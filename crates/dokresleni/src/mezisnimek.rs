use jadro::Obraz;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metoda {
    Pohyb,
    Zarovnani,
    Nejblizsi,
}

#[derive(Clone, Debug)]
pub struct Mezisnimek {
    pub obraz: Obraz,
    pub metoda: Metoda,
    /// Podíl bloků s obousměrně ověřeným pohybem.
    pub jistota: f32,
}

use half::f16;
use rayon::prelude::*;

const KROK: usize = 12;
type Bod = [f32; 2];

fn posun([x, y]: Bod, [u, v]: Bod, t: f32) -> Bod {
    [x + t * u, y + t * v]
}
fn rozdil(a: Bod, b: Bod) -> Bod {
    posun(a, b, -1.)
}
fn ctverec([x, y]: Bod) -> f32 {
    x * x + y * y
}

struct Jas {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

impl Jas {
    fn novy(w: usize, h: usize, f: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        let data = (0..w * h)
            .into_par_iter()
            .map(|i| f(i % w, i / w))
            .collect();
        Self { w, h, data }
    }
    fn bod(&self, [x, y]: Bod) -> f32 {
        self.data
            [(y.round() as usize).min(self.h - 1) * self.w + (x.round() as usize).min(self.w - 1)]
    }
    fn mensi(&self) -> Self {
        Self::novy(self.w.div_ceil(2), self.h.div_ceil(2), |x, y| {
            let i = 2 * (y * self.w + x);
            let j = i + usize::from(2 * x + 1 < self.w);
            let d = if 2 * y + 1 < self.h { self.w } else { 0 };
            (self.data[i] + self.data[j] + self.data[i + d] + self.data[j + d]) * 0.25
        })
    }
}

// Průměr před logaritmem. Rozměr i dosah hledání nezávisí na rozlišení exportu.
fn pyramida(o: &Obraz) -> [Jas; 3] {
    let (w, h) = (o.sirka as usize, o.vyska as usize);
    let s = (w.max(h) as f32 / 960.).max(1.);
    let (a, b) = (
        (w as f32 / s).round().max(1.) as usize,
        (h as f32 / s).round().max(1.) as usize,
    );
    let j = Jas::novy(a, b, |x, y| {
        let mut suma = 0.;
        let mut n = 0;
        for v in y * h / b..(y + 1) * h / b {
            for u in x * w / a..(x + 1) * w / a {
                suma += o.jas(u as u32, v as u32);
                n += 1;
            }
        }
        (suma.max(0.) / n as f32 + 0.001).ln()
    });
    let k = j.mensi();
    let m = k.mensi();
    [j, k, m]
}

/// Bloky, jejichž pohyb potvrdí i hledání v opačném směru.
fn shody(a: &[Jas; 3], b: &[Jas; 3], zacatek: Bod, stop: &dyn Fn() -> bool) -> Option<Vec<Shoda>> {
    let j = &a[0];
    let (w, h) = (j.w.div_ceil(KROK), j.h.div_ceil(KROK));
    let mut body = Vec::new();
    for start in (0..w * h).step_by(512) {
        if stop() {
            return None;
        }
        body.par_extend(
            (start..(start + 512).min(w * h))
                .into_par_iter()
                .filter_map(|i| {
                    let p = [i % w, i / w].map(|x| (x * KROK + KROK / 2) as f32);
                    let (d, c, v) = najdi(a, b, p, zacatek);
                    if v < 0.0004 || c > 0.45 * v + 0.0004 {
                        return None;
                    }
                    let q = posun(p, d, 1.);
                    if q[0] < 0. || q[1] < 0. || q[0] >= j.w as f32 || q[1] >= j.h as f32 {
                        return None;
                    }
                    let (e, _, _) = najdi(b, a, q, zacatek.map(|z| -z));
                    (ctverec(posun(d, e, 1.)) < 1.6).then_some(Shoda { p, d })
                }),
        );
    }
    Some(body)
}

/// Hrubý posun celého obrazu pro rychlé otočky, na které místní hledání nedosáhne.
/// Vrací nulu, pokud posun nevysvětlí obraz zřetelně lépe než stojící kamera.
fn velky_posun(a: &Jas, b: &Jas) -> Bod {
    let (a, b) = (a.mensi(), b.mensi());
    let (w, h) = (a.w as i32, a.h as i32);
    if w < 16 || h < 16 {
        return [0.; 2];
    }
    // Rozptyl rozdílu v překryvu, průměr nahradí změnu expozice.
    let cena = |u: i32, v: i32| {
        let (mut m, mut q, mut n) = (0., 0., 0.);
        for y in (0.max(-v)..h.min(h - v)).step_by(2) {
            let (i, j) = ((y * w) as usize, ((y + v) * w) as usize);
            for x in 0.max(-u)..w.min(w - u) {
                let z = a.data[i + x as usize] - b.data[j + (x + u) as usize];
                m += z;
                q += z * z;
                n += 1.;
            }
        }
        q / n - (m / n).powi(2)
    };
    let (du, dv) = (w * 3 / 4, h / 2);
    let (nej, u, v) = (-dv..=dv)
        .into_par_iter()
        .flat_map_iter(|v| (-du..=du).map(move |u| (u, v)))
        // Malý překryv se snáz shodne náhodou.
        .filter(|(u, v)| (w - u.abs()) * (h - v.abs()) * 5 >= w * h)
        .map(|(u, v)| (cena(u, v), u, v))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    // Do 32 bodů najde pohyb přesněji místní hledání.
    if u.abs().max(v.abs()) <= 4 || nej > 0.6 * cena(0, 0) {
        return [0.; 2];
    }
    [u as f32 * 8., v as f32 * 8.]
}

// Rozptyl rozdílu logaritmů potlačí změnu expozice.
fn najdi(a: &[Jas; 3], b: &[Jas; 3], p: Bod, zacatek: Bod) -> (Bod, f32, f32) {
    let mut d = zacatek.map(|z| z / 8.);
    let mut chyba = 0.;
    let mut kontrast = 0.;
    for k in (0..3).rev() {
        let s = 1 << k;
        let [x, y] = p.map(|v| (v / s as f32).round() as i32);
        let (a, b) = (&a[k], &b[k]);
        let krok = if k == 0 { 2 } else { 1 };
        let cti = |j: &Jas, x: i32, y: i32| {
            j.data[y.clamp(0, j.h as i32 - 1) as usize * j.w + x.clamp(0, j.w as i32 - 1) as usize]
        };
        let vzor: [f32; 49] = std::array::from_fn(|i| {
            cti(
                a,
                x + (i as i32 % 7 - 3) * krok,
                y + (i as i32 / 7 - 3) * krok,
            )
        });
        let prumer = vzor.iter().sum::<f32>() / 49.;
        kontrast = vzor.iter().map(|v| (v - prumer).powi(2)).sum::<f32>() / 49.;
        let z0 = zacatek.map(|z| z / s as f32);
        let cena = |u: i32, v: i32| {
            let (mut m, mut q) = (0., 0.);
            for j in 0..7 {
                let radek = (y + v + (j - 3) * krok).clamp(0, b.h as i32 - 1) as usize * b.w;
                for i in 0..7 {
                    let z = vzor[(j * 7 + i) as usize]
                        - b.data
                            [radek + (x + u + (i - 3) * krok).clamp(0, b.w as i32 - 1) as usize];
                    m += z;
                    q += z * z;
                }
            }
            let [i, j] = [u as f32 - z0[0], v as f32 - z0[1]];
            ((q - m * m / 49.) / 49.).max(0.) + 0.000002 * (i * i + j * j)
        };
        let [u, v] = d.map(|z| (z * 2.) as i32);
        let r = if k == 2 { 8 } else { 2 };
        d = z0.map(f32::round);
        chyba = cena(d[0] as i32, d[1] as i32);
        for j in v - r..=v + r {
            for i in u - r..=u + r {
                let c = cena(i, j);
                if c < chyba {
                    chyba = c;
                    d = [i as f32, j as f32];
                }
            }
        }
        if k == 0 && chyba > 0.0005 {
            let [u, v] = d.map(|z| z as i32);
            let vrchol = |l: f32, r: f32| {
                ((l - r) * 0.5 / (l + r - 2. * chyba).max(0.0001)).clamp(-0.5, 0.5)
            };
            d = posun(
                d,
                [
                    vrchol(cena(u - 1, v), cena(u + 1, v)),
                    vrchol(cena(u, v - 1), cena(u, v + 1)),
                ],
                1.,
            );
        }
    }
    (d, chyba, kontrast)
}

#[derive(Clone, Copy, Default)]
struct Shoda {
    p: Bod,
    d: Bod,
}

#[derive(Default, Clone, Copy)]
struct Kamera {
    posun: Bod,
    zoom: f32,
    otoceni: f32,
}
impl Kamera {
    fn tok(self, [x, y]: Bod) -> Bod {
        posun(
            self.posun,
            [
                x * self.zoom - y * self.otoceni,
                y * self.zoom + x * self.otoceni,
            ],
            1.,
        )
    }
    // Převod cílové souřadnice zpět na začátek dráhy.
    fn zpet(self, p: Bod, t: f32) -> Bod {
        let [x, y] = posun(p, self.posun, -t);
        let (a, b) = (1. + self.zoom * t, self.otoceni * t);
        let q = a * a + b * b;
        [(a * x + b * y) / q, (a * y - b * x) / q]
    }
}

// Podobnostní transformace s postupným potlačením odlehlých pohybů.
fn kamera(body: &[Shoda]) -> Kamera {
    let mut k = Kamera::default();
    for mez in [10000., 64., 9., 1., 0.25] {
        let vaha = |s: &Shoda| mez / (mez + ctverec(rozdil(s.d, k.tok(s.p))));
        let (mut p, mut d, mut n) = ([0.; 2], [0.; 2], 0.);
        for s in body {
            let w = vaha(s);
            p = posun(p, s.p, w);
            d = posun(d, s.d, w);
            n += w;
        }
        if n < 1. {
            break;
        }
        p = p.map(|x| x / n);
        d = d.map(|x| x / n);
        let (mut a, mut b, mut q) = (0., 0., 1.);
        for s in body {
            let w = vaha(s);
            let [x, y] = rozdil(s.p, p);
            let [u, v] = rozdil(s.d, d);
            a += w * (x * u + y * v);
            b += w * (x * v - y * u);
            q += w * (x * x + y * y);
        }
        k = Kamera {
            zoom: (a / q).clamp(-0.2, 0.2),
            otoceni: (b / q).clamp(-0.2, 0.2),
            ..Default::default()
        };
        k.posun = rozdil(d, k.tok(p));
    }
    k
}

fn zisk(a: &Jas, b: &Jas, k: Kamera) -> f32 {
    let mut z = Vec::new();
    for y in (0..a.h).step_by(3) {
        for x in (0..a.w).step_by(3) {
            let p = [x as f32, y as f32];
            let q = posun(p, k.tok(p), 1.);
            let (l, r) = (a.bod(p).exp() - 0.001, b.bod(q).exp() - 0.001);
            if (0.003..0.98).contains(&l)
                && (0.003..0.98).contains(&r)
                && q[0] >= 0.
                && q[1] >= 0.
                && q[0] < b.w as f32
                && q[1] < b.h as f32
            {
                z.push(r / l);
            }
        }
    }
    let n = z.len();
    if n < 8 {
        1.
    } else {
        z.select_nth_unstable_by(n / 2, f32::total_cmp)
            .1
            .clamp(0.0625, 16.)
    }
}

#[derive(Default, Clone, Copy)]
struct Uzel {
    d: Bod,
    vaha: f32,
    chraneny: bool,
}

// Roznesení ověřených shod do cílové mřížky. Přes jasovou hranu
// ani mezi nesouhlasícími vrstvami se zbytkový pohyb neprůměruje.
fn pole(a: &Jas, body: &[Shoda], k: Kamera, t: f32, w: usize, h: usize) -> Vec<Uzel> {
    let mut bunky = vec![Vec::new(); w * h];
    for s in body {
        let [x, y] = posun(s.p, s.d, t);
        bunky[(y as usize / KROK).min(h - 1) * w + (x as usize / KROK).min(w - 1)].push(s);
    }
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let p = [(x * KROK) as f32, (y * KROK) as f32];
            let jas = a.bod(k.zpet(p, t));
            let mut v = Vec::new();
            for j in y.saturating_sub(2)..=(y + 1).min(h - 1) {
                for u in x.saturating_sub(2)..=(x + 1).min(w - 1) {
                    for s in &bunky[j * w + u] {
                        let r = ctverec(rozdil(posun(s.p, s.d, t), p));
                        let cena = r + 80. * (a.bod(s.p) - jas).abs().min(1.);
                        v.push((cena, rozdil(s.d, k.tok(s.p))));
                    }
                }
            }
            let mut uzel = Uzel::default();
            if let Some(&(c, d)) = v.iter().min_by(|a, b| a.0.total_cmp(&b.0))
                && c < 360.
            {
                let mut n = 0.;
                for (r, e) in v {
                    if ctverec(rozdil(e, d)) < 4. {
                        let w = 1. / (25. + r);
                        n += w;
                        uzel.d = posun(uzel.d, e, w);
                    }
                }
                uzel.d = uzel.d.map(|x| x / n);
                if ctverec(uzel.d) < 0.09 || (ctverec(uzel.d) > 4. && n <= 1.01 / (25. + c)) {
                    uzel.d = [0.; 2];
                }
                uzel.vaha = 1.;
            }
            uzel
        })
        .collect()
}

// Rozdíly měříme v cíli jen po zarovnání kamery. Vidíme tak obě
// polohy předmětu, i když místní hledání našlo shodu jen pro jeho část.
fn oblasti(a: &Jas, b: &Jas, k: Kamera, t: f32, log_g: f32, uzly: &mut [Uzel]) {
    let w = a.w.div_ceil(KROK) + 1;
    let h = uzly.len() / w;
    let okoli = |i: usize, r: usize| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(r)..=(y + r).min(h - 1))
            .flat_map(move |v| (x.saturating_sub(r)..=(x + r).min(w - 1)).map(move |u| v * w + u))
    };
    let mut zmena = vec![false; uzly.len()];
    let mut nejiste = zmena.clone();
    let velky = |d| ctverec(d) > (KROK * KROK) as f32;
    for (i, uzel) in uzly.iter().enumerate() {
        let stred = [i % w, i / w].map(|x| (x * KROK) as f32);
        let chyba = |d| {
            let (mut suma, mut odchylka) = (0., 0.);
            for y in -3..3 {
                for x in -3..3 {
                    let p = posun(stred, [x as f32, y as f32], 2.);
                    let q = k.zpet(posun(p, d, -t), t);
                    let r = posun(posun(q, k.tok(q), 1.), d, 1.);
                    if [q, r]
                        .iter()
                        .any(|&[x, y]| x < 0. || y < 0. || x >= a.w as f32 || y >= a.h as f32)
                    {
                        continue;
                    }
                    let rozdil = (a.bod(q) + log_g - b.bod(r)).clamp(-0.6, 0.6);
                    suma += rozdil.abs();
                    odchylka += rozdil;
                }
            }
            (suma / 36., odchylka.abs() / 36.)
        };
        let (e, odchylka) = chyba([0.; 2]);
        // Výrazná textura může mít po zaokrouhlení velkou
        // absolutní chybu. Posun průměrného jasu ji odliší od zákrytu.
        zmena[i] = e > 0.12 || velky(uzel.d);
        nejiste[i] = (odchylka > 0.26 || (e > 0.1 && velky(uzel.d)))
            && (ctverec(uzel.d) < 0.25 || chyba(uzel.d).0 > 0.55 * e);
    }
    // Souvislou vrstvu s převahou ověřených shod zachováme.
    // Pro všechny ostatní oblasti je bližší originál vždy vlevo.
    let mut oblast = Vec::new();
    for i in 0..uzly.len() {
        if !zmena[i] {
            continue;
        }
        oblast.clear();
        oblast.push(i);
        zmena[i] = false;
        let (mut pocet, mut rychle) = (0, 0);
        let mut j = 0;
        while j < oblast.len() {
            let u = oblast[j];
            pocet += usize::from(nejiste[u]);
            rychle += usize::from(velky(uzly[u].d));
            for v in okoli(u, 1) {
                if zmena[v] {
                    zmena[v] = false;
                    oblast.push(v);
                }
            }
            j += 1;
        }
        if (pocet + rychle >= 2) && (pocet * 10 >= oblast.len() || oblast.len() < 64) {
            for &u in &oblast {
                for v in okoli(u, 2) {
                    uzly[v].chraneny = true;
                }
            }
        }
    }
    // Pole ořízneme až po průchodu všemi oblastmi, aby záleželo jen
    // na původních shodách. Zakážeme i vektory sahající dovnitř zvenku.
    for i in 0..uzly.len() {
        let zasahuje = |cas| {
            let [x, y] = posun(
                [(i % w) as f32, (i / w) as f32],
                uzly[i].d,
                cas / KROK as f32,
            );
            uzly[(y.round() as usize).min(h - 1) * w + (x.round() as usize).min(w - 1)].chraneny
        };
        if uzly[i].chraneny || zasahuje(-t) || zasahuje(1. - t) {
            uzly[i].d = [0.; 2];
        }
    }
}

fn vzorek(o: &Obraz, [x, y]: Bod) -> Option<[f32; 3]> {
    if x < -0.5 || y < -0.5 || x >= o.sirka as f32 - 0.5 || y >= o.vyska as f32 - 0.5 {
        return None;
    }
    let (u, v) = (x as u32, y as u32);
    let (dx, dy) = (x.max(0.).fract(), y.max(0.).fract());
    let (i, j) = ((u + 1).min(o.sirka - 1), (v + 1).min(o.vyska - 1));
    let (a, b, c, d) = (o.rgb(u, v), o.rgb(i, v), o.rgb(u, j), o.rgb(i, j));
    Some(std::array::from_fn(|k| {
        let l = a[k] + dx * (b[k] - a[k]);
        let r = c[k] + dx * (d[k] - c[k]);
        l + dy * (r - l)
    }))
}

// Přičteme vysoké frekvence bližšího originálu podle úbytku rozptylu
// při bilineárním čtení. Lokální rozsah zabrání světlým lemům.
fn detail(o: &Obraz, [x, y]: Bod, a: [f32; 3]) -> [f32; 3] {
    let (u, v) = (x.round() as u32, y.round() as u32);
    let ztrata = |x: f32| {
        let f = x.fract();
        1. - 2. * f * (1. - f)
    };
    let sila = 1. - ztrata(x) * ztrata(y);
    if sila < 0.01 || u == 0 || v == 0 || u + 1 >= o.sirka || v + 1 >= o.vyska {
        return a;
    }
    let stred = o.rgb(u, v);
    let okoli = [
        o.rgb(u - 1, v),
        o.rgb(u + 1, v),
        o.rgb(u, v - 1),
        o.rgb(u, v + 1),
    ];
    std::array::from_fn(|i| {
        let mut min = stred[i].min(a[i]);
        let mut max = stred[i].max(a[i]);
        let mut suma = 0.;
        for p in okoli {
            min = min.min(p[i]);
            max = max.max(p[i]);
            suma += p[i];
        }
        (a[i] + sila * (stred[i] - suma * 0.25)).clamp(min, max)
    })
}

/// Vytvoří snímek v čase t mezi levým (0) a pravým (1) originálem.
pub fn mezisnimek(l: &Obraz, r: &Obraz, t: f32, stop: &dyn Fn() -> bool) -> Option<Mezisnimek> {
    vytvor(l, r, t, stop, false)
}

/// Referenční průměr pro měření přínosu místního pohybu v příkladu dopocet.
#[doc(hidden)]
pub fn zarovnany_prumer(l: &Obraz, r: &Obraz) -> Obraz {
    vytvor(l, r, 0.5, &|| false, true).unwrap().obraz
}

fn vytvor(
    l: &Obraz,
    r: &Obraz,
    t: f32,
    stop: &dyn Fn() -> bool,
    prumer: bool,
) -> Option<Mezisnimek> {
    if stop() {
        return None;
    }
    let (l, r, t) = if t <= 0.5 { (l, r, t) } else { (r, l, 1. - t) };
    let nejblizsi = || {
        Some(Mezisnimek {
            obraz: l.clone(),
            metoda: Metoda::Nejblizsi,
            jistota: 0.,
        })
    };
    if t <= 0.
        || !t.is_finite()
        || l.sirka != r.sirka
        || l.vyska != r.vyska
        || l.data.is_empty()
        || l == r
    {
        return nejblizsi();
    }
    let a = pyramida(l);
    if stop() {
        return None;
    }
    let b = pyramida(r);
    let j = &a[0];
    let (w, h) = (j.w.div_ceil(KROK) + 1, j.h.div_ceil(KROK) + 1);
    let pocet = (w - 1) * (h - 1);
    let mut lem = 0.;
    let mut body = shody(&a, &b, [0.; 2], stop)?;
    // Rychlou otočku místní hledání nenajde. Hrubý posun přijmeme, jen když
    // ho potvrdí víc bodů, opakující se vzor totiž také láká k velkému posunu.
    if body.len() * 4 < pocet {
        let hruby = velky_posun(&a[2], &b[2]);
        if hruby != [0.; 2] {
            let jine = shody(&a, &b, hruby, stop)?;
            if jine.len() >= 12 && jine.len() * 2 > body.len() * 3 {
                body = jine;
                lem = 64.;
            }
        }
    }
    let kamera = if body.len() >= 4 {
        kamera(&body)
    } else {
        Kamera::default()
    };
    let g = zisk(j, &b[0], kamera);
    // Opakující se textura může projít i zpětnou kontrolou. Odchylku
    // ponecháme jen při zřetelně lepší shodě než u pohybu kamery.
    let log_g = g.ln();
    for s in &mut body {
        let d = kamera.tok(s.p);
        if ctverec(rozdil(d, s.d)) < 1. {
            continue;
        }
        let cena = |tok| {
            let mut suma = 0.;
            for y in -3..=3 {
                for x in -3..=3 {
                    let p = posun(s.p, [x as f32, y as f32], 2.);
                    suma += (j.bod(p) + log_g - b[0].bod(posun(p, tok, 1.)))
                        .abs()
                        .min(0.5);
                }
            }
            suma
        };
        if cena(s.d) + 0.6 >= 0.65 * cena(d) {
            s.d = d;
        }
    }
    let z = g.powf(t);
    let mut uzly = pole(j, &body, kamera, t, w, h);
    let jistota = body.len() as f32 / ((w - 1) * (h - 1)) as f32;
    let mistni = !prumer && jistota >= 0.08 && body.len() >= 4;
    if mistni {
        oblasti(j, &b[0], kamera, t, log_g, &mut uzly);
    }
    if !prumer && !mistni && body.len() < 4 {
        let shody = j
            .data
            .iter()
            .zip(&b[0].data)
            .filter(|(l, r)| (**l + log_g - **r).abs() < 0.12)
            .count();
        if (g - 1.).abs() < 0.002 || shody * 2 < j.data.len() {
            return nejblizsi();
        }
    }
    let (sx, sy) = (l.sirka as f32 / j.w as f32, l.vyska as f32 / j.h as f32);
    let puvodni = |[x, y]: Bod| [(x + 0.5) * sx - 0.5, (y + 0.5) * sy - 0.5];
    let mut obraz = Obraz::novy(l.sirka, l.vyska, vec![[f16::ONE; 4]; l.data.len()]);
    let sirka = l.sirka as usize;
    for (blok, radky) in obraz.data.chunks_mut(sirka * 128).enumerate() {
        if stop() {
            return None;
        }
        radky
            .par_chunks_mut(sirka)
            .enumerate()
            .for_each(|(y, radek)| {
                let y = blok * 128 + y;
                for (x, pixel) in radek.iter_mut().enumerate() {
                    let p = [(x as f32 + 0.5) / sx - 0.5, (y as f32 + 0.5) / sy - 0.5];
                    let [u, v] = p.map(|a| a.max(0.) / KROK as f32);
                    let i = v as usize * w + u as usize;
                    let (u, v) = (u.fract(), v.fract());
                    let rohy = [i, i + 1, i + w, i + w + 1];
                    let ochrana = |k: usize| if uzly[k].chraneny { 1. } else { 0. };
                    let maska = (1. - v) * ((1. - u) * ochrana(i) + u * ochrana(i + 1))
                        + v * ((1. - u) * ochrana(i + w) + u * ochrana(i + w + 1));
                    let maska = (2. * maska - 0.5).clamp(0., 1.);
                    let mistni = mistni && maska < 1.;
                    let mut stred = uzly[rohy[usize::from(u > 0.5) + 2 * usize::from(v > 0.5)]];
                    // Při střetu vrstev vedeme šev přednostně místem, kde
                    // obě volby dávají podobný jas a malý gradient.
                    if mistni
                        && rohy
                            .iter()
                            .any(|&k| ctverec(rozdil(uzly[k].d, stred.d)) > 4.)
                    {
                        let cena = |k: usize| {
                            let e = uzly[rohy[k]];
                            let q = kamera.zpet(posun(p, e.d, -t), t);
                            let jas = j.bod(q);
                            let gradient = (j.bod(posun(q, [1., 0.], 1.)) - jas).abs()
                                + (j.bod(posun(q, [0., 1.], 1.)) - jas).abs();
                            let chyba = (jas + log_g
                                - b[0].bod(posun(posun(q, kamera.tok(q), 1.), e.d, 1.)))
                            .abs();
                            ctverec([u - (k % 2) as f32, v - (k / 2) as f32])
                                + gradient.min(0.5)
                                + chyba.min(0.5)
                        };
                        let ceny = [0, 1, 2, 3].map(cena);
                        let k = (0..4).min_by(|&a, &b| ceny[a].total_cmp(&ceny[b])).unwrap();
                        stred = uzly[rohy[k]];
                    }
                    let mut d = [0.; 2];
                    if mistni && stred.vaha > 0. {
                        let mut n = 0.;
                        for (k, vaha) in [
                            (i, (1. - u) * (1. - v)),
                            (i + 1, u * (1. - v)),
                            (i + w, (1. - u) * v),
                            (i + w + 1, u * v),
                        ] {
                            let e = uzly[k];
                            if e.vaha > 0. && ctverec(rozdil(e.d, stred.d)) < 4. {
                                d = posun(d, e.d, vaha);
                                n += vaha;
                            }
                        }
                        if n > 0. {
                            d = d.map(|x| x / n);
                        } else {
                            d = stred.d;
                        }
                    }
                    d = d.map(|x| x * (1. - maska));
                    let q = kamera.zpet(posun(p, d, -t), t);
                    let pa = puvodni(q);
                    let pb = puvodni(posun(posun(q, kamera.tok(q), 1.), d, 1.));
                    let a = vzorek(l, pa).map(|p| if prumer { p } else { detail(l, pa, p) });
                    let b = vzorek(r, pb).map(|p| p.map(|c| c / g));
                    let barva = match (a, b) {
                        (Some(a), Some(b)) => {
                            let max = |p: [f32; 3]| p.into_iter().fold(0., f32::max);
                            let (ma, mb) = (max(a), max(b));
                            let chyba = (0..3).map(|i| (a[i] - b[i]).abs()).fold(0., f32::max);
                            let mez = 0.005 + 0.09 * ma.max(mb);
                            let podil = if prumer {
                                0.5
                            } else if ma >= 0.995 && mb * g < 0.98 && mb >= ma * 0.95 {
                                1.
                            } else if mb * g >= 0.995 || stred.vaha == 0. || !mistni {
                                0.
                            } else {
                                t * 0.22 * (1. - chyba / mez).max(0.)
                            };
                            let podil = (1. - maska) * podil;
                            // Po rychlé otočce navazuje na okraj jednoho snímku druhý.
                            let podil = if lem > 0. {
                                let kraj = |[x, y]: Bod| {
                                    x.min(y)
                                        .min(j.w as f32 - 1. - x)
                                        .min(j.h as f32 - 1. - y)
                                        .max(0.)
                                };
                                let c = kraj(posun(posun(q, kamera.tok(q), 1.), d, 1.));
                                podil.max(1. - kraj(q) / lem).min((c / lem).min(1.))
                            } else {
                                podil
                            };
                            std::array::from_fn(|i| a[i] + podil * (b[i] - a[i]))
                        }
                        (Some(a), _) => a,
                        (_, Some(b)) => b,
                        _ => l.rgb(x as u32, y as u32),
                    };
                    for i in 0..3 {
                        pixel[i] = f16::from_f32((barva[i] * z).clamp(-65504., 65504.));
                    }
                }
            });
    }
    Some(Mezisnimek {
        obraz,
        metoda: if mistni {
            Metoda::Pohyb
        } else {
            Metoda::Zarovnani
        },
        jistota,
    })
}

#[cfg(test)]
mod testy {
    use super::*;
    fn scena(w: u32, t: f32, druh: u8) -> Obraz {
        Obraz::z_funkce(w, w * 3 / 4, |x, y| {
            let s = 480. / w as f32;
            let (mut x, mut y) = ((x as f32 + 0.5) * s - 240., (y as f32 + 0.5) * s - 180.);
            if druh == 1 {
                let (u, v) = (0.065 * t).sin_cos();
                (x, y) = (
                    (v * x + u * y) / (1. + 0.05 * t),
                    (v * y - u * x) / (1. + 0.05 * t),
                );
            } else {
                x -= if druh == 2 && y > 0. {
                    -12. * t
                } else {
                    16. * t
                };
                if druh == 0 {
                    y -= 6. * t;
                }
            }
            let a = 0.4
                + 0.13 * (x * 0.17 + y * 0.053).sin()
                + 0.12 * (y * 0.28 - x * 0.04).cos()
                + 0.08 * ((x * x + y * y) * 0.0009).sin()
                + 0.06 * (x * 0.41 - y * 0.36).sin();
            [a; 3]
        })
    }

    fn chyba(a: &Obraz, b: &Obraz) -> f32 {
        let mut e = 0.;
        let mut n = 0.;
        for y in 12..a.vyska - 12 {
            for x in 12..a.sirka - 12 {
                e += (a.jas(x, y) - b.jas(x, y)).powi(2);
                n += 1.;
            }
        }
        (e / n).sqrt()
    }
    fn pokus(druh: u8) {
        let (a, b, c) = (
            scena(480, 0., druh),
            scena(480, 1., druh),
            scena(480, 0.5, druh),
        );
        let m = mezisnimek(&a, &b, 0.5, &|| false).unwrap();
        let e = chyba(&m.obraz, &c);
        eprintln!(
            "scéna {druh}: RMSE {e:.5}, nejbližší {:.5}, jistota {:.3}",
            chyba(&a, &c),
            m.jistota
        );
        assert_eq!(m.metoda, Metoda::Pohyb);
        assert!(e < 0.05);
    }
    #[test]
    fn posun() {
        pokus(0)
    }
    /// Rychlá otočka dronu posune obraz o polovinu a ve snímcích zbyde jen část společná.
    #[test]
    fn posun_pres_polovinu_obrazu() {
        let sum = |x: i64, y: i64| {
            let n = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u32;
            let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
            (n >> 16) as f32 / 65_535.
        };
        // Hladké skvrny dvou velikostí, které se nikde neopakují.
        let krajina = |x: i64, y: i64| {
            [(37, 0.55), (11, 0.35)]
                .iter()
                .map(|&(d, k)| {
                    let (a, b) = (x.div_euclid(d), y.div_euclid(d));
                    let [u, v] = [x.rem_euclid(d), y.rem_euclid(d)].map(|t| t as f32 / d as f32);
                    let r = |i, j| sum(a + i + 1000 * d, b + j);
                    let h = r(0, 0) * (1. - u) + r(1, 0) * u;
                    let s = r(0, 1) * (1. - u) + r(1, 1) * u;
                    k * (h * (1. - v) + s * v)
                })
                .sum::<f32>()
        };
        let snimek =
            |d: i64| Obraz::z_funkce(480, 270, |x, y| [krajina(x as i64 + d, y as i64); 3]);
        let m = mezisnimek(&snimek(0), &snimek(240), 0.5, &|| false)
            .unwrap()
            .obraz;
        let ma = snimek(120);
        let chyba = |o: &Obraz| {
            let mut s = 0.;
            for y in 20..250 {
                for x in 140..340 {
                    s += (o.jas(x, y) - ma.jas(x, y)).abs();
                }
            }
            s / (230. * 200.)
        };
        assert!(
            chyba(&m) < 0.25 * chyba(&snimek(0)),
            "{} {}",
            chyba(&m),
            chyba(&snimek(0))
        );
    }
    #[test]
    fn otoceni_a_zoom() {
        pokus(1)
    }
    #[test]
    fn vrstvy() {
        pokus(2)
    }
    #[test]
    fn velikost() {
        let m = |w| {
            mezisnimek(&scena(w, 0., 1), &scena(w, 1., 1), 0.5, &|| false)
                .unwrap()
                .obraz
        };
        let a = m(960);
        let b = Obraz::z_funkce(480, 360, |x, y| {
            [[(0, 0), (0, 1), (1, 0), (1, 1)]
                .iter()
                .map(|(i, j)| a.jas(2 * x + i, 2 * y + j))
                .sum::<f32>()
                * 0.25; 3]
        });
        let e = chyba(&b, &m(480));
        eprintln!("poloviční rozlišení RMSE {e:.5}");
        assert!(e < 0.035);
    }
    #[test]
    fn objekt() {
        let auto = |u| {
            Obraz::z_funkce(240, 160, |x, y| {
                if (u..u + 12).contains(&x) && (64..74).contains(&y) {
                    [0.9; 3]
                } else {
                    [0.2; 3]
                }
            })
        };
        let m = mezisnimek(&auto(50), &auto(140), 0.5, &|| false).unwrap();
        assert_eq!(m.obraz, auto(50));
        let s = |t, u| {
            let mut o = scena(480, t, 0);
            for p in &mut o.data {
                for c in &mut p[..3] {
                    *c = f16::from_f32(c.to_f32() * 0.4);
                }
            }
            for y in 120..132 {
                for x in u..u + 12 {
                    o.data[y * 480 + x] = [f16::ONE; 4];
                }
            }
            o
        };
        let m = mezisnimek(&s(0., 100usize), &s(1., 300usize), 0.5, &|| false).unwrap();
        assert_eq!(m.metoda, Metoda::Pohyb);
        let mut pocet = 0;
        for y in 0..360 {
            for x in 0..480 {
                let jas = m.obraz.jas(x, y);
                if jas > 0.4 {
                    assert!((90..140).contains(&x) && jas > 0.9, "{x} {y} {jas}");
                    pocet += 1;
                }
            }
        }
        assert_eq!(pocet, 144);
    }

    // Po zmenšení na analytickou mřížku je posun 30 px v dosahu hledání.
    // Částečné shody na trupu by tak mohly odtrhnout veslaře.
    fn over_lode(lode: &[(i32, i32, i32)], odlesky: bool) {
        let snimek = |cas: i32| {
            Obraz::z_funkce(1920, 360, |x, y| {
                let sum = |i: u32| {
                    let n = i.wrapping_mul(2654435761);
                    (n ^ (n >> 15)).wrapping_mul(2246822519) as f32 / u32::MAX as f32
                };
                for &(u, v, d) in lode {
                    let (a, b) = (x as i32 - u - cas * d, y as i32 - v);
                    if (23..28).contains(&a) && (-45..0).contains(&b) {
                        return [0.015; 3];
                    }
                    if (0..120).contains(&a) && (0..40).contains(&b) {
                        return [
                            0.55 + 0.4 * sum((a / 4 + 30 * (b / 4)) as u32),
                            0.06,
                            if d > 0 { 0.1 } else { 0.4 },
                        ];
                    }
                }
                let i = x + 1920 * y;
                if odlesky && (70..290).contains(&y) && sum(i + 400000 * (1 + cas as u32)) > 0.97 {
                    return [1.; 3];
                }
                let voda = 0.18 + 0.22 * sum(i);
                [voda * 0.7, voda, voda + 0.1]
            })
        };
        let (a, b) = (snimek(0), snimek(1));
        let pocet = |o: &Obraz| {
            o.data
                .iter()
                .filter(|p| p[0].to_f32() > 0.5 && p[1].to_f32() < 0.12)
                .count()
        };
        for (t, vzor) in [(0.5, &a), (0.75, &b)] {
            let m = mezisnimek(&a, &b, t, &|| false).unwrap();
            assert!(pocet(&m.obraz).abs_diff(pocet(vzor)) * 10 <= pocet(vzor));
            for &(u, v, d) in lode {
                for y in v - 45..v + 40 {
                    for x in u.min(u + d).max(0)..(u.max(u + d) + 120).min(1920) {
                        let rgb = |o: &Obraz| o.rgb(x as u32, y as u32);
                        let chyba = rgb(&m.obraz)
                            .into_iter()
                            .zip(rgb(vzor))
                            .map(|(a, b)| (a - b).abs())
                            .fold(0., f32::max);
                        assert!(chyba < 0.015, "{x} {y} t={t} chyba={chyba}");
                    }
                }
            }
        }
    }

    #[test]
    fn lod_s_veslarem() {
        for odlesky in [false, true] {
            over_lode(&[(210, 160, 60)], odlesky);
        }
    }

    #[test]
    fn krizeni_lodi() {
        over_lode(&[(210, 150, 60), (290, 198, -60)], true);
    }

    #[test]
    fn lod_opousti_zaber() {
        over_lode(&[(1790, 160, 60)], true);
    }

    #[test]
    fn expozice_a_slunce() {
        let f = |g: f32| {
            Obraz::z_funkce(64, 64, |x, y| {
                [if (27..37).contains(&x) && (27..37).contains(&y) {
                    (0.7 * g).min(1.)
                } else {
                    0.15 * g
                }; 3]
            })
        };
        let m = mezisnimek(&f(2.), &f(1.), 0.5, &|| false).unwrap();
        assert!((m.obraz.jas(1, 1) - 0.15 * 2f32.sqrt()).abs() < 0.002);
        assert!((m.obraz.jas(30, 30) - 0.7 * 2f32.sqrt()).abs() < 0.003);
    }
    #[test]
    fn sum() {
        let f = |s: u32| {
            Obraz::z_funkce(256, 256, |x, y| {
                let n = (x + 256 * y + s).wrapping_mul(2654435761);
                [0.3 + 0.04
                    * ((n ^ (n >> 15)).wrapping_mul(2246822519) as f32 / u32::MAX as f32 - 0.5);
                    3]
            })
        };
        let a = f(0);
        let m = mezisnimek(&a, &f(123456), 0.5, &|| false).unwrap();
        let b = Obraz::z_funkce(256, 256, |_, _| [0.3; 3]);
        let pomer = chyba(&m.obraz, &b) / chyba(&a, &b);
        eprintln!("poměr šumu {pomer:.4}");
        assert!((0.85..1.15).contains(&pomer));
    }
    #[test]
    fn zrno_pri_pohybu() {
        let f = |d: u32| {
            Obraz::z_funkce(480, 360, |x, y| {
                let n = (x + 480 * y + d * 12345).wrapping_mul(2654435761);
                let sum = 0.03
                    * ((n ^ (n >> 15)).wrapping_mul(2246822519) as f32 / u32::MAX as f32 - 0.5);
                let u = x as f32 - d as f32;
                let v = y as f32 - d as f32;
                let vzor = if y < 180 {
                    0.1 * (u * 0.23 + v * 0.11).sin()
                        + 0.08 * (v * 0.37).cos()
                        + 0.04 * ((u * u + v * v) * 0.0007).sin()
                } else {
                    0.
                };
                [0.3 + vzor + sum; 3]
            })
        };
        let a = f(0);
        let m = mezisnimek(&a, &f(5), 0.5, &|| false).unwrap();
        assert_eq!(m.metoda, Metoda::Pohyb);
        let rozptyl = |o: &Obraz| {
            o.data[480 * 200..480 * 340]
                .iter()
                .map(|p| (p[0].to_f32() - 0.3).powi(2))
                .sum::<f32>()
        };
        let pomer = (rozptyl(&m.obraz) / rozptyl(&a)).sqrt();
        eprintln!("zrno při pohybu {pomer:.4}");
        assert!((0.85..1.15).contains(&pomer));
    }
    #[test]
    fn kraje_a_stop() {
        let (a, b) = (scena(64, 0., 0), scena(64, 1., 0));
        for (t, c) in [(0., &a), (1., &b)] {
            assert_eq!(mezisnimek(&a, &b, t, &|| false).unwrap().obraz, *c);
        }
        assert_eq!(mezisnimek(&a, &a, 0.4, &|| false).unwrap().obraz, a);
        assert_eq!(
            mezisnimek(&a, &scena(128, 1., 0), 0.4, &|| false)
                .unwrap()
                .obraz,
            a
        );
        let n = std::cell::Cell::new(0);
        assert!(
            mezisnimek(&a, &b, 0.5, &|| {
                n.set(n.get() + 1);
                n.get() == 2
            })
            .is_none()
        );
    }
    #[test]
    #[ignore = "měření v release"]
    fn rychlost() {
        let (a, b) = (scena(6000, 0., 1), scena(6000, 1., 1));
        let mut a = a;
        let mut b = b;
        for o in [&mut a, &mut b] {
            o.vyska = 4000;
            o.data.truncate(24000000);
        }
        let start = std::time::Instant::now();
        let m = mezisnimek(&a, &b, 0.5, &|| false).unwrap();
        eprintln!(
            "24 MP {:?} {:?} {:.3}",
            start.elapsed(),
            m.metoda,
            m.jistota
        );
    }
}
