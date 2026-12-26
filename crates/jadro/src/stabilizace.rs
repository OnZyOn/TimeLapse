//! Vyrovnání pohybu kamery, hlavně pro záběry z dronu.
//!
//! Souřadnice: počátek ve středu fotografie, jednotka je polovina úhlopříčky, y dolů.
//! Póza převádí bod snímku (po odstranění zkreslení) do společné soustavy sekvence.
//! Ukládá se naměřená dráha. Vyhlazení, síla i přiblížení se z ní dopočítají ihned.
use crate::dopocet::{SPOLECNE, posun_stredu};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfilZaberu {
    Stativ,
    Kolejnice,
    StativVitr,
    Dron,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stabilizace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profil: Option<ProfilZaberu>,
    pub zapnuto: bool,
    /// Starší projekty zachovají původní přiblížení.
    #[serde(default)]
    pub dokresleni: bool,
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
            profil: None,
            zapnuto: true,
            dokresleni: true,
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
    /// Snímky, které na předchozí navazují jen přibližně. Pro plynulou dráhu to
    /// stačí, ale okraje přes takové místo brát nejde, sousedé na sebe nesednou.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub priblizne: Vec<usize>,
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

/// Mez pro každou stranu včetně rezervy na převzorkování.
pub const NEJVIC_OKRAJ: f32 = 0.12;
const REZERVA: f64 = 2. / 1024.;
/// Za letu smí víc chybět tam, kde okraj ukazují sousední snímky.
const KRYTY_OKRAJ: f32 = 0.25;
/// Co musí domalovat síť, má zůstat úzké, širší pruh je ve videu vidět.
const MALOVANY_OKRAJ: f32 = 0.01;
/// Malé přiblížení je nenápadnější než dokreslený okraj, má proto přednost.
const PREDNOST_PRIBLIZENI: f64 = 1.08;
// Rohy výřezu přicházejí z geometrie v přesnosti f32.
const TOLERANCE: f64 = 2e-7;

#[derive(Clone, Debug, PartialEq)]
struct Podklad {
    ev: Option<f64>,
    rozmer: [f32; 2],
    rohy: [[f64; 2]; 4],
    mez: [f64; 2],
    usek: usize,
    platny: bool,
    do_fotky: Matice,
}

fn presah(z: &Zobrazeni, rohy: [[f64; 2]; 4], mez: [f64; 2]) -> [f32; 4] {
    // Homografie zachová úsečky. Vzorkovat jejich vnitřek je třeba až při zkreslení.
    let rohy = rohy.map(|b| zobraz(&z.matice, b));
    let mut ven = [0_f64; 4];
    let n = if z.k == 0. { 1 } else { 128 };
    for i in 0..4 {
        let a = rohy[i];
        let b = rohy[(i + 1) % 4];
        for j in 0..n {
            let t = j as f64 / n as f64;
            let [x, y] = zkresli([0, 1].map(|c| a[c] + t * (b[c] - a[c])), z.k);
            for (d, v) in ven.iter_mut().zip([-x, -y, x, y]) {
                *d = d.max(v);
            }
        }
    }
    std::array::from_fn(|i| {
        let m = mez[i % 2];
        let d = ven[i] - m;
        if d <= TOLERANCE {
            0.
        } else {
            ((d + 2. * mez[0] * REZERVA) / (2. * m)) as f32
        }
    })
}

// Pro odhad stačí vzorky na obvodu a několik sousedů.
fn rychle_pokryti(zdroje: &[Podklad], i: usize, z: &Zobrazeni) -> f32 {
    let a = &zdroje[i];
    if !a.platny {
        return 0.;
    }
    let mut body = Vec::new();
    for j in 0..4 {
        let od = a.rohy[j];
        let do_ = a.rohy[(j + 1) % 4];
        for h in 0..16 {
            let t = f64::from(h) / 16.;
            let b = zobraz(&z.matice, [0, 1].map(|c| od[c] + t * (do_[c] - od[c])));
            let [x, y] = zkresli(b, z.k);
            if x.abs() > a.mez[0] + TOLERANCE || y.abs() > a.mez[1] + TOLERANCE {
                body.push(b)
            }
        }
    }
    if body.is_empty() {
        return 0.;
    }
    Plan::pokryj(zdroje, i, z, &body, 3, &[], true).1
}

/// Hotový výpočet pro celou sekvenci.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Stejná sekvence bez doplňování, včetně případného omezení síly.
    pub bez_okraju: Option<Box<Plan>>,
    pub zobrazeni: Vec<Zobrazeni>,
    /// Chybějící podíly šířky a výšky vlevo, nahoře, vpravo a dole.
    pub okraje: Vec<[f32; 4]>,
    /// Přiblížení původního plánu včetně případného snížení síly.
    /// Pokud ani čtyřnásobek nestačí, uvádí se tato horní mez.
    pub priblizeni_bez_dokresleni: f32,
    zdroje: Vec<Podklad>,
    /// Společné přiblížení po zohlednění povolených okrajů.
    pub priblizeni: f32,
    /// Skutečně použitá síla 0 až 100. Nižší než nastavená, když nestačí povolené přiblížení.
    pub sila: f32,
}

impl Plan {
    /// Nejvýše `max` sousedů a převody mezi narovnanými fotografiemi i → j.
    pub fn sousede(&self, i: usize, max: usize) -> Vec<(usize, Matice)> {
        self.vyber(i, max, &[]).0
    }

    /// Podíl viditelné chybějící plochy dostupný ze tří nejlepších sousedů.
    /// Úplná fotografie má pokrytí jedna.
    pub fn pokryti(&self, i: usize) -> f32 {
        self.vyber(i, 3, &[]).1
    }

    /// Opakovaný výběr po chybě čtení.
    pub fn vyber(&self, i: usize, max: usize, vynech: &[usize]) -> (Vec<(usize, Matice)>, f32) {
        if self.okraje.get(i).is_none_or(|o| *o == [0.; 4]) {
            return (vec![], 1.);
        }
        let a = &self.zdroje[i];
        if !a.platny || max == 0 {
            return (vec![], 0.);
        }
        let z = &self.zobrazeni[i];
        let [o, u, _, v] = a.rohy;
        let mut body = Vec::new();
        // Posun uvnitř buněk po řádcích i sloupcích zachytí také úzké pásy.
        let pridej = |body: &mut Vec<_>, x: f64, y: f64| {
            let b = zobraz(
                &z.matice,
                [0, 1].map(|c| o[c] + x * (u[c] - o[c]) + y * (v[c] - o[c])),
            );
            let [x, y] = zkresli(b, z.k);
            if x.abs() > a.mez[0] + TOLERANCE || y.abs() > a.mez[1] + TOLERANCE {
                body.push(b);
            }
        };
        for y in 0..80 {
            for x in 0..80 {
                let krok = |x, y| (f64::from(x) + (f64::from((y * 31) % 80) + 0.5) / 80.) / 80.;
                pridej(&mut body, krok(x, y), krok(y, x));
            }
        }
        // U přesahů menších než buňka může mřížka minout celý růžek.
        if body.is_empty() {
            for j in 0..=128 {
                let t = f64::from(j) / 128.;
                for [x, y] in [[t, 0.], [t, 1.], [0., t], [1., t]] {
                    pridej(&mut body, x, y);
                }
            }
        }
        if body.is_empty() {
            return (vec![], 0.);
        }
        // Nejvýše 256 rovnoměrně vybraných vzorků. Sjednocení pokrytí pak
        // při každém dalším výběru vyžaduje jen čtyři bitové operace.
        let n = body.len().min(256);
        let vzorky: Vec<_> = (0..n)
            .map(|t| body[(2 * t + 1) * body.len() / (2 * n)])
            .collect();
        Self::pokryj(&self.zdroje, i, z, &vzorky, max, vynech, false)
    }

    fn pokryj(
        zdroje: &[Podklad],
        i: usize,
        z: &Zobrazeni,
        vzorky: &[[f64; 2]],
        max: usize,
        vynech: &[usize],
        rychle: bool,
    ) -> (Vec<(usize, Matice)>, f32) {
        let a = &zdroje[i];
        let n = vzorky.len();
        let scena = inverze(&a.do_fotky);
        let mut nabidky = Vec::new();
        for (j, b) in zdroje
            .iter()
            .enumerate()
            .take(i + 61)
            .skip(i.saturating_sub(60))
        {
            if j == i
                || (rychle && !matches!(i.abs_diff(j), 1..=4 | 8 | 16 | 32 | 60))
                || !b.platny
                || b.usek != a.usek
                || b.rozmer != a.rozmer
                || vynech.contains(&j)
            {
                continue;
            }
            let m = krat(&b.do_fotky, &scena);
            let mut maska = [0_u64; 4];
            for (t, &vzorek) in vzorky.iter().enumerate() {
                let bod = zobraz(&m, vzorek);
                let [x, y] = zkresli(bod, z.k);
                if x.abs() <= b.mez[0] + TOLERANCE
                    && y.abs() <= b.mez[1] + TOLERANCE
                    && 1. + 3. * z.k * (bod[0] * bod[0] + bod[1] * bod[1]) > 0.
                {
                    maska[t / 64] |= 1 << (t % 64);
                }
            }
            let d = i.abs_diff(j) as f32;
            let zaloha = a.ev.zip(b.ev).is_some_and(|(x, y)| (x - y).abs() > 0.7);
            nabidky.push((
                j,
                m,
                maska,
                zaloha,
                1. / (1. + 0.01 * d + 0.05 * (d - 8.).max(0.)),
            ));
        }
        let mut ven = Vec::new();
        let mut zbyva = [u64::MAX; 4];
        let mut celkem = 0;
        while ven.len() < max && celkem < n {
            let prinos = |maska: &[u64; 4]| {
                maska
                    .iter()
                    .zip(zbyva)
                    .map(|(a, b)| (a & b).count_ones() as usize)
                    .sum::<usize>()
            };
            let maximum = nabidky.iter().map(|n| prinos(&n.2)).max().unwrap_or(0);
            let mut nej = (false, 0.);
            let mut volba = None;
            for &(j, m, maska, zaloha, vaha) in &nabidky {
                let nove = prinos(&maska);
                let skore = (!zaloha, nove as f32 * vaha);
                if nove > 0 && 4 * nove >= maximum && skore > nej {
                    nej = skore;
                    volba = Some((j, m, maska, nove));
                }
            }
            let Some((j, m, maska, nove)) = volba else {
                break;
            };
            ven.push((j, m));
            celkem += nove;
            for (a, b) in zbyva.iter_mut().zip(maska) {
                *a &= !b;
            }
        }
        (ven, celkem as f32 / n as f32)
    }
}

/// Nezávislá kontrola hotového vyrovnání podle pohybu sousedních snímků.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Kontrola {
    pub klidny: bool,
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
pub fn vyhlad(y: &[f64], perioda: f64, vahy: &[f64]) -> Vec<f64> {
    let n = y.len();
    if n < 3 {
        return y.to_vec();
    }
    let l = (2. * (std::f64::consts::PI / perioda.max(3.)).sin()).powi(-4);
    // Pětipásmová soustava (W + λDᵀD)x = Wy, rozklad LDLᵀ.
    let mut a: Vec<_> = vahy.iter().map(|&w| [w, 0., 0.]).collect();
    for i in 0..n - 2 {
        for (j, u) in [1., -2., 1.].into_iter().enumerate() {
            for (k, v) in [1., -2., 1.].into_iter().enumerate().skip(j) {
                a[i + j][k - j] += l * u * v;
            }
        }
    }
    let mut x: Vec<_> = y.iter().zip(vahy).map(|(y, w)| y * w).collect();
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

/// Nejhladší dráha, která nikde nepřekročí povolenou odchylku. `pomer` říká,
/// kolikrát je odchylka snímku od naměřené pózy větší, než smí být.
///
/// Řeší se střídavě: vyhlazení celé dráhy a návrat snímků do mezí (ADMM). Mez tak
/// ohne široké okolí plynule, místo aby dráhu přitáhla zpět k roztřesenému letu.
fn nejhladsi(
    dano: &[Vec<f64>; 4],
    perioda: f64,
    mut pomer: impl FnMut(usize, [f64; 4]) -> f64,
) -> [Vec<f64>; 4] {
    let n = dano[0].len();
    let mut draha: [Vec<f64>; 4] = std::array::from_fn(|c| vyhlad(&dano[c], perioda, &vec![1.; n]));
    // Vazba na meze odpovídá vyhlazení kratšímu než `perioda`.
    const HLEDANI: usize = 30;
    let mut vazba = (perioda / 60.).powi(4).max(1.);
    let mut dluh = [(); 4].map(|_| vec![0.; n]);
    for kolo in 0..=60 {
        let mut nejvic = 0_f64;
        let mut cil = [(); 4].map(|_| vec![0.; n]);
        for j in 0..n {
            let bod: [f64; 4] = std::array::from_fn(|c| draha[c][j] + dluh[c][j]);
            let t = 1. / pomer(j, bod).max(1.);
            nejvic = nejvic.max(pomer(j, std::array::from_fn(|c| draha[c][j])));
            for c in 0..4 {
                let v = dano[c][j] + t * (bod[c] - dano[c][j]);
                dluh[c][j] = bod[c] - v;
                cil[c][j] = (dano[c][j] + vazba * (v - dluh[c][j])) / (1. + vazba);
            }
        }
        // Dráha uprostřed hledání může být v mezích, a přesto ne nejhladší.
        if (nejvic <= 1.02 && (kolo == 0 || kolo > HLEDANI)) || kolo == 60 {
            break;
        }
        draha = std::array::from_fn(|c| vyhlad(&cil[c], perioda, &vec![1. + vazba; n]));
        // Nejdřív hledáme nejhladší dráhu, ke konci ji dotlačíme do mezí.
        if kolo >= HLEDANI {
            vazba *= 1.3;
            dluh.iter_mut().flatten().for_each(|d| *d /= 1.3);
        }
    }
    draha
}

#[test]
fn mereni_se_sdili_jen_mimo_vitr() {
    use ProfilZaberu::*;
    let m = MereniPohybu::default();
    let mut s = Stabilizace {
        mereni: Some(m.clone()),
        ..Default::default()
    };
    for profil in [Stativ, Kolejnice, Dron] {
        s.nastav_profil(profil);
        assert_eq!(s.mereni.as_ref(), Some(&m));
    }
    s.nastav_profil(StativVitr);
    assert!(s.mereni.is_none());
    s.mereni = Some(m.clone());
    s.nastav_profil(StativVitr);
    assert_eq!(s.mereni.as_ref(), Some(&m));
    s.nastav_profil(Stativ);
    assert!(s.mereni.is_none());
}

impl Stabilizace {
    pub fn profil_zaberu(&self) -> ProfilZaberu {
        self.profil.unwrap_or(match (self.dokresleni, self.rezim) {
            (true, _) => ProfilZaberu::Dron,
            (_, RezimStabilizace::Zamknout) => ProfilZaberu::Stativ,
            (_, RezimStabilizace::Plynule) => ProfilZaberu::Kolejnice,
        })
    }

    pub fn nastav_profil(&mut self, profil: ProfilZaberu) {
        if (self.profil == Some(ProfilZaberu::StativVitr)) != (profil == ProfilZaberu::StativVitr) {
            self.mereni = None;
        }
        self.profil = Some(profil);
        self.rezim = match profil {
            ProfilZaberu::Stativ | ProfilZaberu::StativVitr => RezimStabilizace::Zamknout,
            ProfilZaberu::Kolejnice => RezimStabilizace::Plynule,
            ProfilZaberu::Dron => self.rezim,
        };
        self.dokresleni = profil == ProfilZaberu::Dron;
        self.zkresleni_auto = self.dokresleni;
    }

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
        self.cil_s_mezi(pozy, pouzit, strihy, |_, _| 1.)
    }

    fn cil_s_mezi(
        &self,
        pozy: &[Poza],
        pouzit: &[bool],
        strihy: impl Iterator<Item = usize>,
        mut pomer: impl FnMut(usize, [f64; 4]) -> f64,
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
            let hotove = match self.rezim {
                RezimStabilizace::Plynule => {
                    nejhladsi(&slozky, self.plynulost.into(), |j, c| pomer(indexy[j], c))
                }
                // Střed rozsahu potřebuje nejmenší přiblížení.
                RezimStabilizace::Zamknout => std::array::from_fn(|c| {
                    let s = &slozky[c];
                    let (a, b) = s
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
                    vec![(a + b) / 2.; s.len()]
                }),
            };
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
                let mez = [w / (2. * r), h / (2. * r)];
                let okraj = (index, [(w / 2. - 1.5) / r, (h / 2. - 1.5) / r], mez);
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
        let zpet: Vec<_> = m.pozy.iter().map(|q| inverze(&q.matice(p))).collect();

        let mut zdroje = Vec::new();
        if s.dokresleni {
            let mut zacatky = vec![false; snimky.len()];
            for &i in strihy.iter().chain(&m.strihy).chain(&m.priblizne) {
                if let Some(v) = zacatky.get_mut(i) {
                    *v = true;
                }
            }
            let mut usek = 0;
            for (i, &(index, _, mez)) in okraje.iter().enumerate() {
                if zacatky[i] {
                    usek = i;
                }
                let rohy = obvody[index].0;
                zdroje.push(Podklad {
                    ev: None,
                    rozmer: snimky[i].0,
                    rohy,
                    mez,
                    usek,
                    platny: pouzit[i] && !m.pozy[i].odhad,
                    do_fotky: zpet[i],
                });
            }
        }

        let strihy = strihy.iter().chain(&m.strihy).copied();
        let dron = s.dokresleni
            && s.rezim == RezimStabilizace::Plynule
            && s.profil_zaberu() == ProfilZaberu::Dron;
        let mut meze = vec![NEJVIC_OKRAJ; snimky.len()];
        // Většinu odchylky pokryje přiblížení, zbytek sousední snímky.
        let rezerva = 0.5 * (1. - 1. / s.max_priblizeni);
        let cil = if dron && s.sila > 0. {
            s.cil_s_mezi(&m.pozy, &pouzit, strihy, |i, c| {
                let q = m.pozy[i].slozky();
                let t = std::array::from_fn(|j| q[j] + f64::from(s.sila) / 100. * (c[j] - q[j]));
                let matice = krat(&zpet[i], &Poza::ze_slozek(t).matice(p));
                let z = Zobrazeni { matice, k };
                let uhel = matice[1][0].atan2(matice[0][0]).to_degrees().abs();
                let a = &zdroje[i];
                let okraj = presah(&z, a.rohy, a.mez).into_iter().fold(0., f32::max);
                let kryti = if okraj > 0.015 {
                    rychle_pokryti(&zdroje, i, &z)
                } else {
                    1.
                };
                // Bez sousedů maluje jen síť, tam smí okraj méně.
                let mez = KRYTY_OKRAJ.min(MALOVANY_OKRAJ / (1. - kryti).max(1e-3));
                meze[i] = mez;
                (uhel / 6.).max(f64::from(okraj / (0.95 * (mez + rezerva))))
            })
        } else {
            s.cil(&m.pozy, &pouzit, strihy)
        };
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
        let plne = matice(f64::from(s.sila) / 100.);
        let spocitej = |dopln: bool, mut hotove: Vec<Matice>| {
            let vejde_s = |m: &[Matice], zoom: f64, nejvic: f32| {
                let z = 1. / zoom;
                pouzite_okraje.iter().all(|&(i, (index, bez, foto))| {
                    let mez = if dopln {
                        foto.map(|v| {
                            (v * (1. + 2. * meze[i].min(nejvic) as f64) - 2. * foto[0] * REZERVA)
                                .max(v)
                        })
                    } else {
                        bez
                    };
                    let (kraj, stred) = &obvody[index];
                    let rohy = kraj.map(|b| {
                        let b = [0, 1].map(|c| stred[c] + (b[c] - stred[c]) * z);
                        zobraz(&m[i], b)
                    });
                    vejde_obvod(rohy, mez, k)
                })
            };
            let vejde = |m: &[Matice], zoom| vejde_s(m, zoom, f32::MAX);
            let max = f64::from(s.max_priblizeni);
            let mut sila = f64::from(s.sila) / 100.;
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
            if dopln && s.profil_zaberu() == ProfilZaberu::Dron {
                let vic = PREDNOST_PRIBLIZENI.min(max);
                if b < vic && !vejde_s(&hotove, b, MALOVANY_OKRAJ) {
                    let (mut a, mut c) = (b, vic);
                    for _ in 0..12 {
                        let t = (a + c) / 2.;
                        if vejde_s(&hotove, t, MALOVANY_OKRAJ) {
                            c = t
                        } else {
                            a = t
                        }
                    }
                    b = c;
                }
            }
            Some((b, sila, hotove))
        };
        let zobraz_plan = |b: f64, hotove: Vec<Matice>| {
            let z = 1. / b;
            hotove
                .iter()
                .zip(okraje.iter().zip(&pouzit))
                .map(|(m, (&(index, _, _), &pouzit))| {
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
                .collect::<Vec<_>>()
        };
        let bez_okraju = if s.dokresleni {
            spocitej(false, plne.clone()).map(|(b, sila, m)| {
                Box::new(Plan {
                    zobrazeni: zobraz_plan(b, m),
                    okraje: vec![],
                    zdroje: vec![],
                    priblizeni: b as f32,
                    priblizeni_bez_dokresleni: b as f32,
                    sila: (100. * sila) as f32,
                    bez_okraju: None,
                })
            })
        } else {
            None
        };
        let (b, sila, hotove) = spocitej(s.dokresleni, plne)?;
        let zobrazeni = zobraz_plan(b, hotove);
        let chybi = zdroje
            .iter()
            .enumerate()
            .map(|(i, a)| {
                if pouzit[i] {
                    presah(&zobrazeni[i], a.rohy, a.mez)
                } else {
                    [0.; 4]
                }
            })
            .collect();
        Some(Plan {
            zobrazeni,
            zdroje,
            okraje: chybi,
            priblizeni_bez_dokresleni: bez_okraju
                .as_ref()
                .map_or(if s.dokresleni { 4. } else { b as f32 }, |p| p.priblizeni),
            bez_okraju,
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
    pub fn chybi_mereni_pohybu(&self) -> bool {
        self.stabilizace.as_ref().is_some_and(|s| s.zapnuto) && !self.pohyb_zmeren()
    }

    /// Střihy sekvence a místa, kde po vynechané části míří kamera jinam. Dráha se
    /// přes ně nevyhlazuje a okraje se přes ně neberou.
    fn strihy_vyrovnani(&self, m: &MereniPohybu) -> Vec<usize> {
        let mut strihy = self.deflicker.strihy.clone();
        let pouzite: Vec<_> = (0..self.snimky.len().min(m.pozy.len()))
            .filter(|&i| !self.snimky[i].vynechan)
            .collect();
        for par in pouzite.windows(2) {
            let [a, b] = [par[0], par[1]];
            if b == a + 1 {
                continue;
            }
            // Přemostění nečitelných snímků změřilo pohyb přímo.
            let premosteno = !m.pozy[a].odhad
                && !m.pozy[b].odhad
                && m.pozy[a + 1..b].iter().all(|p| p.odhad)
                && m.kroky.get(b).is_some_and(Option::is_some);
            let strih = (a + 1..=b).any(|i| m.strihy.contains(&i) || strihy.contains(&i));
            // Nezměřené jsou jen vynechané snímky, o nezměřených krajních rozhodne posun.
            let nezmereno = !premosteno && m.pozy[a + 1..b].iter().any(|p| p.odhad);
            let skok = !self.snimky[b].fotky.is_empty() && {
                let [x, y] = posun_stredu(m, a, b, &self.snimky[b].hlavni().meta);
                x.hypot(y) > SPOLECNE
            };
            if strih || nezmereno || skok {
                strihy.push(b);
            }
        }
        strihy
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
            .enumerate()
            .map(|(i, s)| {
                let rozmer = if s.fotky.is_empty() {
                    [0.; 2]
                } else {
                    let m = &self.snimky[self.predloha(i)].hlavni().meta;
                    [m.sirka as f32, m.vyska as f32]
                };
                (rozmer, !s.vynechan)
            })
            .collect();
        let strihy = self.strihy_vyrovnani(s.mereni.as_ref()?);
        let mut plan = s.plan_snimku(&snimky, &self.geometrie, &strihy)?;
        for (z, snimek) in plan.zdroje.iter_mut().zip(&self.snimky) {
            if snimek.dopocet.is_none() && !snimek.fotky.is_empty() {
                z.ev = snimek.hlavni().meta.ev().filter(|v| v.is_finite());
            }
        }
        Some(plan)
    }
    /// Změří, o kolik se vyrovnáním zmenšily nerovnoměrné posuny mezi snímky.
    pub fn kontrola_stabilizace(&self, plan: &Plan) -> Option<Kontrola> {
        let m = self.stabilizace.as_ref()?.mereni.as_ref()?;
        let n = self.snimky.len();
        if [m.pozy.len(), m.kroky.len(), plan.zobrazeni.len()] != [n; 3] {
            return None;
        }
        let strihy = self.strihy_vyrovnani(m);
        // Trojice po sobě jdoucích snímků a pohyb prostředního do obou sousedů.
        let mut rada: Vec<(usize, Option<Matice>)> = Vec::new();
        let mut krok = None;
        let mut po_strihu = false;
        for i in 0..n {
            if m.strihy.contains(&i) || strihy.contains(&i) {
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
        let (pred, po) = (rms(|b| b.1), rms(|b| b.2));
        // Zlepšení pod desetinu bodu není vidět a za přepočet obrazu nestojí.
        let klidny = pred < 0.3 && po > pred - 0.1 && {
            let pozy: Vec<_> = m
                .pozy
                .iter()
                .zip(&self.snimky)
                .filter(|(_, s)| !s.vynechan)
                .collect();
            let stred = Poza::ze_slozek(std::array::from_fn(|c| {
                let mut v: Vec<_> = pozy.iter().map(|(q, _)| q.slozky()[c]).collect();
                v.sort_unstable_by(f64::total_cmp);
                (v[v.len() / 2] + v[(v.len() - 1) / 2]) * 0.5
            }));
            let zpet = inverze(&stred.matice(m.perspektiva));
            pozy.iter().all(|(q, s)| {
                let f = &s.hlavni().meta;
                let h = f64::from(f.vyska) / f64::from(f.sirka);
                let r = 1f64.hypot(h);
                let posun = krat(&zpet, &q.matice(m.perspektiva));
                [[1., h], [-1., h], [1., -h], [-1., -h], [0., 0.]]
                    .iter()
                    .all(|&[x, y]| {
                        let [a, b] = zobraz(&posun, [x / r, y / r]);
                        (a * r - x).hypot(b * r - y) * 512. < 1.5
                    })
            })
        };
        Some(Kontrola {
            pred,
            po,
            klidny,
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
        // Za letu má přednost co nejklidnější dráha, kratší vyhlazení je jen záloha.
        let moznosti = if leti {
            let mut m = vec![200., 80., 40., 20., 10.];
            if puvodni.plynulost != Stabilizace::default().plynulost {
                m.retain(|&x| x != puvodni.plynulost);
                m.insert(0, puvodni.plynulost);
            }
            m
        } else {
            vec![puvodni.plynulost]
        };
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
            // Kratší vyhlazení vrací pomalé houpání, musí proto cukání zmenšit výrazně.
            if nej.as_ref().is_none_or(|(_, n)| {
                (n.zhorsuje() && !k.zhorsuje())
                    || (n.zhorsuje() == k.zhorsuje() && 1.3 * k.po + 0.1 < n.po)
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
        s.zapnuto = !k.klidny && !k.zhorsuje();
        self.stabilizace = Some(s);
        Some(k)
    }
    /// Kolejnice nebo hlava s motorem: kamera jede rovně a stejně rychle. Je to záměr,
    /// i když by se krátká jízda dala zamknout na místě.
    fn rovnomerna_jizda(&self) -> bool {
        let Some(m) = self.stabilizace.as_ref().and_then(|s| s.mereni.as_ref()) else {
            return false;
        };
        let mut meze = vec![0, m.pozy.len()];
        meze.extend(m.strihy.iter().copied().filter(|&i| i < m.pozy.len()));
        meze.sort_unstable();
        meze.windows(2).any(|z| {
            let pozy = &m.pozy[z[0]..z[1]];
            let n = pozy.len() as f64;
            if n < 12. {
                return false;
            }
            // Přímka nejmenších čtverců pro obě osy.
            let stred = (n - 1.) / 2.;
            let suma = n * (n * n - 1.) / 12.;
            let (mut draha, mut odchylka) = (0., 0.);
            for osa in [|p: &Poza| p.x, |p: &Poza| p.y] {
                let prumer = pozy.iter().map(osa).sum::<f64>() / n;
                let body = || {
                    (0..)
                        .map(|i| f64::from(i) - stred)
                        .zip(pozy.iter().map(osa))
                };
                let smer = body().map(|(t, v)| t * v).sum::<f64>() / suma;
                draha += (smer * (n - 1.)).powi(2);
                odchylka += body()
                    .map(|(t, v)| (v - prumer - smer * t).powi(2))
                    .sum::<f64>()
                    / n;
            }
            // Dráha aspoň asi 4 body při šířce 1024.
            draha.sqrt() > 0.006 && odchylka.sqrt() < 0.08 * draha.sqrt()
        })
    }
    /// Pozná letící dron: záběr nejde zamknout na místě, nebo by ho to stálo
    /// znatelně víc z obrazu než vyhlazení dráhy.
    pub fn dron_leti(&self) -> bool {
        let plan = |rezim| {
            let mut p = self.clone();
            let s = p.stabilizace.as_mut()?;
            s.rezim = rezim;
            s.dokresleni = false;
            p.plan_stabilizace()
        };
        if self.rovnomerna_jizda() {
            return true;
        }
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
            dokresleni: false,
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
    fn stare_nastaveni_bez_dokresleni() {
        let s: Stabilizace = serde_json::from_str(r#"{"zapnuto":true}"#).unwrap();
        assert!(!s.dokresleni);
        assert!(Stabilizace::default().dokresleni);
    }

    #[test]
    fn viditelne_okraje() {
        let mut semeno = 123_u32;
        let mut nahoda = || {
            semeno = semeno.wrapping_mul(1664525).wrapping_add(1013904223);
            f64::from(semeno) / f64::from(u32::MAX) - 0.5
        };
        let mut s = stab(
            (0..40)
                .map(|_| {
                    Poza::ze_slozek([
                        0.06 * nahoda(),
                        0.05 * nahoda(),
                        0.08 * nahoda(),
                        0.02 * nahoda(),
                    ])
                })
                .collect(),
            0.6,
        );
        let r = [4000., 3000.];
        for g in [
            Geometrie::default(),
            Geometrie {
                orez: [0., 0.06, 0.95, 1.],
                narovnani: 2.,
                ctvrtky: 1,
            },
        ] {
            for k in [0., -9., 9.] {
                s.zkresleni = k;
                s.dokresleni = false;
                let bez = s.plan(r, &g, &[]).unwrap();
                assert!(bez.okraje.is_empty());
                s.dokresleni = true;
                let p = s.plan(r, &g, &[]).unwrap();
                assert_eq!(bez.priblizeni, p.priblizeni_bez_dokresleni);
                assert!(f64::from(p.priblizeni) <= PREDNOST_PRIBLIZENI + 1e-6 && p.sila == 100.);
                assert!(p.okraje.iter().any(|o| *o != [0.; 4]));
                for (z, okraj) in p.zobrazeni.iter().zip(p.okraje) {
                    let mut vzor = [0_f32; 4];
                    for j in 0..=1024 {
                        let t = j as f32 / 1024.;
                        for b in [[t, 0.], [t, 1.], [0., t], [1., t]] {
                            let [x, y] = z.na_podil(r, crate::na_zdroj(&g, r, b));
                            for (a, d) in vzor.iter_mut().zip([-x, -y, x - 1., y - 1.]) {
                                *a = a.max(d);
                            }
                        }
                    }
                    for (i, d) in vzor.into_iter().enumerate() {
                        let v = if d > 0. {
                            d + 2. / 1024. * r[0] / r[i % 2]
                        } else {
                            0.
                        };
                        assert!((okraj[i] - v).abs() < 0.00001, "{okraj:?} vs {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn drobny_posun_bez_priblizeni() {
        let mut s = stab(vec![Poza::default(), Poza::default()], 0.);
        s.dokresleni = true;
        s.max_priblizeni = 1.;
        let g = Geometrie::default();
        let r = [4000., 3000.];
        assert_eq!(s.plan(r, &g, &[]).unwrap().okraje, [[0.; 4]; 2]);
        s.mereni.as_mut().unwrap().pozy[0].x = 0.0001;
        let p = s.plan(r, &g, &[]).unwrap();
        assert_eq!(p.sila, 100.);
        assert!(p.okraje[0][0] > 0.);
        assert_eq!(p.pokryti(0), 1.);
    }

    #[test]
    fn mez_dokresleni_a_let() {
        let mut s = stab(
            [-0.22, 0.22]
                .map(|x| Poza::ze_slozek([x, 0., 0., 0.]))
                .to_vec(),
            0.,
        );
        s.dokresleni = true;
        let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        assert!(p.priblizeni > 1. && p.sila == 100.);
        assert!(p.okraje[0][2] > 0.);
        assert!(p.okraje.iter().flatten().all(|&x| x <= NEJVIC_OKRAJ));
        assert!(projekt(s, &[[4000, 3000]; 2]).dron_leti());
    }

    #[test]
    fn doplnujici_se_sousede() {
        let vlevo = Poza::ze_slozek([-0.08, 0., 0., 0.08]);
        let vpravo = Poza::ze_slozek([0.08, 0., 0., 0.08]);
        let mut s = stab(vec![vlevo, vlevo, Poza::default(), vpravo], 0.);
        s.dokresleni = true;
        let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        assert_eq!(p.pokryti(2), 1.);
        assert_eq!(p.sousede(2, 1).len(), 1);
        let mut indexy: Vec<_> = p.sousede(2, 3).into_iter().map(|(i, _)| i).collect();
        indexy.sort_unstable();
        assert_eq!(indexy, [1, 3]);
    }

    #[test]
    fn stridave_expozice() {
        let a = Poza::ze_slozek([0.07, 0., 0.025, 0.]);
        let b = Poza::ze_slozek([-0.07, 0., -0.01, 0.]);
        let mut s = stab(vec![b, a, b, b, b, b, b], 0.5);
        s.dokresleni = true;
        let mut p = projekt(s, &[[4000, 3000]; 7]);
        for (i, snimek) in p.snimky.iter_mut().enumerate() {
            let m = &mut snimek.fotky[0].meta;
            m.iso = Some(100.);
            m.zaverka = Some(1. / [125., 2000., 500.][i % 3]);
        }
        let plan = p.plan_stabilizace().unwrap();
        assert_eq!(plan.sousede(1, 1)[0].0, 4);
        assert!(plan.vyber(1, 1, &[4]).1 > 0.8);
        p.snimky[2].fotky[0].meta.iso = None;
        assert_eq!(p.plan_stabilizace().unwrap().sousede(1, 1)[0].0, 2);
    }

    #[test]
    fn sousede_a_strihy() {
        let a = Poza::ze_slozek([0.07, 0., 0.025, 0.]);
        let b = Poza::ze_slozek([-0.07, 0., -0.01, 0.]);
        let mut s = stab(vec![b, a, b, b, b, b, b], 0.5);
        s.dokresleni = true;
        let m = s.mereni.as_mut().unwrap();
        m.strihy = vec![1];
        m.pozy[2].odhad = true;
        let mut p = projekt(s, &[[4000, 3000]; 7]);
        p.deflicker.strihy = vec![5];
        p.snimky[3].vynechan = true;
        let plan = p.plan_stabilizace().unwrap();
        let sousede = plan.sousede(1, 3);
        assert_eq!(sousede.len(), 1);
        let (j, m) = sousede[0];
        assert_eq!(j, 4);
        for bod in [[-0.83, 0.1], [0.2, -0.4]] {
            blizko(
                zobraz(&b.matice(0.5), zobraz(&m, bod)),
                zobraz(&a.matice(0.5), bod),
                1e-10,
            );
        }
        assert!(plan.pokryti(1) > 0.8);
        assert!(plan.sousede(2, 3).is_empty());
        assert_eq!(plan.okraje[3], [0.; 4]);
        p.snimky[4].fotky[0].meta.sirka = 2000;
        p.snimky[4].fotky[0].meta.vyska = 1500;
        let plan = p.plan_stabilizace().unwrap();
        assert_eq!(plan.pokryti(1), 0.);
        assert!(plan.sousede(1, 3).is_empty());
    }

    #[test]
    #[ignore]
    fn cas_dokresleni() {
        let mut s = stab(trepani(2000), 0.7);
        s.dokresleni = true;
        s.zkresleni = -10.;
        let p = projekt(s, &[[4000, 3000]; 2000]);
        let zacatek = std::time::Instant::now();
        let plan = p.plan_stabilizace().unwrap();
        eprintln!("Plán {:?}", zacatek.elapsed());
        let zacatek = std::time::Instant::now();
        for i in 900..1100 {
            std::hint::black_box(plan.sousede(i, 3));
        }
        eprintln!("Sousedé {:?}", zacatek.elapsed() / 200);
    }

    #[test]
    fn krajni_vstupy_nedaji_nekonecna_cisla() {
        fn konecny(p: &Plan) -> bool {
            [p.priblizeni, p.sila, p.priblizeni_bez_dokresleni]
                .iter()
                .all(|x| x.is_finite())
                && p.zobrazeni
                    .iter()
                    .all(|z| z.matice.iter().flatten().all(|x| x.is_finite()))
                && p.okraje.iter().flatten().all(|x| x.is_finite())
                && p.bez_okraju.as_deref().is_none_or(konecny)
        }
        let otocky: Vec<_> = (0..3)
            .map(|i| Poza::ze_slozek([f64::from(i), 0., 1.6 * f64::from(i), 0.]))
            .collect();
        let mut odhady = vec![Poza::default(); 3];
        odhady.iter_mut().for_each(|p| p.odhad = true);
        for pozy in [vec![], vec![Poza::default()], otocky, odhady] {
            let n = pozy.len();
            for r in [[4000, 3000], [100, 20000], [4, 4], [0, 0]] {
                for (sila, max, zkresleni) in [
                    (0., 1., -100.),
                    (100., 2., 100.),
                    (f32::NAN, f32::INFINITY, f32::NAN),
                ] {
                    for profil in [ProfilZaberu::Dron, ProfilZaberu::Stativ] {
                        let mut s = stab(pozy.clone(), 2.);
                        s.nastav_profil(profil);
                        (s.sila, s.max_priblizeni, s.zkresleni) = (sila, max, zkresleni);
                        let mut p = projekt(s, &vec![r; n]);
                        if let Some(plan) = p.plan_stabilizace() {
                            assert!(konecny(&plan), "{n} {r:?} {sila} {max} {zkresleni}");
                            let _ = p.kontrola_stabilizace(&plan);
                        }
                        p.nastav_stabilizaci();
                    }
                }
            }
        }
        let mut s = stab(vec![Poza::default(); 3], 0.);
        s.mereni.as_mut().unwrap().pozy[1].x = f64::NAN;
        assert!(projekt(s, &[[4000, 3000]; 3]).plan_stabilizace().is_none());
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
                dopocet: None,
                podezrely: None,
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
    fn vystrizena_otocka_rozdeli_drahu() {
        // Let, otočka o dvě šířky obrazu a zase let.
        let pozy: Vec<_> = (0..60)
            .map(|i| {
                let t = f64::from(i);
                let otocka = 0.4 * (t - 24.).clamp(0., 8.);
                Poza::ze_slozek([0.01 * t + otocka + 0.005 * (t * 2.1).sin(), 0., 0., 0.])
            })
            .collect();
        let mut p = projekt(stab(pozy.clone(), 0.), &[[4000, 3000]; 60]);
        let s = p.stabilizace.as_mut().unwrap();
        s.rezim = RezimStabilizace::Plynule;
        s.dokresleni = true;
        for snimek in &mut p.snimky[25..32] {
            snimek.vynechan = true;
        }
        let plan = p.plan_stabilizace().unwrap();
        let mut se_strihem = p.clone();
        se_strihem.deflicker.strihy = vec![32];
        assert_eq!(plan, se_strihem.plan_stabilizace().unwrap());
        assert!(plan.sousede(32, 60).iter().all(|s| s.0 >= 32));
        assert!(plan.sousede(24, 60).iter().all(|s| s.0 < 25));
        assert!(
            p.kontrola_stabilizace(&plan)
                .is_none_or(|k| k.mista.is_empty())
        );

        // Obyčejné vynechání s malým posunem dráhu nedělí.
        let let_: Vec<_> = (0..60).map(|i| pozy[i.min(24)]).collect();
        let mut q = projekt(stab(let_, 0.), &[[4000, 3000]; 60]);
        q.snimky[10].vynechan = true;
        assert_eq!(q.strihy_vyrovnani(mereni_z(&q)), [0usize; 0]);
        // Nezměřený vynechaný úsek ano, přemostěný jedním krokem ne.
        let m = q.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap();
        m.pozy[10].odhad = true;
        assert_eq!(q.strihy_vyrovnani(mereni_z(&q)), [11]);
        let m = q.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap();
        m.kroky = vec![Some(Poza::default()); 60];
        assert_eq!(q.strihy_vyrovnani(mereni_z(&q)), [0usize; 0]);
    }
    fn mereni_z(p: &Projekt) -> &MereniPohybu {
        p.stabilizace.as_ref().unwrap().mereni.as_ref().unwrap()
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

    #[test]
    fn jizda_po_kolejnici_zustane() {
        for (draha, chveni, bloudi, jede) in [
            (0.07, 0.002, 0., true),
            (0.03, 0., 0., true),
            (0.004, 0., 0., false),
            (0.03, 0.02, 0., false),
            (0.03, 0., 0.02, false),
        ] {
            let pozy = trepani(60).into_iter().enumerate().map(|(i, p)| {
                let t = i as f64 / 59.;
                Poza::ze_slozek([
                    draha * t + chveni / 0.02 * p.x + bloudi * (t * 9.).sin(),
                    chveni / 0.02 * p.y,
                    0.,
                    0.,
                ])
            });
            let p = projekt(stab(pozy.collect(), 0.), &[[6000, 4000]; 60]);
            assert_eq!(p.dron_leti(), jede, "{draha} {chveni} {bloudi}");
        }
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
    fn stativ_a_pomaly_let() {
        for drift in [0., 0.01] {
            // Druhá diference u střídavého posunu má dvojnásobnou amplitudu.
            let rada = |neklid: f64| {
                (0..60)
                    .map(|i| {
                        Poza::ze_slozek([
                            drift * f64::from(i) / 59. + f64::from(i % 2) * neklid / 2400.,
                            0.,
                            0.,
                            0.,
                        ])
                    })
                    .collect::<Vec<_>>()
            };
            let mut p = s_kroky(
                projekt(stab(rada(-0.079), 0.), &[[4000, 3000]; 60]),
                &rada(0.120),
            );
            let k = p.nastav_stabilizaci().unwrap();
            assert!(
                (k.pred - 0.120).abs() < 0.001 && (k.po - 0.199).abs() < 0.003,
                "{k:?}"
            );
            assert_eq!(k.klidny, drift == 0.);
            assert_eq!(p.stabilizace.unwrap().zapnuto, drift != 0.);
        }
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
    fn dron_na_krajich() {
        let mut pozy = vec![Poza::default(); 80];
        for i in [0, 79] {
            pozy[i] = Poza {
                odhad: true,
                ..Poza::ze_slozek([0.18, 0., 0.17, 0.])
            };
        }
        let mut s = stab(pozy, 0.);
        s.nastav_profil(ProfilZaberu::Dron);
        s.rezim = RezimStabilizace::Plynule;
        let plan = |s: &Stabilizace| s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        let p = plan(&s);
        assert_eq!(p.sila, 100.);
        for i in [0, 79] {
            // Kde chybějí i sousedé, zbude pro síť jen úzký proužek.
            let chybi = p.okraje[i].iter().copied().fold(0., f32::max) * (1. - p.pokryti(i));
            assert!(chybi <= 0.015, "{chybi}");
            let m = p.zobrazeni[i].matice;
            assert!(m[1][0].atan2(m[0][0]).to_degrees().abs() <= 6.1);
        }
        s.sila = 0.;
        assert!(plan(&s).zobrazeni.iter().all(|z| z.matice == JEDNOTKOVA));
    }

    #[test]
    fn dron_v_obratu() {
        let pozy: Vec<_> = (0..101)
            .map(|i| Poza::ze_slozek([0.04 * (i as f64 - 50.).abs(), 0., 0., 0.]))
            .collect();
        let mut s = stab(pozy.clone(), 0.);
        s.dokresleni = true;
        s.rezim = RezimStabilizace::Plynule;
        s.plynulost = 100.;
        let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        let cesta: Vec<_> = pozy
            .iter()
            .zip(p.zobrazeni)
            .map(|(q, z)| q.x + z.matice[0][2])
            .collect();
        assert_eq!(p.sila, 100.);
        // Zlom 0,08 se rozloží do širokého okolí.
        let zlom = cesta
            .windows(3)
            .map(|x| (x[0] - 2. * x[1] + x[2]).abs())
            .fold(0., f64::max);
        assert!(zlom < 0.012, "{zlom}");
    }

    #[test]
    fn dron_nehoupe_obrazem() {
        // Let s pomalým houpáním, chvěním a jedním uhnutím z dráhy.
        let pozy: Vec<_> = (0..240)
            .map(|i| {
                let t = f64::from(i);
                Poza::ze_slozek([
                    0.012 * t + 0.03 * (t * 0.15).sin() + 0.002 * (t * 2.9).sin(),
                    0.02 * (t * 0.11).cos() + 0.12 * (-((t - 120.) / 9.).powi(2)).exp(),
                    0.02 * (t * 0.13).sin(),
                    0.,
                ])
            })
            .collect();
        let mut s = stab(pozy.clone(), 0.);
        s.nastav_profil(ProfilZaberu::Dron);
        s.rezim = RezimStabilizace::Plynule;
        s.plynulost = 200.;
        let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        assert_eq!(p.sila, 100.);
        let stred = |i: usize, m: &Matice| zobraz(&krat(&pozy[i].matice(0.), m), [0.; 2]);
        for d in [1, 4, 8, 16] {
            let houpani = |poloha: &dyn Fn(usize) -> [f64; 2]| {
                let n = (d..240 - d)
                    .map(|i| {
                        let [a, b, c] = [i - d, i, i + d].map(poloha);
                        (a[0] - 2. * b[0] + c[0]).powi(2) + (a[1] - 2. * b[1] + c[1]).powi(2)
                    })
                    .sum::<f64>();
                (n / (240 - 2 * d) as f64).sqrt()
            };
            let pred = houpani(&|i| stred(i, &JEDNOTKOVA));
            let po = houpani(&|i| stred(i, &p.zobrazeni[i].matice));
            assert!(po < 0.45 * pred, "{d}: {pred} → {po}");
        }
    }

    #[test]
    fn nejhladsi_draha_dodrzi_meze() {
        let n = 200;
        let dano: [Vec<f64>; 4] = std::array::from_fn(|c| {
            (0..n)
                .map(|i| {
                    if c == 0 {
                        ((i as f64 - 96.) / 8.).clamp(0., 1.)
                    } else {
                        0.
                    }
                })
                .collect()
        });
        let mez = 0.2;
        let d = nejhladsi(&dano, 200., |i, v| (v[0] - dano[0][i]).abs() / mez);
        for i in 0..n {
            assert!(
                (d[0][i] - dano[0][i]).abs() <= 1.03 * mez,
                "{i}: {}",
                d[0][i]
            );
        }
        // Prudké uhnutí se rozloží do okolí a dráha se cestou nevrací.
        assert!(d[0].windows(2).all(|x| x[1] > x[0] - 0.02));
        let volna = nejhladsi(&dano, 200., |_, _| 0.);
        assert_eq!(volna[0], vyhlad(&dano[0], 200., &vec![1.; n]));
    }

    #[test]
    fn ostatni_profily_drzi_cil() {
        let mut pozy = vec![Poza::default(); 60];
        pozy[0].x = 0.15;
        for profil in [
            ProfilZaberu::Stativ,
            ProfilZaberu::StativVitr,
            ProfilZaberu::Kolejnice,
            ProfilZaberu::Dron,
        ] {
            let mut s = stab(pozy.clone(), 0.);
            let m = s.mereni.take();
            s.nastav_profil(profil);
            s.mereni = m;
            let cil = s.cil(&pozy, &[true; 60], std::iter::empty());
            let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
            assert_eq!(p.sila, 100.);
            for (i, z) in p.zobrazeni.iter().enumerate() {
                assert!((z.matice[0][2] + pozy[i].x - cil[i][0]).abs() < 1e-8);
            }
        }
    }

    #[test]
    #[ignore]
    fn cas_planu_dronu() {
        for k in [0., -10.] {
            let mut s = stab(trepani(1000), 0.7);
            s.dokresleni = true;
            s.rezim = RezimStabilizace::Plynule;
            s.zkresleni = k;
            let od = std::time::Instant::now();
            let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
            eprintln!("Dron {k}: {:?}, síla {}", od.elapsed(), p.sila);
        }
        let pozy = (0..3000)
            .map(|i| {
                let t = f64::from(i);
                Poza::ze_slozek([0.3 * (t * 0.05).sin(), 0.3 * (t * 0.031).cos(), 0., 0.])
            })
            .collect();
        let mut s = stab(pozy, 0.);
        s.nastav_profil(ProfilZaberu::Dron);
        s.rezim = RezimStabilizace::Plynule;
        s.plynulost = 200.;
        let od = std::time::Instant::now();
        let p = s.plan([4000., 3000.], &Geometrie::default(), &[]).unwrap();
        eprintln!("Dron v oblouku 3000: {:?}, síla {}", od.elapsed(), p.sila);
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
