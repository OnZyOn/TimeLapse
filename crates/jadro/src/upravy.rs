use crate::pokrocile::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Barvy HSL v pořadí: červená, oranžová, žlutá, zelená, azurová, modrá, fialová, purpurová.
pub const BARVY: [&str; 8] = [
    "Červená",
    "Oranžová",
    "Žlutá",
    "Zelená",
    "Azurová",
    "Modrá",
    "Fialová",
    "Purpurová",
];

pub fn nazvy_barev() -> [&'static str; 8] {
    crate::t!(
        BARVY,
        [
            "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Violet", "Magenta"
        ]
    )
}

/// Parametry fotografie. Není-li uvedeno jinak, rozsah je −100 až 100 a 0 nic nemění.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Upravy {
    /// EV, −5 až 5.
    pub expozice: f32,
    pub kontrast: f32,
    pub svetla: f32,
    pub stiny: f32,
    pub bila: f32,
    pub cerna: f32,
    /// Výstupy křivky pro vstupy 0; 0,25; 0,5; 0,75; 1. Rozsah 0 až 1, neklesající.
    pub krivka: [f32; 5],
    /// Kelviny, 2000 až 12000. Hodnota 6500 nic nemění, vyšší obraz otepluje.
    pub teplota: f32,
    /// Záporný do zelena, kladný do purpurova.
    pub odstin: f32,
    pub zivost: f32,
    pub sytost: f32,
    /// Pro každou z [`BARVY`]: posun odstínu, sytost, jas.
    pub hsl: [[f32; 3]; 8],
    pub zretelnost: f32,
    pub opar: f32,
    /// 0 až 100.
    pub doostreni: f32,
    /// Redukce šumu, 0 až 100.
    pub sum: f32,
    /// Záporná ztmaví okraje.
    pub vinetace: f32,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub krivky_rgb: KrivkyRgb,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub tonovani: Tonovani,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub detail: Detail,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub masky: Vec<Maska>,
}

impl Default for Upravy {
    fn default() -> Self {
        Self {
            expozice: 0.,
            kontrast: 0.,
            svetla: 0.,
            stiny: 0.,
            bila: 0.,
            cerna: 0.,
            krivka: [0., 0.25, 0.5, 0.75, 1.],
            teplota: 6500.,
            odstin: 0.,
            zivost: 0.,
            sytost: 0.,
            hsl: [[0.; 3]; 8],
            zretelnost: 0.,
            opar: 0.,
            doostreni: 0.,
            sum: 0.,
            vinetace: 0.,
            krivky_rgb: Default::default(),
            tonovani: Default::default(),
            detail: Default::default(),
            masky: vec![],
        }
    }
}

fn mez(v: f32, od: f32, do_: f32, vychozi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(od, do_)
    } else {
        vychozi
    }
}

impl Upravy {
    /// Omezí všechny hodnoty na povolené rozsahy. NaN nahradí výchozí hodnotou.
    pub fn omez(&mut self) {
        self.expozice = mez(self.expozice, -5., 5., 0.);
        for v in [
            &mut self.kontrast,
            &mut self.svetla,
            &mut self.stiny,
            &mut self.bila,
            &mut self.cerna,
            &mut self.odstin,
            &mut self.zivost,
            &mut self.sytost,
            &mut self.zretelnost,
            &mut self.opar,
            &mut self.vinetace,
        ] {
            *v = mez(*v, -100., 100., 0.);
        }
        for v in self.hsl.iter_mut().flatten() {
            *v = mez(*v, -100., 100., 0.);
        }
        self.teplota = mez(self.teplota, 2000., 12000., 6500.);
        self.doostreni = mez(self.doostreni, 0., 100., 0.);
        self.sum = mez(self.sum, 0., 100., 0.);
        let mut dno = 0.;
        for (i, v) in self.krivka.iter_mut().enumerate() {
            *v = mez(*v, 0., 1., i as f32 * 0.25).max(dno);
            dno = *v;
        }
    }

    /// Hodnoty v jednotkách vhodných k prolínání. Teplota je v miredech.
    fn pole(&self) -> [f32; 44] {
        let mut p = [0.; 44];
        p[..15].copy_from_slice(&[
            self.expozice,
            self.kontrast,
            self.svetla,
            self.stiny,
            self.bila,
            self.cerna,
            1e6 / self.teplota,
            self.odstin,
            self.zivost,
            self.sytost,
            self.zretelnost,
            self.opar,
            self.doostreni,
            self.sum,
            self.vinetace,
        ]);
        p[15..20].copy_from_slice(&self.krivka);
        for (c, h) in p[20..].iter_mut().zip(self.hsl.iter().flatten()) {
            *c = *h;
        }
        p
    }

    fn z_pole(p: &[f32; 44]) -> Self {
        let mut u = Self {
            expozice: p[0],
            kontrast: p[1],
            svetla: p[2],
            stiny: p[3],
            bila: p[4],
            cerna: p[5],
            teplota: 1e6 / p[6],
            odstin: p[7],
            zivost: p[8],
            sytost: p[9],
            zretelnost: p[10],
            opar: p[11],
            doostreni: p[12],
            sum: p[13],
            vinetace: p[14],
            // Pokročilé úpravy zatím bez prolínání.
            ..Default::default()
        };
        u = Self {
            krivka: std::array::from_fn(|i| p[15 + i]),
            hsl: std::array::from_fn(|i| std::array::from_fn(|k| p[20 + i * 3 + k])),
            ..u
        };
        u.omez();
        u
    }
}

/// Hodnoty mezi klíči: monotónní kubika (Fritsch–Carlson), bez překmitu.
/// Před prvním a za posledním klíčem platí krajní hodnota.
pub fn prolni(klice: &BTreeMap<usize, Upravy>, snimek: usize) -> Upravy {
    if let Some(u) = klice.get(&snimek) {
        return u.clone();
    }
    let (Some((&a, ua)), Some((&b, ub))) = (
        klice.range(..snimek).next_back(),
        klice.range(snimek..).next(),
    ) else {
        return klice
            .range(..snimek)
            .next_back()
            .or_else(|| klice.iter().next())
            .map(|(_, u)| u.clone())
            .unwrap_or_default();
    };
    let pred = klice.range(..a).next_back().map(|(&i, u)| (i, u.pole()));
    let za = klice.range(b + 1..).next().map(|(&i, u)| (i, u.pole()));
    let (pa, pb) = (ua.pole(), ub.pole());
    let h = (b - a) as f32;
    let t = (snimek - a) as f32 / h;
    let sklon = |d0: f32, h0: f32, d1: f32, h1: f32| {
        if d0 * d1 <= 0. {
            0.
        } else {
            let (w0, w1) = (2. * h1 + h0, h1 + 2. * h0);
            (w0 + w1) / (w0 / d0 + w1 / d1)
        }
    };
    let vysledek = std::array::from_fn(|k| {
        let d = (pb[k] - pa[k]) / h;
        let ma = pred.as_ref().map_or(d, |(i, p)| {
            let h0 = (a - i) as f32;
            sklon((pa[k] - p[k]) / h0, h0, d, h)
        });
        let mb = za.as_ref().map_or(d, |(i, p)| {
            let h1 = (i - b) as f32;
            sklon(d, h, (p[k] - pb[k]) / h1, h1)
        });
        let (t2, t3) = (t * t, t * t * t);
        (2. * t3 - 3. * t2 + 1.) * pa[k]
            + (t3 - 2. * t2 + t) * h * ma
            + (3. * t2 - 2. * t3) * pb[k]
            + (t3 - t2) * h * mb
    });
    Upravy::z_pole(&vysledek)
}

/// Geometrie společná pro celou sekvenci.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Geometrie {
    /// Vlevo, nahoře, vpravo, dole jako podíl 0 až 1 po otočení.
    pub orez: [f32; 4],
    /// Narovnání ve stupních, −45 až 45, po směru hodin. Prázdné rohy se oříznou zvětšením.
    pub narovnani: f32,
    /// Počet čtvrtotáček po směru hodin, 0 až 3.
    pub ctvrtky: u8,
}
impl Default for Geometrie {
    fn default() -> Self {
        Self {
            orez: [0., 0., 1., 1.],
            narovnani: 0.,
            ctvrtky: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exp(v: f32) -> Upravy {
        Upravy {
            expozice: v,
            ..Default::default()
        }
    }

    #[test]
    fn klice_drzi_kraje_a_neprekmitnou() {
        let k = BTreeMap::from([(10, exp(0.)), (20, exp(1.)), (30, exp(1.)), (40, exp(-1.))]);
        assert_eq!(prolni(&k, 0).expozice, 0.);
        assert_eq!(prolni(&k, 99).expozice, -1.);
        let mut minula = 0.;
        for i in 10..=20 {
            let e = prolni(&k, i).expozice;
            assert!(e >= minula - 1e-6 && e <= 1.0001, "{i}: {e}");
            minula = e;
        }
        for i in 20..=30 {
            assert!((prolni(&k, i).expozice - 1.).abs() < 1e-5);
        }
    }

    #[test]
    fn dva_klice_jsou_primka_a_teplota_v_miredech() {
        let mut a = exp(0.);
        a.teplota = 4000.;
        let mut b = exp(2.);
        b.teplota = 8000.;
        let s = prolni(&BTreeMap::from([(0, a), (10, b)]), 5);
        assert!((s.expozice - 1.).abs() < 1e-5);
        assert!((s.teplota - 5333.33).abs() < 1.);
    }

    #[test]
    fn bez_klicu_vychozi() {
        assert_eq!(prolni(&BTreeMap::new(), 3), Upravy::default());
    }

    #[test]
    fn omezeni_opravi_nesmysly() {
        let mut u = Upravy {
            expozice: f32::NAN,
            sytost: 900.,
            teplota: 0.,
            krivka: [0.5, 0.2, 2., 0.1, 1.],
            ..Default::default()
        };
        u.omez();
        assert_eq!((u.expozice, u.sytost, u.teplota), (0., 100., 2000.));
        assert_eq!(u.krivka, [0.5, 0.5, 1., 1., 1.]);
    }
}
