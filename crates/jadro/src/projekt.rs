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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nebe: bool,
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
            nebe: false,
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
    K16,
    Puvodni,
    Sd,
    Hd,
    Qhd,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CilExportu {
    #[default]
    Vlastni,
    YouTube,
    Shorts,
    Reels,
    Prispevek,
    Ctverec,
}
impl CilExportu {
    pub fn pevne_rozmery(self) -> Option<(u32, u32)> {
        match self {
            Self::Shorts | Self::Reels => Some((1080, 1920)),
            Self::Prispevek => Some((1080, 1350)),
            Self::Ctverec => Some((1080, 1080)),
            _ => None,
        }
    }

    pub fn instagram(self) -> bool {
        matches!(self, Self::Reels | Self::Prispevek | Self::Ctverec)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NastaveniExportu {
    pub cil: CilExportu,
    /// Čtvrtotáčky po směru hodin.
    pub otoceni: u8,
    /// Poloha výřezu v ořezávané ose.
    pub posun: f32,
    pub format: Format,
    pub rozliseni: Rozliseni,
    /// Výslovná volba rozlišení v nabídce, včetně výchozí hodnoty.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rucni_rozliseni: bool,
    /// 24, 25, 30, 50 nebo 60.
    pub fps: u32,
    /// Počet prolnutých snímků, 1 až 9. Hodnota 1 nic neprolíná.
    pub rozmazani: u8,
    /// 1 až 100.
    pub kvalita: u8,
    /// Kolik sekund začátku se prolne přes konec, aby video šlo plynule dokola. 0 vypnuto, jinak 1 až 30.
    #[serde(skip_serializing_if = "nula")]
    pub prolnuti: u8,
}
fn nula(x: &u8) -> bool {
    *x == 0
}
impl Default for NastaveniExportu {
    fn default() -> Self {
        Self {
            cil: CilExportu::Vlastni,
            otoceni: 0,
            posun: 0.5,
            format: Format::H264,
            rozliseni: Rozliseni::K4,
            rucni_rozliseni: false,
            fps: 25,
            rozmazani: 1,
            kvalita: 85,
            prolnuti: 0,
        }
    }
}

impl NastaveniExportu {
    /// Kolik snímků se při celém exportu prolne ze začátku do konce, nejvýš polovina.
    /// O tolik je pak video kratší.
    pub fn prolnute_snimky(&self, snimku: usize) -> usize {
        (self.fps as usize)
            .saturating_mul(usize::from(self.prolnuti))
            .min(snimku / 2)
    }

    pub fn format_cile(&self) -> Format {
        match self.cil {
            CilExportu::Vlastni => self.format,
            CilExportu::YouTube if self.format == Format::Hevc10 => Format::Hevc10,
            _ => Format::H264,
        }
    }

    pub fn rozliseni_cile(&self) -> Rozliseni {
        match (self.cil, self.rozliseni) {
            (CilExportu::YouTube, Rozliseni::K16 | Rozliseni::Puvodni) => Rozliseni::K4,
            _ => self.rozliseni,
        }
    }

    pub fn datovy_tok(&self, w: u32, h: u32) -> u32 {
        let rychle = self.fps >= 48;
        let (bezny, vysoky) = match self.cil {
            CilExportu::Vlastni => return 0,
            CilExportu::YouTube => match w.max(h) {
                7680.. => (160, 240),
                3840.. => (45, 68),
                2560.. => (16, 24),
                _ => (8, 12),
            },
            CilExportu::Shorts => (8, 12),
            _ => (12, 18),
        };
        (if rychle { vysoky } else { bezny }) * 1_000_000
    }
}

#[test]
fn stary_export() {
    let n: NastaveniExportu = serde_json::from_str(
        r#"{"format":"Jpg","rozliseni":"Puvodni","fps":24,"rozmazani":2,"kvalita":90}"#,
    )
    .unwrap();
    assert_eq!(
        n,
        NastaveniExportu {
            format: Format::Jpg,
            rozliseni: Rozliseni::Puvodni,
            fps: 24,
            rozmazani: 2,
            kvalita: 90,
            ..Default::default()
        }
    );
    assert_eq!((n.cil, n.otoceni, n.posun), (CilExportu::Vlastni, 0, 0.5));
}

#[test]
fn tok_pro_sitove_cile() {
    let mut n = NastaveniExportu {
        cil: CilExportu::YouTube,
        ..Default::default()
    };
    for (w, h, bezny, vysoky) in [
        (1920, 1080, 8, 12),
        (2560, 1440, 16, 24),
        (3840, 2160, 45, 68),
        (7680, 4320, 160, 240),
    ] {
        n.fps = 30;
        assert_eq!(n.datovy_tok(w, h), bezny * 1_000_000);
        n.fps = 60;
        assert_eq!(n.datovy_tok(h, w), vysoky * 1_000_000);
    }
    n.cil = CilExportu::Shorts;
    assert_eq!(n.datovy_tok(1080, 1920), 12_000_000);
    n.cil = CilExportu::Prispevek;
    assert_eq!(n.datovy_tok(1080, 1350), 18_000_000);
    n.fps = 30;
    assert_eq!(n.datovy_tok(1080, 1350), 12_000_000);
    n.cil = CilExportu::Vlastni;
    assert_eq!(n.datovy_tok(1920, 1080), 0);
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

pub const VERZE_PROJEKTU: u32 = 7;
pub const MAX_ZACHYTNYCH: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rozlozeni {
    /// Pravý konec chrání před použitím na jiný úsek po změně klíčů.
    pub do_: usize,
    /// Podíl změny ve čtvrtině, polovině a třech čtvrtinách úseku.
    pub body: [f32; 3],
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stabilizace: Option<crate::Stabilizace>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skvrny: Vec<crate::Skvrna>,
    #[serde(default)]
    pub klice: BTreeMap<usize, Upravy>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rozlozeni: BTreeMap<usize, Rozlozeni>,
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
            stabilizace: None,
            skvrny: vec![],
            klice: BTreeMap::new(),
            rozlozeni: BTreeMap::new(),
            deflicker: Default::default(),
            korekce: vec![],
            export: Default::default(),
        }
    }
    pub fn rozmisti_zachytne(&mut self, pocet: usize) {
        let n = self.snimky.len();
        let k = pocet.clamp(1, MAX_ZACHYTNYCH).min(n);
        self.uklid_rozlozeni();
        let rovnomerne: Vec<usize> = (0..k)
            .map(|j| {
                if k == 1 {
                    0
                } else {
                    (j * (n - 1) + (k - 1) / 2) / (k - 1)
                }
            })
            .collect();
        // Podle poškozené fotky se barvy ladit nedají, vezme se nejbližší zdravá.
        let podezrele = self.podezrele();
        let mut mista: Vec<usize> = rovnomerne
            .iter()
            .copied()
            .filter(|i| !podezrele.contains(i))
            .collect();
        for &i in rovnomerne.iter().filter(|i| podezrele.contains(i)) {
            let zdrave = (0..n)
                .filter(|j| {
                    !self.snimky[*j].vynechan && !podezrele.contains(j) && !mista.contains(j)
                })
                .min_by_key(|j| j.abs_diff(i));
            mista.push(zdrave.unwrap_or(i));
        }
        self.klice = mista.into_iter().map(|i| (i, self.upravy(i))).collect();
        self.uklid_rozlozeni();
    }

    pub fn dopln_zachytnou(&mut self) -> bool {
        self.klice.is_empty() && self.pridej_zachytnou(0)
    }

    pub fn pridej_zachytnou(&mut self, i: usize) -> bool {
        if i >= self.snimky.len()
            || self.klice.len() >= MAX_ZACHYTNYCH
            || self.klice.contains_key(&i)
        {
            return false;
        }
        self.uklid_rozlozeni();
        let u = self.upravy(i);
        self.klice.insert(i, u);
        self.uklid_rozlozeni();
        true
    }

    pub fn odeber_zachytnou(&mut self, i: usize) -> bool {
        self.uklid_rozlozeni();
        if self.klice.len() <= 1 || self.klice.remove(&i).is_none() {
            return false;
        }
        self.uklid_rozlozeni();
        true
    }

    pub fn presun_zachytnou(&mut self, z: usize, na: usize) -> bool {
        if na >= self.snimky.len() || self.klice.contains_key(&na) {
            return false;
        }
        self.uklid_rozlozeni();
        let Some(u) = self.klice.remove(&z) else {
            return false;
        };
        self.klice.insert(na, u);
        self.uklid_rozlozeni();
        true
    }

    pub fn nastav_rozlozeni(&mut self, leva: usize, mut body: [f32; 3]) {
        if body.iter().any(|v| v.is_nan()) || !self.klice.contains_key(&leva) {
            return;
        }
        let Some((&do_, _)) = self.klice.range(leva..).nth(1) else {
            return;
        };
        body = body.map(|v| v.clamp(0., 1.));
        body.sort_by(f32::total_cmp);
        self.rozlozeni.insert(leva, Rozlozeni { do_, body });
    }

    pub fn uklid_rozlozeni(&mut self) {
        self.rozlozeni.retain(|&i, r| {
            let mut k = self.klice.range(i..);
            k.next().is_some_and(|(&j, _)| i == j)
                && k.next().is_some_and(|(&j, _)| j == r.do_)
                && r.body.iter().all(|v| (0.0..=1.0).contains(v))
                && r.body.is_sorted()
        });
    }

    pub fn upravy(&self, snimek: usize) -> Upravy {
        upravy::prolni_v(&self.klice, snimek, &self.rozlozeni)
    }
    pub fn masky_snimku(&self, snimek: usize) -> Vec<crate::MaskaSnimku> {
        upravy::masky_v(&self.klice, snimek, &self.rozlozeni)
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
        let mut zapis = self.clone();
        zapis.uklid_rozlozeni();
        let mereni = self.stabilizace.as_ref().and_then(|s| s.mereni.as_ref());
        zapis.verze = if self.snimky.iter().any(|s| s.podezrely.is_some()) {
            VERZE_PROJEKTU
        } else if self.export.prolnuti > 0 {
            6
        } else if mereni.is_some_and(|m| !m.priblizne.is_empty()) {
            5
        } else if !zapis.rozlozeni.is_empty()
            || self.deflicker.nebe
            || self
                .stabilizace
                .as_ref()
                .is_some_and(|s| s.profil.is_some())
        {
            4
        } else if self.ma_dopocet() {
            3
        } else if self.skvrny.is_empty()
            && self.stabilizace.is_none()
            && self.export.rozliseni != Rozliseni::K16
            && self.klice.values().all(|u| !u.pokrocile())
        {
            1
        } else {
            2
        };
        let data = serde_json::to_vec_pretty(&zapis)?;
        // JSON nezná NaN ani nekonečno a zapíše místo nich null. Takový soubor by
        // nešel otevřít, proto jím předchozí uložení nepřepíšeme.
        if serde_json::from_slice::<Self>(&data).is_err() {
            return Err(crate::t!(
                "Projekt obsahuje neplatné číslo, proto se neuložil. Předchozí uložení zůstalo beze změny.",
                "The project contains an invalid number and wasn’t saved. The previous save is unchanged."
            )
            .into());
        }
        t.write_all(&data)?;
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
            return Err(crate::t!(
                "Projekt vytvořila novější verze aplikace. Nejdřív aktualizujte.",
                "This project was created with a newer version of the app. Update the app first."
            )
            .into());
        }
        let mut p: Self = serde_json::from_value(hodnota)?;
        if p.snimky.is_empty() {
            return Err(crate::t!(
                "Projekt neobsahuje žádné snímky.",
                "The project contains no frames."
            )
            .into());
        }
        if p.snimky.iter().any(|s| s.fotky.is_empty()) {
            return Err(crate::t!(
                "Projekt obsahuje prázdný snímek.",
                "The project contains an empty frame."
            )
            .into());
        }
        let n = p.snimky.len();
        let d = &mut p.deflicker;
        d.chranene.retain(|&[od, do_]| od <= do_ && do_ < n);
        d.strihy.retain(|&i| i < n);
        d.rucni_skoky.retain(|&i| i < n);
        d.dlouhodoba.retain(|i, _| *i < n);
        d.dlouhodoba.retain(|_, ev| ev.is_finite());
        d.perioda = mez(d.perioda, 5., 300., 30.);
        d.sila = mez(d.sila, 0., 1., 1.);
        d.limit = mez(d.limit, 0.1, 3., 1.);
        d.pruchody = d.pruchody.clamp(1, 6);
        let g = &mut p.geometrie;
        g.orez = g.orez.map(|v| mez(v, 0., 1., 0.));
        if g.orez[0] >= g.orez[2] || g.orez[1] >= g.orez[3] {
            g.orez = Geometrie::default().orez;
        }
        g.narovnani = mez(g.narovnani, -45., 45., 0.);
        g.ctvrtky %= 4;
        let e = &mut p.export;
        e.otoceni %= 4;
        e.posun = mez(e.posun, 0., 1., 0.5);
        e.fps = e.fps.clamp(1, 240);
        e.rozmazani = e.rozmazani.clamp(1, 9);
        e.kvalita = e.kvalita.clamp(1, 100);
        e.prolnuti = e.prolnuti.min(30);
        p.klice.retain(|i, _| *i < n);
        p.uklid_rozlozeni();
        p.klice.values_mut().for_each(Upravy::omez);
        p.skvrny.truncate(crate::SKVRN);
        for s in &mut p.skvrny {
            crate::upravy::omez_bod(&mut s.cil);
            crate::upravy::omez_bod(&mut s.zdroj);
            s.polomer = crate::upravy::polomer_skvrny(s.polomer);
        }
        if let Some(s) = &mut p.stabilizace {
            s.omez();
            s.mereni = s.mereni.take().filter(|m| m.pozy.len() == n);
        }
        let cisla = |k: &Korekce| [k.skok, k.blikani, k.barva[0], k.barva[1]];
        if p.korekce.len() != n || p.korekce.iter().flat_map(cisla).any(|v| !v.is_finite()) {
            p.korekce.clear();
        }
        Ok(p)
    }

    /// Soubory, které na disku chybí.
    pub fn chybejici(&self) -> Vec<&Path> {
        self.snimky
            .iter()
            .filter(|s| s.dopocet.is_none())
            .flat_map(|s| &s.fotky)
            .map(|f| f.cesta.as_path())
            .filter(|p| !p.exists())
            .collect()
    }

    /// Najde přesunuté fotografie podle názvu v nové složce. Vrátí počet opravených.
    pub fn presmeruj(&mut self, slozka: &Path) -> usize {
        self.presmeruj_s_limitem(slozka, 200_000)
    }

    fn presmeruj_s_limitem(&mut self, slozka: &Path, mut zbyva: usize) -> usize {
        use std::collections::{HashMap, HashSet};
        use std::path::PathBuf;

        #[cfg(unix)]
        fn identita(p: &Path) -> Option<(u64, u64)> {
            use std::os::unix::fs::MetadataExt;
            let m = p.metadata().ok()?;
            Some((m.dev(), m.ino()))
        }
        #[cfg(not(unix))]
        fn identita(p: &Path) -> Option<PathBuf> {
            p.canonicalize().ok()
        }

        let mut pouzite = HashSet::new();
        let mut chybi = HashMap::<_, Vec<&mut Fotka>>::new();
        let mut presuny = HashMap::new();
        for f in self
            .snimky
            .iter_mut()
            .filter(|s| s.pocet_fotek() > 0)
            .flat_map(|s| &mut s.fotky)
        {
            if let Some(id) = identita(&f.cesta) {
                pouzite.insert(id);
            } else if let Some(jmeno) = f.cesta.file_name() {
                chybi.entry(jmeno.to_owned()).or_default().push(f);
            }
        }
        if chybi.is_empty() {
            return 0;
        }
        let mut nalezy = HashMap::<_, Vec<PathBuf>>::new();
        let mut slozky = vec![(slozka.to_owned(), 0)];
        let zacatek = std::time::Instant::now();
        let vyprsel_cas = || zacatek.elapsed() >= std::time::Duration::from_secs(3);
        let mut nedokonceno = false;
        'hledani: while let Some((cesta, hloubka)) = slozky.pop() {
            if zbyva == 0 || vyprsel_cas() {
                nedokonceno = true;
                break;
            }
            let Ok(obsah) = std::fs::read_dir(cesta) else {
                continue;
            };
            for polozka in obsah {
                if zbyva == 0 || vyprsel_cas() {
                    nedokonceno = true;
                    break 'hledani;
                }
                zbyva -= 1;
                let Ok(e) = polozka else { continue };

                let jmeno = e.file_name();
                if jmeno.to_string_lossy().starts_with('.') {
                    continue;
                }
                let Ok(typ) = e.file_type() else { continue };
                if typ.is_dir() && hloubka < 6 {
                    slozky.push((e.path(), hloubka + 1));
                } else if typ.is_file() && chybi.contains_key(&jmeno) {
                    nalezy.entry(jmeno).or_default().push(e.path());
                }
            }
        }
        fn rodic(p: &Path) -> Option<&std::ffi::OsStr> {
            p.parent()?.file_name()
        }
        let mut n = 0;
        for (jmeno, mut fotky) in chybi {
            let Some(cesty) = nalezy.get(&jmeno) else {
                continue;
            };
            let mut volne: Vec<_> = cesty
                .iter()
                // Při přerušení nelze vyloučit další shody v podsložkách.
                .filter(|p| !nedokonceno || p.parent() == Some(slozka))
                .filter_map(|p| Some((p, identita(p)?)))
                .filter(|(_, id)| !pouzite.contains(id))
                .collect();
            // Shodu složky rezervujeme před hledáním jen podle názvu.
            enum Shoda {
                Rodic,
                Primo,
                Nazev,
            }
            for shoda in [Shoda::Rodic, Shoda::Primo, Shoda::Nazev] {
                let mut navrhy = HashMap::<_, Vec<_>>::new();
                for (i, f) in fotky.iter().enumerate() {
                    let mut moznosti = volne.iter().filter(|(p, _)| match shoda {
                        Shoda::Rodic => rodic(p) == rodic(&f.cesta),
                        Shoda::Primo => p.parent() == Some(slozka),
                        Shoda::Nazev => true,
                    });
                    if let Some((p, id)) = moznosti.next()
                        && moznosti.next().is_none()
                    {
                        navrhy.entry(id.to_owned()).or_default().push((i, *p));
                    }
                }
                for (id, navrh) in navrhy {
                    if let [(i, p)] = navrh.as_slice()
                        && pouzite.insert(id)
                    {
                        presuny.insert(
                            std::mem::replace(&mut fotky[*i].cesta, (*p).clone()),
                            (*p).clone(),
                        );
                        n += 1;
                    }
                }
                fotky.retain(|f| !f.cesta.exists());
                volne.retain(|(_, id)| !pouzite.contains(id));
            }
        }
        for s in &mut self.snimky {
            if s.dopocet == Some(Dopocet::Vlozeny) {
                for f in &mut s.fotky {
                    if let Some(cesta) = presuny.get(&f.cesta) {
                        f.cesta.clone_from(cesta);
                    }
                }
            }
        }
        n
    }
}

/// Hodnotu z ručně upraveného nebo poškozeného souboru vrátí do mezí.
fn mez(v: f32, od: f32, do_: f32, vychozi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(od, do_)
    } else {
        vychozi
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
                dopocet: None,
                podezrely: None,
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
        p.verze = 1;
        assert_eq!(Projekt::otevri(&s).unwrap(), p);
        let json = std::fs::read_to_string(s.join("projekt.json")).unwrap();
        for k in ["skvrny", "krivky_rgb", "tonovani", "detail", "masky"] {
            assert!(!json.contains(k));
        }
        p.klice.get_mut(&0).unwrap().detail.textura = 5.;
        p.uloz(&s).unwrap();
        assert_eq!(Projekt::otevri(&s).unwrap().verze, 2);
        p.klice.clear();
        p.skvrny = vec![
            crate::Skvrna {
                cil: [3., 0.],
                zdroj: [0.; 2],
                polomer: 0.
            };
            65
        ];
        p.skvrny[1].polomer = 0.002;
        p.skvrny[2].polomer = 1.;
        p.uloz(&s).unwrap();
        let q = Projekt::otevri(&s).unwrap();
        assert_eq!(q.skvrny[1].polomer, 0.002);
        assert_eq!(q.skvrny[2].polomer, 0.05);
        assert_eq!(
            (
                q.verze,
                q.skvrny.len(),
                q.skvrny[0].cil[0],
                q.skvrny[0].polomer
            ),
            (2, 64, 2., 0.001)
        );
        assert_eq!(std::fs::read_dir(&s).unwrap().count(), 1);
    }

    #[test]
    fn novejsi_a_poskozeny_projekt() {
        let d = tempfile::tempdir().unwrap();
        let mut p = projekt(Path::new("/a.jpg"));
        p.verze = 99;
        std::fs::write(
            d.path().join("projekt.json"),
            serde_json::to_vec(&p).unwrap(),
        )
        .unwrap();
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
    fn neplatne_cislo_neprepise_ulozeny_projekt() {
        let d = tempfile::tempdir().unwrap();
        let mut p = projekt(Path::new("/a.jpg"));
        p.uloz(d.path()).unwrap();
        p.korekce = vec![Korekce {
            skok: f32::NAN,
            ..Default::default()
        }];
        assert!(p.uloz(d.path()).is_err());
        assert!(Projekt::otevri(d.path()).unwrap().korekce.is_empty());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn hodnoty_mimo_meze_pri_nacteni() {
        let d = tempfile::tempdir().unwrap();
        projekt(Path::new("/a.jpg")).uloz(d.path()).unwrap();
        let soubor = d.path().join("projekt.json");
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&soubor).unwrap()).unwrap();
        // 1e39 se do f32 nevejde a načte se jako nekonečno.
        v["geometrie"] = serde_json::json!(
            {"orez": [5., 5., -1., -1.], "narovnani": 1e39, "ctvrtky": 255});
        v["export"] = serde_json::json!(
            {"fps": 0, "rozmazani": 0, "kvalita": 0, "posun": 1e39, "otoceni": 201});
        v["deflicker"] = serde_json::json!(
            {"perioda": 0., "sila": -5., "limit": 1e39, "pruchody": 0, "dlouhodoba": {"0": 1e39}});
        v["korekce"] = serde_json::json!([{"skok": 1e39}]);
        std::fs::write(&soubor, v.to_string()).unwrap();
        let p = Projekt::otevri(d.path()).unwrap();
        assert_eq!(
            p.geometrie,
            Geometrie {
                ctvrtky: 3,
                ..Default::default()
            }
        );
        let e = &p.export;
        assert_eq!(
            (e.fps, e.rozmazani, e.kvalita, e.posun, e.otoceni),
            (1, 1, 1, 0.5, 1)
        );
        let n = &p.deflicker;
        assert_eq!((n.perioda, n.sila, n.limit, n.pruchody), (5., 0., 1., 1));
        assert!(n.dlouhodoba.is_empty() && p.korekce.is_empty());
        p.uloz(d.path()).unwrap();
        assert_eq!(Projekt::otevri(d.path()).unwrap().geometrie, p.geometrie);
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
    fn presunute_fotky_s_kopii() {
        let d = tempfile::tempdir().unwrap();
        let primo = d.path().join("a.jpg");
        let kopie = d.path().join("zaloha/a.jpg");
        std::fs::create_dir(d.path().join("zaloha")).unwrap();
        std::fs::write(&primo, "").unwrap();
        std::fs::write(&kopie, "").unwrap();
        let mut p = projekt(Path::new("/neni/puvodni/a.jpg"));
        assert_eq!(p.presmeruj(d.path()), 1);
        assert_eq!(p.snimky[0].hlavni().cesta, primo);
        let mut p = projekt(Path::new("/neni/zaloha/a.jpg"));
        assert_eq!(p.presmeruj(d.path()), 1);
        assert_eq!(p.snimky[0].hlavni().cesta, kopie);
    }

    #[test]
    fn presunute_fotky_limit_nevybere_prvni_kopii() {
        let d = tempfile::tempdir().unwrap();
        for j in ["a", "b"] {
            std::fs::create_dir(d.path().join(j)).unwrap();
            std::fs::write(d.path().join(j).join("a.jpg"), "").unwrap();
        }
        let mut p = projekt(Path::new("/neni/puvodni/a.jpg"));
        assert_eq!(p.presmeruj_s_limitem(d.path(), 3), 0);
    }

    #[test]
    fn presunute_fotky_shodne_nazvy() {
        let d = tempfile::tempdir().unwrap();
        let cesta = |j: &str| d.path().join(j).join("a.jpg");
        for j in ["karta/100DCIM", "karta/101DCIM", ".skryta/100DCIM"] {
            std::fs::create_dir_all(cesta(j).parent().unwrap()).unwrap();
            std::fs::write(cesta(j), "").unwrap();
        }
        let mut p = projekt(Path::new("/neni/jina/a.jpg"));
        assert_eq!(p.presmeruj(d.path()), 0);
        p.snimky
            .extend(projekt(Path::new("/neni/100DCIM/a.jpg")).snimky);
        assert_eq!(p.presmeruj(d.path()), 2);
        assert_eq!(p.snimky[1].hlavni().cesta, cesta("karta/100DCIM"));
        assert_eq!(p.snimky[0].hlavni().cesta, cesta("karta/101DCIM"));
        p.snimky
            .extend(projekt(Path::new("/neni/jina/a.jpg")).snimky);
        assert_eq!(p.presmeruj(d.path()), 0);
        let mut q = projekt(Path::new("/neni/x/a.jpg"));
        q.snimky.extend(projekt(Path::new("/neni/y/a.jpg")).snimky);
        assert_eq!(q.presmeruj(&d.path().join("karta/100DCIM")), 0);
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

#[cfg(test)]
mod zachytne_testy {
    use super::*;
    fn rada() -> Projekt {
        let s = Snimek {
            fotky: vec![Fotka {
                cesta: "a.jpg".into(),
                meta: Default::default(),
            }],
            reference: 0,
            vynechan: false,
            jen_reference: false,
            dopocet: None,
            podezrely: None,
        };
        Projekt::novy("Test", vec![s; 101])
    }

    #[test]
    fn zmeny_klicu() {
        let mut p = rada();
        assert!(p.dopln_zachytnou());
        assert!(!p.dopln_zachytnou());
        assert!(!p.odeber_zachytnou(0));
        p.klice.get_mut(&0).unwrap().expozice = 1.5;
        p.rozmisti_zachytne(5);
        assert_eq!(
            p.klice.keys().copied().collect::<Vec<_>>(),
            [0, 25, 50, 75, 100]
        );
        assert!(p.klice.values().all(|u| u.expozice == 1.5));
        p.klice.get_mut(&100).unwrap().expozice = 3.;
        p.rozmisti_zachytne(2);
        assert_eq!(p.klice[&0].expozice, 1.5);
        assert!(!p.presun_zachytnou(100, 0));
        assert!(p.presun_zachytnou(100, 90));
        assert_eq!(p.klice[&90].expozice, 3.);
        p.rozmisti_zachytne(15);
        assert_eq!(p.klice.len(), 10);
        assert!(!p.pridej_zachytnou(1));
    }

    #[test]
    fn cas_a_masky() {
        let mut p = rada();
        p.rozmisti_zachytne(2);
        let u = p.klice.get_mut(&100).unwrap();
        u.expozice = 4.;
        u.tonovani.kola[0].sytost = 50.;
        u.krivky_rgb.0[0][2] = 0.6;
        u.masky.push(Maska {
            id: 1,
            tvar: Tvar::Elipsa {
                stred: [0.5; 2],
                polomery: [0.2; 2],
                uhel: 0.,
            },
            mekkost: 50.,
            sila: 100.,
            obratit: false,
            jas: None,
            upravy: Default::default(),
        });
        for i in 0..=100 {
            let stary = prolni(&p.klice, i);
            // Původní Hermitova interpolace mezi 0 a 4 EV bez změny času.
            let t = i as f32 / 100.;
            let (t2, t3) = (t * t, t * t * t);
            let ev = (t3 - 2. * t2 + t) * 100. * 0.04
                + (3. * t2 - 2. * t3) * 4.
                + (t3 - t2) * 100. * 0.04;
            assert_eq!(p.upravy(i).expozice.to_bits(), ev.to_bits());
            assert_eq!(p.upravy(i), stary);
            assert_eq!(p.masky_snimku(i), masky_snimku(&p.klice, i));
        }
        p.nastav_rozlozeni(0, [2., -1., 0.25]);
        p.nastav_rozlozeni(0, [f32::NAN; 3]);
        assert_eq!(p.rozlozeni[&0].body, [0., 0.25, 1.]);
        assert_eq!(p.upravy(0), p.klice[&0]);
        assert_eq!(p.upravy(100), p.klice[&100]);
        assert_eq!(p.upravy(50), prolni(&p.klice, 25));
        assert_eq!(p.masky_snimku(50), masky_snimku(&p.klice, 25));
        assert_eq!(p.upravy(50).masky.len(), 1);
        assert!((1..=100).all(|i| p.upravy(i).expozice >= p.upravy(i - 1).expozice));
        let puvodni = p.upravy(50);
        assert!(p.pridej_zachytnou(50));
        assert_eq!(p.klice[&50], puvodni);
        assert!(p.rozlozeni.is_empty());
        p.nastav_rozlozeni(0, [0.; 3]);
        p.klice.remove(&50);
        assert_eq!(p.upravy(50), prolni(&p.klice, 50));
        p.uklid_rozlozeni();
        assert!(p.rozlozeni.is_empty());
    }

    #[test]
    fn verze_a_profil() {
        let d = tempfile::tempdir().unwrap();
        let ulozeny = |p: &Projekt| {
            p.uloz(d.path()).unwrap();
            Projekt::otevri(d.path()).unwrap()
        };
        let mut p = rada();
        assert_eq!(ulozeny(&p).verze, 1);
        let json = std::fs::read_to_string(d.path().join("projekt.json")).unwrap();
        assert!(!json.contains("nebe") && !json.contains("rozlozeni"));
        p.deflicker.nebe = true;
        assert_eq!(ulozeny(&p).verze, 4);
        p.deflicker.nebe = false;
        p.rozmisti_zachytne(2);
        p.nastav_rozlozeni(0, [0.; 3]);
        assert_eq!(ulozeny(&p).verze, 4);
        p.rozlozeni.clear();
        p.stabilizace = Some(Stabilizace::default());
        let q = ulozeny(&p);
        assert_eq!(q.verze, 2);
        let mut s = q.stabilizace.unwrap();
        assert_eq!(s.profil_zaberu(), ProfilZaberu::Dron);
        s.dokresleni = false;
        assert_eq!(s.profil_zaberu(), ProfilZaberu::Stativ);
        s.rezim = RezimStabilizace::Plynule;
        assert_eq!(s.profil_zaberu(), ProfilZaberu::Kolejnice);
        s.nastav_profil(ProfilZaberu::StativVitr);
        assert_eq!(s.rezim, RezimStabilizace::Zamknout);
        assert!(!s.zkresleni_auto);
        p.stabilizace = Some(s);
        assert_eq!(ulozeny(&p).verze, 4);
    }
    #[test]
    fn prolnuti_konce_se_zacatkem() {
        let d = tempfile::tempdir().unwrap();
        let ulozeny = |p: &Projekt| {
            p.uloz(d.path()).unwrap();
            let json = std::fs::read_to_string(d.path().join("projekt.json")).unwrap();
            (Projekt::otevri(d.path()).unwrap(), json)
        };
        let mut p = rada();
        let (q, json) = ulozeny(&p);
        assert_eq!((q.verze, q.export.prolnuti), (1, 0));
        assert!(!json.contains("prolnuti"));
        p.export.prolnuti = 30;
        let (q, _) = ulozeny(&p);
        assert_eq!((q.verze, q.export.prolnuti), (6, 30));
        p.export.prolnuti = 200;
        assert_eq!(ulozeny(&p).0.export.prolnuti, 30);

        let mut n = NastaveniExportu::default();
        assert_eq!(n.prolnute_snimky(1000), 0);
        n.prolnuti = 2;
        assert_eq!(n.prolnute_snimky(1000), 50);
        assert_eq!(n.prolnute_snimky(100), 50);
        assert_eq!(n.prolnute_snimky(31), 15);
        assert_eq!(n.prolnute_snimky(1), 0);
        assert_eq!(n.prolnute_snimky(0), 0);
    }

    #[test]
    fn projekt_1_4_se_zmerenym_stativem_ve_vetru() {
        let d = tempfile::tempdir().unwrap();
        let mut p = rada();
        p.stabilizace = Some(Stabilizace {
            profil: Some(ProfilZaberu::StativVitr),
            mereni: Some(crate::MereniPohybu {
                pozy: vec![crate::Poza::default(); p.snimky.len()],
                ..Default::default()
            }),
            ..Default::default()
        });
        p.uloz(d.path()).unwrap();
        let otevreny = Projekt::otevri(d.path()).unwrap();
        assert_eq!(otevreny.verze, 4);
        assert!(otevreny.pohyb_zmeren());
        assert_eq!(otevreny.stabilizace, p.stabilizace);
        // Přibližná místa zná až další verze, starší aplikace požádá o aktualizaci.
        let mereni = p.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap();
        mereni.priblizne = vec![1];
        p.uloz(d.path()).unwrap();
        let otevreny = Projekt::otevri(d.path()).unwrap();
        assert_eq!(otevreny.verze, 5);
        assert_eq!(otevreny.stabilizace, p.stabilizace);
    }
}
