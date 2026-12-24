use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// Obdélník jako podíl obrazu: vlevo, nahoře, vpravo, dole.
pub type Oblast = [f32; 4];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NastaveniDeflickeru {
    pub zapnuto: bool,
    /// Prázdné znamená celý snímek.
    pub oblasti: Vec<Oblast>,
    /// Hladkost: perioda ve snímcích, 5 až 300.
    pub perioda: f32,
    /// Podíl použité korekce, 0 až 1.
    pub sila: f32,
    /// Limit zbytkové korekce v EV, 0,1 až 3.
    pub limit: f32,
    /// Nejvyšší počet průchodů, 1 až 6.
    pub pruchody: u8,
    /// Vyrovnat skoky expozice (Holy Grail).
    pub skoky: bool,
    /// Vyhladit i teplotu a odstín.
    pub barva: bool,
    /// Chráněné úseky [od, do] včetně, kde se nic nevyhlazuje.
    pub chranene: Vec<[usize; 2]>,
    /// Snímky, kterými začíná nový záběr.
    pub strihy: Vec<usize>,
    /// Ručně označené skoky expozice (první snímek po skoku).
    pub rucni_skoky: Vec<usize>,
    /// Body dlouhodobé křivky jasu: snímek → EV přičtené k vyrovnání skoků.
    pub dlouhodoba: BTreeMap<usize, f32>,
}
impl Default for NastaveniDeflickeru {
    fn default() -> Self {
        Self {
            zapnuto: true,
            oblasti: vec![],
            perioda: 30.,
            sila: 1.,
            limit: 1.,
            pruchody: 6,
            skoky: true,
            barva: false,
            chranene: vec![],
            strihy: vec![],
            rucni_skoky: vec![],
            dlouhodoba: BTreeMap::new(),
        }
    }
}

/// Vypočtené korekce snímku.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Korekce {
    /// EV z vyrovnání skoků expozice.
    pub skok: f32,
    /// EV z deflickeru.
    pub blikani: f32,
    /// Násobky kanálů R a B (log₂) z vyhlazení barev.
    pub barva: [f32; 2],
}
impl Korekce {
    pub fn ev(&self) -> f32 {
        self.skok + self.blikani
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    H264,
    Hevc10,
    ProRes422Hq,
    Jpg,
    Tiff16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rozliseni {
    FullHd,
    K4,
    K8,
    Puvodni,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NastaveniExportu {
    pub format: Format,
    pub rozliseni: Rozliseni,
    /// 24, 25, 30, 50 nebo 60.
    pub fps: u32,
    /// Počet prolnutých snímků, 1 až 9. Hodnota 1 nic neprolíná.
    pub rozmazani: u8,
    /// 1 až 100.
    pub kvalita: u8,
}
impl Default for NastaveniExportu {
    fn default() -> Self {
        Self {
            format: Format::H264,
            rozliseni: Rozliseni::K4,
            fps: 25,
            rozmazani: 1,
            kvalita: 85,
        }
    }
}

/// Vyvolání RAW společné pro celou sekvenci. Fotoaparát si vyvážení bílé často volí
/// pro každý snímek zvlášť, a barvy by pak blikaly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VolbyRaw {
    pub dekoder: String,
    /// Kelviny.
    pub teplota: f32,
    pub odstin: f32,
    /// EV.
    pub zaklad: f32,
}

pub const VERZE_PROJEKTU: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projekt {
    pub verze: u32,
    pub nazev: String,
    pub snimky: Vec<Snimek>,
    /// Nastavení RAW zmrazené při importu. U JPG chybí.
    #[serde(default)]
    pub raw: Option<VolbyRaw>,
    #[serde(default)]
    pub geometrie: Geometrie,
    #[serde(default)]
    pub klice: BTreeMap<usize, Upravy>,
    #[serde(default)]
    pub deflicker: NastaveniDeflickeru,
    /// Stejně dlouhé jako `snimky`, nebo prázdné před výpočtem.
    #[serde(default)]
    pub korekce: Vec<Korekce>,
    #[serde(default)]
    pub export: NastaveniExportu,
}
impl Projekt {
    pub fn novy(nazev: impl Into<String>, snimky: Vec<Snimek>) -> Self {
        Self {
            verze: VERZE_PROJEKTU,
            nazev: nazev.into(),
            snimky,
            raw: None,
            geometrie: Default::default(),
            klice: BTreeMap::new(),
            deflicker: Default::default(),
            korekce: vec![],
            export: Default::default(),
        }
    }
    pub fn upravy(&self, snimek: usize) -> Upravy {
        prolni(&self.klice, snimek)
    }
    pub fn korekce(&self, snimek: usize) -> Korekce {
        if self.deflicker.zapnuto {
            self.korekce.get(snimek).copied().unwrap_or_default()
        } else {
            Korekce::default()
        }
    }

    /// Projekt je složka `název.timelapse` se souborem `projekt.json`. Zápis nahradí soubor jedním krokem.
    pub fn uloz(&self, slozka: &Path) -> Vysledek<()> {
        std::fs::create_dir_all(slozka)?;
        let mut t = tempfile::NamedTempFile::new_in(slozka)?;
        serde_json::to_writer_pretty(&mut t, self)?;
        t.flush()?;
        t.as_file().sync_all()?;
        t.persist(slozka.join("projekt.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }

    pub fn otevri(slozka: &Path) -> Vysledek<Self> {
        let hodnota: serde_json::Value =
            serde_json::from_slice(&std::fs::read(slozka.join("projekt.json"))?)?;
        if hodnota["verze"].as_u64().unwrap_or(0) > VERZE_PROJEKTU as u64 {
            return Err("Projekt vytvořila novější verze aplikace. Nejdřív aktualizujte.".into());
        }
        let mut p: Self = serde_json::from_value(hodnota)?;
        if p.snimky.is_empty() {
            return Err("Projekt neobsahuje žádné snímky.".into());
        }
        if p.snimky.iter().any(|s| s.fotky.is_empty()) {
            return Err("Projekt obsahuje prázdný snímek.".into());
        }
        let n = p.snimky.len();
        let d = &mut p.deflicker;
        d.chranene.retain(|&[od, do_]| od <= do_ && do_ < n);
        d.strihy.retain(|&i| i < n);
        d.rucni_skoky.retain(|&i| i < n);
        d.dlouhodoba.retain(|i, _| *i < n);
        p.klice.retain(|i, _| *i < n);
        p.klice.values_mut().for_each(Upravy::omez);
        if p.korekce.len() != n {
            p.korekce.clear();
        }
        Ok(p)
    }

    /// Soubory, které na disku chybí.
    pub fn chybejici(&self) -> Vec<&Path> {
        self.snimky
            .iter()
            .flat_map(|s| &s.fotky)
            .map(|f| f.cesta.as_path())
            .filter(|p| !p.exists())
            .collect()
    }

    /// Najde přesunuté fotografie podle názvu v nové složce. Vrátí počet opravených.
    pub fn presmeruj(&mut self, slozka: &Path) -> usize {
        let mut n = 0;
        for f in self.snimky.iter_mut().flat_map(|s| &mut s.fotky) {
            if f.cesta.exists() {
                continue;
            }
            let nova = slozka.join(f.cesta.file_name().unwrap_or_default());
            if nova.is_file() {
                f.cesta = nova;
                n += 1;
            }
        }
        n
    }
}

/// Zpět a vpřed nad celým projektem.
#[derive(Default)]
pub struct Historie {
    zpet: Vec<Projekt>,
    vpred: Vec<Projekt>,
}
impl Historie {
    const MEZ: usize = 100;
    /// Zavolá se se stavem před změnou. Tah posuvníku se zapíše jednou.
    pub fn zapis(&mut self, pred: Projekt) {
        self.vpred.clear();
        if self.zpet.last() != Some(&pred) {
            self.zpet.push(pred);
        }
        if self.zpet.len() > Self::MEZ {
            self.zpet.remove(0);
        }
    }
    pub fn zpet(&mut self, p: &mut Projekt) -> bool {
        Self::prejdi(&mut self.zpet, &mut self.vpred, p)
    }
    pub fn vpred(&mut self, p: &mut Projekt) -> bool {
        Self::prejdi(&mut self.vpred, &mut self.zpet, p)
    }
    fn prejdi(z: &mut Vec<Projekt>, do_: &mut Vec<Projekt>, p: &mut Projekt) -> bool {
        let Some(stav) = z.pop() else { return false };
        do_.push(std::mem::replace(p, stav));
        true
    }
    pub fn lze_zpet(&self) -> bool {
        !self.zpet.is_empty()
    }
    pub fn lze_vpred(&self) -> bool {
        !self.vpred.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn projekt(cesta: &Path) -> Projekt {
        let f = Fotka {
            cesta: cesta.into(),
            meta: Default::default(),
        };
        Projekt::novy(
            "Západ",
            vec![Snimek {
                fotky: vec![f],
                reference: 0,
                vynechan: false,
                jen_reference: false,
            }],
        )
    }

    #[test]
    fn ulozeni_a_nacteni() {
        let d = tempfile::tempdir().unwrap();
        let s = d.path().join("a.timelapse");
        let mut p = projekt(Path::new("/neni/a.jpg"));
        p.klice.insert(
            0,
            Upravy {
                expozice: 1.,
                ..Default::default()
            },
        );
        p.uloz(&s).unwrap();
        p.uloz(&s).unwrap();
        assert_eq!(Projekt::otevri(&s).unwrap(), p);
        assert_eq!(std::fs::read_dir(&s).unwrap().count(), 1);
    }

    #[test]
    fn novejsi_a_poskozeny_projekt() {
        let d = tempfile::tempdir().unwrap();
        let mut p = projekt(Path::new("/a.jpg"));
        p.verze = 99;
        p.uloz(d.path()).unwrap();
        assert!(
            Projekt::otevri(d.path())
                .unwrap_err()
                .to_string()
                .contains("novější")
        );
        std::fs::write(d.path().join("projekt.json"), "{").unwrap();
        assert!(Projekt::otevri(d.path()).is_err());
    }

    #[test]
    fn meze_snimku_pri_nacteni() {
        let d = tempfile::tempdir().unwrap();
        let mut p = projekt(Path::new("/a.jpg"));
        p.klice.insert(1, Upravy::default());
        p.korekce = vec![Korekce::default(); 2];
        p.deflicker.chranene = vec![[0, 0], [0, 1], [1, 0]];
        p.deflicker.strihy = vec![1];
        p.deflicker.rucni_skoky = vec![2];
        p.deflicker.dlouhodoba.insert(1, 0.5);
        p.uloz(d.path()).unwrap();
        let q = Projekt::otevri(d.path()).unwrap();
        assert!(q.klice.is_empty() && q.korekce.is_empty());
        assert_eq!(q.deflicker.chranene, [[0, 0]]);
        assert!(q.deflicker.strihy.is_empty());
        assert!(q.deflicker.rucni_skoky.is_empty());
        assert!(q.deflicker.dlouhodoba.is_empty());
        p.snimky.clear();
        p.uloz(d.path()).unwrap();
        assert!(
            Projekt::otevri(d.path())
                .unwrap_err()
                .to_string()
                .contains("žádné snímky")
        );
    }

    #[test]
    fn presunute_fotky() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.jpg"), "").unwrap();
        let mut p = projekt(Path::new("/neni/a.jpg"));
        assert_eq!(p.chybejici().len(), 1);
        assert_eq!(p.presmeruj(d.path()), 1);
        assert!(p.chybejici().is_empty());
    }

    #[test]
    fn historie() {
        let mut p = projekt(Path::new("/a.jpg"));
        let mut h = Historie::default();
        h.zapis(p.clone());
        p.nazev = "B".into();
        assert!(h.zpet(&mut p) && p.nazev == "Západ" && !h.lze_zpet());
        assert!(h.vpred(&mut p) && p.nazev == "B" && !h.lze_vpred());
    }
}
