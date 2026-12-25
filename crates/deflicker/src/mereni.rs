use crate::MaskaNebe;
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

fn orezany(v: &mut [(f32, f64)], vazeny: bool) -> f32 {
    if v.is_empty() {
        return 0.;
    }
    v.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    if vazeny {
        let celkem = v.iter().map(|&(_, w)| w).sum::<f64>();
        let (od, do_) = (celkem * 0.1, celkem * 0.9);
        let mut poloha = 0.0_f64;
        let mut soucet = 0.;
        for &(hodnota, vaha) in v.iter() {
            let dalsi = poloha + vaha;
            let cast = (dalsi.min(do_) - poloha.max(od)).max(0.);
            soucet += cast * f64::from(hodnota);
            poloha = dalsi;
        }
        return (soucet / (do_ - od)) as f32;
    }
    let okraj = v.len() / 10;
    let stred = &v[okraj..v.len() - okraj];
    stred.iter().map(|&(hodnota, _)| hodnota).sum::<f32>() / stred.len() as f32
}

pub fn zmer(obraz: &Obraz, oblasti: &[Oblast]) -> Mereni {
    zmer_vazene(obraz, oblasti, None)
}

/// Změří jas a barvu v masce přepočtené na rozměr obrazu.
pub fn zmer_s_maskou(obraz: &Obraz, maska: &MaskaNebe) -> Mereni {
    let (mw, mh) = (maska.sirka as usize, maska.vyska as usize);
    if mw == 0 || mh == 0 || mw.checked_mul(mh) != Some(maska.vahy.len()) {
        return Mereni::default();
    }
    let osa = |i: usize, d: u32, n: usize| {
        let p = ((i as f64 + 0.5) * n as f64 / f64::from(d) - 0.5).clamp(0., (n - 1) as f64);
        let a = p as usize;
        (a, (a + 1).min(n - 1), (p - a as f64) as f32)
    };
    let vaha = |x, y| {
        let (l, r, u) = osa(x, obraz.sirka, mw);
        let (t, b, v) = osa(y, obraz.vyska, mh);
        let bod = |x, y| {
            let w: f32 = maska.vahy[y * mw + x];
            if w.is_finite() { w.clamp(0., 1.) } else { 0. }
        };
        let radek = |y| bod(l, y) * (1. - u) + bod(r, y) * u;
        radek(t) * (1. - v) + radek(b) * v
    };
    zmer_vazene(obraz, &[[0., 0., 1., 1.]], Some(&vaha))
}

fn zmer_vazene(
    obraz: &Obraz,
    oblasti: &[Oblast],
    vaha: Option<&dyn Fn(usize, usize) -> f32>,
) -> Mereni {
    let mut m = Mereni::default();
    let (w, h) = (obraz.sirka as usize, obraz.vyska as usize);
    if w == 0 || h == 0 || w * h != obraz.data.len() {
        return m;
    }
    let mut celkem = 0.;
    let mut vzorky: [Vec<(f32, f64)>; 3] = Default::default();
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
                let mut platnych = 0.;
                for sy in 0..ny {
                    let (ya, yb) = hranice(sy, t, b - t, ny);
                    for sx in 0..nx {
                        let (xa, xb) = hranice(sx, l, r - l, nx);
                        let mut rgb = [0.; 3];
                        let mut pocet = 0.;
                        // U malých obrazů některé dlaždice sdílejí pixel.
                        // Do statistik původních bodů jej započteme jen jednou.
                        let pocitat =
                            x + (i + 1) * (u - x) / 32 > l && y + (j + 1) * (v - y) / 18 > t;
                        for py in ya..yb {
                            for px in xa..xb {
                                let w = vaha.map_or(1., |f| f(px, py));
                                if w == 0. {
                                    continue;
                                }
                                let p = obraz.rgb(px as u32, py as u32);
                                let jas = p[0] * JAS[0] + p[1] * JAS[1] + p[2] * JAS[2];
                                if pocitat {
                                    celkem += f64::from(w);
                                    if jas.is_finite() && jas >= 0.98 {
                                        m.prepaly += f64::from(w)
                                    }
                                }
                                if !(1. / 1024. ..0.98).contains(&jas) {
                                    continue;
                                }
                                if pocitat {
                                    m.platnost += f64::from(w)
                                }
                                pocet += f64::from(w);
                                for c in 0..3 {
                                    rgb[c] += p[c] * w
                                }
                            }
                        }
                        if pocet == 0. {
                            continue;
                        }
                        platnych += pocet;
                        let [a, g, d] = rgb.map(|s| s / pocet as f32);
                        let jas = a * JAS[0] + g * JAS[1] + d * JAS[2];
                        vzorky[0].push((jas.log2(), pocet));
                        if g > 0. {
                            if a > 0. {
                                vzorky[1].push(((a / g).log2(), pocet))
                            }
                            if d > 0. {
                                vzorky[2].push(((d / g).log2(), pocet))
                            }
                        }
                    }
                }
                let pokryti = platnych as f32 / ((r - l) * (b - t)) as f32;
                m.dlazdice.push(Dlazdice {
                    vahy: std::array::from_fn(|c| {
                        if vaha.is_some() {
                            (vzorky[c].iter().map(|&(_, w)| w).sum::<f64>()
                                / ((r - l) * (b - t)) as f64) as f32
                        } else {
                            pokryti * vzorky[c].len() as f32 / vzorky[0].len().max(1) as f32
                        }
                    }),
                    hodnoty: std::array::from_fn(|c| orezany(&mut vzorky[c], vaha.is_some())),
                });
            }
        }
    }
    if m.dlazdice.is_empty() {
        return zmer(obraz, &[[0., 0., 1., 1.]]);
    }
    if celkem == 0. {
        return m;
    }
    m.platnost /= celkem;
    m.prepaly /= celkem;
    let mediany: [f64; 3] = std::array::from_fn(|c| {
        if vaha.is_some() {
            let mut hodnoty: Vec<_> = m
                .dlazdice
                .iter()
                .filter(|d| d.vahy[c] > 0.)
                .map(|d| (d.hodnoty[c], f64::from(d.vahy[c])))
                .collect();
            hodnoty.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let polovina = hodnoty.iter().map(|&(_, w)| w).sum::<f64>() / 2.;
            let mut soucet = 0.;
            for (hodnota, w) in hodnoty {
                soucet += w;
                if soucet > polovina {
                    return f64::from(hodnota);
                }
            }
            return 0.;
        }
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
