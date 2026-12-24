use jadro::{JAS, Oblast, Obraz};

#[derive(Clone, Debug, Default)]
pub struct Mereni {
    pub median: f64,
    pub prepaly: f64,
    pub platnost: f64,
    pub barva: [f64; 2],
    pub dlazdice: Vec<Dlazdice>,
}

/// Pořadí složek je log₂ jasu, log₂ R/G a log₂ B/G.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dlazdice {
    pub hodnoty: [f32; 3],
    pub vahy: [f32; 3],
}

fn orezany(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.;
    }
    v.sort_unstable_by(f32::total_cmp);
    let okraj = v.len() / 10;
    let stred = &v[okraj..v.len() - okraj];
    stred.iter().sum::<f32>() / stred.len() as f32
}

pub fn zmer(obraz: &Obraz, oblasti: &[Oblast]) -> Mereni {
    let mut m = Mereni::default();
    let (w, h) = (obraz.sirka as usize, obraz.vyska as usize);
    if w == 0 || h == 0 || w * h != obraz.data.len() {
        return m;
    }
    let mut celkem = 0.;
    let mut vzorky: [Vec<f32>; 3] = Default::default();
    for &[x, y, u, v] in oblasti {
        if ![x, y, u, v].into_iter().all(f32::is_finite) {
            continue;
        }
        let kraj = |a: f32, d: usize| (a.clamp(0., 1.) as f64 * d as f64).round() as usize;
        let (x, y, u, v) = (kraj(x, w), kraj(y, h), kraj(u, w), kraj(v, h));
        if u <= x || v <= y {
            continue;
        }
        // Pevné pozice i pro jediný pixel. Průměrování v lineárním světle
        // omezuje počet logaritmů na 256 × 144 v každé oblasti.
        let hranice = |i: usize, zac: usize, d: usize, n: usize| {
            let a = zac + i * d / n;
            (a, (zac + (i + 1) * d / n).max(a + 1))
        };
        for j in 0..18 {
            let (t, b) = hranice(j, y, v - y, 18);
            for i in 0..32 {
                let (l, r) = hranice(i, x, u - x, 32);
                for s in &mut vzorky {
                    s.clear()
                }
                let nx = (r - l).min(8);
                let ny = (b - t).min(8);
                let mut platnych = 0;
                for sy in 0..ny {
                    let (ya, yb) = hranice(sy, t, b - t, ny);
                    for sx in 0..nx {
                        let (xa, xb) = hranice(sx, l, r - l, nx);
                        let mut rgb = [0.; 3];
                        let mut pocet = 0;
                        // U malých obrazů některé dlaždice sdílejí pixel.
                        // Do statistik původních bodů jej započteme jen jednou.
                        let pocitat =
                            x + (i + 1) * (u - x) / 32 > l && y + (j + 1) * (v - y) / 18 > t;
                        for py in ya..yb {
                            for px in xa..xb {
                                let p = obraz.rgb(px as u32, py as u32);
                                let jas = p[0] * JAS[0] + p[1] * JAS[1] + p[2] * JAS[2];
                                if pocitat {
                                    celkem += 1.;
                                    if jas.is_finite() && jas >= 0.98 {
                                        m.prepaly += 1.
                                    }
                                }
                                if !(1. / 1024. ..0.98).contains(&jas) {
                                    continue;
                                }
                                if pocitat {
                                    m.platnost += 1.
                                }
                                pocet += 1;
                                for c in 0..3 {
                                    rgb[c] += p[c]
                                }
                            }
                        }
                        if pocet == 0 {
                            continue;
                        }
                        platnych += pocet;
                        let [a, g, d] = rgb.map(|s| s / pocet as f32);
                        let jas = a * JAS[0] + g * JAS[1] + d * JAS[2];
                        vzorky[0].push(jas.log2());
                        if g > 0. {
                            if a > 0. {
                                vzorky[1].push((a / g).log2())
                            }
                            if d > 0. {
                                vzorky[2].push((d / g).log2())
                            }
                        }
                    }
                }
                let pokryti = platnych as f32 / ((r - l) * (b - t)) as f32;
                m.dlazdice.push(Dlazdice {
                    vahy: std::array::from_fn(|c| {
                        pokryti * vzorky[c].len() as f32 / vzorky[0].len().max(1) as f32
                    }),
                    hodnoty: std::array::from_fn(|c| orezany(&mut vzorky[c])),
                });
            }
        }
    }
    if m.dlazdice.is_empty() {
        return zmer(obraz, &[[0., 0., 1., 1.]]);
    }
    m.platnost /= celkem;
    m.prepaly /= celkem;
    let mediany: [f64; 3] = std::array::from_fn(|c| {
        let mut v: Vec<_> = m
            .dlazdice
            .iter()
            .filter(|d| d.vahy[c] > 0.)
            .map(|d| d.hodnoty[c])
            .collect();
        if v.is_empty() {
            return 0.;
        }
        let i = v.len() / 2;
        *v.select_nth_unstable_by(i, f32::total_cmp).1 as f64
    });
    m.median = mediany[0];
    m.barva = [mediany[1], mediany[2]];
    m
}

#[test]
fn male_a_vadne() {
    for (p, platnost, prepaly) in [
        (0., 0., 0.),
        (1., 0., 1.),
        (f32::NAN, 0., 0.),
        (0.25, 1., 0.),
    ] {
        let m = zmer(&Obraz::z_funkce(1, 1, |_, _| [p; 3]), &[[f32::NAN; 4]]);
        assert_eq!((m.platnost, m.prepaly), (platnost, prepaly));
        assert!(m.median.is_finite());
    }
}

#[test]
fn podily() {
    for w in [3, 1023] {
        let obraz = Obraz::z_funkce(w, 9, |x, _| {
            [match x % 3 {
                0 => 0.,
                1 => 0.25,
                _ => 1.,
            }; 3]
        });
        let m = zmer(&obraz, &[]);
        assert_eq!(m.platnost, 1. / 3.);
        assert_eq!(m.prepaly, 1. / 3.);
        assert!((m.median + 2.).abs() < 1e-5);
    }
}
