//! Nastavení aplikace, nedávné projekty, rozpracované projekty a doplněk projektu.
use asistent::Sluzba;
use jadro::{Fotka, Jazyk, Projekt};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Kam aplikace zapisuje a zda smí na síť. Testy dostanou dočasnou složku.
#[derive(Clone, Debug)]
pub struct Prostredi {
    pub data: PathBuf,
    pub mezipamet: PathBuf,
    pub offline: bool,
}
impl Prostredi {
    pub fn vychozi() -> Self {
        #[cfg(unix)]
        let domov = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into()));
        Self {
            #[cfg(windows)]
            data: crate::windows::slozka("APPDATA"),
            #[cfg(windows)]
            mezipamet: crate::windows::slozka("LOCALAPPDATA").join("Cache"),
            #[cfg(unix)]
            data: domov.join("Library/Application Support/TimeLapse"),
            #[cfg(unix)]
            mezipamet: domov.join("Library/Caches/cz.onzy.timelapse"),
            offline: std::env::var_os("TIMELAPSE_OFFLINE").is_some_and(|v| v != "0"),
        }
    }
    pub fn rozpracovane(&self) -> PathBuf {
        self.data.join("Rozpracované")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nedavny {
    pub cesta: PathBuf,
    pub nazev: String,
    pub snimku: usize,
    /// Sekundy od roku 1970.
    pub cas: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nastaveni {
    pub nedavne: Vec<Nedavny>,
    pub sluzba: asistent::Sluzba,
    pub model_claude: Option<String>,
    pub model_chatgpt: Option<String>,
    pub model_lokalni: Option<String>,
    pub souhlas: bool,
    pub kontrolovat: bool,
    pub slozka_exportu: Option<PathBuf>,
    /// `None` znamená jazyk podle macOS.
    pub jazyk: Option<Jazyk>,
}
impl Default for Nastaveni {
    fn default() -> Self {
        Self {
            nedavne: vec![],
            sluzba: asistent::Sluzba::Claude,
            model_claude: None,
            model_chatgpt: None,
            model_lokalni: None,
            souhlas: false,
            kontrolovat: true,
            slozka_exportu: None,
            jazyk: None,
        }
    }
}
impl Nastaveni {
    /// Přepne jazyk textů, chyb i nabídky. Bez volby platí jazyk systému.
    pub fn pouzij_jazyk(&self) {
        let j = self.jazyk.unwrap_or_else(apple::jazyk_systemu);
        jadro::nastav_jazyk(j);
        apple::nastav_jazyk(j);
    }
    pub fn nacti(p: &Prostredi) -> Self {
        std::fs::read(p.data.join("nastaveni.json"))
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }
    pub fn uloz(&self, p: &Prostredi) {
        let _ = std::fs::create_dir_all(&p.data);
        if let (Ok(d), Ok(mut t)) = (
            serde_json::to_vec_pretty(self),
            tempfile::NamedTempFile::new_in(&p.data),
        ) && std::io::Write::write_all(&mut t, &d).is_ok()
        {
            let _ = t.persist(p.data.join("nastaveni.json"));
        }
    }
    pub fn pridej_nedavny(&mut self, cesta: &Path, p: &Projekt) {
        self.nedavne.retain(|n| n.cesta != cesta);
        self.nedavne.insert(
            0,
            Nedavny {
                cesta: cesta.into(),
                nazev: nazev_slozky(cesta),
                snimku: p.snimky.len(),
                cas: ted(),
            },
        );
        self.nedavne.truncate(8);
    }
}

pub const BOK: &str = "rozhrani.json";
/// Stav, který do projektu nepatří, ale po otevření se hodí.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bok {
    /// Otisk úprav při posledním odstranění blikání.
    pub otisk: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blikani_zastaralo: bool,
    pub vynechane_pri_behu: Option<Vec<usize>>,
    pub rms_pred: Option<f64>,
    pub rms_po: Option<f64>,
    pub pruchody: u8,
    /// Fotografie z neúplné série HDR, které se nepoužily.
    pub zbytek: Vec<Fotka>,
    pub snimek: usize,
    pub ignoruje_mezery: bool,
}
impl Bok {
    pub fn vynechane(p: &Projekt) -> Vec<usize> {
        p.snimky
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.vynechan.then_some(i))
            .collect()
    }
    pub fn dopln_vynechane(&mut self, p: &Projekt) {
        // Starší projekty znají jen výběr při uložení.
        if self.otisk.is_some() {
            self.vynechane_pri_behu
                .get_or_insert_with(|| Self::vynechane(p));
        }
    }
    pub fn pokryva(&self, p: &Projekt) -> bool {
        // Vynechání může změnit sousedy dopočítaného snímku.
        if p.ma_dopocet() {
            return self.vynechane_pri_behu.as_ref() == Some(&Self::vynechane(p));
        }
        self.vynechane_pri_behu
            .iter()
            .flatten()
            .all(|&i| p.snimky.get(i).is_some_and(|s| s.vynechan))
    }

    pub fn nacti(slozka: &Path) -> Self {
        std::fs::read(slozka.join(BOK))
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }
}

pub fn ted() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
pub fn nazev_slozky(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn nazev_souboru(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn je_projekt(p: &Path) -> bool {
    p.join("projekt.json").is_file()
}
pub fn prazdna(p: &Path) -> bool {
    std::fs::read_dir(p).is_ok_and(|mut d| d.next().is_none())
}
/// Název bez znaků, které v názvu souboru nejdou použít.
pub fn bezpecny_nazev(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if matches!(c, '/' | ':' | '\0')
                || cfg!(windows)
                    && (c.is_control() || matches!(c, '\\' | '<' | '>' | '"' | '|' | '?' | '*'))
            {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_owned();
    #[cfg(windows)]
    let s = crate::windows::nazev(s.trim_end_matches(['.', ' ']));
    if s.is_empty() {
        jadro::t!("Časosběr", "Timelapse").into()
    } else {
        s
    }
}
/// Cesta, která ještě neexistuje: „Západ.mp4“, „Západ 2.mp4“ a tak dál.
pub fn volna_cesta(slozka: &Path, nazev: &str, pripona: Option<&str>) -> PathBuf {
    let jmeno = |s: &str| match pripona {
        Some(p) => slozka.join(format!("{s}.{p}")),
        None => slozka.join(s),
    };
    let prvni = jmeno(nazev);
    if !prvni.exists() {
        return prvni;
    }
    (2..)
        .map(|i| jmeno(&format!("{nazev} {i}")))
        .find(|c| !c.exists())
        .unwrap_or(prvni)
}
/// Rozpracované projekty, které zůstaly po pádu. Nejnovější první.
pub fn opustene(p: &Prostredi) -> Vec<Nedavny> {
    let mut v: Vec<Nedavny> = std::fs::read_dir(p.rozpracovane())
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let cesta = e.ok()?.path();
            let cas = std::fs::metadata(cesta.join("projekt.json"))
                .ok()?
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            let q = Projekt::otevri(&cesta).ok()?;
            Some(Nedavny {
                nazev: q.nazev,
                snimku: q.snimky.len(),
                cesta,
                cas,
            })
        })
        .collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.cas));
    v
}
/// „před 5 minutami“, „včera“, „před 3 dny“.
pub fn pred(cas: u64) -> String {
    let s = ted().saturating_sub(cas);
    match s {
        0..60 => jadro::t!("před chvílí", "just now").into(),
        60..3600 => {
            let m = s / 60;
            if m == 1 {
                jadro::t!("před minutou", "1 minute ago").into()
            } else {
                jadro::tf!("před {m} minutami", "{m} minutes ago")
            }
        }
        3600..86400 => {
            let h = s / 3600;
            if h == 1 {
                jadro::t!("před hodinou", "1 hour ago").into()
            } else {
                jadro::tf!("před {h} hodinami", "{h} hours ago")
            }
        }
        86400..172800 => jadro::t!("včera", "yesterday").into(),
        _ => jadro::tf!(
            "před {} dny",
            "{} days ago",
            crate::vzhled::cislo((s / 86400) as f64, 0)
        ),
    }
}

pub(crate) type VysledekVzhledu = jadro::Vysledek<(Vec<(String, jadro::Upravy)>, bool)>;

pub fn nazev_vzhledu(nazev: &str) -> String {
    let nazev = nazev.trim_matches(|c: char| c == '.' || c.is_whitespace());
    bezpecny_nazev(&nazev.replace(['\\', '<', '>', '"', '|', '?', '*'], "-"))
}

pub fn nacti_vzhledy(data: &Path) -> Vec<(String, jadro::Upravy)> {
    let mut vzhledy: Vec<_> = std::fs::read_dir(data.join("vzhledy"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            if !z.file_type().ok()?.is_file() {
                return None;
            }
            let cesta = z.path();
            let nazev = cesta.file_stem()?.to_str()?;
            if cesta.extension()?.to_str()? != "json" || nazev_vzhledu(nazev) != nazev {
                return None;
            }
            let soubor = std::fs::File::open(&cesta).ok()?;
            use std::io::Read;
            let mut obsah = Vec::new();
            soubor.take(16_385).read_to_end(&mut obsah).ok()?;
            if obsah.len() > 16_384 {
                return None;
            }
            let mut u: jadro::Upravy = serde_json::from_slice(&obsah).ok()?;
            u.omez();
            Some((nazev.to_owned(), u))
        })
        .collect();
    vzhledy.sort_by(|a, b| a.0.cmp(&b.0));
    vzhledy
}

/// Vrací false, pokud již existuje soubor a nahrazení nebylo potvrzeno.
pub fn uloz_vzhled(
    data: &Path,
    nazev: &str,
    u: &jadro::Upravy,
    nahradit: bool,
) -> jadro::Vysledek<bool> {
    let slozka = data.join("vzhledy");
    std::fs::create_dir_all(&slozka)?;
    let cesta = slozka.join(format!("{}.json", nazev_vzhledu(nazev)));
    let mut docasny = tempfile::NamedTempFile::new_in(&slozka)?;
    serde_json::to_writer(docasny.as_file_mut(), u)?;
    if nahradit {
        docasny.persist(cesta).map_err(|e| e.error)?;
    } else if let Err(e) = docasny.persist_noclobber(cesta) {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            return Ok(false);
        }
        return Err(e.error.into());
    }
    Ok(true)
}

pub fn smaz_vzhled(data: &Path, nazev: &str) -> jadro::Vysledek<()> {
    std::fs::remove_file(
        data.join("vzhledy")
            .join(format!("{}.json", nazev_vzhledu(nazev))),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cesty() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            volna_cesta(d.path(), "Západ", Some("mp4")),
            d.path().join("Západ.mp4")
        );
        std::fs::write(d.path().join("Západ.mp4"), "").unwrap();
        assert_eq!(
            volna_cesta(d.path(), "Západ", Some("mp4")),
            d.path().join("Západ 2.mp4")
        );
        assert_eq!(bezpecny_nazev(" a/b:c "), "a-b-c");
        assert_eq!(bezpecny_nazev(""), "Časosběr");
    }

    #[test]
    fn oprava_vraceny_snimek() {
        let f = Fotka {
            cesta: "a.jpg".into(),
            meta: Default::default(),
        };
        let mut p = Projekt::novy("test", jadro::seskup(vec![f; 3], 1).0);
        p.snimky[1].vynechan = true;
        let mut bok: Bok = serde_json::from_str(r#"{"otisk":42}"#).unwrap();
        bok.dopln_vynechane(&p);
        p.snimky[2].vynechan = true;
        assert!(bok.pokryva(&p));
        let mut bok: Bok = serde_json::from_slice(&serde_json::to_vec(&bok).unwrap()).unwrap();
        bok.dopln_vynechane(&p);
        p.snimky[2].vynechan = false;
        assert!(bok.pokryva(&p));
        p.snimky[1].vynechan = false;
        assert!(!bok.pokryva(&p));
    }
}

/// Souhlas vybrané služby zůstává v nastavení, kde ho mění i dialog.
fn cesta_souhlasu(data: &std::path::Path, sluzba: Sluzba) -> std::path::PathBuf {
    data.join(match sluzba {
        Sluzba::Claude => "souhlas-claude",
        Sluzba::ChatGpt => "souhlas-chatgpt",
        Sluzba::Lokalni => unreachable!(),
    })
}

pub(crate) fn vymen_souhlas(
    data: &std::path::Path,
    puvodni: Sluzba,
    souhlas: bool,
    nova: Sluzba,
) -> std::io::Result<bool> {
    if puvodni == nova {
        return Ok(nova != Sluzba::Lokalni && souhlas);
    }
    let nacteny = nova != Sluzba::Lokalni
        && std::fs::read(cesta_souhlasu(data, nova)).is_ok_and(|d| d == b"1");
    if puvodni == Sluzba::Lokalni {
        return Ok(nacteny);
    }
    std::fs::create_dir_all(data)?;
    std::fs::write(
        cesta_souhlasu(data, puvodni),
        if souhlas { b"1" } else { b"0" },
    )?;
    Ok(nacteny)
}

#[test]
fn souhlas_patri_vybrane_sluzbe() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (Sluzba::Claude, Sluzba::ChatGpt);
    assert!(!vymen_souhlas(d.path(), a, true, b).unwrap());
    assert!(vymen_souhlas(d.path(), b, true, a).unwrap());
    assert!(vymen_souhlas(d.path(), a, false, b).unwrap());
    assert!(!vymen_souhlas(d.path(), b, true, a).unwrap());
}

#[test]
fn lokalni_ai_neprenasi_souhlas() {
    let d = tempfile::tempdir().unwrap();
    let (a, b, l) = (Sluzba::Claude, Sluzba::ChatGpt, Sluzba::Lokalni);
    assert!(!vymen_souhlas(d.path(), a, true, l).unwrap());
    assert!(!vymen_souhlas(d.path(), l, true, b).unwrap());
    assert!(!vymen_souhlas(d.path(), b, false, l).unwrap());
    assert!(vymen_souhlas(d.path(), l, true, a).unwrap());
}
