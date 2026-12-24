use half::f16;
use jadro::{Obraz, Vysledek};

fn rgb(o: &Obraz, i: usize) -> [f32; 3] {
    let [r, g, b, _] = o.data[i];
    [r, g, b].map(|x| {
        if x.is_finite() {
            f32::from(x).max(0.)
        } else {
            0.
        }
    })
}
fn maximum([r, g, b]: [f32; 3]) -> f32 {
    r.max(g).max(b)
}
fn median(a: &mut [f32]) -> f32 {
    *a.select_nth_unstable_by(a.len() / 2, f32::total_cmp).1
}

struct Vrstva {
    w: i32,
    h: i32,
    data: Vec<f32>,
    prah: f32,
}
impl Vrstva {
    fn nova(w: i32, h: i32, data: Vec<f32>) -> Self {
        let mut vzorek: Vec<_> = data
            .iter()
            .step_by(data.len().div_ceil(16384))
            .copied()
            .collect();
        let prah = median(&mut vzorek);
        Self { w, h, data, prah }
    }
    fn bod(&self, x: i32, y: i32) -> f32 {
        self.data[(y * self.w + x) as usize]
    }
    fn mensi(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut data = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let (i, j) = (x * 2, y * 2);
                data.push(
                    (self.bod(i, j)
                        + self.bod(i + 1, j)
                        + self.bod(i, j + 1)
                        + self.bod(i + 1, j + 1))
                        * 0.25,
                )
            }
        }
        Self::nova(w, h, data)
    }
    // Prahové bitmapy vyhodnocujeme jen na pravidelné síti.
    fn chyba(&self, b: &Self, dx: i32, dy: i32) -> f32 {
        let mut n = 0;
        let mut chyb = 0;
        let krok = (self.w.max(self.h) / 210).max(1) as usize;
        for y in ((-dy).max(0)..self.h - dy.max(0)).step_by(krok) {
            for x in ((-dx).max(0)..self.w - dx.max(0)).step_by(krok) {
                let u = self.bod(x, y) - self.prah;
                let v = b.bod(x + dx, y + dy) - b.prah;
                if u.abs() > 0.012 * self.prah && v.abs() > 0.012 * b.prah {
                    n += 1;
                    chyb += i32::from(u * v < 0.);
                }
            }
        }
        if n < 8 { 1. } else { chyb as f32 / n as f32 }
    }
}
fn pyramida(o: &Obraz) -> Vec<Vrstva> {
    let data = (0..o.data.len())
        .map(|i| {
            let [r, g, b] = rgb(o, i);
            0.2627 * r + 0.678 * g + 0.0593 * b
        })
        .collect();
    let mut v = vec![Vrstva::nova(o.sirka as i32, o.vyska as i32, data)];
    while let Some(a) = v.last() {
        if a.w.max(a.h) <= 128 || a.w.min(a.h) < 16 {
            break;
        }
        v.push(a.mensi());
    }
    v
}
fn posun(a: &[Vrstva], b: &[Vrstva]) -> (i32, i32) {
    let mut stred = (0, 0);
    for (i, (r, s)) in a.iter().zip(b).rev().enumerate() {
        let mut chyba = f32::INFINITY;
        let mut nej = (0, 0);
        let mx = (r.w * 3 + 99) / 100;
        let my = (r.h * 3 + 99) / 100;
        let k = if i == 0 { mx.max(my) } else { 2 };
        for dy in (2 * stred.1 - k).max(-my)..=(2 * stred.1 + k).min(my) {
            for dx in (2 * stred.0 - k).max(-mx)..=(2 * stred.0 + k).min(mx) {
                let e = r.chyba(s, dx, dy) + 0.000001 * (dx.abs() + dy.abs()) as f32;
                if e < chyba {
                    chyba = e;
                    nej = (dx, dy)
                }
            }
        }
        stred = nej;
    }
    stred
}
struct Snimek<'a> {
    o: &'a Obraz,
    dx: i32,
    dy: i32,
    pomer: f32,
}
impl Snimek<'_> {
    fn bod(&self, x: u32, y: u32) -> Option<[f32; 3]> {
        let x = x.wrapping_add_signed(self.dx);
        let y = y.wrapping_add_signed(self.dy);
        (x < self.o.sirka && y < self.o.vyska)
            .then(|| rgb(self.o, y as usize * self.o.sirka as usize + x as usize))
    }
    fn zpresni(&mut self, r: &Obraz, odhad: Option<f64>) {
        let mut vzorky = Vec::new();
        for i in (0..r.data.len()).step_by(r.data.len().div_ceil(32768)) {
            let Some(a) = self.bod((i % r.sirka as usize) as u32, (i / r.sirka as usize) as u32)
            else {
                continue;
            };
            let b = rgb(r, i);
            if maximum(a).max(maximum(b)) < 0.95 && maximum(a).min(maximum(b)) > 0.003 {
                vzorky.push(a.iter().sum::<f32>() / b.iter().sum::<f32>());
            }
        }
        let exif = odhad
            .filter(|x| x.is_finite() && x.abs() <= 20.)
            .map(|x| x.exp2() as f32);
        self.pomer = exif.unwrap_or(1.);
        if !vzorky.is_empty() {
            let m = median(&mut vzorky);
            let shoda = vzorky.iter().filter(|&&x| (x - m).abs() < 0.12 * m).count();
            if shoda * 2 >= vzorky.len()
                && exif.is_none_or(|e| (m / e).log2().abs() < 0.5 && vzorky.len() >= 8)
            {
                self.pomer = m
            }
        }
    }
}

fn vaha(a: f32, pomer: f32) -> f32 {
    // Rozptyl po přepočtu do měřítka reference. Čtecí a fotonový šum.
    let rezerva = ((0.95 - a) * 10.).clamp(0., 1.);
    rezerva * rezerva * pomer * pomer / (0.01 + a)
}
fn sluc(r: [f32; 3], dalsi: &[Snimek], x: u32, y: u32) -> [f16; 4] {
    let jas = maximum(r);
    let mut soucet = vaha(jas, 1.);
    let mut suma = r.map(|v| v * soucet);
    for s in dalsi {
        let Some(a) = s.bod(x, y) else { continue };
        let vrchol = maximum(a);
        if vrchol >= 0.95 {
            continue;
        }
        let mut w = vaha(vrchol, s.pomer);
        let b = a.map(|v| v / s.pomer);
        if jas < 0.95 {
            let rozdil = maximum(std::array::from_fn(|i| (b[i] - r[i]).abs()));
            let rozptyl = 0.000025 * ((jas + 0.01) + (vrchol + 0.01) / (s.pomer * s.pomer));
            let z = rozdil * rozdil / (16. * rozptyl);
            w /= 1. + z * z * z;
        }
        soucet += w;
        for i in 0..3 {
            suma[i] += b[i] * w
        }
    }
    let [r, g, b] = if soucet > 0. {
        suma.map(|v| v / soucet)
    } else {
        r
    };
    [
        f16::from_f32(r.min(65504.)),
        f16::from_f32(g.min(65504.)),
        f16::from_f32(b.min(65504.)),
        f16::ONE,
    ]
}

pub fn sluc_hdr(fotky: &[Obraz], ev: &[Option<f64>], reference: usize) -> Vysledek<Obraz> {
    let r = fotky.get(reference).ok_or(jadro::t!(
        "Chybí referenční fotografie HDR.",
        "The reference HDR photo is missing."
    ))?;
    let (w, h) = (r.sirka, r.vyska);
    if w.min(h) == 0
        || r.data.len() > i32::MAX as usize
        || fotky
            .iter()
            .any(|o| o.sirka != w || o.vyska != h || o.data.len() != w as usize * h as usize)
    {
        return Err(jadro::t!(
            "Fotografie HDR mají různé nebo neplatné rozměry.",
            "The HDR photos have mismatched or invalid dimensions."
        )
        .into());
    }
    if fotky.len() == 1 {
        return Ok(r.clone());
    }
    let hodnota = |i: usize| ev.get(i).copied().flatten();
    let dalsi = {
        let zaklad = pyramida(r);
        fotky
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != reference)
            .map(|(i, o)| {
                let (dx, dy) = posun(&zaklad, &pyramida(o));
                let mut s = Snimek {
                    o,
                    dx,
                    dy,
                    pomer: 1.,
                };
                s.zpresni(r, hodnota(i).zip(hodnota(reference)).map(|(a, b)| a - b));
                s
            })
            .collect::<Vec<_>>()
    };
    let mut data = vec![[f16::ZERO; 4]; r.data.len()];
    let pocet = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(12);
    let delka = data.len().div_ceil(pocet).max(8192);
    std::thread::scope(|vlakna| {
        for (i, cast) in data.chunks_mut(delka).enumerate() {
            let snimky = &dalsi;
            vlakna.spawn(move || {
                for (j, pixel) in cast.iter_mut().enumerate() {
                    let n = i * delka + j;
                    *pixel = sluc(
                        rgb(r, n),
                        snimky,
                        (n % w as usize) as u32,
                        (n / w as usize) as u32,
                    );
                }
            });
        }
    });
    Ok(Obraz::novy(w, h, data))
}
