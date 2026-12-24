use jadro::{JAS, Obraz};
use rayon::prelude::*;

#[derive(Clone, Debug)]
pub(crate) struct Bod {
    pub p: [f64; 2],
    pub bunka: usize,
    pub kod: [u64; 4],
}
#[derive(Clone, Debug, Default)]
pub struct Rysy {
    pub(crate) rozmer: [usize; 2],
    pub(crate) body: Vec<Bod>,
}

fn normalizuj(o: &Obraz, w: usize, h: usize) -> Vec<f32> {
    let mut jas: Vec<_> = o
        .data
        .par_chunks(8192)
        .flat_map_iter(|radky| {
            radky.iter().map(|p| {
                let y = p[0].to_f32() * JAS[0] + p[1].to_f32() * JAS[1] + p[2].to_f32() * JAS[2];
                (y.max(0.) + 0.0001).ln()
            })
        })
        .collect();
    // Integrální obraz v dvojité přesnosti kvůli odečítání v tmavých plochách.
    let s = w + 1;
    let mut sum = vec![[0.; 2]; s * (h + 1)];
    for y in 0..h {
        let mut r = [0.; 2];
        for x in 0..w {
            let v = jas[y * w + x] as f64;
            r[0] += v;
            r[1] += v * v;
            let i = y * s + x + 1;
            sum[i + s] = [sum[i][0] + r[0], sum[i][1] + r[1]];
        }
    }
    jas.par_chunks_mut(w).enumerate().for_each(|(y, radek)| {
        let a = y.saturating_sub(15);
        let b = (y + 16).min(h);
        for (x, v) in radek.iter_mut().enumerate() {
            let l = x.saturating_sub(15);
            let p = (x + 16).min(w);
            let [m, q] = [0, 1].map(|k| {
                (sum[b * s + p][k] - sum[b * s + l][k] - sum[a * s + p][k] + sum[a * s + l][k])
                    / ((b - a) * (p - l)) as f64
            });
            *v = ((*v as f64 - m) / ((q - m * m).max(0.).sqrt() + 0.05)) as f32;
        }
    });
    jas
}
fn vzorek(a: &[f32], w: usize, x: f32, y: f32) -> f32 {
    let i = y as usize * w + x as usize;
    let (u, v) = (x.fract(), y.fract());
    (a[i] * (1. - u) + a[i + 1] * u) * (1. - v) + (a[i + w] * (1. - u) + a[i + w + 1] * u) * v
}
// Oddělitelný binomický filtr, okraj při detekci vynecháme.
fn hlad<const N: usize>(a: &mut [[f32; N]], w: usize) {
    let mut b = vec![[0.; N]; a.len()];
    for (v, t) in b[2..].iter_mut().zip(a.windows(5)) {
        *v = std::array::from_fn(|k| {
            (t[0][k] + t[4][k] + 4. * (t[1][k] + t[3][k]) + 6. * t[2][k]) / 16.
        });
    }
    for (i, v) in a.iter_mut().enumerate().skip(2 * w).take(b.len() - 4 * w) {
        *v = std::array::from_fn(|k| {
            (b[i - 2 * w][k] + b[i + 2 * w][k] + 4. * (b[i - w][k] + b[i + w][k]) + 6. * b[i][k])
                / 16.
        });
    }
}
// Dvojnásobek menšího vlastního čísla lokálního tenzoru gradientů.
fn rohy(a: &[f32], w: usize) -> Vec<f32> {
    let mut t = vec![[0.; 3]; a.len()];
    for i in w..a.len() - w {
        let x = a[i + 1] - a[i - 1];
        let y = a[i + w] - a[i - w];
        t[i] = [x * x, x * y, y * y];
    }
    hlad(&mut t, w);
    hlad(&mut t, w);
    t.iter()
        .map(|&[x, b, y]| x + y - ((x - y) * (x - y) + 4. * b * b).sqrt())
        .collect()
}
// BRIEF natočený podle prvního momentu jasu v kruhu.
fn popis(a: &[f32], w: usize, x: f32, y: f32, vzor: &[[f32; 2]]) -> [u64; 4] {
    let mut u = 0.;
    let mut v = 0.;
    for j in -12..=12 {
        for i in -12..=12 {
            let r = 144 - i * i - j * j;
            if r > 0 {
                let z = vzorek(a, w, x + i as f32, y + j as f32) * r as f32;
                u += i as f32 * z;
                v += j as f32 * z;
            }
        }
    }
    let (s, c) = v.atan2(u).sin_cos();
    let bod = |[i, j]: [f32; 2]| vzorek(a, w, x + c * i - s * j, y + s * i + c * j);
    let mut kod = [0; 4];
    for (i, p) in vzor.as_chunks::<2>().0.iter().enumerate() {
        kod[i / 64] |= ((bod(p[0]) < bod(p[1])) as u64) << (i % 64);
    }
    kod
}
/// Najde body v lineárním obraze s delší stranou kolem 1024 bodů.
pub fn rysy(o: &Obraz) -> Rysy {
    let rozmer = [o.sirka as usize, o.vyska as usize];
    let [sw, sh] = rozmer;
    let mut body = Vec::new();
    if sw.min(sh) < 36 {
        return Rysy { rozmer, body };
    }
    let r = (sw as f64).hypot(sh as f64) * 0.5;
    let jas = normalizuj(o, sw, sh);
    let mut stav = 17u32;
    let mut nahoda = || {
        stav = stav.wrapping_mul(1664525).wrapping_add(1013904223);
        stav as f32 / u32::MAX as f32
    };
    let vzor: Vec<_> = (0..512)
        .map(|_| {
            let (s, c) = (nahoda() * std::f32::consts::TAU).sin_cos();
            let d = nahoda().sqrt() * 12.;
            [s * d, c * d]
        })
        .collect();
    let mut vrstvy: Vec<_> = [1., 1.4, 1.96]
        .into_par_iter()
        .map(|z: f32| {
            let w = (sw as f32 / z) as usize;
            let h = (sh as f32 / z) as usize;
            let mut a: Vec<_> = if z == 1. {
                jas.iter().map(|&v| [v]).collect()
            } else {
                (0..w * h)
                    .map(|i| [vzorek(&jas, sw, (i % w) as f32 * z, (i / w) as f32 * z)])
                    .collect()
            };
            hlad(&mut a, w);
            let a = a.into_flattened();
            let q = rohy(&a, w);
            let mut bunky = vec![Vec::new(); 192];
            for y in 15..h.saturating_sub(15) {
                for x in 15..w.saturating_sub(15) {
                    let i = y * w + x;
                    let m = q[i];
                    if m < 0.003
                        || m <= q[i - 1]
                        || m < q[i + 1]
                        || m <= q[i - w]
                        || m < q[i + w]
                        || [i - w - 1, i - w + 1, i + w - 1, i + w + 1]
                            .iter()
                            .any(|&j| q[j] > m)
                    {
                        continue;
                    }
                    let posun = |d: usize| {
                        0.5 * (q[i + d] - q[i - d]) / (2. * m - q[i + d] - q[i - d]).max(1e-8)
                    };
                    bunky[y * 12 / h * 16 + x * 16 / w].push((
                        m,
                        x as f32 + posun(1),
                        y as f32 + posun(w),
                    ));
                }
            }
            (a, w, z, bunky)
        })
        .collect();
    // Kvóty podle úrovně ponechají i jemné rohy vedle výrazných hrubých.
    for bunka in 0..192 {
        for (l, (a, w, z, bunky)) in vrstvy.iter_mut().enumerate() {
            let z = *z;
            let vyber = &mut bunky[bunka];
            vyber.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            for &(_, x, y) in vyber.iter().take([2, 2, 1][l]) {
                let p = [
                    ((x * z) as f64 + 0.5 - sw as f64 / 2.) / r,
                    ((y * z) as f64 + 0.5 - sh as f64 / 2.) / r,
                ];
                body.push(Bod {
                    p,
                    bunka,
                    kod: popis(a, *w, x, y, &vzor),
                });
            }
        }
    }
    Rysy { rozmer, body }
}
