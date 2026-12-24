//! Nastavení aplikace, nedávné projekty, rozpracované projekty a doplněk projektu.
use jadro::{Fotka, Projekt};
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
        let domov = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into()));
        Self {
            data: domov.join("Library/Application Support/TimeLapse"),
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
    pub souhlas: bool,
    pub kontrolovat: bool,
    pub slozka_exportu: Option<PathBuf>,
}
impl Default for Nastaveni {
    fn default() -> Self {
        Self {
            nedavne: vec![],
            sluzba: asistent::Sluzba::Claude,
            model_claude: None,
            model_chatgpt: None,
            souhlas: false,
            kontrolovat: true,
            slozka_exportu: None,
        }
    }
}
impl Nastaveni {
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
    pub rms_pred: Option<f64>,
    pub rms_po: Option<f64>,
    pub pruchody: u8,
    /// Fotografie z neúplné série HDR, které se nepoužily.
    pub zbytek: Vec<Fotka>,
    pub snimek: usize,
}
impl Bok {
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
            if matches!(c, '/' | ':' | '\0') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_owned();
    if s.is_empty() { "Časosběr".into() } else { s }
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
        0..60 => "před chvílí".into(),
        60..3600 => {
            let m = s / 60;
            if m == 1 {
                "před minutou".into()
            } else {
                format!("před {m} minutami")
            }
        }
        3600..86400 => {
            let h = s / 3600;
            if h == 1 {
                "před hodinou".into()
            } else {
                format!("před {h} hodinami")
            }
        }
        86400..172800 => "včera".into(),
        _ => format!("před {} dny", crate::vzhled::cislo((s / 86400) as f64, 0)),
    }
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
}
