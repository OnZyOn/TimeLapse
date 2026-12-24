use crate::Doplneny;
use half::f16;
use jadro::{Obraz, Vysledek};
use rayon::prelude::*;
use std::array::from_fn;
#[cfg(test)]
use std::time::Instant;

type Barva = [f32; 3];
const HLAVICKA: &[u8] = b"TLsit\x01";
// Vstupy, vystupy, krok, dilatace.
const VRSTVY: [(usize, usize, usize, usize); 8] = [
    (5, 16, 1, 1),
    (16, 32, 2, 1),
    (32, 96, 2, 1),
    (96, 96, 1, 2),
    (96, 96, 1, 4),
    (128, 32, 1, 1),
    (48, 16, 1, 1),
    (16, 3, 1, 1),
];

#[cfg(target_os = "macos")]
#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn cblas_sgemm(
        rad: i32,
        ta: i32,
        tb: i32,
        m: i32,
        n: i32,
        k: i32,
        alfa: f32,
        a: *const f32,
        sa: i32,
        b: *const f32,
        sb: i32,
        beta: f32,
        c: *mut f32,
        sc: i32,
    );
}

fn nasob(a: &[f32], b: &[f32], c: &mut [f32], k: usize, ta: bool, tb: bool, beta: f32) {
    let (m, n) = (a.len() / k, b.len() / k);
    assert!(m <= i32::MAX as usize && a.len() == m * k && b.len() == k * n && c.len() == m * n);
    #[cfg(target_os = "macos")]
    // Rozmery jsou overene, C je samostatny souvisly vystup.
    unsafe {
        cblas_sgemm(
            101,
            111 + ta as i32,
            111 + tb as i32,
            m as _,
            n as _,
            k as _,
            1.,
            a.as_ptr(),
            if ta { m } else { k } as _,
            b.as_ptr(),
            if tb { k } else { n } as _,
            beta,
            c.as_mut_ptr(),
            n as _,
        )
    };
    #[cfg(not(target_os = "macos"))]
    {
        let (rsa, csa) = if ta { (1, m) } else { (k, 1) };
        let (rsb, csb) = if tb { (1, k) } else { (n, 1) };
        // Slice lengths match the logical dimensions, and C is a separate row-major output.
        unsafe {
            matrixmultiply::sgemm(
                m,
                k,
                n,
                1.,
                a.as_ptr(),
                rsa as isize,
                csa as isize,
                b.as_ptr(),
                rsb as isize,
                csb as isize,
                beta,
                c.as_mut_ptr(),
                n as isize,
                1,
            )
        };
    }
}

#[test]
fn nasob_transpozice() {
    for ta in [false, true] {
        for tb in [false, true] {
            let a = if ta {
                [1., 4., 2., 5., 3., 6.]
            } else {
                [1., 2., 3., 4., 5., 6.]
            };
            let b = if tb {
                [1., 5., 9., 2., 6., 10., 3., 7., 11., 4., 8., 12.]
            } else {
                [1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12.]
            };
            for beta in [0., 1.] {
                let mut c = [7.; 8];
                nasob(&a, &b, &mut c, 3, ta, tb, beta);
                let expected = [38., 44., 50., 56., 83., 98., 113., 128.];
                assert_eq!(c, expected.map(|x| x + beta * 7.));
            }
        }
    }
}

struct Nahoda(u64);
impl Nahoda {
    fn dalsi(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as usize % n
    }
}

#[derive(Clone)]
pub struct Sit {
    vahy: Vec<Vec<f32>>,
}

#[derive(Clone, Copy)]
struct Tvar {
    w: usize,
    h: usize,
}
impl Tvar {
    fn bod(self, x: isize, y: isize) -> usize {
        y.clamp(0, self.h as isize - 1) as usize * self.w + x.clamp(0, self.w as isize - 1) as usize
    }
    fn vzorky(self, x: f32, y: f32) -> [(usize, f32); 4] {
        let (a, b) = (x.floor(), y.floor());
        let (u, v) = (x - a, y - b);
        let (a, b) = (a as isize, b as isize);
        [
            (self.bod(a, b), (1. - u) * (1. - v)),
            (self.bod(a + 1, b), u * (1. - v)),
            (self.bod(a, b + 1), (1. - u) * v),
            (self.bod(a + 1, b + 1), u * v),
        ]
    }
    fn mensi(self, k: usize) -> Self {
        Self {
            w: self.w / k,
            h: self.h / k,
        }
    }
}

// Stejne indexy pro im2col i jeho transpozici.
fn okna(t: Tvar, p: usize, k: usize, d: usize) -> [usize; 9] {
    let w = t.w / k;
    from_fn(|j| {
        t.bod(
            (p % w * k + j % 3 * d) as isize - d as isize,
            (p / w * k + j / 3 * d) as isize - d as isize,
        )
    })
}

struct Vrstva<'a> {
    t: Tvar,
    i: usize,
    v: &'a [f32],
}
impl Vrstva<'_> {
    fn proved(&self, x: &[f32], mut zpet: Option<(&[f32], &mut [f32])>) -> Vec<f32> {
        let Self { t, i, v } = *self;
        let (a, b, k, d) = VRSTVY[i];
        let n = t.w * t.h / (k * k);
        let r = 9 * a;
        let mut y = vec![0.; if zpet.is_some() { x.len() } else { n * b }];
        let blok = n.min(1024);
        let mut sl = vec![0.; blok * r];
        let mut ds = vec![0.; if zpet.is_some() { blok * r } else { 0 }];
        for p in (0..n).step_by(blok) {
            let l = blok.min(n - p);
            let sl = &mut sl[..l * r];
            for (j, radek) in sl.chunks_exact_mut(r).enumerate() {
                for (kus, q) in radek.chunks_exact_mut(a).zip(okna(t, p + j, k, d)) {
                    kus.copy_from_slice(&x[q * a..][..a]);
                }
            }
            if let Some((dy, dv)) = &mut zpet {
                let dy = &dy[p * b..][..l * b];
                nasob(sl, dy, dv, l, true, false, 1.);
                let ds = &mut ds[..l * r];
                nasob(dy, v, ds, b, false, true, 0.);
                for (j, radek) in ds.chunks_exact(r).enumerate() {
                    for (kus, q) in radek.chunks_exact(a).zip(okna(t, p + j, k, d)) {
                        for (o, g) in y[q * a..][..a].iter_mut().zip(kus) {
                            *o += g;
                        }
                    }
                }
            } else {
                nasob(sl, v, &mut y[p * b..][..l * b], r, false, false, 0.);
            }
        }
        if zpet.is_none() && i != 7 {
            for z in &mut y {
                if *z < 0. {
                    *z *= 0.1
                }
            }
        }
        y
    }
}

fn spoj(t: Tvar, maly: &[f32], velky: &[f32]) -> Vec<f32> {
    let n = t.w * t.h;
    let (a, b) = (4 * maly.len() / n, velky.len() / n);
    let mut y = vec![0.; n * (a + b)];
    for (p, o) in y.chunks_exact_mut(a + b).enumerate() {
        o[a..].copy_from_slice(&velky[p * b..][..b]);
        for (q, f) in zvetsi(t, p) {
            for (z, x) in o[..a].iter_mut().zip(&maly[q * a..]) {
                *z += x * f
            }
        }
    }
    y
}
fn zvetsi(t: Tvar, p: usize) -> [(usize, f32); 4] {
    t.mensi(2)
        .vzorky((p % t.w) as f32 * 0.5, (p / t.w) as f32 * 0.5)
}

impl Sit {
    fn nova(mut nahoda: Option<&mut Nahoda>) -> Self {
        let vahy = VRSTVY
            .iter()
            .map(|&(a, b, _, _)| {
                let s = if b == 3 {
                    0.01
                } else {
                    (6. / (9 * a) as f32).sqrt()
                };
                (0..9 * a * b)
                    .map(|_| {
                        nahoda
                            .as_mut()
                            .map_or(0., |r| (r.dalsi(65536) as f32 / 32768. - 1.) * s)
                    })
                    .collect()
            })
            .collect();
        Self { vahy }
    }
    fn beh(&self, t: Tvar, x: Vec<f32>, uceni: Option<(&Uloha, &mut Sit)>) -> Vec<f32> {
        let mut vstupy = vec![];
        let trenink = uceni.is_some();
        let mut vystupy: Vec<Vec<f32>> = vec![x];
        let mut tvary = vec![];
        let mut roz = t;
        for i in 0..8 {
            let v = if i == 5 || i == 6 {
                roz = t.mensi(if i == 5 { 2 } else { 1 });
                spoj(roz, &vystupy[i], &vystupy[7 - i])
            } else {
                if trenink || i <= 2 {
                    vystupy[i].clone()
                } else {
                    std::mem::take(&mut vystupy[i])
                }
            };
            tvary.push(roz);
            let y = Vrstva {
                t: roz,
                i,
                v: &self.vahy[i],
            }
            .proved(&v, None);
            if trenink {
                vstupy.push(v);
            }
            vystupy.push(y);
            roz = roz.mensi(VRSTVY[i].2);
        }
        let y = vystupy.pop().unwrap();
        if let Some((u, g)) = uceni {
            let mut dy = u.ztrata(&y).1;
            let mut preskok = [vec![], vec![]];
            for i in (0..8).rev() {
                let t = tvary[i];
                if i < 2 {
                    for (o, z) in dy.iter_mut().zip(&preskok[i]) {
                        *o += z
                    }
                }
                if i != 7 {
                    for (o, z) in dy.iter_mut().zip(&vystupy[i + 1]) {
                        if *z < 0. {
                            *o *= 0.1
                        }
                    }
                }
                let dx = Vrstva {
                    t,
                    i,
                    v: &self.vahy[i],
                }
                .proved(&vstupy[i], Some((&dy, &mut g.vahy[i])));
                if i == 5 || i == 6 {
                    let a = VRSTVY[i - 1].1;
                    dy = vec![0.; vystupy[i].len()];
                    for (p, o) in dx.chunks_exact(VRSTVY[i].0).enumerate() {
                        preskok[6 - i].extend_from_slice(&o[a..]);
                        for (q, f) in zvetsi(t, p) {
                            for (z, x) in dy[q * a..].iter_mut().zip(&o[..a]) {
                                *z += x * f
                            }
                        }
                    }
                } else {
                    dy = dx
                }
            }
        }
        y
    }
    pub fn uloz(&self) -> Vec<u8> {
        let mut data = HLAVICKA.to_vec();
        for v in self.vahy.iter().flatten() {
            data.extend(v.to_le_bytes())
        }
        data.extend(soucet(&data).to_le_bytes());
        data
    }
    pub fn nacti(data: &[u8]) -> Option<Self> {
        let n: usize = VRSTVY.iter().map(|(a, b, _, _)| 9 * a * b).sum();
        if data.len() != HLAVICKA.len() + 4 * n + 4 || !data.starts_with(HLAVICKA) {
            return None;
        }
        let (telo, konec) = data.split_at(data.len() - 4);
        if soucet(telo).to_le_bytes() != konec {
            return None;
        }
        let mut sit = Self::nova(None);
        for (v, b) in sit
            .vahy
            .iter_mut()
            .flatten()
            .zip(telo[HLAVICKA.len()..].as_chunks::<4>().0)
        {
            *v = f32::from_le_bytes(*b);
            if !v.is_finite() {
                return None;
            }
        }
        Some(sit)
    }
}
fn soucet(data: &[u8]) -> u32 {
    data.iter()
        .fold(2166136261, |s, &b| (s ^ b as u32).wrapping_mul(16777619))
}

fn rozdil(t: Tvar, p: usize, q: usize) -> (isize, isize) {
    (
        (p % t.w) as isize - (q % t.w) as isize,
        (p / t.w) as isize - (q / t.w) as isize,
    )
}
fn delka(t: Tvar, p: usize, q: usize) -> f32 {
    let (x, y) = rozdil(t, p, q);
    ((x * x + y * y) as f32).sqrt()
}

// Dva pruchody jen pres prazdna mista, vcetne sikmych hran.
fn nejblizsi(t: Tvar, prazdne: &[usize]) -> Vec<u32> {
    let mut mapa: Vec<u32> = (0..(t.w * t.h) as u32).collect();
    for &p in prazdne {
        mapa[p] = u32::MAX
    }
    let mut oprav = |p: usize, k: isize| {
        let x = (p % t.w) as isize;
        let y = (p / t.w) as isize;
        let mut min = isize::MAX;
        for j in [
            p,
            t.bod(x + k, y),
            t.bod(x - 1, y + k),
            t.bod(x, y + k),
            t.bod(x + 1, y + k),
        ] {
            let q = mapa[j];
            if q != u32::MAX {
                let (dx, dy) = rozdil(t, p, q as usize);
                let d = dx * dx + dy * dy;
                if d < min {
                    min = d;
                    mapa[p] = q
                }
            }
        }
    };
    for &p in prazdne {
        oprav(p, -1)
    }
    for &p in prazdne.iter().rev() {
        oprav(p, 1)
    }
    mapa
}

struct Maly {
    t: Tvar,
    rgb: Vec<Barva>,
    chybi: Vec<usize>,
}
fn zmensi(o: &Obraz, maska: Option<&[u8]>) -> Maly {
    let (w, h) = (o.sirka as usize, o.vyska as usize);
    let meritko = (384. / w.max(h) as f32).min(1.);
    let roz = |n: usize| {
        ((n as f32 * meritko).round() as usize)
            .max(4)
            .next_multiple_of(4)
    };
    let t = Tvar {
        w: roz(w),
        h: roz(h),
    };
    let mut rgb = vec![[0.; 3]; t.w * t.h];
    rgb.par_chunks_mut(t.w).enumerate().for_each(|(y, radek)| {
        let y0 = y * h / t.h;
        for (x, c) in radek.iter_mut().enumerate() {
            let x0 = x * w / t.w;
            let mut n = 0;
            for j in y0..((y + 1) * h / t.h).max(y0 + 1) {
                for i in x0..((x + 1) * w / t.w).max(x0 + 1) {
                    let p = j * w + i;
                    if maska.is_some_and(|m| m[p] == 0) {
                        continue;
                    }
                    let v = o.data[p];
                    for l in 0..3 {
                        c[l] += v[l].to_f32().clamp(0., 65504.).max(0.)
                    }
                    n += 1;
                }
            }
            if n == 0 {
                *c = [-1.; 3]
            } else {
                *c = c.map(|z| z / n as f32)
            }
        }
    });
    let chybi = rgb
        .iter()
        .enumerate()
        .filter_map(|(p, c)| (c[0] < 0.).then_some(p))
        .collect();
    Maly { t, rgb, chybi }
}

struct Uloha {
    t: Tvar,
    x: Vec<f32>,
    cil: Vec<f32>,
    mista: Vec<usize>,
    zaklad: Vec<Barva>,
    prumer: f32,
}
impl Uloha {
    fn nova(m: &Maly) -> Self {
        let t = m.t;
        let mapa = nejblizsi(t, &m.chybi);
        let mut zaklad = m.rgb.clone();
        let mut suma = 0.;
        let mut n = 0;
        for &p in &m.chybi {
            let q = mapa[p] as usize;
            let (dx, dy) = rozdil(t, p, q);
            let d = delka(t, p, q);
            let dovnitr = |r: f32| {
                let j = t.bod(
                    (q % t.w) as isize - (dx as f32 * r / d).round() as isize,
                    (q / t.w) as isize - (dy as f32 * r / d).round() as isize,
                );
                if mapa[j] as usize == j {
                    m.rgb[j]
                } else {
                    m.rgb[q]
                }
            };
            let a = m.rgb[q];
            let b = dovnitr(6.);
            let c = dovnitr(3.);
            zaklad[p] = from_fn(|l| {
                let z = 0.5 * (a[l] + b[l]);
                let chyba = (c[l] - z).abs() + (a[l] - b[l]).abs() * 0.1;
                let spolehlivost = (1. + chyba / (0.008 + 0.04 * z)).recip();
                (a[l] + (a[l] - b[l]) * spolehlivost * d.min(30.) / 6.).clamp(0., 2. * a[l] + 0.05)
            });
            suma += a.iter().sum::<f32>() + b.iter().sum::<f32>();
            n += 6;
        }
        let prumer = (suma / n.max(1) as f32).max(0.01);
        let mut x = Vec::with_capacity(m.rgb.len() * 5);
        let mut cil = vec![0.; m.rgb.len() * 3];
        for (p, &q) in mapa.iter().enumerate() {
            for l in 0..3 {
                let z = (zaklad[p][l] / prumer).sqrt();
                x.push(z.min(4.) - 1.);
                cil[3 * p + l] = (m.rgb[p][l].max(0.) / prumer).sqrt() - z;
            }
            x.push((p != q as usize) as u8 as f32);
            x.push((delka(t, p, q as usize) / 24.).min(2.));
        }
        Self {
            t,
            x,
            cil,
            mista: m.chybi.clone(),
            zaklad,
            prumer,
        }
    }
    fn ztrata(&self, y: &[f32]) -> (f32, Vec<f32>) {
        let mut g = vec![0.; y.len()];
        let mut suma = 0.;
        for &p in &self.mista {
            let vaha = 1. / ((0.3 + self.x[p * 5 + 4]) * self.mista.len() as f32 * 3.);
            for l in 0..3 {
                let i = p * 3 + l;
                let e = y[i] - self.cil[i];
                let r = (e * e + 0.0001).sqrt();
                suma += vaha * r;
                g[i] += vaha * e / r;
                for q in [
                    p.wrapping_sub(1),
                    p.wrapping_sub(self.t.w),
                    p + 1,
                    p + self.t.w,
                ] {
                    if q >= self.zaklad.len() || (p % self.t.w).abs_diff(q % self.t.w) > 1 {
                        continue;
                    }
                    let j = q * 3 + l;
                    let znamy = self.x[q * 5 + 3] == 0.;
                    let de = if znamy { e } else { e - y[j] + self.cil[j] };
                    let r = (de * de + 0.0001).sqrt();
                    let dg = 0.12 * vaha * de / r;
                    suma += 0.12 * vaha * r;
                    g[i] += dg;
                    if !znamy {
                        g[j] -= dg
                    }
                }
            }
        }
        (suma, g)
    }
    fn barva(&self, p: usize, y: &[f32]) -> Barva {
        from_fn(|l| {
            ((self.zaklad[p][l] / self.prumer).sqrt() + y[l].clamp(-1., 1.))
                .max(0.)
                .powi(2)
                * self.prumer
        })
    }
    fn chyba(&self, sit: Option<&Sit>) -> f64 {
        let y = sit.map(|s| s.beh(self.t, self.x.clone(), None));
        let mut chyba = 0.;
        for &p in &self.mista {
            let a = y
                .as_ref()
                .map_or(self.zaklad[p], |y| self.barva(p, &y[3 * p..]));
            for (l, z) in a.iter().enumerate() {
                let cil = ((self.zaklad[p][l] / self.prumer).sqrt() + self.cil[3 * p + l]).powi(2)
                    * self.prumer;
                chyba += (z - cil).powi(2) as f64;
            }
        }
        chyba / self.mista.len() as f64
    }
}

fn vyrez(m: &Maly, r: &mut Nahoda, strana: usize) -> Uloha {
    let w = m.t.w.min(48);
    let h = m.t.h.min(48);
    let x0 = match strana {
        4 => 0,
        5 => m.t.w - w,
        _ => r.dalsi(m.t.w - w + 1),
    };
    let y0 = match strana {
        6 => 0,
        7 => m.t.h - h,
        _ => r.dalsi(m.t.h - h + 1),
    };
    let strana = strana % 4;
    let mut rgb = vec![];
    let mut chybi = vec![];
    let max = if strana < 2 { w } else { h } / 2;
    let a = 1 + r.dalsi(max);
    let b = if r.dalsi(3) == 0 { a } else { r.dalsi(max) };
    for y in 0..h {
        for x in 0..w {
            let (d, j, n) = match strana {
                0 => (x, y, h),
                1 => (w - 1 - x, y, h),
                2 => (y, x, w),
                _ => (h - 1 - y, x, w),
            };
            if d * n < a * (n - j) + b * j {
                chybi.push(rgb.len())
            }
            rgb.push(m.rgb[(y + y0) * m.t.w + x + x0]);
        }
    }
    Uloha::nova(&Maly {
        t: Tvar { w, h },
        rgb,
        chybi,
    })
}

impl Sit {
    pub fn nauc(
        priklady: &[Obraz],
        over: impl Fn() -> Vysledek<()> + Sync,
        postup: impl Fn(usize, usize) + Sync,
    ) -> Vysledek<Self> {
        Self::trenuj(priklady, over, postup, 640)
    }
    fn trenuj(
        priklady: &[Obraz],
        over: impl Fn() -> Vysledek<()> + Sync,
        postup: impl Fn(usize, usize) + Sync,
        kroky: usize,
    ) -> Vysledek<Self> {
        over()?;
        if priklady.is_empty() || priklady.iter().any(|o| o.sirka == 0 || o.vyska == 0) {
            return Err("Chybí snímky pro učení.".into());
        }
        let mut r = Nahoda(736819);
        let mut snimky = vec![];
        let n = priklady.len().min(24);
        for i in 0..n {
            over()?;
            snimky.push(zmensi(
                &priklady[i * (priklady.len() - 1) / (n - 1).max(1)],
                None,
            ));
        }
        let uceni = (n - n.div_ceil(5)).max(1);
        let kontrola = &snimky[uceni.min(n - 1)..];
        let zkousky: Vec<_> = (0..12)
            .map(|i| vyrez(&kontrola[i % kontrola.len()], &mut r, 4 + i % 4))
            .collect();
        let mut nej = Self::nova(None);
        let mut chyba: f64 = zkousky.iter().map(|u| u.chyba(None)).sum();
        let mut sit = Self::nova(Some(&mut r));
        let mut m = nej.clone();
        let mut v = nej.clone();
        let mut g = nej.clone();
        for krok in 1..=kroky {
            over()?;
            for a in &mut g.vahy {
                a.fill(0.)
            }
            for _ in 0..2 {
                let j = r.dalsi(uceni);
                let strana = r.dalsi(8);
                let u = vyrez(&snimky[j], &mut r, strana);
                sit.beh(u.t, u.x.clone(), Some((&u, &mut g)));
            }
            let rychlost = 0.00045
                * (1. - 0.75 * krok as f32 / kroky as f32)
                * (1. - 0.999f32.powi(krok as i32)).sqrt()
                / (1. - 0.9f32.powi(krok as i32));
            for i in 0..8 {
                for (((w, &d), a), b) in sit.vahy[i]
                    .iter_mut()
                    .zip(&g.vahy[i])
                    .zip(&mut m.vahy[i])
                    .zip(&mut v.vahy[i])
                {
                    *a = 0.9 * *a + 0.1 * d;
                    *b = 0.999 * *b + 0.001 * d * d;
                    *w -= rychlost * *a / (b.sqrt() + 1e-8);
                }
            }
            if krok % 40 == 0 || krok == kroky {
                let mut e = 0.;
                for u in &zkousky {
                    over()?;
                    e += u.chyba(Some(&sit))
                }
                if e < chyba {
                    chyba = e;
                    nej.clone_from(&sit)
                }
            }
            if krok < kroky {
                postup(krok, kroky)
            }
        }
        over()?;
        postup(kroky, kroky);
        Ok(nej)
    }
}

fn barva(o: &Obraz, p: usize) -> Barva {
    from_fn(|l| o.data[p][l].to_f32().clamp(0., 65504.).max(0.))
}
// Statistiku počítáme výhradně ze známé části. Síť ani předběžná
// výplň z dopln nesmějí ovlivnit meze pro další body.
fn okoli(
    d: &Doplneny,
    t: Tvar,
    p: usize,
    r: isize,
    posun: (isize, isize),
) -> (Barva, Barva, Barva) {
    let x = (p % t.w) as isize;
    let y = (p / t.w) as isize;
    let mut suma = [0.; 3];
    let mut ctverce = [0.; 3];
    let mut soucin = [0.; 3];
    let mut sx = 0.;
    let mut sx2 = 0.;
    let (dx, dy) = posun;
    let vodorovne = dx.abs() > dy.abs();
    let vzd = if vodorovne { dx } else { dy } as f32 / r as f32;
    let mut n = 0.;
    for j in -3..=3 {
        for k in -7..=7 {
            let (i, j) = if vodorovne {
                (j * r, k * r)
            } else {
                (k * r, j * r)
            };
            let q = t.bod(x + i, y + j);
            if d.jistota[q] == 0 {
                continue;
            }
            let u = if vodorovne { i } else { j } as f32 / r as f32;
            sx += u;
            sx2 += u * u;
            let b = barva(&d.obraz, q).map(f32::sqrt);
            for l in 0..3 {
                soucin[l] += u * b[l];
                suma[l] += b[l];
                ctverce[l] += b[l] * b[l];
            }
            n += 1.;
        }
    }
    let stred = suma.map(|a| a / n);
    let rozptyl = (sx2 - sx * sx / n).max(0.001);
    let sigma: Barva = from_fn(|l| (ctverce[l] / n - stred[l] * stred[l]).max(0.).sqrt());
    let sklon = from_fn(|l| {
        let kov = soucin[l] - sx * stred[l];
        let shoda = kov * kov / (rozptyl * n * (sigma[l] * sigma[l] + 1e-8));
        (vzd - sx / n) * kov / rozptyl * ((shoda - 0.94) / 0.06).clamp(0., 1.)
    });
    (stred, sigma, sklon)
}

fn hladka(d: &Doplneny, t: Tvar, p: usize, r: isize) -> Barva {
    let x = (p % t.w) as isize;
    let y = (p / t.w) as isize;
    let mut c = [0.; 3];
    let mut n = 0.;
    for dy in [-r, 0, r] {
        for dx in [-r, 0, r] {
            if dy != 0 && dx != 0 {
                continue;
            }
            let q = t.bod(x + dx, y + dy);
            if d.jistota[q] != 0 {
                let b = barva(&d.obraz, q).map(f32::sqrt);
                for l in 0..3 {
                    c[l] += b[l]
                }
                n += 1.;
            }
        }
    }
    c.map(|z| z / n)
}

impl Sit {
    // Kontext 40 bodu pokryje receptivni pole i pri dilataci.
    fn okraje(&self, u: &Uloha, rgb: &mut [Barva]) {
        let Tvar { w, h } = u.t;
        let mut pasy = [0; 4];
        for &p in &u.mista {
            let x = p % w;
            let y = p / w;
            let vzd = [x, w - 1 - x, y, h - 1 - y];
            let i = (0..4).min_by_key(|&i| vzd[i]).unwrap();
            pasy[i] = pasy[i].max(vzd[i] + 1);
        }

        // Roh muze lezet ve dvou pasech. Uz pokryty pas vynechame.
        for i in 0..4 {
            let stary = pasy[i];
            pasy[i] = 0;
            if u.mista.iter().any(|&p| {
                let (x, y) = (p % w, p / w);
                x >= pasy[0] && x < w - pasy[1] && y >= pasy[2] && y < h - pasy[3]
            }) {
                pasy[i] = stary
            }
        }
        let mut oblasti = vec![];
        for (i, d) in pasy.into_iter().enumerate() {
            if d == 0 {
                continue;
            }
            let k = (d + 40).next_multiple_of(4);
            let a = k.min(w);
            let b = k.min(h);
            oblasti.push(match i {
                0 => (0, 0, a, h),
                1 => (w - a, 0, a, h),
                2 => (0, 0, w, b),
                _ => (0, h - b, w, b),
            });
        }
        if oblasti.iter().map(|&(_, _, a, b)| a * b).sum::<usize>() >= w * h {
            oblasti = vec![(0, 0, w, h)]
        }
        for (x, y, a, b) in oblasti {
            let mut vstup = Vec::with_capacity(a * b * 5);
            for j in y..y + b {
                vstup.extend_from_slice(&u.x[(j * w + x) * 5..][..a * 5]);
            }
            let vystup = self.beh(Tvar { w: a, h: b }, vstup, None);
            for &p in &u.mista {
                let (i, j) = (p % w, p / w);
                if (x == 0 || i >= x + 40)
                    && (y == 0 || j >= y + 40)
                    && (x + a == w || i + 40 < x + a)
                    && (y + b == h || j + 40 < y + b)
                {
                    let q = (j - y) * a + i - x;
                    rgb[p] = u.barva(p, &vystup[3 * q..][..3])
                }
            }
        }
    }
    /// Domaluje pouze body s nulovou jistotou.
    pub fn dokresli(
        &self,
        d: &mut Doplneny,
        over: impl Fn() -> Vysledek<()> + Sync,
    ) -> Vysledek<()> {
        over()?;
        let t = Tvar {
            w: d.obraz.sirka as usize,
            h: d.obraz.vyska as usize,
        };
        if d.jistota.len() != t.w * t.h || d.obraz.data.len() != d.jistota.len() {
            return Err("Nesprávný rozměr masky.".into());
        }
        if !d.jistota.contains(&0) {
            return Ok(());
        }
        let prazdne: Vec<_> = d
            .jistota
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| (v == 0).then_some(i))
            .collect();
        if prazdne.len() == d.jistota.len() {
            return Err("Chybí známá část obrazu.".into());
        }
        let maly = zmensi(&d.obraz, Some(&d.jistota));
        over()?;
        let u = Uloha::nova(&maly);
        let mut rgb = u.zaklad.clone();
        if !u.mista.is_empty() && self.vahy[7].iter().any(|&v| v != 0.) {
            self.okraje(&u, &mut rgb);
        }
        over()?;

        // Pro obdelnikovou znamou oblast staci orez souradnic.
        let (mut x0, mut x1, mut y0, mut y1) = (t.w, 0, t.h, 0);
        for (y, radek) in d.jistota.chunks_exact(t.w).enumerate() {
            if let Some(x) = radek.iter().position(|&j| j != 0) {
                x0 = x0.min(x);
                x1 = x1.max(radek.iter().rposition(|&j| j != 0).unwrap());
                y0 = y0.min(y);
                y1 = y;
            }
        }
        let mapa = ((x1 + 1 - x0) * (y1 + 1 - y0) != d.jistota.len() - prazdne.len())
            .then(|| nejblizsi(t, &prazdne));

        let sx = u.t.w as f32 / t.w as f32;
        let sy = u.t.h as f32 / t.h as f32;
        let vzorek = |p: usize| {
            let mut c = [0.; 3];
            for (j, f) in u.t.vzorky(
                (p % t.w) as f32 * sx + 0.5 * sx - 0.5,
                (p / t.w) as f32 * sy + 0.5 * sy - 0.5,
            ) {
                for (z, b) in c.iter_mut().zip(rgb[j]) {
                    *z += f * b
                }
            }
            c
        };
        let r = (0.9 / sx).round().max(1.) as isize;
        let znamy = |p: usize| match &mapa {
            Some(m) => m[p] as usize,
            None => (p / t.w).clamp(y0, y1) * t.w + (p % t.w).clamp(x0, x1),
        };
        let doplnene: Vec<_> = prazdne
            .par_iter()
            .map(|&p| {
                let q = znamy(p);
                let (dx, dy) = rozdil(t, p, q);
                let z = t.bod((q % t.w) as isize - dx, (q / t.w) as isize - dy);
                let z = if d.jistota[z] != 0 { z } else { q };
                let vzd = ((dx * dx + dy * dy) as f32).sqrt();
                let a = vzorek(p).map(f32::sqrt);
                let uvnitr = vzorek(z).map(f32::sqrt);
                let (stred, odchylka, sklon) = okoli(d, t, q, r, (dx, dy));
                // Na kontrastním přechodu dáme přednost úzkému pásu podél okraje.
                let mut pas = [0.; 3];
                let krok = (vzd as isize / 4).clamp(1, (2 * r - 1).min(8));
                for i in -6..=6 {
                    let (x, y) = if dx.abs() > dy.abs() {
                        (0, i * krok)
                    } else {
                        (i * krok, 0)
                    };
                    let j = t.bod((q % t.w) as isize + x, (q / t.w) as isize + y);
                    let b = barva(&d.obraz, znamy(j));
                    for l in 0..3 {
                        pas[l] += b[l].sqrt() / 13.;
                    }
                }
                let lem = hladka(d, t, q, 1);
                let vzor = hladka(d, t, z, 1);
                let detail = barva(&d.obraz, z).map(f32::sqrt);
                let hrana = barva(&d.obraz, q).map(f32::sqrt);
                let prechod = ((vzd - 1.) / (2. + 1. / sx)).clamp(0., 1.);
                let utlum = 1. / (1. + (vzd - 1.) * sx * 1.5);
                let mut bod = [f16::ONE; 4];
                for l in 0..3 {
                    // Reziduum v odmocninovém prostoru může po umocnění
                    // zhasnout celý lalok dilatované konvoluce.
                    let m = stred[l];
                    let rezerva = 0.001 + 0.035 * m;
                    let trend = sklon[l].clamp(-0.45 * m, 0.45 * m);
                    let rozsah = rezerva + 2.5 * odchylka[l] + trend.abs();
                    let hladkost = 1. / (1. + (odchylka[l] / (0.001 + 0.026 * m)).powi(4));
                    let sklon = (m - uvnitr[l]).clamp(-rezerva * 2., rezerva * 2.);
                    let odhad = m
                        + trend
                        + (0.25 + 0.25 * hladkost) * (a[l] - m - trend).clamp(-rezerva, rezerva)
                        + 0.75 * hladkost * (sklon - trend) * (1. - trend.abs() / rezerva).max(0.);
                    let kontrast = ((odchylka[l] / (m + 0.01) - 0.14) * 6.).clamp(0., 1.);
                    let odhad = odhad + kontrast * (pas[l] - odhad);
                    let jas = odhad + (lem[l] - odhad) * utlum;
                    let textura = 1.12 * (detail[l] - vzor[l]);
                    let barva = (jas + textura).clamp(m - rozsah, m + rozsah);
                    let hodnota = hrana[l] + prechod * (barva - hrana[l]);
                    bod[l] = f16::from_f32(hodnota.max(0.).powi(2).min(65504.));
                }
                (bod, (127. / (1. + (vzd - 1.) * sx / 12.)).max(1.) as u8)
            })
            .collect();
        over()?;
        for (p, (bod, j)) in prazdne.into_iter().zip(doplnene) {
            d.obraz.data[p] = bod;
            d.jistota[p] = j
        }
        Ok(())
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    fn krajina(w: u32, h: u32, k: u32) -> Obraz {
        Obraz::z_funkce(w, h, |x, y| {
            let x = x as f32 / w as f32 + 0.002 * k as f32;
            let y = y as f32 / h as f32 + 0.001 * k as f32;
            let hreben = 0.52 + 0.06 * (x * 9.).sin() + 0.02 * (x * 26.).cos();
            if y < hreben {
                [0.12 + 0.9 * y, 0.28 + 0.8 * y, 0.85 + 0.2 * y]
            } else {
                let z = 0.7 - 0.56 * y
                    + 0.019 * (x * 317. + y * 428.).sin()
                    + 0.012 * (x * 621. - y * 297.).cos();
                [z * 0.68, z, z * 0.4]
            }
        })
    }
    fn maskuj(o: &Obraz) -> Doplneny {
        let mut d = Doplneny {
            obraz: o.clone(),
            okraj: Default::default(),
            jistota: vec![255; o.data.len()],
        };
        let w = o.sirka as usize;
        for (p, j) in d.jistota.iter_mut().enumerate() {
            if p % w < w / 16 || p / w < w / 16 {
                *j = 0;
                d.obraz.data[p] = [f16::NAN; 4]
            }
        }
        d
    }
    #[test]
    fn gradient() {
        let mut r = Nahoda(832);
        let s = Sit::nova(Some(&mut r));
        let mut g = Sit::nova(None);
        let u = vyrez(&zmensi(&krajina(16, 16, 0), None), &mut r, 0);
        s.beh(u.t, u.x.clone(), Some((&u, &mut g)));
        for i in 0..8 {
            let (j, &d) = g.vahy[i]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .unwrap();
            let f = |h: f32| {
                let mut a = s.clone();
                a.vahy[i][j] += h;
                u.ztrata(&a.beh(u.t, u.x.clone(), None)).0
            };
            let h = 0.001;
            let odhad = (f(h) - f(-h)) / (2. * h);
            assert!(
                (odhad - d).abs() < 0.0002 + 0.035 * d.abs(),
                "{i}: {odhad} vs {d}"
            );
        }
    }
    #[test]
    fn soubor() {
        let s = Sit::nova(Some(&mut Nahoda(5)));
        let mut data = s.uloz();
        let n = Sit::nacti(&data).unwrap();
        assert_eq!(data, n.uloz());
        let o = krajina(64, 48, 1);
        let mut a = maskuj(&o);
        let mut b = maskuj(&o);
        s.dokresli(&mut a, || Ok(())).unwrap();
        n.dokresli(&mut b, || Ok(())).unwrap();
        assert_eq!(a.obraz, b.obraz);
        assert_eq!(a.jistota, b.jistota);
        data[300] ^= 1;
        assert!(Sit::nacti(&data).is_none());
        assert!(Sit::nacti(&data[..50]).is_none());
    }
    #[test]
    fn zruseni_a_plny_obraz() {
        let o = krajina(64, 48, 1);
        let mut d = Doplneny {
            obraz: o.clone(),
            okraj: Default::default(),
            jistota: vec![255; o.data.len()],
        };
        let s = Sit::nova(None);
        s.dokresli(&mut d, || Ok(())).unwrap();
        assert_eq!(d.obraz, o);
        let zrus = || Err(jadro::Chyba::Zruseno);
        assert!(Sit::nauc(&[o], zrus, |_, _| {}).is_err());
        assert!(s.dokresli(&mut d, zrus).is_err());
    }

    #[test]
    fn klin() {
        let o = krajina(128, 96, 0);
        let mut d = Doplneny {
            obraz: o.clone(),
            okraj: Default::default(),
            jistota: vec![255; o.data.len()],
        };
        for y in 0..96 {
            for x in 128 - y / 8..128 {
                let p = 128 * y + x;
                d.jistota[p] = 0;
                d.obraz.data[p] = [f16::NAN; 4];
            }
        }
        let sit = Sit::nova(Some(&mut Nahoda(28)));
        sit.dokresli(&mut d, || Ok(())).unwrap();
        for (p, &j) in d.jistota.iter().enumerate() {
            if p % 128 >= 128 - p / 128 / 8 {
                assert!((1..=127).contains(&j));
                assert!(
                    d.obraz.data[p]
                        .iter()
                        .all(|v| v.is_finite() && *v >= f16::ZERO)
                );
            } else {
                assert_eq!(j, 255);
                assert_eq!(d.obraz.data[p], o.data[p]);
            }
        }
    }
    fn mereni(kroky: usize, w: u32) {
        let snimky: Vec<_> = (0..7).map(|k| krajina(320, 240, k)).collect();
        let start = Instant::now();
        let sit = Sit::trenuj(&snimky, || Ok(()), |_, _| {}, kroky).unwrap();
        eprintln!(
            "uceni {:?}, {} vah, aktivni {}",
            start.elapsed(),
            sit.vahy.iter().flatten().count(),
            sit.vahy[7].iter().any(|&z| z != 0.)
        );
        let o = krajina(w, w * 3 / 4, 8);
        let mut d = maskuj(&o);
        let mut b = maskuj(&o);
        let start = Instant::now();
        sit.dokresli(&mut d, || Ok(())).unwrap();
        eprintln!("{}x{} {:?}", w, o.vyska, start.elapsed());
        Sit::nova(None).dokresli(&mut b, || Ok(())).unwrap();
        let mut chyby = [0f64; 3];
        let w = w as usize;
        for p in 0..o.data.len() {
            let q = (p / w).max(w / 16) * w + (p % w).max(w / 16);
            if p == q {
                assert_eq!(d.obraz.data[p], o.data[p]);
                continue;
            }
            assert!((1..=127).contains(&d.jistota[p]));
            for (s, a) in
                chyby
                    .iter_mut()
                    .zip([barva(&o, q), barva(&b.obraz, p), barva(&d.obraz, p)])
            {
                for (x, y) in a.into_iter().zip(barva(&o, p)) {
                    *s += (x - y).powi(2) as f64
                }
            }
        }
        let db = |i: usize| 10. * (chyby[i] / chyby[2]).log10();
        eprintln!(
            "proti hrane {:.3} dB, proti hladkemu {:.3} dB",
            db(0),
            db(1)
        );
        assert!(db(0) >= 1.5);
    }
    #[test]
    fn obzor() {
        mereni(160, 320)
    }
    #[test]
    #[ignore]
    fn velky_snimek() {
        mereni(2400, 4000)
    }
}
