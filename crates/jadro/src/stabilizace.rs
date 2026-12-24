//! Vyrovnání pohybu kamery, hlavně pro záběry z dronu.
//!
//! Souřadnice: počátek ve středu fotografie, jednotka je polovina úhlopříčky, y dolů.
//! Póza převádí bod snímku (po odstranění zkreslení) do společné soustavy sekvence.
//! Ukládá se naměřená dráha. Vyhlazení, síla i přiblížení se z ní dopočítají ihned.
use crate::{Geometrie, Projekt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    /// Přímo změřený pohyb snímku do předchozího změřeného snímku, bez vlivu
    /// vzdálených snímků. Slouží jen ke kontrole výsledku. Na začátku části chybí.
    pub kroky: Vec<Option<Poza>>,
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

/// Nezávislá kontrola hotového vyrovnání podle pohybu sousedních snímků.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Kontrola {
    /// Neklid obrazu v bodech videa širokého 1920 bodů, před vyrovnáním a po něm.
    pub pred: f32,
    pub po: f32,
    /// Snímky, u kterých obraz po vyrovnání pořád cukne.
    pub mista: Vec<usize>,
}
impl Kontrola {
    /// Vyrovnání by záběr spíš pokazilo.
    pub fn zhorsuje(&self) -> bool {
        self.po > self.pred + 0.1
    }
    pub fn v_poradku(&self) -> bool {
        !self.zhorsuje() && self.mista.is_empty()
    }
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

    fn cil(
        &self,
        pozy: &[Poza],
        pouzit: &[bool],
        strihy: impl Iterator<Item = usize>,
    ) -> Vec<[f64; 4]> {
        let mut ven = Vec::with_capacity(pozy.len());
        let mut meze: Vec<_> = strihy.filter(|&i| i > 0 && i < pozy.len()).collect();
        meze.push(0);
        meze.push(pozy.len());
        meze.sort_unstable();
        meze.dedup();
        for m in meze.windows(2) {
            let usek = &pozy[m[0]..m[1]];
            let indexy: Vec<_> = (m[0]..m[1]).filter(|&i| pouzit[i]).collect();
            if indexy.is_empty() {
                ven.extend(usek.iter().map(Poza::slozky));
                continue;
            }
            let slozky: [Vec<f64>; 4] =
                std::array::from_fn(|c| indexy.iter().map(|&i| pozy[i].slozky()[c]).collect());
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
            let bod = |i| std::array::from_fn(|c| hotove[c][i]);
            ven.resize(indexy[0] + 1, bod(0));
            for (j, par) in indexy.windows(2).enumerate() {
                let [a, b] = [par[0], par[1]];
                let (od, do_) = (bod(j), bod(j + 1));
                for i in a + 1..b {
                    let t = (i - a) as f64 / (b - a) as f64;
                    ven.push(std::array::from_fn(|c| od[c] + t * (do_[c] - od[c])));
                }
                ven.push(do_);
            }
            ven.resize(m[1], bod(indexy.len() - 1));
        }
        ven
    }

    /// `rozmer` je velikost fotografie, `strihy` začátky nezávislých částí.
    pub fn plan(&self, rozmer: [f32; 2], g: &Geometrie, strihy: &[usize]) -> Option<Plan> {
        let n = self.mereni.as_ref()?.pozy.len();
        self.plan_snimku(&vec![(rozmer, true); n], g, strihy)
    }

    fn plan_snimku(
        &self,
        snimky: &[([f32; 2], bool)],
        g: &Geometrie,
        strihy: &[usize],
    ) -> Option<Plan> {
        let m = self.mereni.as_ref()?;
        let p = m.perspektiva;
        if !self.zapnuto || !(0. ..=2.).contains(&p) || !snimky.iter().any(|s| s.1) {
            return None;
        }
        // Shodná délka měření nestačí: poškozené hodnoty mohou rozbít inverzi.
        if m.pozy.iter().any(|q| {
            q.x.abs() > 1e4
                || q.y.abs() > 1e4
                || q.natoceni.abs() > 1e4
                || q.meritko.abs() > 100_f64.ln()
                || q.slozky().iter().any(|x| !x.is_finite())
        }) {
            return None;
        }
        let platny = |r: [f32; 2]| r.iter().all(|x| x.is_finite() && *x > 0.);
        let zalozni = snimky.iter().map(|s| s.0).find(|&r| platny(r))?;
        let mut pomery = HashMap::new();
        let mut obvody = Vec::new();
        let mut posledni = None;
        let okraje: Vec<_> = snimky
            .iter()
            .map(|&(rozmer, _)| {
                let rozmer = if platny(rozmer) { rozmer } else { zalozni };
                if let Some((r, okraj)) = posledni
                    && r == rozmer
                {
                    return okraj;
                }
                let [w, h] = rozmer.map(f64::from);
                let pomer = (w / h).to_bits();
                let index = *pomery.entry(pomer).or_insert_with(|| {
                    let kraj = obvod(rozmer, g);
                    let stred =
                        [0, 1].map(|c| kraj.iter().map(|b| b[c]).sum::<f64>() / kraj.len() as f64);
                    obvody.push((kraj, stred));
                    obvody.len() - 1
                });
                let r = w.hypot(h) / 2.;
                // Rezerva bodu a půl pro okolí bikubického filtru.
                let okraj = (index, [(w / 2. - 1.5) / r, (h / 2. - 1.5) / r]);
                posledni = Some((rozmer, okraj));
                okraj
            })
            .collect();

        let mut s = Self {
            mereni: None,
            ..*self
        };
        s.omez();
        let k = koeficient(s.zkresleni);
        let pouzit: Vec<_> = snimky.iter().map(|s| s.1).collect();
        let cil = s.cil(&m.pozy, &pouzit, strihy.iter().chain(&m.strihy).copied());
        let zpet: Vec<_> = m.pozy.iter().map(|q| inverze(&q.matice(p))).collect();
        let matice = |sila: f64| -> Vec<Matice> {
            if sila == 0. {
                return vec![JEDNOTKOVA; m.pozy.len()];
            }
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
        let pouzite_okraje: Vec<_> = okraje
            .iter()
            .zip(&pouzit)
            .enumerate()
            .filter_map(|(i, (&okraj, &pouzit))| pouzit.then_some((i, okraj)))
            .collect();
        let vejde = |m: &[Matice], zoom: f64| {
            let z = 1. / zoom;
            pouzite_okraje.iter().all(|&(i, (index, mez))| {
                let (kraj, stred) = &obvody[index];
                let rohy = kraj.map(|b| {
                    let b = [0, 1].map(|c| stred[c] + (b[c] - stred[c]) * z);
                    zobraz(&m[i], b)
                });
                vejde_obvod(rohy, mez, k)
            })
        };
        let max = f64::from(s.max_priblizeni);
        let mut sila = f64::from(s.sila) / 100.;
        let mut hotove = matice(sila);
        if !vejde(&hotove, max) {
            let (mut a, mut b) = (0., sila);
            if vejde(&matice(0.), max) {
                for _ in 0..12 {
                    let t = (a + b) / 2.;
                    if vejde(&matice(t), max) { a = t } else { b = t }
                }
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
                b = (b * 1.05).min(4.);
            }
            if !vejde(&hotove, b) {
                return None;
            }
            for _ in 0..20 {
                let t = (a + b) / 2.;
                if vejde(&hotove, t) { b = t } else { a = t }
            }
        }
        let z = 1. / b;
        Some(Plan {
            zobrazeni: hotove
                .iter()
                .zip(okraje.into_iter().zip(pouzit))
                .map(|(m, ((index, _), pouzit))| {
                    let (rohy, stred) = &obvody[index];
                    let zoom = [
                        [z, 0., stred[0] * (1. - z)],
                        [0., z, stred[1] * (1. - z)],
                        [0., 0., 1.],
                    ];
                    let matice = krat(m, &zoom);
                    if !pouzit
                        && !vejde_obvod(rohy.map(|b| zobraz(&matice, b)), [f64::INFINITY; 2], k)
                    {
                        return Zobrazeni::default();
                    }
                    Zobrazeni { matice, k }
                })
                .collect(),
            priblizeni: b as f32,
            sila: (sila * 100.) as f32,
        })
    }
}

/// Projektivní převod zachová přímé hrany, pokud jsou všechny vrcholy před kamerou.
fn vejde_obvod(rohy: [[f64; 2]; 4], mez: [f64; 2], k: f64) -> bool {
    if !rohy
        .iter()
        .all(|&[x, y]| x.is_finite() && y.is_finite() && 1. + 3. * k * (x * x + y * y) > 0.)
    {
        return false;
    }
    let zkreslene = rohy.map(|b| zkresli(b, k));
    if !zkreslene
        .iter()
        .all(|b| b[0].abs() <= mez[0] && b[1].abs() <= mez[1])
    {
        return false;
    }
    if k == 0. {
        return true;
    }
    for i in 0..4 {
        let a = rohy[i];
        let b = rohy[(i + 1) % 4];
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let delka2 = dx * dx + dy * dy;
        let soucin = a[0] * dx + a[1] * dy;
        // Na hraně je radiální násobek kvadratický. Nejdřív levná horní mez.
        let t = if k < 0. && delka2 > 0. {
            (-soucin / delka2).clamp(0., 1.)
        } else {
            0.
        };
        let r2 = |x: f64, y: f64| x * x + y * y;
        let horni = if k < 0. {
            1. + k * r2(a[0] + t * dx, a[1] + t * dy)
        } else {
            1. + k * r2(a[0], a[1]).max(r2(b[0], b[1]))
        };
        for (c, d) in [dx, dy].into_iter().enumerate() {
            if a[c].abs().max(b[c].abs()) * horni <= mez[c] {
                continue;
            }
            // Extrémy kubické souřadnice leží v kořenech její derivace.
            let (u, v, w) = (1. + k * r2(a[0], a[1]), 2. * k * soucin, k * delka2);
            let (aa, bb, cc) = (3. * d * w, 2. * (a[c] * w + d * v), a[c] * v + d * u);
            let diskriminant = bb * bb - 4. * aa * cc;
            if diskriminant < 0. {
                continue;
            }
            let q = -0.5 * (bb + diskriminant.sqrt().copysign(bb));
            for t in [q / aa, cc / q] {
                if t > 0. && t < 1. && ((a[c] + d * t) * (u + t * (v + t * w))).abs() > mez[c] {
                    return false;
                }
            }
        }
    }
    true
}

fn obvod([w, h]: [f32; 2], g: &Geometrie) -> [[f64; 2]; 4] {
    let r = w.hypot(h) / 2.;
    [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|b| {
        let [x, y] = crate::na_zdroj(g, [w, h], b);
        [f64::from((x - 0.5) * w / r), f64::from((y - 0.5) * h / r)]
    })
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
        let snimky: Vec<_> = self
            .snimky
            .iter()
            .map(|s| {
                let rozmer = if s.fotky.is_empty() {
                    [0.; 2]
                } else {
                    let m = &s.hlavni().meta;
                    [m.sirka as f32, m.vyska as f32]
                };
                (rozmer, !s.vynechan)
            })
            .collect();
        s.plan_snimku(&snimky, &self.geometrie, &self.deflicker.strihy)
    }
    /// Změří, o kolik se vyrovnáním zmenšily nerovnoměrné posuny mezi snímky.
    pub fn kontrola_stabilizace(&self, plan: &Plan) -> Option<Kontrola> {
        let m = self.stabilizace.as_ref()?.mereni.as_ref()?;
        let n = self.snimky.len();
        if [m.pozy.len(), m.kroky.len(), plan.zobrazeni.len()] != [n; 3] {
            return None;
        }
        // Trojice po sobě jdoucích snímků a pohyb prostředního do obou sousedů.
        let mut rada: Vec<(usize, Option<Matice>)> = Vec::new();
        let mut krok = None;
        let mut po_strihu = false;
        for i in 0..n {
            if m.strihy.contains(&i) || self.deflicker.strihy.contains(&i) {
                po_strihu = true;
            }
            if m.pozy[i].odhad {
                // Chybějící snímek by v rovnoměrném pohybu vypadal jako cuknutí.
                po_strihu |= !self.snimky[i].vynechan;
                continue;
            }
            let novy = m.kroky[i].filter(|_| !po_strihu && !rada.is_empty());
            po_strihu = false;
            krok = match (novy, krok) {
                (Some(p), Some(k)) => Some(krat(&k, &p.matice(m.perspektiva))),
                _ => None,
            };
            if !self.snimky[i].vynechan {
                rada.push((i, krok));
                krok = Some(JEDNOTKOVA);
            }
        }
        let mut body = Vec::new();
        for w in rada.windows(3) {
            let (Some(a), Some(b)) = (w[1].1, w[2].1) else {
                continue;
            };
            let [i, j, l] = [w[0].0, w[1].0, w[2].0];
            let foto = &self.snimky[j].hlavni().meta;
            let (sirka, vyska) = (f64::from(foto.sirka), f64::from(foto.vyska));
            let r = sirka.hypot(vyska) / 2.;
            if r.is_nan() || r <= 0. {
                continue;
            }
            let (x, y) = (0.35 * sirka / r, 0.35 * vyska / r);
            let neklid = |z: [&Matice; 3]| {
                let zpet = krat(&inverze(z[0]), &krat(&a, z[1]));
                let dal = krat(&inverze(z[2]), &krat(&inverze(&b), z[1]));
                let d = [[-x, -y], [x, -y], [x, y], [-x, y], [0., 0.]].map(|q| {
                    let (u, v) = (zobraz(&zpet, q), zobraz(&dal, q));
                    (u[0] - 2. * q[0] + v[0]).powi(2) + (u[1] - 2. * q[1] + v[1]).powi(2)
                });
                (d.iter().sum::<f64>() / 5.).sqrt() * r * 1920. / sirka
            };
            let z = [i, j, l].map(|i| &plan.zobrazeni[i].matice);
            let (pred, po) = (neklid([&JEDNOTKOVA; 3]), neklid(z));
            if pred.is_finite() && po.is_finite() {
                body.push((j, pred, po));
            }
        }
        if body.is_empty() {
            return None;
        }
        let rms = |f: fn(&(usize, f64, f64)) -> f64| {
            (body.iter().map(|b| f(b).powi(2)).sum::<f64>() / body.len() as f64).sqrt() as f32
        };
        let mut serazene: Vec<_> = body.iter().map(|b| b.2).collect();
        serazene.sort_unstable_by(f64::total_cmp);
        let mez = (4. * serazene[serazene.len() / 2]).max(2.5);
        // Jedno cuknutí zasáhne i sousední snímky, stačí ukázat to největší.
        let mut mista: Vec<(usize, f64)> = Vec::new();
        for &(i, _, po) in body.iter().filter(|b| b.2 > mez) {
            match mista.last_mut() {
                Some(m) if i - m.0 <= 3 => {
                    if po > m.1 {
                        *m = (i, po);
                    }
                }
                _ => mista.push((i, po)),
            }
        }
        Some(Kontrola {
            pred: rms(|b| b.1),
            po: rms(|b| b.2),
            mista: mista.into_iter().map(|m| m.0).collect(),
        })
    }
    /// Po měření sám zvolí režim a plynulost podle kontroly. Vyrovnání, které by
    /// záběr zhoršilo, vypne.
    pub fn nastav_stabilizaci(&mut self) -> Option<Kontrola> {
        let leti = self.dron_leti();
        let puvodni = self.stabilizace.clone()?;
        let mut nej: Option<(Stabilizace, Kontrola)> = None;
        let mut nahradni = None;
        let mut moznosti = vec![puvodni.plynulost];
        if leti {
            moznosti.extend(
                [20., 80., 10.]
                    .into_iter()
                    .filter(|&x| x != puvodni.plynulost),
            );
        }
        for plynulost in moznosti {
            let s = self.stabilizace.as_mut()?;
            s.plynulost = plynulost;
            s.rezim = if leti {
                RezimStabilizace::Plynule
            } else {
                RezimStabilizace::Zamknout
            };
            let s = s.clone();
            let k = self
                .plan_stabilizace()
                .and_then(|p| self.kontrola_stabilizace(&p));
            let Some(k) = k else {
                nahradni.get_or_insert(s);
                continue;
            };
            let hotovo = k.v_poradku();
            let klic = |k: &Kontrola| (k.zhorsuje(), k.mista.len());
            if nej.as_ref().is_none_or(|(_, n)| {
                klic(&k) < klic(n) || (klic(&k) == klic(n) && k.po + 0.1 < n.po)
            }) {
                nej = Some((s, k));
            }
            if hotovo {
                break;
            }
        }
        let Some((mut s, k)) = nej else {
            self.stabilizace = nahradni;
            return None;
        };
        s.zapnuto = !k.zhorsuje();
        self.stabilizace = Some(s);
        Some(k)
    }
    /// Pozná letící dron: záběr nejde zamknout na místě, nebo by ho to stálo
    /// znatelně víc z obrazu než vyhlazení dráhy.
    pub fn dron_leti(&self) -> bool {
        let plan = |rezim| {
            let mut p = self.clone();
            p.stabilizace.as_mut()?.rezim = rezim;
            p.plan_stabilizace()
        };
        let sila = self.stabilizace.as_ref().map_or(0., |s| s.sila);
        plan(RezimStabilizace::Zamknout)
            .zip(plan(RezimStabilizace::Plynule))
            .is_some_and(|(visi, leti)| {
                let ztrata = visi.priblizeni - 1.;
                sila - visi.sila > 1. || (ztrata > 0.08 && ztrata > 2. * (leti.priblizeni - 1.))
            })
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
        let c = s.cil(
            &s.mereni.as_ref().unwrap().pozy,
            &[true; 200],
            std::iter::empty(),
        );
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
    fn projekt(s: Stabilizace, rozmery: &[[u32; 2]]) -> Projekt {
        let snimky = rozmery
            .iter()
            .map(|&[sirka, vyska]| crate::Snimek {
                fotky: vec![crate::Fotka {
                    cesta: Default::default(),
                    meta: crate::Metadata {
                        sirka,
                        vyska,
                        ..Default::default()
                    },
                }],
                reference: 0,
                vynechan: false,
                jen_reference: false,
            })
            .collect();
        let mut p = Projekt::novy("test", snimky);
        p.stabilizace = Some(s);
        p
    }

    #[test]
    fn vynechany_snimek_neovlivni_plan() {
        let mut pozy = vec![Poza::default(); 60];
        pozy[30].x = 0.4;
        let mut p = projekt(stab(pozy, 0.), &[[4000, 3000]; 60]);
        p.snimky[30].vynechan = true;
        for rezim in [RezimStabilizace::Zamknout, RezimStabilizace::Plynule] {
            p.stabilizace.as_mut().unwrap().rezim = rezim;
            let plan = p.plan_stabilizace().unwrap();
            assert_eq!(plan.zobrazeni.len(), 60);
            assert!(plan.priblizeni < 1.002 && plan.sila == 100., "{rezim:?}");
            blizko(plan.zobrazeni[30].na_fotku([0., 0.]), [-0.4, 0.], 1e-8);
        }
    }

    #[test]
    fn plynuly_cil_vynechane_body_doplni_mezi_pouzitymi() {
        let pozy = [20., 0., 10., 2., 4., 20.].map(|x| Poza::ze_slozek([x, 0., 0., 0.]));
        let s = Stabilizace {
            rezim: RezimStabilizace::Plynule,
            ..Default::default()
        };
        let c = s.cil(
            &pozy,
            &[false, true, false, true, true, false],
            std::iter::empty(),
        );
        for (c, x) in c.iter().zip([0., 0., 1., 2., 4., 4.]) {
            assert!((c[0] - x).abs() < 1e-8);
        }
    }

    #[test]
    fn odstraneny_strih_zachova_pocatek_mereni() {
        let mut s = stab(
            vec![Poza::default(), Poza::ze_slozek([0.4, 0., 0., 0.])],
            0.,
        );
        s.mereni.as_mut().unwrap().strihy = vec![0, 1, usize::MAX];
        let plan = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        assert!(plan.priblizeni < 1.002 && plan.sila == 100.);
    }

    #[test]
    fn kazdy_pomer_stran_ma_vlastni_okraje() {
        let s = stab(
            vec![Poza::default(), Poza::ze_slozek([0.1, 0., 0., 0.])],
            0.,
        );
        let p = projekt(s, &[[4000, 1000], [1000, 4000]]);
        let plan = p.plan_stabilizace().unwrap();
        let mut bez_rozmeru = p.clone();
        bez_rozmeru.snimky[0].fotky[0].meta.sirka = 0;
        let zalozni = bez_rozmeru.plan_stabilizace().unwrap();
        bez_rozmeru.snimky[0].fotky.clear();
        assert_eq!(bez_rozmeru.plan_stabilizace().unwrap(), zalozni);
        bez_rozmeru.snimky[0].fotky = p.snimky[1].fotky.clone();
        assert_eq!(bez_rozmeru.plan_stabilizace().unwrap(), zalozni);
        for b in [[0., 0.], [1., 0.], [0., 1.], [1., 1.]] {
            let v = plan.zobrazeni[1].na_podil([1000., 4000.], b);
            assert!(v.iter().all(|x| (0. ..=1.).contains(x)), "{v:?}");
        }
    }

    #[test]
    fn silne_zkresleni_nepreklopi_okraj() {
        let mut s = stab(
            [-0.4, 0.4]
                .map(|x| Poza::ze_slozek([x, 0., 0., 0.]))
                .to_vec(),
            0.,
        );
        s.zkresleni = 100.;
        let g = Geometrie::default();
        let plan = s.plan([4000., 3000.], &g, &[]).unwrap();
        assert!((1. ..=4.).contains(&plan.priblizeni));
        for z in plan.zobrazeni {
            for b in obvod([4000., 3000.], &g) {
                let [x, y] = zobraz(&z.matice, b);
                assert!(1. + 3. * z.k * (x * x + y * y) > 0.);
            }
        }
    }

    #[test]
    fn obvod_hlida_vnitrek_hrany_a_body_za_kamerou() {
        let rohy = [[-0.8, -0.6], [0.8, -0.6], [0.8, 0.6], [-0.8, 0.6]];
        assert!(!vejde_obvod(rohy, [0.65, 1.], -0.25));
        let m = [[1., 0., 0.], [0., 1., 0.], [1., 0., 0.]];
        assert!(!vejde_obvod(rohy.map(|b| zobraz(&m, b)), [2.; 2], 0.));
    }

    #[test]
    fn poskozene_mereni_nevraci_neplatne_matice() {
        for (slozky, perspektiva) in [
            ([f64::NAN, 0., 0., 0.], 0.),
            ([0., f64::INFINITY, 0., 0.], 0.),
            ([1e300, 0., 0., 0.], 0.),
            ([0., 0., 0., 1000.], 0.),
            ([0.; 4], f64::NAN),
            ([0.; 4], 3.),
        ] {
            let s = stab(vec![Poza::ze_slozek(slozky)], perspektiva);
            if let Some(plan) = s.plan([4000., 3000.], &Geometrie::default(), &[]) {
                assert!(
                    plan.zobrazeni[0]
                        .matice
                        .iter()
                        .flatten()
                        .all(|v| v.is_finite())
                );
                assert_eq!(plan.zobrazeni[0].na_fotku([0., 0.]), [0., 0.]);
            }
        }
    }

    #[test]
    fn pozna_visici_a_letici_dron() {
        // Změna za celý záběr: posun do strany a měřítko.
        for (posun, meritko, leti) in [
            (0., 0., false),
            (0.03, 0.02, false),
            (0., -0.37, true),
            (0.3, 0., true),
            (3., 0., true),
        ] {
            let mut pozy = trepani(300);
            for (i, p) in pozy.iter_mut().enumerate() {
                let t = i as f64 / 299.;
                p.x += posun * t;
                p.meritko += meritko * t;
            }
            let p = projekt(stab(pozy, 0.), &[[4000, 3000]; 300]);
            assert_eq!(p.dron_leti(), leti, "posun {posun}, měřítko {meritko}");
        }
        assert!(!projekt(Stabilizace::default(), &[[4000, 3000]; 3]).dron_leti());
    }

    // Přímé kroky odpovídající zadané skutečné dráze.
    fn s_kroky(mut p: Projekt, skutecne: &[Poza]) -> Projekt {
        let m = p.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap();
        m.kroky = (0..skutecne.len())
            .map(|i| {
                let j = i.checked_sub(1)?;
                let k = krat(&inverze(&skutecne[j].matice(0.)), &skutecne[i].matice(0.));
                Some(Poza::ze_slozek([
                    k[0][2],
                    k[1][2],
                    k[1][0].atan2(k[0][0]),
                    k[0][0].hypot(k[1][0]).ln(),
                ]))
            })
            .collect();
        p
    }

    #[test]
    fn kontrola_najde_skok_ktery_v_zaberu_neni() {
        let skutecne = trepani(60);
        let p = s_kroky(
            projekt(stab(skutecne.clone(), 0.), &[[4000, 3000]; 60]),
            &skutecne,
        );
        let k = p
            .kontrola_stabilizace(&p.plan_stabilizace().unwrap())
            .unwrap();
        assert!(k.pred > 20. && k.po < 0.01 && k.v_poradku(), "{k:?}");

        // Chyba měření posune zbytek záběru, sousední snímky to prozradí.
        let mut spatne = skutecne.clone();
        for q in &mut spatne[30..] {
            q.meritko += 0.02;
        }
        let mut p = s_kroky(projekt(stab(spatne, 0.), &[[4000, 3000]; 60]), &skutecne);
        let k = p
            .kontrola_stabilizace(&p.plan_stabilizace().unwrap())
            .unwrap();
        assert_eq!(k.mista.len(), 1);
        assert!((29..=30).contains(&k.mista[0]), "{k:?}");

        // Nezměřený snímek v rovnoměrném letu nesmí vypadat jako cuknutí.
        let let_: Vec<_> = (0..60)
            .map(|i| Poza::ze_slozek([0.01 * f64::from(i), 0., 0., 0.]))
            .collect();
        let mut q = s_kroky(projekt(stab(let_.clone(), 0.), &[[4000, 3000]; 60]), &let_);
        let m = q.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap();
        m.pozy[25].odhad = true;
        m.kroky[25] = None;
        m.kroky[26] = Some(Poza::ze_slozek([0.02, 0., 0., 0.]));
        assert!(q.nastav_stabilizaci().unwrap().v_poradku());

        // Vynechané snímky se přeskočí, střih návaznost přeruší.
        p.snimky[10].vynechan = true;
        p.deflicker.strihy = vec![30];
        let k = p
            .kontrola_stabilizace(&p.plan_stabilizace().unwrap())
            .unwrap();
        assert!(k.v_poradku(), "{k:?}");
    }

    #[test]
    fn nastaveni_zhorsujici_zaber_se_vypne() {
        let klid = vec![Poza::default(); 60];
        let mut p = s_kroky(projekt(stab(trepani(60), 0.), &[[4000, 3000]; 60]), &klid);
        assert!(p.nastav_stabilizaci().unwrap().zhorsuje());
        assert!(!p.stabilizace.as_ref().unwrap().zapnuto);

        let mut p = s_kroky(
            projekt(stab(trepani(60), 0.), &[[4000, 3000]; 60]),
            &trepani(60),
        );
        assert!(p.nastav_stabilizaci().unwrap().v_poradku());
        let s = p.stabilizace.unwrap();
        assert!(s.zapnuto && s.rezim == RezimStabilizace::Zamknout);
    }

    #[test]
    #[ignore]
    fn cas_planu_2000_snimku() {
        for (zkresleni, max) in [
            (0., 1.25),
            (40., 1.25),
            (100., 1.25),
            (-40., 1.25),
            (0., 1.02),
        ] {
            let mut s = stab(trepani(2000), 0.7);
            s.zkresleni = zkresleni;
            s.max_priblizeni = max;
            let p = projekt(s, &[[4000, 3000]; 2000]);
            let mut casy = Vec::new();
            for _ in 0..31 {
                let zacatek = std::time::Instant::now();
                std::hint::black_box(std::hint::black_box(&p).plan_stabilizace().unwrap());
                casy.push(zacatek.elapsed());
            }
            casy.sort_unstable();
            eprintln!(
                "Zkreslení {zkresleni}, nejvyšší přiblížení {max}: medián {:.3} ms",
                casy[15].as_secs_f64() * 1000.
            );
        }
    }
}
