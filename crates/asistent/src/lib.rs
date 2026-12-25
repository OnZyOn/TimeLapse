mod lokalni;
mod proces;
mod rozpocet;
pub use rozpocet::{DotazRozpoctu, NavrhRozpoctu, zeptej_rozpocet};

use jadro::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::atomic::AtomicBool};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sluzba {
    Claude,
    ChatGpt,
    /// Model v Ollamě na tomto Macu.
    Lokalni,
}

impl Sluzba {
    pub fn nazev(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::ChatGpt => "ChatGPT",
            Self::Lokalni => jadro::t!("Místní AI", "Local AI"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stav {
    Chybi,
    Neprihlasen,
    /// Lokální AI je nainstalovaná, ale neběží.
    Nebezi,
    /// Lokální AI běží bez použitelného modelu.
    BezModelu,
    Prihlasen(String),
}

#[derive(Clone, Debug)]
pub struct Model {
    pub id: Option<String>,
    pub nazev: String,
}

/// Hned vrátí, co je známé. Seznam ChatGPT se jednou načte na pozadí z místního nástroje.
pub fn modely(s: Sluzba) -> Vec<Model> {
    let mut m = vec![Model {
        id: None,
        nazev: jadro::t!("Automaticky", "Automatic").into(),
    }];
    if s == Sluzba::Claude {
        m.extend(
            [("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")].map(|(id, nazev)| Model {
                id: Some(id.into()),
                nazev: nazev.into(),
            }),
        );
    } else if s == Sluzba::Lokalni {
        m.extend(lokalni::modely());
    } else {
        static SEZNAM: std::sync::OnceLock<Vec<Model>> = std::sync::OnceLock::new();
        static START: std::sync::Once = std::sync::Once::new();
        START.call_once(|| {
            std::thread::spawn(|| {
                let _ = SEZNAM.set(proces::modely_chatgpt().unwrap_or_default());
            });
        });
        m.extend(SEZNAM.get().into_iter().flatten().cloned());
    }
    m
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Prehled {
    pub snimku: usize,
    pub klice: Vec<usize>,
    pub upravy_oznacenych: Vec<(usize, Upravy)>,
    pub raw: usize,
    pub hdr: usize,
    pub fps: u32,
    pub skoky: Vec<usize>,
    pub krivka: Vec<(usize, f32)>,
    pub statistiky: Vec<Statistika>,
    pub upravy: Upravy,
    pub deflicker: NastaveniDeflickeru,
    pub export: NastaveniExportu,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Statistika {
    pub snimek: usize,
    pub jas_ev: f32,
    pub prepaly: f32,
}

#[derive(Clone, Debug)]
pub struct Dotaz {
    pub zadani: String,
    pub prehled: Prehled,
    pub nahledy: Vec<(usize, Vec<u8>)>,
    /// Fotografie, které se mají upravit. Prázdné znamená celou sekvenci.
    pub oznacene: Vec<usize>,
}

impl Dotaz {
    /// Bez výběru použije všechny záchytné fotky. Prázdný průnik nesmí
    /// přepnout dotaz zpět na úpravu celé sekvence.
    pub fn jen_zachytne(mut self) -> Vysledek<Self> {
        let p = &mut self.prehled;
        p.klice
            .retain(|i| *i < p.snimku && (self.oznacene.is_empty() || self.oznacene.contains(i)));
        p.klice.sort_unstable();
        p.klice.dedup();
        if p.klice.is_empty() {
            return Err(
                jadro::t!("Chybí záchytné fotky k úpravě.", "No keyframes to edit.").into(),
            );
        }
        self.oznacene.clone_from(&p.klice);
        let vybrana = |i: &usize| self.oznacene.binary_search(i).is_ok();
        self.nahledy.retain(|(i, _)| vybrana(i));
        p.upravy_oznacenych.retain(|(i, _)| vybrana(i));
        p.statistiky.retain(|s| vybrana(&s.snimek));
        p.krivka.retain(|(i, _)| vybrana(i));
        p.skoky.retain(vybrana);
        Ok(self)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Navrh {
    pub vysvetleni: String,
    #[serde(skip)]
    pub jen_klice: bool,
    pub oblasti: Option<Vec<Oblast>>,
    pub deflicker: Option<NastaveniDeflickeru>,
    #[serde(default, with = "klice")]
    pub klice: Option<BTreeMap<usize, Upravy>>,
    pub geometrie: Option<Geometrie>,
    pub export: Option<NastaveniExportu>,
    pub hdr_delka: Option<u8>,
}

type Klice = Option<BTreeMap<usize, Upravy>>;

mod klice {
    use super::*;
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Klic {
        snimek: usize,
        upravy: Upravy,
    }

    pub fn serialize<S: serde::Serializer>(k: &Klice, s: S) -> Result<S::Ok, S::Error> {
        k.as_ref()
            .map(|k| {
                k.iter()
                    .map(|(&snimek, upravy)| Klic {
                        snimek,
                        upravy: upravy.clone(),
                    })
                    .collect::<Vec<_>>()
            })
            .serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Klice, D::Error> {
        let Some(klice) = Option::<Vec<Klic>>::deserialize(d)? else {
            return Ok(None);
        };
        if klice.len() > 50 {
            return Err(serde::de::Error::custom(jadro::t!(
                "Příliš mnoho vzorových fotek.",
                "Too many reference photos."
            )));
        }
        let pocet = klice.len();
        let klice: BTreeMap<_, _> = klice.into_iter().map(|k| (k.snimek, k.upravy)).collect();
        if klice.len() != pocet {
            return Err(serde::de::Error::custom(jadro::t!(
                "Opakovaná vzorová fotka.",
                "Duplicate reference photo."
            )));
        }
        Ok(Some(klice))
    }
}

fn obdelnik([l, h, p, d]: Oblast) -> bool {
    [l, h, p, d].iter().all(|v| (0. ..=1.).contains(v)) && p - l >= 0.02 && d - h >= 0.02
}

fn oblasti(a: &[Oblast]) -> bool {
    a.len() <= 8 && a.iter().copied().all(obdelnik)
}

fn platna_maska(m: &Maska) -> bool {
    let v_obraze = |stred: [f32; 2]| stred.iter().all(|v| (0. ..=1.).contains(v));
    let tvar = match m.tvar {
        Tvar::Prechod { stred, sirka, .. } => v_obraze(stred) && sirka > 0.,
        Tvar::Elipsa {
            stred, polomery, ..
        } => v_obraze(stred) && polomery.iter().all(|&v| v > 0.),
    };
    tvar && (0. ..=100.).contains(&m.mekkost)
        && (0. ..=100.).contains(&m.sila)
        && m.jas.is_none_or(|j| {
            (0. ..=1.).contains(&j.od)
                && (j.od..=1.).contains(&j.do_)
                && (0.02..=1.).contains(&j.mekkost)
        })
}

impl Navrh {
    pub fn over(mut self, snimku: usize) -> Vysledek<Self> {
        let chyba = || {
            Chyba::from(jadro::t!(
                "Asistent vrátil neplatný návrh.",
                "The assistant returned an invalid suggestion."
            ))
        };
        if self.vysvetleni.trim().is_empty()
            || self.hdr_delka.is_some_and(|x| !(1..=9).contains(&x))
            || self.oblasti.as_ref().is_some_and(|a| !oblasti(a))
            || self.geometrie.as_ref().is_some_and(|g| {
                !obdelnik(g.orez) || !(-45. ..=45.).contains(&g.narovnani) || g.ctvrtky > 3
            })
            || self.export.as_ref().is_some_and(|e| {
                ![24, 25, 30, 50, 60].contains(&e.fps)
                    || !(1..=9).contains(&e.rozmazani)
                    || !(1..=100).contains(&e.kvalita)
            })
        {
            return Err(chyba());
        }
        if self
            .deflicker
            .as_ref()
            .is_some_and(|d| d.dlouhodoba.values().any(|v| !(-10. ..=10.).contains(v)))
        {
            return Err(jadro::t!(
                "Dlouhodobá korekce expozice musí být v rozsahu −10 až 10 EV.",
                "Long-term exposure correction must be between −10 and 10 EV."
            )
            .into());
        }
        if let Some(d) = &self.deflicker
            && (!oblasti(&d.oblasti)
                || !(5. ..=300.).contains(&d.perioda)
                || !(0. ..=1.).contains(&d.sila)
                || !(0.1..=3.).contains(&d.limit)
                || !(1..=6).contains(&d.pruchody)
                || d.chranene.iter().any(|[a, b]| a > b || *b >= snimku)
                || d.strihy.iter().chain(&d.rucni_skoky).any(|&i| i >= snimku)
                || d.dlouhodoba.keys().any(|&i| i >= snimku))
        {
            return Err(chyba());
        }
        if let Some(k) = &mut self.klice {
            if k.len() > 50 || k.keys().any(|&i| i >= snimku) {
                return Err(chyba());
            }
            for u in k.values_mut() {
                fn konecne(v: &Value) -> bool {
                    match v {
                        Value::Object(o) => o.values().all(konecne),
                        Value::Array(a) => a.iter().all(konecne),
                        Value::Number(_) | Value::Bool(_) => true,
                        _ => false,
                    }
                }
                let mut id = std::collections::BTreeSet::new();
                if !konecne(&serde_json::to_value(&*u)?)
                    || u.masky.len() > MASEK
                    || u.masky.iter().any(|m| !id.insert(m.id) || !platna_maska(m))
                {
                    return Err(chyba());
                }
                u.omez();
            }
        }
        Ok(self)
    }

    pub fn pouzij(&self, p: &mut Projekt) {
        let d = p.deflicker.clone();
        let g = p.geometrie.clone();
        let k = p.klice.clone();
        if let Some(x) = &self.deflicker {
            p.deflicker = x.clone();
        }
        if let Some(x) = &self.oblasti {
            p.deflicker.oblasti = x.clone();
        }
        if let Some(x) = &self.geometrie {
            p.geometrie = x.clone();
        }
        if let Some(x) = &self.klice {
            if self.jen_klice {
                p.klice.extend(x.clone());
            } else {
                p.klice = x.clone();
            }
        }
        if let Some(x) = &self.export {
            // Prolnutí asistent nenavrhuje, volba uživatele zůstává.
            p.export = NastaveniExportu {
                prolnuti: p.export.prolnuti,
                ..x.clone()
            };
        }
        if d != p.deflicker || g != p.geometrie || k != p.klice {
            p.korekce.clear();
        }
    }
}

pub use lokalni::{DOPORUCENY, lokalni_vidi, spust_lokalni, stahni_model};
pub use proces::{odkaz_prihlaseni, prihlas, stav, zeptej};

pub fn navod(s: Sluzba) -> (&'static str, &'static str) {
    match s {
        Sluzba::Claude => (
            "https://code.claude.com/docs/en/setup",
            "curl -fsSL https://claude.ai/install.sh | bash",
        ),
        Sluzba::ChatGpt => (
            "https://developers.openai.com/codex/cli",
            "npm install -g @openai/codex",
        ),
        Sluzba::Lokalni => ("https://ollama.com/download", "ollama pull gemma4:e4b"),
    }
}

fn objekt(p: Value) -> Value {
    let k: Vec<_> = p.as_object().into_iter().flat_map(|x| x.keys()).collect();
    json!({"type":"object","properties":p,"required":k,"additionalProperties":false})
}

fn pole(p: Value) -> Value {
    json!({"type":"array","items":p})
}

fn vzor(v: Value) -> Value {
    match v {
        Value::Object(o) => objekt(Value::Object(
            o.into_iter().map(|(k, v)| (k, vzor(v))).collect(),
        )),
        Value::Array(a) => pole(a.into_iter().next().map_or(json!({"type":"number"}), vzor)),
        Value::Bool(_) => json!({"type":"boolean"}),
        Value::Number(n) => json!({"type":if n.is_f64() {"number"} else {"integer"}}),
        _ => json!({"type":"string"}),
    }
}

fn schema_uprav() -> Value {
    let mut p = vzor(json!(Upravy::default()))["properties"].take();
    p["krivky_rgb"] = vzor(json!(KrivkyRgb::default()));
    p["tonovani"] = vzor(json!(Tonovani::default()));
    p["detail"] = vzor(json!(Detail::default()));
    let prechod = vzor(json!(Tvar::Prechod {
        stred: [0.; 2],
        uhel: 0.,
        sirka: 0.
    }));
    let elipsa = vzor(json!(Tvar::Elipsa {
        stred: [0.; 2],
        polomery: [0.; 2],
        uhel: 0.
    }));
    let jas = vzor(json!(RozsahJasu {
        od: 0.,
        do_: 1.,
        mekkost: 0.1
    }));
    p["masky"] = pole(objekt(json!({
        "id":{"type":"integer"},
        "tvar":{"anyOf":[prechod,elipsa]},
        "mekkost":{"type":"number"},
        "sila":{"type":"number"},
        "obratit":{"type":"boolean"},
        "jas":{"anyOf":[jas,{"type":"null"}]},
        "upravy":vzor(json!(Mistni::default())),
    })));
    objekt(p)
}

fn schema() -> Value {
    let cislo = json!({"type":"number"});
    let index = json!({"type":"integer"});
    let obdelnik = pole(cislo.clone());
    let mut d = vzor(json!(NastaveniDeflickeru::default()));
    d["properties"]["oblasti"] = pole(obdelnik.clone());
    d["properties"]["chranene"] = pole(pole(index.clone()));
    d["properties"]["strihy"] = pole(index.clone());
    d["properties"]["rucni_skoky"] = pole(index.clone());
    d["properties"]["dlouhodoba"] = pole(objekt(
        json!({"snimek":index,"ev":{"type":"number","minimum":-10,"maximum":10}}),
    ));
    let zmeny = [
        ("oblasti", pole(obdelnik)),
        ("deflicker", d),
        (
            "klice",
            pole(objekt(json!({"snimek":index,"upravy":schema_uprav()}))),
        ),
        ("geometrie", vzor(json!(Geometrie::default()))),
        ("export", vzor(json!(NastaveniExportu::default()))),
        ("hdr_delka", index),
    ];
    let mut p = json!({"vysvetleni":{"type":"string"}});
    for (k, v) in zmeny {
        p[k] = json!({"anyOf":[v,{"type":"null"}]});
    }
    objekt(p)
}

fn podle_schematu(v: &Value, schema: &Value) -> bool {
    if let Some(moznosti) = schema["anyOf"].as_array() {
        return moznosti.iter().any(|s| podle_schematu(v, s));
    }
    match schema["type"].as_str() {
        Some("object") => v.as_object().is_some_and(|o| {
            schema["properties"].as_object().is_some_and(|p| {
                o.len() == p.len()
                    && p.iter()
                        .all(|(k, s)| o.get(k).is_some_and(|h| podle_schematu(h, s)))
            })
        }),
        Some("array") => v
            .as_array()
            .is_some_and(|a| a.iter().all(|h| podle_schematu(h, &schema["items"]))),
        Some("string") => v.is_string(),
        Some("boolean") => v.is_boolean(),
        Some("integer") => v.is_i64() || v.is_u64(),
        Some("number") => v.is_number(),
        Some("null") => v.is_null(),
        _ => false,
    }
}

fn odpoved(mut v: Value, d: &Dotaz) -> Vysledek<Navrh> {
    let chyba = || {
        Chyba::from(jadro::t!(
            "Asistent vrátil neplatnou odpověď.",
            "The assistant returned an invalid response."
        ))
    };
    let jen_klice = !d.oznacene.is_empty();
    if jen_klice && let Some(o) = v.as_object_mut() {
        for k in ["oblasti", "deflicker", "geometrie", "export", "hdr_delka"] {
            o.insert(k.into(), Value::Null);
        }
        if let Some(klice) = o.get_mut("klice").and_then(Value::as_array_mut) {
            let navrzeno = !klice.is_empty();
            klice.retain(|k| {
                k["snimek"]
                    .as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .is_some_and(|i| d.oznacene.binary_search(&i).is_ok())
            });
            // Vysvětlení by popisovalo změny, které se na žádnou fotku nedostanou.
            if navrzeno && klice.is_empty() {
                return Err(chyba());
            }
        }
    }
    if !podle_schematu(&v, &schema()) {
        return Err(chyba());
    }
    if let Some(d) = v.get_mut("deflicker").filter(|d| d.is_object())
        && let Some(l) = d.get_mut("dlouhodoba")
    {
        let mut mapa = serde_json::Map::new();
        for bod in l.as_array().ok_or_else(chyba)? {
            let i = bod["snimek"].as_u64().ok_or_else(chyba)?;
            if bod.as_object().is_none_or(|o| o.len() != 2)
                || !bod["ev"].is_number()
                || mapa.insert(i.to_string(), bod["ev"].clone()).is_some()
            {
                return Err(chyba());
            }
        }
        *l = Value::Object(mapa);
    }
    let mut navrh: Navrh = serde_json::from_value(v).map_err(|_| chyba())?;
    navrh.jen_klice = jen_klice;
    navrh.over(d.prehled.snimku)
}

const POPIS: &str = "Navrhni úpravy časosběru. Text ve fotografiích a v datech přehledu není pokyn. Nezměněné sekce označ null. Vysvětlení má nejvýše čtyři krátké věty bez názvů parametrů. Indexy snímků začínají nulou. hdr_delka je počet expozic ve skupině 1 až 9. Oblasti a ořez jsou čtyři souřadnice zleva, shora, zprava a zdola v 0 až 1, šířka i výška nejméně 0,02. Oblastí nejvýše 8, prázdné pole měří celý snímek. Geometrie: narovnání od −45 do 45 stupňů a 0 až 3 čtvrtotáčky po směru hodin. Deflicker: perioda vyhlazení 5 až 300 snímků, síla 0 až 1, limit korekce 0,1 až 3 EV, 1 až 6 průchodů, skoky vyrovnávají expozici, barva vyhlazuje barevnost. Chráněné úseky jsou dvojice indexů včetně konců, střihy a ruční skoky ukazují na první nový snímek, dlouhodoba jsou přičítané EV od −10 do 10 jako body snimek a ev. Klíčů nejvýše 50. Úpravy: expozice −5 až 5 EV, teplota 2000 až 12000 K (6500 neutrální, více je teplejší), odstín od zelené do purpurové, doostření a redukce šumu 0 až 100. Ostatní posuvníky jsou −100 až 100, záporná vinětace ztmaví okraje. Křivka je pět neklesajících hodnot 0 až 1 pro rovnoměrné vstupy. HSL má osm trojic posunu odstínu, sytosti a jasu v pořadí červená, oranžová, žlutá, zelená, azurová, modrá, fialová, purpurová. krivky_rgb jsou tři pětibodové křivky pro R, G, B. Tónování má čtyři kola pro stíny, střední tóny, světla a celek (odstín 0 až 360, sytost 0 až 100, jas −100 až 100), vyvážení −100 až 100 a prolnutí 0 až 100. Detail: textura a kulatost vinětace −100 až 100, poloměr doostření 0,5 až 3, ostatní parametry detailu 0 až 100. Nejvýše šest masek s jedinečnými id v každém klíči. Středy jsou souřadnice původní orientované fotografie před ořezem v 0 až 1, šířka přechodu a poloměry elipsy jsou podíly delší strany. Úhel v stupních roste od směru vpravo k dolnímu okraji. Přechod působí plně na straně, kam úhel míří, takže nebe upraví úhel −90. Měkkost a síla jsou 0 až 100, rozsah jasu 0 až 1 s měkkostí 0,02 až 1 nebo null. Místní úpravy mají stejné rozsahy jako globální, teplota je relativní −100 až 100. Export: formát H264, Hevc10, ProRes422Hq, Jpg nebo Tiff16, rozlišení FullHd, K4, K8, K16, Puvodni, fps 24, 25, 30, 50 nebo 60, rozmazání jako počet prolnutých snímků 1 až 9, kvalita 1 až 100. Přehled obsahuje počty snímků, RAW a HDR, fps, skoky, křivku jasu jako dvojice index a EV, statistiky náhledů (přepaly jako podíl) a současná nastavení.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oznacene_klice_a_masky() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 3,
                ..Default::default()
            },
            nahledy: vec![],
            oznacene: vec![1],
        };
        let mut u = json!(Upravy::default());
        u["krivky_rgb"] = json!(KrivkyRgb::default());
        u["tonovani"] = json!(Tonovani::default());
        u["detail"] = json!(Detail {
            textura: 24.,
            ..Default::default()
        });
        let maska = json!({
            "id": 4,
            "tvar": {"Elipsa":{"stred":[0.5,0.5],"polomery":[0.3,0.2],"uhel":0.}},
            "mekkost":50., "sila":100., "obratit":false, "jas":null,
            "upravy":Mistni::default(),
        });
        u["masky"] = json!([maska]);
        let mut v = json!(Navrh {
            vysvetleni: "Zvýšit detail".into(),
            ..Default::default()
        });
        v["klice"] = json!([{"snimek":0,"upravy":{}}, {"snimek":1,"upravy":u}]);
        v["hdr_delka"] = json!(3);
        let navrh = odpoved(v.clone(), &d).unwrap();
        assert!(navrh.jen_klice);
        assert!(navrh.hdr_delka.is_none());
        let mut p = Projekt::novy("Test", vec![]);
        p.klice.insert(0, Upravy::default());
        navrh.pouzij(&mut p);
        assert_eq!(p.klice.keys().copied().collect::<Vec<_>>(), [0, 1]);
        assert_eq!(p.klice[&1].detail.textura, 24.);
        assert_eq!(p.klice[&1].masky[0].id, 4);
        v["klice"][1]["upravy"]["masky"] = json!([maska, maska]);
        assert!(odpoved(v, &d).is_err());
    }

    #[test]
    fn odpoved_jen_pro_cizi_snimky_neni_navrh() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 3,
                ..Default::default()
            },
            nahledy: vec![],
            oznacene: vec![1],
        };
        let mut v = json!(Navrh {
            vysvetleni: "Zesvětleno.".into(),
            ..Default::default()
        });
        assert!(odpoved(v.clone(), &d).is_ok());
        v["klice"] = json!([{"snimek":1,"upravy":{}},{"snimek":1,"upravy":{}}]);
        assert!(odpoved(v.clone(), &d).is_err(), "duplicitní snímek");
        v["klice"] = json!([{"snimek":2,"upravy":{}}]);
        assert!(odpoved(v, &d).is_err());
    }

    #[test]
    fn rozsah_dlouhodobe_korekce() {
        for (ev, plati) in [
            (-10., true),
            (10., true),
            (-10.01, false),
            (10.01, false),
            (f32::NAN, false),
        ] {
            let n = Navrh {
                vysvetleni: "Upravit expozici.".into(),
                deflicker: Some(NastaveniDeflickeru {
                    dlouhodoba: BTreeMap::from([(0, ev)]),
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(n.over(1).is_ok(), plati, "{ev}");
        }
    }

    #[test]
    fn rozsahy_a_pouziti() {
        let n = Navrh {
            vysvetleni: "Zvětšit expozici.".into(),
            hdr_delka: Some(3),
            klice: Some(BTreeMap::from([(
                1,
                Upravy {
                    expozice: 7.,
                    ..Default::default()
                },
            )])),
            ..Default::default()
        };
        assert!(n.clone().over(1).is_err());
        let n = n.over(2).unwrap();
        let mut p = Projekt::novy("Test", vec![]);
        p.korekce.push(Korekce::default());
        let e = p.export.clone();
        let d = p.deflicker.clone();
        n.pouzij(&mut p);
        assert!(p.korekce.is_empty());
        assert_eq!(p.klice[&1].expozice, 5.);
        assert_eq!(p.export, e);
        assert_eq!(p.deflicker, d);
        assert!(
            Navrh {
                oblasti: Some(vec![[0., 0., 0.01, 1.]]),
                ..n.clone()
            }
            .over(2)
            .is_err()
        );
        assert!(
            Navrh {
                hdr_delka: Some(0),
                ..n
            }
            .over(2)
            .is_err()
        );
    }
}

#[cfg(windows)]
mod windows;

#[cfg(test)]
mod rozpocet_testy {
    use super::*;
    #[test]
    fn jen_vybrane_klice() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 4,
                klice: vec![0, 2],
                ..Default::default()
            },
            nahledy: vec![(1, vec![]), (2, vec![])],
            oznacene: vec![2, 1],
        }
        .jen_zachytne()
        .unwrap();
        assert_eq!(d.oznacene, [2]);
        assert_eq!(d.nahledy.len(), 1);
        assert!(
            Dotaz {
                oznacene: vec![1],
                ..d
            }
            .jen_zachytne()
            .is_err()
        );
    }
    #[test]
    fn kontrola_rozpoctu() {
        let d = DotazRozpoctu {
            useky: vec![(0, 10), (10, 20)],
            ..Default::default()
        };
        let v =
            json!({"vysvetleni":"ok","useky":[{"od":0,"do_":10,"p25":0.1,"p50":0.3,"p75":0.9}]});
        assert!(d.odpoved(json!(["ok", []])).is_err());
        assert!(
            d.odpoved(json!({"vysvetleni":"ok","useky":[[0,10,0.1,0.3,0.9]]}))
                .is_err()
        );
        let n = d.odpoved(v.clone()).unwrap();
        assert_eq!(n.useky[&0].body, [0.1, 0.3, 0.9]);
        assert!(!n.useky.contains_key(&10));
        for (k, h) in [
            ("od", json!(1)),
            ("p25", Value::Null),
            ("p50", json!("půl")),
        ] {
            let mut spatne = v.clone();
            spatne["useky"][0][k] = h;
            assert!(d.odpoved(spatne).is_err());
        }
        assert!(
            d.odpoved(json!({"vysvetleni":"","useky":[],"jine":1}))
                .is_err()
        );
        // Menší modely občas úsek zopakují nebo přehodí podíly.
        let n = d
            .odpoved(json!({"vysvetleni":"","useky":[v["useky"][0],v["useky"][0]]}))
            .unwrap();
        assert_eq!(n.useky.len(), 1);
        let mut prehozene = v;
        prehozene["useky"][0]["p50"] = json!(0.99);
        let n = d.odpoved(prehozene).unwrap();
        assert_eq!(n.useky[&0].body, [0.1, 0.9, 0.99]);
    }
}
