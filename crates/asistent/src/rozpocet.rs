use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default)]
pub struct DotazRozpoctu {
    pub useky: Vec<(usize, usize)>,
    /// Dvojice index snímku a jas v EV.
    pub krivka: Vec<(usize, f32)>,
    /// Index, jas v EV a úpravy. Model uvidí jen hlavní posuvníky.
    pub zachytne: Vec<(usize, f32, Upravy)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavrhRozpoctu {
    pub vysvetleni: String,
    /// Chybějící úseky mají rovnoměrný průběh. Nahrazuje celou mapu projektu.
    pub useky: BTreeMap<usize, Rozlozeni>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Odpoved {
    vysvetleni: String,
    useky: Vec<Usek>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Usek {
    od: i128,
    do_: i128,
    p25: f64,
    p50: f64,
    p75: f64,
}

impl DotazRozpoctu {
    pub(super) fn odpoved(&self, v: Value) -> Vysledek<NavrhRozpoctu> {
        let chyba = || {
            Chyba::from(jadro::t!(
                "Asistent vrátil neplatné rozpočítání.",
                "The assistant returned invalid interpolation data."
            ))
        };
        if !podle_schematu(&v, &schema_rozpoctu(&[], false)) {
            return Err(chyba());
        }
        let o: Odpoved = serde_json::from_value(v).map_err(|_| chyba())?;
        let mut useky = BTreeMap::new();
        for Usek {
            od,
            do_,
            p25,
            p50,
            p75,
        } in o.useky
        {
            let (Ok(od), Ok(do_)) = (usize::try_from(od), usize::try_from(do_)) else {
                continue;
            };
            if od >= do_ || !self.useky.contains(&(od, do_)) || useky.contains_key(&od) {
                continue;
            }
            let mut body = [p25, p50, p75];
            if body.iter().all(|v| (1. ..=100.).contains(v)) && body.iter().any(|&v| v > 1.) {
                body = body.map(|v| v / 100.);
            }
            let mut body = body.map(|v| v.clamp(0., 1.) as f32);
            body.sort_by(f32::total_cmp);
            useky.insert(od, Rozlozeni { do_, body });
        }
        if useky.is_empty() && !self.useky.is_empty() {
            return Err(chyba());
        }
        Ok(NavrhRozpoctu {
            vysvetleni: o.vysvetleni,
            useky,
        })
    }
}

fn schema_rozpoctu(useky: &[(usize, usize)], presny_pocet: bool) -> Value {
    let index = |hodnoty: BTreeSet<usize>| {
        if hodnoty.is_empty() {
            json!({"type":"integer","minimum":0})
        } else {
            json!({"type":"integer","enum":hodnoty})
        }
    };
    let od = index(useky.iter().map(|&(od, _)| od).collect());
    let do_ = index(useky.iter().map(|&(_, do_)| do_).collect());
    let podil = json!({"type":"number","minimum":0,"maximum":1});
    let mut polozky = pole(objekt(
        json!({"od":od,"do_":do_,"p25":podil,"p50":podil,"p75":podil}),
    ));
    if presny_pocet {
        polozky["minItems"] = json!(useky.len());
        polozky["maxItems"] = json!(useky.len());
    }
    objekt(json!({"vysvetleni":{"type":"string"},"useky":polozky}))
}

pub fn zeptej_rozpocet(
    s: Sluzba,
    model: Option<&str>,
    d: &DotazRozpoctu,
    stop: &AtomicBool,
) -> Vysledek<NavrhRozpoctu> {
    let schema = schema_rozpoctu(&d.useky, s == Sluzba::Lokalni);
    let (od, do_) = d.useky.first().copied().unwrap_or((0, 10));
    let priklad = json!({"od":od,"do_":do_,"p25":0.25,"p50":0.5,"p75":0.75});
    let krivka = if d.krivka.len() > 200 {
        (0..200)
            .map(|i| d.krivka[i * (d.krivka.len() - 1) / 199])
            .collect::<Vec<_>>()
    } else {
        d.krivka.clone()
    };
    let zachytne: Vec<_> = d
        .zachytne
        .iter()
        .map(|(i, ev, u)| {
            json!([
                i, ev, u.expozice, u.teplota, u.odstin, u.kontrast, u.svetla, u.stiny, u.sytost
            ])
        })
        .collect();
    let jazyk = jadro::t!("Czech", "English");
    let prompt = format!(
        "Estimate how far edits should progress at 25%, 50%, 75% of each frame interval based on the EV trend. Use nondecreasing fractions 0 <= p25 <= p50 <= p75 <= 1. Ignore flicker. Use 0.25, 0.5, 0.75 when uncertain. Return each requested interval once. Example of one item in useky: {priklad}. Briefly explain in {jazyk}. JSON schema: {schema}\nIntervals [od,do_]: {}\nKeyframes [index,EV,exposure,temperature,tint,contrast,highlights,shadows,saturation]: {}\nBrightness [index,EV]: {}",
        json!(d.useky),
        json!(zachytne),
        json!(krivka)
    );
    let v = if s == Sluzba::Lokalni {
        lokalni::rozpocet(model, schema, prompt, stop)?
    } else {
        proces::vzdalene(
            s,
            model,
            stop,
            &proces::cesty(),
            proces::CEKANI,
            proces::Zprava {
                prompt,
                schema: schema.to_string(),
                nahledy: vec![],
            },
        )?
    };
    d.odpoved(v)
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn rozpocet_opravi_hodnoty_a_vynecha_neplatne_useky() {
        let d = DotazRozpoctu {
            useky: vec![(0, 10), (10, 20), (20, 30)],
            ..Default::default()
        };
        let v = json!({"vysvetleni":"ok","useky":[
            {"od":-1,"do_":10,"p25":0.1,"p50":0.3,"p75":0.9},
            {"od":0,"do_":20,"p25":0.1,"p50":0.3,"p75":0.9},
            {"od":10,"do_":0,"p25":0.1,"p50":0.3,"p75":0.9},
            {"od":0,"do_":10,"p25":75,"p50":1,"p75":50},
            {"od":0,"do_":10,"p25":0.1,"p50":0.3,"p75":0.9},
            {"od":10,"do_":20,"p25":2,"p50":0.4,"p75":-0.1}
        ]});
        let n = d.odpoved(v).unwrap();
        assert_eq!(n.useky[&0].body, [0.01, 0.5, 0.75]);
        assert_eq!(n.useky[&10].body, [0., 0.4, 1.]);
        assert!(!n.useky.contains_key(&20));
        assert!(d.odpoved(json!({"vysvetleni":"","useky":[]})).is_err());
        assert!(
            d.odpoved(json!({"vysvetleni":"","useky":[[0,10,0.25,0.5,0.75]]}))
                .is_err()
        );
        assert!(
            d.odpoved(
                json!({"vysvetleni":"","useky":[{"od":10,"do_":0,"p25":0.25,"p50":0.5,"p75":0.75}]})
            )
            .is_err()
        );
        assert!(
            d.odpoved(
                json!({"vysvetleni":"","useky":[{"od":0,"do_":10,"p25":null,"p50":0.5,"p75":0.75}]})
            )
            .is_err()
        );
    }
}
