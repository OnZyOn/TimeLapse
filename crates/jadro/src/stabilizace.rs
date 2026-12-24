//! Vyrovnání pohybu kamery, hlavně pro záběry z dronu.
//!
//! Souřadnice: počátek ve středu fotografie, jednotka je polovina úhlopříčky, y dolů.
//! Póza převádí bod snímku (po odstranění zkreslení) do společné soustavy sekvence.
//! Ukládá se naměřená dráha. Vyhlazení, síla i přiblížení se z ní dopočítají ihned.
use crate::{Geometrie, Projekt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RezimStabilizace {
    /// Dron visí na místě, záběr se zamkne.
    #[default]
    Zamknout,
    /// Dron letí, dráha se jen vyhladí.
    Plynule,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stabilizace {
    pub zapnuto: bool,
    pub rezim: RezimStabilizace,
    /// 0 až 100.
    pub sila: f32,
    /// Délka vyhlazení ve snímcích, 5 až 200. Jen pro plynulý let.
    pub plynulost: f32,
    /// Nejvyšší společné přiblížení, 1 až 2.
    pub max_priblizeni: f32,
    /// Zkreslení objektivu −100 až 100. Kladné narovnává soudek.
    pub zkresleni: f32,
    /// Zkreslení při měření odhadnout ze sekvence.
    pub zkresleni_auto: bool,
    pub mereni: Option<MereniPohybu>,
}
impl Default for Stabilizace {
    fn default() -> Self {
        Self {
            zapnuto: true,
            rezim: Default::default(),
            sila: 100.,
            plynulost: 40.,
            max_priblizeni: 1.25,
            zkresleni: 0.,
            zkresleni_auto: true,
            mereni: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MereniPohybu {
    /// Převrácená ohnisková vzdálenost v jednotkách souřadnic. Nula znamená plochý model.
    pub perspektiva: f64,
    /// Zkreslení použité při měření, stejná stupnice jako `Stabilizace::zkresleni`.
    pub zkresleni: f32,
    /// Stejně dlouhé jako snímky projektu.
    pub pozy: Vec<Poza>,
    /// Začátky částí s vlastním počátkem: střihy při měření a místa bez společných bodů.
    pub strihy: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Poza {
    pub x: f64,
    pub y: f64,
    /// Radiány po směru hodin, bez skoků o celou otáčku.
    pub natoceni: f64,
    /// Přirozený logaritmus měřítka.
    pub meritko: f64,
    /// Snímek se nepodařilo změřit, póza je dopočtená ze sousedů.
    pub odhad: bool,
}

pub type Matice = [[f64; 3]; 3];
pub const JEDNOTKOVA: Matice = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

pub fn krat(a: &Matice, b: &Matice) -> Matice {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
pub fn inverze(m: &Matice) -> Matice {
    let k = |a: usize, b: usize, c: usize, d: usize| m[a][b] * m[c][d] - m[a][d] * m[c][b];
    let a = [
        [k(1, 1, 2, 2), -k(0, 1, 2, 2), k(0, 1, 1, 2)],
        [-k(1, 0, 2, 2), k(0, 0, 2, 2), -k(0, 0, 1, 2)],
        [k(1, 0, 2, 1), -k(0, 0, 2, 1), k(0, 0, 1, 1)],
    ];
    let det = m[0][0] * a[0][0] + m[0][1] * a[1][0] + m[0][2] * a[2][0];
    a.map(|r| r.map(|x| x / det))
}
/// Bod za kamerou vrátí nekonečno.
pub fn zobraz(m: &Matice, [x, y]: [f64; 2]) -> [f64; 2] {
    let [a, b, w] = m.map(|r| r[0] * x + r[1] * y + r[2]);
    if w > 1e-6 {
        [a / w, b / w]
    } else {
        [f64::INFINITY; 2]
    }
}

impl Poza {
    /// Měřítko a natočení kolem středu, potom odklon kamery (při nulové perspektivě posun).
    pub fn matice(&self, g: f64) -> Matice {
        let (s, c) = self.natoceni.sin_cos();
        let e = self.meritko.exp();
        let rs = [[e * c, -e * s, 0.], [e * s, e * c, 0.], [0., 0., 1.]];
        // f·sin(x/f), pro malé g plynule přechází v x.
        let fsin = |x: f64| {
            if (x * g).abs() < 1e-9 {
                x
            } else {
                (x * g).sin() / g
            }
        };
        let (cx, cy) = ((self.x * g).cos(), (self.y * g).cos());
        let (sx, sy) = ((self.x * g).sin(), (self.y * g).sin());
        let vodorovne = [[cx, 0., fsin(self.x)], [0., 1., 0.], [-sx * g, 0., cx]];
        let svisle = [[1., 0., 0.], [0., cy, fsin(self.y)], [0., -sy * g, cy]];
        krat(&krat(&vodorovne, &svisle), &rs)
    }
    pub fn slozky(&self) -> [f64; 4] {
        [self.x, self.y, self.natoceni, self.meritko]
    }
    pub fn ze_slozek([x, y, natoceni, meritko]: [f64; 4]) -> Self {
        Self {
            x,
            y,
            natoceni,
            meritko,
            odhad: false,
        }
    }
}

/// Koeficient radiálního zkreslení. Meze zaručují rostoucí funkci v celé fotografii.
pub fn koeficient(zkresleni: f32) -> f64 {
    -0.0025 * f64::from(if zkresleni.is_finite() { zkresleni } else { 0. }).clamp(-100., 100.)
}
/// Rovný obraz → zkreslená fotografie.
pub fn zkresli([x, y]: [f64; 2], k: f64) -> [f64; 2] {
    let z = 1. + k * (x * x + y * y);
    [x * z, y * z]
}
/// Zkreslená fotografie → rovný obraz.
pub fn narovnej([x, y]: [f64; 2], k: f64) -> [f64; 2] {
    let r = x.hypot(y);
    if k == 0. || r < 1e-12 {
        return [x, y];
    }
    let mut t = r;
    for _ in 0..12 {
        t -= (t * (1. + k * t * t) - r) / (1. + 3. * k * t * t).max(0.05);
    }
    [x * t / r, y * t / r]
}

/// Převod bodu vyrovnaného obrazu na bod fotografie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zobrazeni {
    pub matice: Matice,
    pub k: f64,
}
impl Default for Zobrazeni {
    fn default() -> Self {
        Self {
            matice: JEDNOTKOVA,
            k: 0.,
        }
    }
}
impl Zobrazeni {
    /// Normalizované souřadnice.
    pub fn na_fotku(&self, b: [f64; 2]) -> [f64; 2] {
        zkresli(zobraz(&self.matice, b), self.k)
    }
    pub fn z_fotky(&self, b: [f64; 2]) -> [f64; 2] {
        zobraz(&inverze(&self.matice), narovnej(b, self.k))
    }
    /// Obě souřadnice v podílech rozměrů fotografie.
    pub fn na_podil(&self, rozmer: [f32; 2], b: [f32; 2]) -> [f32; 2] {
        prevod(rozmer, b, |b| self.na_fotku(b))
    }
    pub fn z_podilu(&self, rozmer: [f32; 2], b: [f32; 2]) -> [f32; 2] {
        prevod(rozmer, b, |b| self.z_fotky(b))
    }
}
fn prevod(rozmer: [f32; 2], b: [f32; 2], f: impl Fn([f64; 2]) -> [f64; 2]) -> [f32; 2] {
    let [w, h] = rozmer.map(f64::from);
    let r = w.hypot(h) / 2.;
    let [x, y] = f([
        (f64::from(b[0]) - 0.5) * w / r,
        (f64::from(b[1]) - 0.5) * h / r,
    ]);
    [(0.5 + x * r / w) as f32, (0.5 + y * r / h) as f32]
}

/// Hotový výpočet pro celou sekvenci.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub zobrazeni: Vec<Zobrazeni>,
    /// Společné přiblížení, které schová prázdné okraje.
    pub priblizeni: f32,
    /// Skutečně použitá síla 0 až 100. Nižší než nastavená, když nestačí povolené přiblížení.
    pub sila: f32,
}

/// Vyhlazení druhé diference, konstantní rychlost zůstane beze změny.
fn vyhlad(y: &[f64], perioda: f64) -> Vec<f64> {
    let n = y.len();
    if n < 3 {
        return y.to_vec();
    }
    let l = (2. * (std::f64::consts::PI / perioda.max(3.)).sin()).powi(-4);
    // Pětipásmová soustava (I + λDᵀD)x = y, rozklad LDLᵀ.
    let mut a = vec![[1., 0., 0.]; n];
    for i in 0..n - 2 {
        for (j, u) in [1., -2., 1.].into_iter().enumerate() {
            for (k, v) in [1., -2., 1.].into_iter().enumerate().skip(j) {
                a[i + j][k - j] += l * u * v;
            }
        }
    }
    let mut x = y.to_vec();
    for i in 0..n {
        let d = a[i][0];
        let (p, q) = (a[i][1] / d, a[i][2] / d);
        if i + 1 < n {
            a[i + 1][0] -= p * a[i][1];
            a[i + 1][1] -= p * a[i][2];
            x[i + 1] -= p * x[i];
        }
        if i + 2 < n {
            a[i + 2][0] -= q * a[i][2];
            x[i + 2] -= q * x[i];
        }
        x[i] /= d;
        a[i] = [d, p, q];
    }
    for i in (0..n).rev() {
        if i + 1 < n {
            x[i] -= a[i][1] * x[i + 1];
        }
        if i + 2 < n {
            x[i] -= a[i][2] * x[i + 2];
        }
    }
    x
}

impl Stabilizace {
    pub fn omez(&mut self) {
        let m = |x: &mut f32, a: f32, b: f32, v: f32| {
            *x = if x.is_finite() { x.clamp(a, b) } else { v };
        };
        m(&mut self.sila, 0., 100., 100.);
        m(&mut self.plynulost, 5., 200., 40.);
        m(&mut self.max_priblizeni, 1., 2., 1.25);
        m(&mut self.zkresleni, -100., 100., 0.);
    }

    fn cil(&self, pozy: &[Poza], strihy: &[usize]) -> Vec<[f64; 4]> {
        let mut ven = Vec::with_capacity(pozy.len());
        let mut meze: Vec<_> = strihy
            .iter()
            .copied()
            .filter(|&i| i > 0 && i < pozy.len())
            .collect();
        meze.push(0);
        meze.push(pozy.len());
        meze.sort_unstable();
        meze.dedup();
        for m in meze.windows(2) {
            let usek = &pozy[m[0]..m[1]];
            let slozky: [Vec<f64>; 4] =
                std::array::from_fn(|c| usek.iter().map(|p| p.slozky()[c]).collect());
            let hotove = slozky.map(|s| match self.rezim {
                RezimStabilizace::Plynule => vyhlad(&s, self.plynulost.into()),
                // Střed rozsahu potřebuje nejmenší přiblížení.
                RezimStabilizace::Zamknout => {
                    let (a, b) = s
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
                    vec![(a + b) / 2.; s.len()]
                }
            });
            ven.extend((0..usek.len()).map(|i| std::array::from_fn(|c| hotove[c][i])));
        }
        ven
    }

    /// `rozmer` je velikost fotografie, `strihy` začátky nezávislých částí.
    pub fn plan(&self, rozmer: [f32; 2], g: &Geometrie, strihy: &[usize]) -> Option<Plan> {
        let m = self.mereni.as_ref().filter(|m| !m.pozy.is_empty())?;
        if !self.zapnuto || rozmer.iter().any(|x| !x.is_finite() || *x <= 0.) {
            return None;
        }
        let mut s = self.clone();
        s.omez();
        let k = koeficient(s.zkresleni);
        let p = m.perspektiva.clamp(0., 2.);
        let cil = s.cil(&m.pozy, strihy);
        let zpet: Vec<_> = m.pozy.iter().map(|q| inverze(&q.matice(p))).collect();
        let kraj = obvod(rozmer, g);
        let stred = [0, 1].map(|c| kraj.iter().map(|b| b[c]).sum::<f64>() / kraj.len() as f64);
        let [w, h] = rozmer.map(f64::from);
        let r = w.hypot(h) / 2.;
        // Rezerva bodu a půl pro okolí bikubického filtru.
        let mez = [(w / 2. - 1.5) / r, (h / 2. - 1.5) / r];
        let matice = |sila: f64| -> Vec<Matice> {
            zpet.iter()
                .zip(&m.pozy)
                .zip(&cil)
                .map(|((z, q), c)| {
                    let q = q.slozky();
                    let t = std::array::from_fn(|i| q[i] + sila * (c[i] - q[i]));
                    krat(z, &Poza::ze_slozek(t).matice(p))
                })
                .collect()
        };
        let vejde = |m: &[Matice], zoom: f64| {
            m.iter().all(|m| {
                kraj.iter().all(|b| {
                    let b = [0, 1].map(|c| stred[c] + (b[c] - stred[c]) / zoom);
                    let v = zkresli(zobraz(m, b), k);
                    v[0].abs() <= mez[0] && v[1].abs() <= mez[1]
                })
            })
        };
        let max = f64::from(s.max_priblizeni);
        let mut sila = f64::from(s.sila) / 100.;
        let mut hotove = matice(sila);
        if !vejde(&hotove, max) {
            let (mut a, mut b) = (0., sila);
            for _ in 0..12 {
                let t = (a + b) / 2.;
                if vejde(&matice(t), max) { a = t } else { b = t }
            }
            sila = a;
            hotove = matice(sila);
        }
        let (mut a, mut b) = (1., max);
        if vejde(&hotove, 1.) {
            b = 1.;
        } else {
            // Samotné narovnání objektivu může chtít víc, než je povolené. Prázdné okraje nikdy.
            while !vejde(&hotove, b) && b < 4. {
                b *= 1.05;
            }
            for _ in 0..20 {
                let t = (a + b) / 2.;
                if vejde(&hotove, t) { b = t } else { a = t }
            }
        }
        let z = 1. / b;
        let zoom = [
            [z, 0., stred[0] * (1. - z)],
            [0., z, stred[1] * (1. - z)],
            [0., 0., 1.],
        ];
        Some(Plan {
            zobrazeni: hotove
                .iter()
                .map(|m| Zobrazeni {
                    matice: krat(m, &zoom),
                    k,
                })
                .collect(),
            priblizeni: b as f32,
            sila: (sila * 100.) as f32,
        })
    }
}

/// Obvod výřezu v normalizovaných souřadnicích fotografie před vyrovnáním.
fn obvod([w, h]: [f32; 2], g: &Geometrie) -> Vec<[f64; 2]> {
    const N: usize = 16;
    let r = w.hypot(h) / 2.;
    (0..4 * N)
        .map(|i| {
            let t = (i % N) as f32 / N as f32;
            let b = match i / N {
                0 => [t, 0.],
                1 => [1., t],
                2 => [1. - t, 1.],
                _ => [0., 1. - t],
            };
            let [x, y] = crate::na_zdroj(g, [w, h], b);
            [f64::from((x - 0.5) * w / r), f64::from((y - 0.5) * h / r)]
        })
        .collect()
}

impl Projekt {
    /// Měření patří k dnešním snímkům, například po změně sérií HDR už ne.
    pub fn pohyb_zmeren(&self) -> bool {
        self.stabilizace
            .as_ref()
            .and_then(|s| s.mereni.as_ref())
            .is_some_and(|m| m.pozy.len() == self.snimky.len())
    }
    pub fn plan_stabilizace(&self) -> Option<Plan> {
        let s = self.stabilizace.as_ref()?;
        let n = self.snimky.len();
        if s.mereni.as_ref()?.pozy.len() != n {
            return None;
        }
        let m = &self.snimky.iter().find(|s| !s.vynechan)?.hlavni().meta;
        s.plan(
            [m.sirka as f32, m.vyska as f32],
            &self.geometrie,
            &self.deflicker.strihy,
        )
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    fn blizko(a: [f64; 2], b: [f64; 2], mez: f64) {
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < mez, "{a:?} != {b:?}");
    }
    fn trepani(n: usize) -> Vec<Poza> {
        (0..n)
            .map(|i| {
                let t = i as f64;
                Poza::ze_slozek([
                    0.02 * (t * 1.7).sin(),
                    0.015 * (t * 2.3).cos(),
                    0.03 * (t * 1.1).sin(),
                    0.01 * (t * 0.9).cos(),
                ])
            })
            .collect()
    }
    fn stab(pozy: Vec<Poza>, perspektiva: f64) -> Stabilizace {
        Stabilizace {
            mereni: Some(MereniPohybu {
                perspektiva,
                zkresleni: 0.,
                pozy,
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    #[test]
    fn prevody_tam_a_zpet() {
        let z = Zobrazeni {
            matice: Poza::ze_slozek([0.1, -0.05, 0.2, 0.1]).matice(0.6),
            k: koeficient(40.),
        };
        for b in [[0., 0.], [0.7, 0.5], [-0.8, 0.3]] {
            blizko(z.z_fotky(z.na_fotku(b)), b, 1e-9);
        }
        for z in [-100., 100.] {
            let k = koeficient(z);
            blizko(narovnej(zkresli([0.8, 0.6], k), k), [0.8, 0.6], 1e-6);
        }
        let p = Poza::ze_slozek([0.3, 0.2, 0., 0.]);
        blizko(zobraz(&p.matice(0.), [0., 0.]), [0.3, 0.2], 1e-12);
        blizko(
            zobraz(&p.matice(1e-7), [0.4, 0.1]),
            zobraz(&p.matice(0.), [0.4, 0.1]),
            1e-6,
        );
    }
    #[test]
    fn zamknuti_drzi_bod_na_miste_bez_prazdnych_okraju() {
        for g in [0., 0.7] {
            let pozy = trepani(50);
            let s = stab(pozy.clone(), g);
            let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
            assert!((p.sila - 100.).abs() < 1e-3 && p.priblizeni > 1. && p.priblizeni < 1.15);
            // Pevný bod scény musí ve výstupu zůstat na stejném místě.
            let videt = |i: usize| {
                let fotka = zobraz(&inverze(&pozy[i].matice(g)), [0.3, -0.2]);
                p.zobrazeni[i].z_fotky(fotka)
            };
            for (i, z) in p.zobrazeni.iter().enumerate() {
                blizko(videt(i), videt(0), 1e-9);
                for b in [[-0.8, -0.6], [0.8, -0.6], [0.8, 0.6], [-0.8, 0.6]] {
                    let v = z.na_fotku(b);
                    assert!(v[0].abs() <= 0.8 && v[1].abs() <= 0.6);
                }
            }
        }
    }
    #[test]
    fn plynuly_let_zachova_rychlost_a_odstrani_trepani() {
        let mut pozy = trepani(200);
        for (i, p) in pozy.iter_mut().enumerate() {
            p.x += 0.01 * i as f64;
        }
        let mut s = stab(pozy, 0.);
        s.rezim = RezimStabilizace::Plynule;
        let c = s.cil(&s.mereni.as_ref().unwrap().pozy, &[]);
        for i in 30..170 {
            assert!((c[i + 1][0] - c[i][0] - 0.01).abs() < 0.0005);
            assert!(c[i][2].abs() < 0.003);
        }
        assert!(s.plan([4000., 3000.], &Geometrie::default(), &[]).is_some());
    }
    #[test]
    fn male_povolene_priblizeni_snizi_silu() {
        let mut s = stab(trepani(40), 0.);
        s.max_priblizeni = 1.02;
        let g = Geometrie::default();
        let p = s.plan([4000., 3000.], &g, &[]).unwrap();
        assert!(p.sila > 5. && p.sila < 90. && p.priblizeni <= 1.0201);
        s.sila = 0.;
        let p = s.plan([4000., 3000.], &g, &[]).unwrap();
        assert!(p.priblizeni < 1.002);
        s.zapnuto = false;
        assert!(s.plan([4000., 3000.], &g, &[]).is_none());
    }
}
