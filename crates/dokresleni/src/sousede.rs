use crate::{Doplneny, Okraj, Zdroj};
use half::f16;
use jadro::{
    Obraz, Vysledek,
    stabilizace::{narovnej, zkresli, zobraz},
};
use rayon::prelude::*;
use std::array::from_fn;

type Barva = [f32; 3];
type Bod = [f32; 2];

fn mezi<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    from_fn(|i| a[i] + t * (b[i] - a[i]))
}
fn cti(o: &Obraz, x: u32, y: u32) -> Barva {
    o.rgb(x, y).map(|a| if a.is_finite() { a } else { 0. })
}
fn vzorek(o: &Obraz, [x, y]: Bod) -> Option<Barva> {
    if !(x >= -0.001 && x <= o.sirka as f32 - 0.999 && y >= -0.001 && y <= o.vyska as f32 - 0.999) {
        return None;
    }
    let (u, v) = (x as u32, y as u32);
    let (a, b) = ((u + 1).min(o.sirka - 1), (v + 1).min(o.vyska - 1));
    let t = (x - u as f32).max(0.);
    let z = (y - v as f32).max(0.);
    let radek = |j| {
        let c = o.rgb(u, j);
        if t == 0. { c } else { mezi(c, o.rgb(a, j), t) }
    };
    let c = radek(v);
    let rgb = if z == 0. { c } else { mezi(c, radek(b), z) };
    rgb.into_iter().all(f32::is_finite).then_some(rgb)
}
fn jas([r, g, b]: Barva) -> f32 {
    0.2627 * r + 0.678 * g + 0.0593 * b
}

#[derive(Clone, Copy)]
struct Mrizka {
    stred: [f64; 2],
    r: f64,
}
impl Mrizka {
    fn nova(o: &Obraz) -> Self {
        let (w, h) = (o.sirka as f64, o.vyska as f64);
        Self {
            stred: [(w - 1.) / 2., (h - 1.) / 2.],
            r: w.hypot(h) / 2.,
        }
    }
    fn bod(self, x: i32, y: i32, k: f64) -> [f64; 2] {
        let p = [
            (x as f64 - self.stred[0]) / self.r,
            (y as f64 - self.stred[1]) / self.r,
        ];
        if k == 0. { p } else { narovnej(p, k) }
    }
}
// Kladné hodnoty f16 mají stejné pořadí jako jejich bity. Hledáme
// nahromadění na horním konci histogramu, ne jednotlivý horký pixel.
fn bila(o: &Obraz) -> Barva {
    let krok = (o.data.len() / 65536) | 1;
    let mut hist = vec![[0u32; 3]; 0x7c00];
    for p in o.data.iter().step_by(krok) {
        for c in 0..3 {
            if let Some(h) = hist.get_mut(p[c].to_bits() as usize) {
                h[c] += 1;
            }
        }
    }
    let n = o.data.len().div_ceil(krok) as u32;
    let mut mez = [f32::INFINITY; 3];
    let mut ploche = 0;
    for c in 0..3 {
        let mut nad = 0;
        for (i, h) in hist.iter().enumerate().rev() {
            if h[c] >= (n / 2000).max(8) {
                let v = f16::from_bits(i as u16).to_f32();
                if h[c] + 2 >= n {
                    ploche += 1;
                }
                if v > 0. && (h[c] + 2 < n || v >= 0.98) {
                    mez[c] = 0.98 * v;
                }
                break;
            }
            nad += h[c];
            if nad > (n / 10000).max(2) {
                break;
            }
        }
    }
    // Dvě ploché barvy lišící se jen jedním kanálem nedokládají saturaci.
    if let Some(c) = mez.iter().position(|v| v.is_finite())
        && ploche == 2
        && mez.iter().filter(|v| v.is_finite()).count() == 1
        && hist.iter().filter(|h| h[c] > 0).take(3).count() < 3
    {
        mez[c] = f32::INFINITY;
    }
    mez
}
fn prepal(a: Barva, mez: Barva) -> bool {
    (0..3).any(|c| a[c] >= mez[c])
}

struct Soused<'a> {
    bila: Barva,
    cilova: Barva,
    z: &'a Zdroj<'a>,
    m: Mrizka,
    k: f64,
}
impl Soused<'_> {
    fn bod(&self, p: [f64; 2]) -> Bod {
        let q = zkresli(zobraz(&self.z.matice, p), self.k);
        from_fn(|i| (q[i] * self.m.r + self.m.stred[i]) as f32)
    }
}

#[derive(Clone, Copy)]
struct Strana {
    osa: usize,
    delka: i32,
    hloubka: i32,
    sirka: i32,
    kroku: usize,
}
impl Strana {
    fn xy(self, u: i32, d: i32) -> [i32; 2] {
        let v = if self.osa < 2 {
            -d
        } else {
            self.hloubka - 1 + d
        };
        if self.osa.is_multiple_of(2) {
            [v, u]
        } else {
            [u, v]
        }
    }
    fn hranice(self, j: usize) -> i32 {
        (j as i32 * self.delka + self.kroku as i32 / 2) / self.kroku as i32
    }
    fn poloha(self, u: i32) -> f32 {
        (u as f32 + 0.5) * self.kroku as f32 / self.delka as f32
    }
}
fn median(a: &mut [f32], jinak: f32) -> f32 {
    if a.is_empty() {
        jinak
    } else {
        *a.select_nth_unstable_by(a.len() / 2, f32::total_cmp).1
    }
}
fn posun(p: Bod, d: Bod) -> Bod {
    [p[0] + d[0], p[1] + d[1]]
}

#[derive(Clone, Copy)]
struct Shoda {
    d: Bod,
    zisk: Barva,
    chyba: f32,
    pokryti: f32,
    rozsah: [f32; 2],
}
fn zmer(cil: &Obraz, m: Mrizka, s: &Soused, str: Strana, i: usize) -> Shoda {
    let krok = str.delka as f32 / str.kroku as f32;
    let stred = (i as f32 + 0.5) * krok;
    let mut body = Vec::new();
    for j in 0..24 {
        let u = (stred + (j as f32 - 11.5) * krok / 19.).floor() as i32;
        if !(0..str.delka).contains(&u) {
            continue;
        }
        for h in [0, 1, 3, 5, 8, 12, 17, 23] {
            if h >= str.hloubka {
                break;
            }
            let [x, y] = str.xy(u, -h);
            let a = cti(cil, x as u32, y as u32);
            body.push((s.bod(m.bod(x, y, s.k)), a, jas(a)));
        }
    }
    // Odchylka od mediánu poměru jasů potlačí změnu expozice i pohyb ve scéně.
    let mut pomery = Vec::with_capacity(body.len());
    let mut chyba = |d: Bod| {
        pomery.clear();
        for &(p, _, a) in &body {
            if let Some(b) = vzorek(s.z.obraz, posun(p, d)).map(jas)
                && a > 0.001
                && b > 0.001
            {
                pomery.push((a - b) / (a + b));
            }
        }
        if pomery.len() < 8 {
            return 1.;
        }
        let z = median(&mut pomery, 0.);
        pomery.iter().map(|a| (a - z).abs().min(0.08)).sum::<f32>() / pomery.len() as f32
    };
    let mut d = [0.; 2];
    let mut e = chyba(d);
    for (krok, r) in [(2., 3), (1., 2), (0.5, 1), (0.25, 1), (0.125, 1)] {
        if e < 0.00015 {
            break;
        }
        // U jemné textury může dvoubodový krok minout i sousední minimum.
        let (p, r) = if krok == 1. && e > 0.035 {
            ([0.; 2], 3)
        } else {
            (d, r)
        };
        for y in -r..=r {
            for x in -r..=r {
                if x == 0 && y == 0 {
                    continue;
                }
                let q = posun(p, [x as f32 * krok, y as f32 * krok]);
                let c = chyba(q) + 0.000025 * (q[0].abs() + q[1].abs());
                if c < e {
                    e = c;
                    d = q
                }
            }
        }
    }
    let mut zisky: [Vec<f32>; 3] = from_fn(|_| Vec::new());
    let mut min = f32::INFINITY;
    let mut max = 0f32;
    let mut soucet = [0.; 3];
    let mut vzor = 0.;
    let mut pocet = 0;
    for (p, a, l) in body {
        min = min.min(l);
        max = max.max(l);
        if let Some(b) = vzorek(s.z.obraz, posun(p, d)) {
            if prepal(b, s.bila) && !prepal(a, s.cilova) {
                continue;
            }
            for c in 0..3 {
                soucet[c] += b[c];
            }
            vzor += l;
            pocet += 1;
            if prepal(a, s.cilova) || prepal(b, s.bila) {
                continue;
            }
            for j in 0..3 {
                if a[j] > 0.004 && b[j] > 0.004 {
                    zisky[j].push(a[j] / b[j]);
                }
            }
        }
    }
    let dost = zisky.iter().all(|v| v.len() >= 12);
    let mut rozptyl = 0.;
    let zisk = zisky.map(|mut a| {
        let z = median(&mut a, 0.);
        for v in &mut a {
            *v = (*v / z - 1.).abs()
        }
        rozptyl += median(&mut a, 0.) / 3.;
        z
    });
    // I při dobrém mediánu může větší část švu po korekci ujet.
    let po = jas(from_fn(|c| soucet[c] * zisk[c]));
    let mut chyba = 18. * e + 3. * rozptyl;
    if !dost || chyba > 1.8 || (po - vzor).abs() > 0.25 * vzor + pocet as f32 * 0.0005 {
        chyba = f32::INFINITY;
    }
    let mut n = 0;
    for j in 0..8 {
        for h in 1..=4 {
            let [x, y] = str.xy(
                (stred + (j as f32 - 3.5) * krok / 8.) as i32,
                (str.sirka * h + 3) / 4,
            );
            if vzorek(s.z.obraz, posun(s.bod(m.bod(x, y, s.k)), d)).is_some() {
                n += 1;
            }
        }
    }
    Shoda {
        d,
        zisk,
        chyba,
        pokryti: n as f32 / 32.,
        rozsah: [min * 0.65 - 0.003, max * 1.35 + 0.003],
    }
}

impl Shoda {
    fn tmavy(self) -> bool {
        jas(self.zisk) > 4.01
    }
}

struct Usek {
    shody: Vec<Shoda>,
    poradi: Vec<usize>,
}
fn priprav(
    cil: &Obraz,
    m: Mrizka,
    zdroje: &[Soused],
    str: Strana,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Usek>> {
    let rada: Vec<Vec<_>> = (0..str.kroku)
        .into_par_iter()
        .map(|i| {
            zdroje
                .iter()
                .map(|s| {
                    over()?;
                    Ok(zmer(cil, m, s, str, i))
                })
                .collect::<Vysledek<_>>()
        })
        .collect::<Vysledek<_>>()?;
    Ok(rada
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut shody = r.clone();
            for (j, a) in shody.iter_mut().enumerate() {
                for soused in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                    if let Some(b) = rada.get(soused).map(|v| v[j])
                        && b.chyba < 0.6
                    {
                        let rozdil = (a.d[0] - b.d[0]).abs() + (a.d[1] - b.d[1]).abs();
                        if rozdil < 1.5 {
                            a.d = mezi(a.d, b.d, 0.2);
                        }
                        // Při skoku přes čtvrtinu vyřadíme méně spolehlivý odhad.
                        if (a.chyba > b.chyba
                            || (a.chyba == b.chyba
                                && jas(a.zisk).ln().abs() > jas(b.zisk).ln().abs()))
                            && (0..3).any(|c| (a.zisk[c] / b.zisk[c]).ln().abs() > 0.23)
                        {
                            a.chyba = f32::INFINITY;
                        }
                        if (0..3).all(|c| (a.zisk[c] / b.zisk[c] - 1.).abs() < 0.08) {
                            a.zisk = mezi(a.zisk, b.zisk, 0.2);
                        }
                    }
                }
            }
            let mut poradi: Vec<_> = (0..r.len())
                .filter(|&j| shody[j].chyba.is_finite())
                .collect();
            poradi.sort_by(|&a, &b| {
                let cena =
                    |j: usize| shody[j].chyba.min(1.5) - 0.25 * shody[j].pokryti + 0.025 * j as f32;
                shody[a]
                    .tmavy()
                    .cmp(&shody[b].tmavy())
                    .then_with(|| cena(a).total_cmp(&cena(b)))
            });
            Usek { shody, poradi }
        })
        .collect())
}

type Vzorek = (Barva, f32);
fn prolnout(a: Option<Vzorek>, b: Option<Vzorek>, t: f32) -> Option<Vzorek> {
    match (a, b) {
        (Some((a, u)), Some((b, v))) => Some((mezi(a, b, t), u + (v - u) * t)),
        _ => a.or(b),
    }
}
impl Usek {
    fn barva(&self, zdroje: &[Soused], p: [f64; 2], svetly: bool) -> Option<Vzorek> {
        let mut prvni = None;
        let mut t = 0.;
        for &j in &self.poradi {
            let a = self.shody[j];
            if prvni.is_some() && a.tmavy() {
                break;
            }
            let s = &zdroje[j];
            let o = s.z.obraz;
            let q = posun(s.bod(p), a.d);
            if let Some(b) = vzorek(o, q) {
                if !svetly && prepal(b, s.bila) {
                    continue;
                }
                let rgb = from_fn(|c| b[c] * a.zisk[c]);
                if !(a.rozsah[0]..=a.rozsah[1]).contains(&jas(rgb)) {
                    continue;
                }
                let v = Some((rgb, 1. / (1. + a.chyba)));
                let rezerva = q[0]
                    .min(q[1])
                    .min(o.sirka as f32 - 1. - q[0])
                    .min(o.vyska as f32 - 1. - q[1]);
                if prvni.is_some() {
                    // Když oba snímky končí společně, zachováme první.
                    let presah = rezerva - 4. * (1. - t);
                    if presah > 0. {
                        return prolnout(prvni, v, t * prechod(presah));
                    }
                    continue;
                }
                if rezerva >= 4. {
                    return v;
                }
                prvni = v;
                t = (1. - rezerva / 4.).min(1.);
            }
        }
        prvni
    }
}
#[derive(Clone, Copy, Default)]
struct Sev {
    stred: f32,
    polomer: f32,
}
impl Sev {
    fn vaha(self, x: f32) -> f32 {
        if self.polomer == 0. {
            return 0.;
        }
        let t = (0.5 + (self.stred - x) / (2. * self.polomer)).clamp(0., 1.);
        // Široký přechod rozložíme rovnoměrněji, aby se změna
        // nekoncentrovala v prostředním sloupci.
        let podil = 0.7 * prechod((self.polomer - 3.) / 6.);
        podil * t + (1. - podil) * prechod(t)
    }
}

#[derive(Clone, Copy)]
struct Rozdil {
    barva: f32,
    prvni: f32,
    druhy: f32,
}
impl Rozdil {
    fn novy(a: Barva, b: Barva) -> Self {
        let meritko = 1. / (0.01 + jas(a).abs() + jas(b).abs());
        Self {
            barva: (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>() * meritko / 3.,
            prvni: jas(a),
            druhy: jas(b),
        }
    }
}

// Řádky podél švu, sloupce kolmo k němu. U spoje dvou zdrojů
// preferujeme střed překryvu, u fotografie její kraj.
fn cesta(
    delka: usize,
    n: usize,
    kraj: bool,
    vzorky: impl Fn(usize, usize) -> Option<(Barva, Barva)> + Sync,
) -> Vec<Sev> {
    let pole: Vec<_> = (0..delka * n)
        .into_par_iter()
        .map(|i| vzorky(i / n, i % n).map(|(a, b)| Rozdil::novy(a, b)))
        .collect();
    let stred = (n - 1) as f32 * 0.5;
    let min = stred.min(3.);
    let max = stred.min((n as f32 * 0.355).clamp(5., 30.));
    let mut ceny = vec![2.; pole.len()];
    let mut sirky = Vec::with_capacity(delka);
    let mut limity = Vec::with_capacity(delka);
    for (u, radek) in pole.chunks_exact(n).enumerate() {
        let mut chyba = 0.;
        let mut hrana = 0f32;
        for (x, &bod) in radek.iter().enumerate() {
            let Some(a) = bod else { continue };
            let i = u * n + x;
            let mut g = 0.;
            for b in [
                radek[x.saturating_sub(1)],
                pole[if u == 0 { i } else { i - n }],
            ]
            .into_iter()
            .flatten()
            {
                let da = a.prvni - b.prvni;
                let db = a.druhy - b.druhy;
                let meritko =
                    1. / (0.02 + a.prvni.abs() + a.druhy.abs() + b.prvni.abs() + b.druhy.abs());
                g += 2. * (da - db).abs() * meritko;
                hrana = hrana.max(da.abs().max(db.abs()) * meritko);
            }
            let posun = if kraj {
                x as f32
            } else {
                (x as f32 - stred).abs()
            };
            ceny[i] = a.barva + 0.6 * g + 0.006 * posun / n as f32;
            chyba += a.barva.min(0.2);
        }
        let pohyb = prechod((chyba / n as f32 - 0.012) / 0.055);
        // Vysoký kontrast omezí šířku i po vyhlazení, jinak by se
        // izolovaný obrys uprostřed pohybu zobrazil dvakrát.
        let limit = min + (max - min) * (1. - prechod((hrana - 0.09) / 0.12));
        limity.push(limit);
        sirky.push(min + (limit - min) * pohyb);
    }
    // Vyhladíme šířku, aby na vlnách nekolísala bod od bodu.
    let mut sev: Vec<_> = (0..delka)
        .map(|u| {
            let okoli = &sirky[u.saturating_sub(5)..(u + 6).min(delka)];
            Sev {
                stred: 0.,
                polomer: (okoli.iter().sum::<f32>() / okoli.len() as f32).min(limity[u]),
            }
        })
        .collect();
    let mut pred = vec![0.; n];
    let mut ted = vec![0.; n];
    let mut zpet = vec![0i8; pole.len()];
    let mez = if kraj {
        (n as f32 - 2.).max(0.)
    } else {
        2. * stred
    };
    for (u, s) in sev.iter().enumerate() {
        // Celé prolnutí musí ležet v pásmu. U malých fotek necháme
        // na vnitřní straně rezervu pro zaokrouhlení.
        let r = s.polomer;
        let konec = mez.max(2. * r);
        for (x, cena) in ted.iter_mut().enumerate() {
            let i = u * n + x;
            let mut j = x;
            for k in [x.saturating_sub(1), (x + 1).min(n - 1)] {
                if pred[k] < pred[j] {
                    j = k;
                }
            }
            zpet[i] = (j as isize - x as isize) as i8;
            *cena = if (x as f32) >= r.floor() && (x as f32) <= (konec - r).ceil() {
                pred[j] + ceny[i]
            } else {
                f32::INFINITY
            };
        }
        std::mem::swap(&mut pred, &mut ted);
    }
    let mut x = pred
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .unwrap()
        .0;
    for u in (0..delka).rev() {
        let r = sev[u].polomer;
        let konec = mez.max(2. * r);
        sev[u].stred = (x as f32).clamp(r, (konec - r).max(r));
        x = x.wrapping_add_signed(zpet[u * n + x] as isize);
    }
    sev
}

struct Pas {
    svetla: Vec<bool>,
    str: Strana,
    useky: Vec<Usek>,
    sev: Vec<Sev>,
    spoje: Vec<Vec<Sev>>,
    pasmo: i32,
}
impl Pas {
    fn svetly(&self, u: i32) -> bool {
        self.svetla[u.clamp(0, self.str.delka - 1) as usize]
    }
    fn spoje(&self, zdroje: &[Soused], m: Mrizka, k: f64) -> Vec<Vec<Sev>> {
        let str = self.str;
        (1..str.kroku)
            .into_par_iter()
            .map(|j| {
                let hranice = str.hranice(j);
                cesta(
                    (self.pasmo + str.sirka + 1) as usize,
                    self.pasmo as usize,
                    false,
                    |i, x| {
                        let u = hranice + x as i32 - self.pasmo / 2;
                        let [x, y] = str.xy(u, i as i32 - self.pasmo);
                        let p = m.bod(x, y, k);
                        Some((
                            self.useky[j - 1].barva(zdroje, p, self.svetly(u))?.0,
                            self.useky[j].barva(zdroje, p, self.svetly(u))?.0,
                        ))
                    },
                )
            })
            .collect()
    }
    fn barva(&self, zdroje: &[Soused], p: [f64; 2], u: i32, d: i32) -> Option<Vzorek> {
        let f = self
            .str
            .poloha(u)
            .clamp(0., self.useky.len() as f32 - 0.001);
        let j = f.round() as usize;
        if j > 0 && j < self.useky.len() {
            let hranice = self.str.hranice(j);
            let x = u - hranice + self.pasmo / 2;
            if (0..self.pasmo).contains(&x) {
                let spoj = &self.spoje[j - 1];
                let t =
                    spoj[(d + self.pasmo).clamp(0, spoj.len() as i32 - 1) as usize].vaha(x as f32);
                return prolnout(
                    self.useky[j].barva(zdroje, p, self.svetly(u)),
                    self.useky[j - 1].barva(zdroje, p, self.svetly(u)),
                    t,
                );
            }
        }
        self.useky[f as usize].barva(zdroje, p, self.svetly(u))
    }
}

fn prechod(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn prodluz(o: &Obraz, x: i32, y: i32, d: i32) -> Barva {
    let mut soucet = [0.; 3];
    let r = (d / 3).clamp(1, 12);
    let w = o.sirka as i32 - 1;
    let h = o.vyska as i32 - 1;
    for j in -3..=3 {
        let u = if (0..=w).contains(&x) { x + j * r } else { x };
        let v = if (0..=h).contains(&y) { y + j * r } else { y };
        let a = cti(o, u.clamp(0, w) as u32, v.clamp(0, h) as u32);
        for c in 0..3 {
            soucet[c] += a[c]
        }
    }
    soucet.map(|a| a / 7.)
}

/// Doplní okraj z nejbližších snímků v původní zkreslené mřížce.
pub fn dopln(
    cil: &Obraz,
    okraj: Okraj,
    k: f64,
    zdroje: &[Zdroj],
    over: impl Fn() -> Vysledek<()> + Sync,
) -> Vysledek<Doplneny> {
    over()?;
    let k = if k.is_finite() { k } else { 0. };
    let m = Mrizka::nova(cil);
    let cilova = if zdroje.is_empty() {
        [f32::INFINITY; 3]
    } else {
        bila(cil)
    };
    let zdroje: Vec<_> = zdroje
        .iter()
        .map(|z| Soused {
            cilova,
            bila: bila(z.obraz),
            z,
            m: Mrizka::nova(z.obraz),
            k,
        })
        .collect();
    let Okraj {
        vlevo,
        nahore,
        vpravo,
        dole,
    } = okraj;
    let (w, h) = (cil.sirka as i32, cil.vyska as i32);
    let (sirka, vyska) = (cil.sirka + vlevo + vpravo, cil.vyska + nahore + dole);
    let kratka = w.min(h);
    let pasmo = ((kratka * 15 / 1000).max(12)).min((kratka / 3).max(1));
    let mut pasy = Vec::new();
    for (osa, s) in [vlevo, nahore, vpravo, dole].into_iter().enumerate() {
        if s == 0 || kratka == 0 {
            continue;
        }
        let (delka, hloubka) = if osa % 2 == 0 { (h, w) } else { (w, h) };
        let str = Strana {
            osa,
            delka,
            hloubka,
            sirka: s as i32,
            kroku: (delka / 24).clamp(1, 16) as usize,
        };
        let useky = priprav(cil, m, &zdroje, str, &over)?;
        let mut pas = Pas {
            svetla: (0..delka)
                .map(|u| {
                    let [x, y] = str.xy(u, 0);
                    prepal(cti(cil, x as u32, y as u32), cilova)
                })
                .collect(),
            str,
            useky,
            sev: vec![],
            spoje: vec![],
            pasmo,
        };
        if !zdroje.is_empty() {
            pas.spoje = pas.spoje(&zdroje, m, k);
            let navazuje: Vec<_> = (0..delka)
                .map(|u| {
                    let [x, y] = str.xy(u, 1);
                    pas.barva(&zdroje, m.bod(x, y, k), u, 1).is_some()
                })
                .collect();
            pas.sev = cesta(delka as usize, pasmo as usize, true, |u, h| {
                if !navazuje[u] {
                    return None;
                }
                let [x, y] = str.xy(u as i32, -(h as i32));
                let b = pas.barva(&zdroje, m.bod(x, y, k), u as i32, -(h as i32))?.0;
                Some((cti(cil, x as u32, y as u32), b))
            });
            for (s, ok) in pas.sev.iter_mut().zip(navazuje) {
                if !ok {
                    s.polomer = 0.;
                }
            }
        }
        pasy.push(pas);
    }
    over()?;
    // V rohu vedeme řádky podél úhlopříčky. Souřadnice napříč
    // je rozdíl vzdáleností od svislé a vodorovné strany.
    let mut rohy: [Vec<Sev>; 4] = Default::default();
    if !zdroje.is_empty() {
        for a in pasy.iter().filter(|p| p.str.osa % 2 == 0) {
            for b in pasy.iter().filter(|p| p.str.osa % 2 == 1) {
                let delka = pasmo + 1 + a.str.sirka.max(b.str.sirka);
                rohy[a.str.osa + b.str.osa / 2] =
                    cesta(delka as usize, pasmo as usize, false, |i, j| {
                        let d = i as i32 - pasmo;
                        let delta = j as i32 - pasmo / 2;
                        let da = d + delta.min(0);
                        let db = d - delta.max(0);
                        let x = a.str.xy(0, da)[0];
                        let y = b.str.xy(0, db)[1];
                        let p = m.bod(x, y, k);
                        Some((b.barva(&zdroje, p, x, db)?.0, a.barva(&zdroje, p, y, da)?.0))
                    });
            }
        }
    }
    let n = sirka as usize * vyska as usize;
    let mut data = vec![[f16::ZERO; 4]; n];
    let mut jistota = vec![0; n];
    let krok = (sirka as usize).max(1);
    data.par_chunks_mut(krok)
        .zip(jistota.par_chunks_mut(krok))
        .enumerate()
        .try_for_each(|(radek, (rgb, jist))| -> Vysledek<()> {
            if radek % 16 == 0 {
                over()?
            }
            if kratka == 0 {
                return Ok(());
            }
            let y = radek as i32 - nahore as i32;
            let l = vlevo as usize;
            let r = l + w as usize;
            let uvnitr = (0..h).contains(&y);
            if uvnitr {
                let a = y as usize * w as usize;
                rgb[l..r].copy_from_slice(&cil.data[a..a + w as usize]);
                jist[l..r].fill(255);
            }
            let cely = !uvnitr
                || (!zdroje.is_empty()
                    && ((nahore > 0 && y < pasmo) || (dole > 0 && y >= h - pasmo)));
            let kraj = |s| {
                if s > 0u32 && !zdroje.is_empty() {
                    pasmo as usize
                } else {
                    0
                }
            };
            let konce = if cely {
                [0..krok, 0..0]
            } else {
                [0..l + kraj(vlevo), r - kraj(vpravo)..krok]
            };
            for index in konce.into_iter().flatten() {
                let x = index as i32 - vlevo as i32;
                let vzd = [-x, -y, x - w + 1, y - h + 1];
                let Some(pas) = pasy.iter().max_by_key(|p| vzd[p.str.osa]) else {
                    continue;
                };
                let d = vzd[pas.str.osa];
                let poloha = |p: &Pas| if p.str.osa.is_multiple_of(2) { y } else { x };
                let u = poloha(pas);
                let jiny = pasy
                    .iter()
                    .find(|p| p.str.osa % 2 != pas.str.osa % 2 && d - vzd[p.str.osa] <= pasmo);
                let mut t = 1.;
                if d <= 0 {
                    t = pas.sev[u as usize].vaha(-d as f32);
                    if let Some(b) = jiny {
                        t = t.max(b.sev[poloha(b) as usize].vaha(-vzd[b.str.osa] as f32));
                    }
                    if t == 0. {
                        continue;
                    }
                }
                let vz = if zdroje.is_empty() {
                    None
                } else {
                    let p = m.bod(x, y, k);
                    let vzorek = |a: &Pas| a.barva(&zdroje, p, poloha(a), vzd[a.str.osa]);
                    if let Some(b) = jiny
                        && d - vzd[b.str.osa] <= pasmo / 2
                    {
                        let (s, v) = if pas.str.osa % 2 == 0 {
                            (pas, b)
                        } else {
                            (b, pas)
                        };
                        let delta = vzd[s.str.osa] - vzd[v.str.osa];
                        let roh = rohy[s.str.osa + v.str.osa / 2][(pasmo + d) as usize];
                        prolnout(vzorek(s), vzorek(v), roh.vaha((delta + pasmo / 2) as f32))
                    } else {
                        vzorek(pas)
                    }
                };
                let barva = if d > 0 {
                    if let Some((b, q)) = vz {
                        jist[index] =
                            (254. * q / (1. + 3. * d as f32 / kratka as f32)).clamp(1., 254.) as u8;
                        b
                    } else {
                        prodluz(cil, x, y, d)
                    }
                } else {
                    let Some((b, _)) = vz else {
                        continue;
                    };
                    mezi(cti(cil, x as u32, y as u32), b, t)
                };
                let [r, g, b] = barva.map(|v| f16::from_f32(v.clamp(0., 65504.)));
                let alfa = if d > 0 { f16::ONE } else { rgb[index][3] };
                rgb[index] = [r, g, b, alfa];
            }
            Ok(())
        })?;
    over()?;
    Ok(Doplneny {
        obraz: Obraz::novy(sirka, vyska, data),
        okraj,
        jistota,
    })
}

#[cfg(test)]
mod testy {
    use super::*;
    use jadro::{
        Chyba,
        stabilizace::{JEDNOTKOVA, Matice},
    };
    const W: u32 = 640;
    const H: u32 = 480;
    fn scena(x: f32, y: f32) -> Barva {
        let a = 0.36 + 0.12 * (x * 0.23 + y * 0.13).sin() + 0.08 * (y * 0.39 - x * 0.09).cos();
        [a + 0.05 * (x * 0.61).cos(), a, a + 0.07 * (y * 0.33).sin()]
    }
    fn posuv(o: &Obraz, x: f64, y: f64) -> Matice {
        let mut m = JEDNOTKOVA;
        m[0][2] = x / Mrizka::nova(o).r;
        m[1][2] = y / Mrizka::nova(o).r;
        m
    }
    fn vlevo() -> Okraj {
        Okraj {
            vlevo: 40,
            ..Okraj::default()
        }
    }
    fn pokus(zisk: f32, chyba: f64, vrstvy: bool, k: f64) -> f32 {
        let cil = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let m = Mrizka::nova(&cil);
        let obraz = Obraz::z_funkce(W, H, |x, y| {
            let [u, v] = m.bod(x as i32, y as i32, k);
            let d = if vrstvy && y >= H / 2 { 46. } else { 40. };
            let [a, b] = zkresli([u - d / m.r, v], k);
            scena((a * m.r + m.stred[0]) as f32, (b * m.r + m.stred[1]) as f32).map(|c| c * zisk)
        });
        let z = Zdroj {
            obraz: &obraz,
            matice: posuv(&cil, 40. + chyba, 0.),
        };
        let d = dopln(&cil, vlevo(), k, &[z], || Ok(())).unwrap();
        let mut suma = 0.;
        for y in 0..H {
            for x in 0..40 {
                let a = d.obraz.rgb(x, y);
                let b = scena(x as f32 - 40., y as f32);
                for c in 0..3 {
                    suma += (a[c] - b[c]).powi(2)
                }
                if k == 0. && !vrstvy {
                    assert!(d.jistota[(y * (W + 40) + x) as usize] > 128);
                }
            }
        }
        let psnr = -10. * (suma / (H * 40 * 3) as f32).log10();
        eprintln!("{zisk}× chyba {chyba} vrstvy {vrstvy} k {k}: {psnr:.2} dB");
        psnr
    }
    #[test]
    fn vlny() {
        let vlna = |x: f32, y: f32, faze: f32| {
            let a = 0.3
                + 0.085 * (0.32 * y + 0.063 * x + faze * (y * 0.018).sin()).sin()
                + 0.05 * (0.17 * y - 0.046 * x + faze * (y * 0.043).cos()).cos();
            [a; 3]
        };
        let cil = Obraz::z_funkce(4000, 3000, |x, y| vlna(x as f32, y as f32, 0.));
        let b = Obraz::z_funkce(4000, 3000, |x, y| vlna(x as f32 - 50., y as f32, 3.));
        let z = Zdroj {
            obraz: &b,
            matice: posuv(&cil, 50., 0.),
        };
        let d = dopln(&cil, vlevo(), 0., &[z], || Ok(())).unwrap();
        // Nejsilnější sloupec v celém pásmu proti 24 sloupcům na každé straně.
        let rozdil = |x| {
            (16..2984)
                .map(|y| (d.obraz.rgb(x, y)[1] - d.obraz.rgb(x - 1, y)[1]).abs())
                .sum::<f32>()
        };
        let okoli = (16..40).chain(85..109).map(rozdil).sum::<f32>() / 48.;
        let pomer = (40..85).map(rozdil).fold(0., f32::max) / okoli;
        eprintln!("Vlny: {pomer:.3}×");
        assert!(pomer < 1.25);
    }

    #[test]
    fn ostra_hrana() {
        let scena = |x: i32, y: u32| [if x < (y % 24) as i32 - 8 { 0.06 } else { 0.85 }; 3];
        let cil = Obraz::z_funkce(W, H, |x, y| scena(x as i32, y));
        let b = Obraz::z_funkce(W, H, |x, y| scena(x as i32 - 40, y));
        let z = Zdroj {
            obraz: &b,
            matice: posuv(&cil, 40., 0.),
        };
        let d = dopln(&cil, vlevo(), 0., &[z], || Ok(())).unwrap();
        for y in 0..H {
            for x in 0..60 {
                assert_eq!(d.obraz.rgb(x, y), b.rgb(x, y));
            }
        }
    }

    #[test]
    fn posunuta_hrana_zuzi_sev() {
        let sev = cesta(32, 45, true, |u, x| {
            let a = if u == 16 && x >= 8 { 0.95 } else { 0.1 };
            let b = if u == 16 && x >= 11 { 0.95 } else { 0.15 };
            Some(([a; 3], [b; 3]))
        });
        assert!(sev[0].polomer >= 12.);
        assert_eq!(sev[16].polomer, 3.);
    }

    #[test]
    fn posun() {
        assert!(pokus(1., 0., false, 0.) >= 38.);
    }
    #[test]
    fn expozice() {
        assert!(pokus(1.3, 0., false, 0.) >= 38.);
    }
    #[test]
    fn prepal_a_tmavy_soused() {
        let cil = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let svetly = Obraz::z_funkce(W, H, |x, y| {
            let a = scena(x as f32 - 40., y as f32);
            from_fn(|c| (8. * a[c]).min([1.1, 1.2, 1.3][c]))
        });
        let tmavy = Obraz::z_funkce(W, H, |x, y| scena(x as f32 - 40., y as f32).map(|v| v / 4.));
        let z = [&svetly, &tmavy].map(|obraz| Zdroj {
            obraz,
            matice: posuv(&cil, 40., 0.),
        });
        for n in 1..=2 {
            let d = dopln(&cil, vlevo(), 0., &z[..n], || Ok(())).unwrap();
            for y in 0..H {
                for x in 0..40 {
                    let q = d.jistota[(y * (W + 40) + x) as usize];
                    let a = d.obraz.rgb(x, y);
                    assert!(a.into_iter().all(|v| v < 0.7));
                    if n == 1 {
                        assert_eq!(q, 0);
                    } else {
                        assert!(q > 128);
                        assert!((a[1] - scena(x as f32 - 40., y as f32)[1]).abs() < 0.001);
                    }
                }
            }
        }
    }
    #[test]
    fn prepal_za_hranou_pri_platnem_zisku() {
        let cil = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let obraz = Obraz::z_funkce(W, H, |x, y| {
            if x < 20 {
                [0.66, 0.65, 0.67]
            } else {
                scena(x as f32 - 40., y as f32)
            }
        });
        let z = Zdroj {
            obraz: &obraz,
            matice: posuv(&cil, 40., 0.),
        };
        let d = dopln(&cil, vlevo(), 0., &[z], || Ok(())).unwrap();
        for radek in d.jistota.as_chunks::<{ (W + 40) as usize }>().0 {
            assert_eq!(radek[10], 0);
            assert!(radek[30] > 128);
        }
    }
    #[test]
    fn odchylka() {
        assert!(pokus(1., -3., false, 0.) >= 38.);
    }
    #[test]
    fn paralaxa() {
        assert!(pokus(1., 3., true, 0.) >= 32.);
    }
    #[test]
    fn zkresleni() {
        assert!(pokus(1., 0., false, 0.08) >= 38.);
    }
    #[test]
    fn roh_a_vnitrek() {
        let o = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let zdroje = [(40., 0.), (0., 20.)].map(|(x, y)| Zdroj {
            obraz: &o,
            matice: posuv(&o, x, y),
        });
        let d = dopln(
            &o,
            Okraj {
                nahore: 20,
                ..vlevo()
            },
            0.,
            &zdroje,
            || Ok(()),
        )
        .unwrap();
        assert_eq!(d.jistota[0], 0);
        assert!(d.obraz.rgb(0, 0)[0] > 0.);
        for y in 0..H as usize {
            let a = y * W as usize;
            let b = (y + 20) * d.obraz.sirka as usize + 40;
            assert!(d.jistota[b..b + W as usize].iter().all(|&v| v == 255));
            if y >= 10 {
                assert_eq!(
                    o.data[a + 10..a + W as usize],
                    d.obraz.data[b + 10..b + W as usize]
                );
            }
        }
    }
    #[test]
    fn svetly_pruh_u_svu_neztmavi_stin() {
        let cil = Obraz::z_funkce(W, H, |x, y| {
            [if (60..80).contains(&x) && y >= H - 7 {
                0.14
            } else {
                0.05
            }; 3]
        });
        let obraz = Obraz::z_funkce(W, H, |_, _| [0.05; 3]);
        let z = Zdroj {
            obraz: &obraz,
            matice: posuv(&cil, 0., -8.),
        };
        let d = dopln(
            &cil,
            Okraj {
                dole: 8,
                ..Default::default()
            },
            0.,
            &[z],
            || Ok(()),
        )
        .unwrap();
        let g = d.obraz.rgb(70, H - 8)[1];
        assert_eq!(g, cil.rgb(70, H - 8)[1]);
    }
    #[test]
    fn bez_zdroju() {
        let o = Obraz::z_funkce(3, 2, |_, _| [0.5; 3]);
        for okraj in [
            Okraj::default(),
            Okraj {
                dole: 2,
                vpravo: 4,
                ..Default::default()
            },
        ] {
            let d = dopln(&o, okraj, 0., &[], || Ok(())).unwrap();
            assert_eq!(d.jistota.iter().filter(|&&a| a == 255).count(), 6);
            assert!(d.obraz.data.iter().all(|p| p == &o.data[0]));
        }
    }
    #[test]
    fn nahradni_zdroj() {
        let cil = Obraz::z_funkce(128, 96, |_, _| [0.5; 3]);
        let mut prvni = cil.clone();
        let mut druhy = cil.clone();
        for y in 0..96 {
            for x in 112..128 {
                druhy.data[y * 128 + x][0] = f16::ONE;
            }
        }
        prvni.data[50 * 128 + 120][1] = f16::NAN;
        let z = [&prvni, &druhy].map(|obraz| Zdroj {
            obraz,
            matice: posuv(&cil, -16., -8.),
        });
        let d = dopln(
            &cil,
            Okraj {
                vpravo: 16,
                dole: 8,
                ..Default::default()
            },
            f64::NAN,
            &z,
            || Ok(()),
        )
        .unwrap();
        assert_eq!(d.obraz.rgb(136, 58)[0], 1.);
        assert_eq!(d.obraz.rgb(135, 58)[0], 0.5);
        assert_eq!(d.obraz.rgb(143, 103)[0], 0.5);
        assert!(d.obraz.data.iter().flatten().all(|v| v.is_finite()));
        for (i, &q) in d.jistota.iter().enumerate() {
            let (x, y) = (i % 144, i / 144);
            if (x >= 128 && y < 8) || (y >= 96 && x < 16) {
                assert_eq!(q, 0);
            } else {
                assert!(q > 128, "{x},{y}: {q}");
            }
        }
    }
    #[test]
    fn zruseni() {
        let o = Obraz::z_funkce(32, 32, |_, _| [0.; 3]);
        let pocet = std::sync::atomic::AtomicUsize::new(0);
        assert!(matches!(
            dopln(&o, vlevo(), 0., &[], || {
                if pocet.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2 {
                    Err(Chyba::Zruseno)
                } else {
                    Ok(())
                }
            }),
            Err(Chyba::Zruseno)
        ));
    }
    #[test]
    #[ignore]
    fn rychlost() {
        let o = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32, y as f32));
        let a = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32 - 125., y as f32 - 95.));
        let b = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32 - 135., y as f32 - 105.));
        let zdroje = [
            Zdroj {
                obraz: &a,
                matice: posuv(&o, 122., 95.),
            },
            Zdroj {
                obraz: &b,
                matice: posuv(&o, 135., 103.),
            },
        ];
        for _ in 0..4 {
            let zacatek = std::time::Instant::now();
            let d = dopln(
                &o,
                Okraj {
                    vlevo: 120,
                    nahore: 90,
                    ..Default::default()
                },
                0.,
                &zdroje,
                || Ok(()),
            )
            .unwrap();
            eprintln!("4000 × 3000: {:?}", zacatek.elapsed());
            assert!(d.jistota[0] > 128);
        }
    }
}
