use super::*;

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
    od: usize,
    do_: usize,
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
        if !podle_schematu(&v, &schema_rozpoctu()) {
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
            if od >= do_
                || !self.useky.contains(&(od, do_))
                || useky.contains_key(&od)
                || ![0., p25, p50, p75, 1.].is_sorted()
            {
                return Err(chyba());
            }
            useky.insert(
                od,
                Rozlozeni {
                    do_,
                    body: [p25, p50, p75].map(|v| v as f32),
                },
            );
        }
        Ok(NavrhRozpoctu {
            vysvetleni: o.vysvetleni,
            useky,
        })
    }
}

fn schema_rozpoctu() -> Value {
    let index = json!({"type":"integer","minimum":0});
    let podil = json!({"type":"number","minimum":0,"maximum":1});
    let usek = objekt(json!({"od":index,"do_":index,"p25":podil,"p50":podil,"p75":podil}));
    objekt(json!({"vysvetleni":{"type":"string"},"useky":pole(usek)}))
}

pub fn zeptej_rozpocet(
    s: Sluzba,
    model: Option<&str>,
    d: &DotazRozpoctu,
    stop: &AtomicBool,
) -> Vysledek<NavrhRozpoctu> {
    let schema = schema_rozpoctu();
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
        "Estimate how far edits should progress at 25%, 50%, 75% of each frame interval based on the EV trend. Use nondecreasing fractions 0 <= p25 <= p50 <= p75 <= 1. Ignore flicker. Use 0.25, 0.5, 0.75 when uncertain. Return each requested interval once. Briefly explain in {jazyk}. JSON schema: {schema}\nIntervals [od,do_]: {}\nKeyframes [index,EV,exposure,temperature,tint,contrast,highlights,shadows,saturation]: {}\nBrightness [index,EV]: {}",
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
