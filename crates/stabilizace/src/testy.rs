use super::*;
use jadro::{Obraz, stabilizace::*};
use std::time::{Duration, Instant};
const Z: Zadani = Zadani {
    strihy: &[],
    zkresleni: 0.,
    zkresleni_auto: true,
    vitr: false,
};
fn sum(x: i32, y: i32) -> f64 {
    let mut v = (x as u32).wrapping_mul(2342317) ^ (y as u32).wrapping_mul(17771377);
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    v as f64 / u32::MAX as f64 - 0.5
}
fn textura(x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let hlad = |v: f64| v * v * (3. - 2. * v);
    let a = hlad(x - i as f64);
    let b = hlad(y - j as f64);
    let radek = |r| sum(i, r) * (1. - a) + sum(i + 1, r) * a;
    radek(j) * (1. - b) + radek(j + 1) * b
}
fn obraz(w: u32, i: usize, p: Poza, g: f64, z: f32, mraky: bool) -> Obraz {
    scena(w, i, p, g, z, if mraky { 0.35 } else { 0. })
}
fn scena(w: u32, i: usize, p: Poza, g: f64, z: f32, podil: f64) -> Obraz {
    let mat = p.matice(g);
    let k = koeficient(z);
    let ev = 2f64.powf(2. * (i as f64 * 1.72).sin());
    let r = w as f64 * 0.625;
    Obraz::z_funkce(w, w * 3 / 4, |x, y| {
        let [mut a, b] = zobraz(
            &mat,
            narovnej([(x as f64 + 0.5) / r - 0.8, (y as f64 + 0.5) / r - 0.6], k),
        );
        if podil > 0. && b < 1.2 * podil - 0.6 {
            a += 0.012 * i as f64
        }
        let jas = 0.5
            + 0.38 * textura(a * 65., b * 65.)
            + 0.31 * textura(a * 31., b * 31.)
            + 0.23 * textura(a * 132., b * 132.);
        [(ev * jas + 0.008 * sum(x as i32 + i as i32 * 113, y as i32)) as f32; 3]
    })
}
fn trepani(i: usize) -> Poza {
    let t = i as f64;
    Poza::ze_slozek([
        0.064 * (t * 1.44).sin(),
        0.048 * (t * 2.17).sin(),
        3f64.to_radians() * (t * 2.7).sin(),
        0.02 * (t * 0.76).sin(),
    ])
}
fn pokus(
    n: usize,
    g: f64,
    z: f32,
    mraky: bool,
    f: impl Fn(usize) -> Poza,
) -> (MereniPohybu, f64, f64) {
    let mut cas = Duration::ZERO;
    let s: Vec<_> = (0..n)
        .map(|i| {
            let o = obraz(640, i, f(i), g, z, mraky);
            let t = Instant::now();
            let r = rysy(&o);
            cas += t.elapsed();
            Some(r)
        })
        .collect();
    let t = Instant::now();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    let doba = t.elapsed();
    let mut chyby = Vec::new();
    for (i, p) in m.pozy.iter().enumerate() {
        let mat = krat(&inverze(&f(i).matice(g)), &p.matice(m.perspektiva));
        for x in [-0.65, 0., 0.65] {
            for y in [-0.48, 0., 0.48] {
                let [a, b] = zobraz(&mat, [x, y]);
                chyby.push(400. * (a - x).hypot(b - y))
            }
        }
    }
    let rms = (chyby.iter().map(|x| x * x).sum::<f64>() / chyby.len() as f64).sqrt();
    let max = chyby.into_iter().fold(0., f64::max);
    eprintln!(
        "n={n} g={} z={} RMS={rms:.4} max={max:.4} odhad={} rysy={:?} zmer={doba:?}",
        m.perspektiva,
        m.zkresleni,
        m.pozy.iter().filter(|p| p.odhad).count(),
        cas / n as u32
    );
    (m, rms, max)
}
#[test]
fn chveni() {
    assert!(pokus(18, 0., 0., false, trepani).1 < 0.7)
}
#[test]
fn viseni() {
    assert!(pokus(200, 0., 0., false, trepani).2 < 1.5)
}
#[test]
fn perspektiva() {
    let (m, r, _) = pokus(22, 0.8, 0., false, |i| {
        let mut p = trepani(i);
        p.meritko = 0.;
        p
    });
    assert!((m.perspektiva - 0.8).abs() < 0.15 && r < 1.)
}
#[test]
fn soudek() {
    let (m, _, _) = pokus(22, 0., 40., false, trepani);
    assert!((m.zkresleni - 40.).abs() <= 10.)
}
#[test]
fn mraky() {
    assert!(pokus(30, 0., 0., true, trepani).1 < 0.7)
}
#[test]
fn otocka() {
    let (m, r, _) = pokus(61, 0., 0., false, |i| {
        Poza::ze_slozek([0., 0., i as f64 * std::f64::consts::TAU / 60., 0.])
    });
    assert!(r < 1. && m.pozy.windows(2).all(|p| p[1].natoceni > p[0].natoceni))
}
#[test]
fn mezery() {
    let a = Some(rysy(&obraz(640, 0, Poza::default(), 0., 0., false)));
    let b = Some(rysy(&obraz(640, 1, trepani(1), 0., 0., false)));
    let c = Some(rysy(&Obraz::z_funkce(640, 480, |_, _| [0.; 3])));
    let s = [a.clone(), None, b.clone(), a, c, b];
    let m = zmer(&s, Zadani { strihy: &[3], ..Z }, || Ok(()), |_, _| {}).unwrap();
    assert_eq!(
        m.kroky.iter().map(Option::is_some).collect::<Vec<_>>(),
        [false, false, true, false, false, true]
    );
    for p in m.pozy.chunks(3) {
        assert!(p[1].odhad && p[0] == Poza::default() && p[1].x == p[2].x * 0.5)
    }
}
#[test]
fn jen_sum() {
    let s: Vec<_> = (0..5)
        .map(|i| {
            Some(rysy(&Obraz::z_funkce(640, 480, |x, y| {
                [(0.5 + sum(x as i32 + 1100 * i, y as i32)) as f32; 3]
            })))
        })
        .collect();
    assert!(zmer(&s, Z, || Ok(()), |_, _| {}).is_err())
}
#[test]
fn rychlost() {
    let o = obraz(1024, 0, Poza::default(), 0., 0., false);
    let t = Instant::now();
    for _ in 0..10 {
        assert!(rysy(&o).body.len() > 800)
    }
    eprintln!("1024 {:?}", t.elapsed() / 10);
}

#[test]
fn dlouhe_otaceni_kamery() {
    let g = 0.8;
    let n = 141;
    let krok = std::f64::consts::TAU / (n - 1) as f64;
    let s: Vec<_> = (0..n)
        .map(|i| {
            let o = Obraz::z_funkce(640, 480, |x, y| {
                let u = ((x as f64 + 0.5) / 400. - 0.8) * g;
                let v = ((y as f64 + 0.5) / 400. - 0.6) * g;
                let a = (u.atan() + i as f64 * krok + std::f64::consts::PI)
                    .rem_euclid(std::f64::consts::TAU);
                let b = v / (1. + u * u).sqrt();
                let jas = 0.5 + 0.54 * textura(a * 85., b * 85.) + 0.35 * textura(a * 41., b * 41.);
                [jas as f32; 3]
            });
            Some(rysy(&o))
        })
        .collect();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    let max = m
        .pozy
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x * m.perspektiva - i as f64 * krok).abs())
        .fold(0., f64::max);
    eprintln!(
        "g={} z={} max úhel={max} odhad={}",
        m.perspektiva,
        m.zkresleni,
        m.pozy.iter().filter(|p| p.odhad).count()
    );
    assert!((m.perspektiva - g).abs() < 0.1 && max < 0.03);
}

#[test]
fn ruzne_rozmery() {
    let s: Vec<_> = [640, 448, 640, 896, 640]
        .into_iter()
        .enumerate()
        .map(|(i, w)| Some(rysy(&obraz(w, i, trepani(i), 0., 0., false))))
        .collect();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    for (i, p) in m.pozy.iter().enumerate() {
        assert!(!p.odhad && (p.x - trepani(i).x).abs() < 0.002, "{i} {p:?}")
    }
}

#[test]
fn opakovatelnost_a_prubeh() {
    let s: Vec<_> = (0..7)
        .map(|i| Some(rysy(&obraz(640, i, trepani(i), 0., 30., false))))
        .collect();
    let z = Zadani {
        zkresleni: 30.,
        zkresleni_auto: false,
        ..Z
    };
    let spust = |vlakna| {
        let prubeh = std::sync::Mutex::new(Vec::new());
        let m = rayon::ThreadPoolBuilder::new()
            .num_threads(vlakna)
            .build()
            .unwrap()
            .install(|| {
                zmer(&s, z, || Ok(()), |i, n| prubeh.lock().unwrap().push((i, n))).unwrap()
            });
        let kroky = prubeh.into_inner().unwrap();
        let n = kroky.len() - 1;
        assert!(kroky.iter().copied().eq((0..=n).map(|i| (i, n))));
        assert_eq!(m.zkresleni, 30.);
        m
    };
    assert_eq!(spust(1), spust(3));
    let zrusit = std::sync::atomic::AtomicBool::new(false);
    let vysledek = zmer(
        &s,
        z,
        || {
            if zrusit.load(std::sync::atomic::Ordering::Relaxed) {
                Err(jadro::Chyba::Zruseno)
            } else {
                Ok(())
            }
        },
        |i, _| zrusit.store(i > 0, std::sync::atomic::Ordering::Relaxed),
    );
    assert!(matches!(vysledek, Err(jadro::Chyba::Zruseno)));
}

#[test]
fn malo_pohybu_a_malo_snimku() {
    let a = Some(rysy(&obraz(640, 0, Poza::default(), 0., 0., false)));
    let b = Some(rysy(&obraz(
        640,
        1,
        Poza::ze_slozek([0.002, 0., 0., 0.]),
        0.,
        0.,
        false,
    )));
    let s = [a, b, None, None, None];
    let z = Zadani {
        zkresleni: 15.,
        ..Z
    };
    let m = zmer(&s[..4], z, || Ok(()), |_, _| {}).unwrap();
    assert_eq!(m.zkresleni, 15.);
    assert!(m.pozy[2..].iter().all(|p| p.odhad));
    assert!(zmer(&s, z, || Ok(()), |_, _| {}).is_ok());
    assert!(zmer(&s[1..], z, || Ok(()), |_, _| {}).is_err());
}

fn chod(n: usize, posun: impl Fn(usize) -> Option<f64>) -> MereniPohybu {
    let s: Vec<_> = (0..n)
        .map(|i| {
            posun(i).map(|x| {
                rysy(&obraz(
                    640,
                    i,
                    Poza::ze_slozek([x, 0., 0., 0.]),
                    0.,
                    0.,
                    false,
                ))
            })
        })
        .collect();
    zmer(&s, Z, || Ok(()), |_, _| {}).unwrap()
}

#[test]
fn vynechane_kotvy() {
    for (zac, krok) in [(10, 0.004), (15, 0.05)] {
        let prvni = usize::from(zac == 10);
        let m = chod(45, |i| {
            (i >= prvni && !(zac..=20).contains(&i)).then_some(i as f64 * krok)
        });
        let max = m
            .pozy
            .iter()
            .enumerate()
            .skip(prvni)
            .map(|(i, p)| (p.x - (i - prvni) as f64 * krok).abs() * 2500.)
            .fold(0., f64::max);
        eprintln!("mezera {zac}: {max} px");
        assert!(max < 10. && m.strihy.is_empty());
        assert!(m.pozy[zac..=20].iter().all(|p| p.odhad));
    }
}
#[test]
fn kazdy_treti() {
    let m = chod(15, |i| i.is_multiple_of(3).then_some(0.));
    assert_eq!(m.pozy.iter().filter(|p| !p.odhad).count(), 5)
}
#[test]
fn zmena_sceny() {
    let m = chod(16, |i| match i {
        0..6 => Some(0.),
        6..9 => None,
        _ => Some(10.),
    });
    assert_eq!(m.strihy, [9]);
}
#[test]
fn vlozena_dvojice() {
    let m = chod(14, |i| Some(if (6..8).contains(&i) { 10. } else { 0. }));
    assert!(m.strihy.is_empty() && m.pozy[6..8].iter().all(|p| p.odhad));
}
#[test]
fn premosteni() {
    let m = chod(30, |i| {
        Some(if (15..21).contains(&i) {
            10. * i as f64
        } else {
            i as f64 * 0.01
        })
    });
    assert!(m.strihy.is_empty() && (m.pozy[21].x - 0.21).abs() < 0.002);
}
#[test]
fn vetsina_mraku() {
    for podil in [0.5, 0.62] {
        let s: Vec<_> = (0..45)
            .map(|i| Some(rysy(&scena(640, i, trepani(i), 0., 0., podil))))
            .collect();
        let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
        let max = m
            .pozy
            .iter()
            .enumerate()
            .map(|(i, p)| (p.x - trepani(i).x).hypot(p.y - trepani(i).y) * 2500.)
            .fold(0., f64::max);
        eprintln!("mraky {podil}: {max} px");
        assert!(max < 10.);
    }
}

#[test]
fn navrat_sceny() {
    let a = Some(rysy(&obraz(640, 0, Poza::default(), 0., 0., false)));
    let b = Some(rysy(&obraz(
        640,
        0,
        Poza::ze_slozek([10., 0., 0., 0.]),
        0.,
        0.,
        false,
    )));
    let mut s = vec![a; 18];
    s[6..9].fill(b);
    let z = Zadani {
        strihy: &[14, 3, 14],
        ..Z
    };
    let m = zmer(&s, z, || Ok(()), |_, _| {}).unwrap();
    assert_eq!(m.strihy, [3, 6, 9, 14]);
}

#[test]
fn vzdalena_vrstva_neudela_skok() {
    let s: Vec<_> = (0..60)
        .map(|i: i32| {
            let body = (0..415)
                .map(|j: i32| {
                    let blizko = j < 360;
                    let krok: f64 = if blizko { -0.0045 } else { -0.0015 };
                    let m = (krok * f64::from(i)).exp();
                    let [x, y] = [
                        1.65 * sum(j, 1),
                        if blizko {
                            0.30 + 0.48 * sum(j, 2)
                        } else {
                            -0.15 + 0.32 * sum(j, 2)
                        },
                    ];
                    let p = [
                        m * x + 0.0004 * sum(j, 2 * i + 3),
                        m * y + 0.0004 * sum(j, 2 * i + 4),
                    ];
                    let sloupec = ((p[0] / 0.872 + 1.) * 8.) as usize;
                    let radek = ((p[1] / 0.49 + 1.) * 6.) as usize;
                    // Blízké detaily se obměňují průběžně, vzdálené vydrží celý let.
                    let obmena = if blizko { (i + j % 8) / 8 } else { 0 };
                    let slovo = |k| ((sum(j, 200 + 8 * obmena + k) + 0.5) * u32::MAX as f64) as u64;
                    let kod = std::array::from_fn(|k| {
                        let k = 2 * k as i32;
                        (slovo(k) << 32) | slovo(k + 1)
                    });
                    rysy::Bod {
                        p,
                        bunka: radek.min(11) * 16 + sloupec.min(15),
                        kod,
                    }
                })
                .collect();
            Some(Rysy {
                rozmer: [1024, 576],
                body,
            })
        })
        .collect();
    let z = Zadani {
        zkresleni_auto: false,
        ..Z
    };
    let m = zmer(&s, z, || Ok(()), |_, _| {}).unwrap();
    assert!(m.pozy.iter().all(|p| !p.odhad));
    let (i, skok) = m
        .pozy
        .windows(3)
        .enumerate()
        .map(|(i, p)| {
            (
                i + 1,
                (p[0].meritko - 2. * p[1].meritko + p[2].meritko).abs(),
            )
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    assert!(
        skok < 0.004,
        "snímek {i}: druhá diference měřítka {skok:.6}"
    );
}

#[test]
fn chybny_soused_neshodi_kotvy() {
    let pixel = 2. / 1024f64.hypot(576.);
    let posun = |i: usize| 2. * pixel * i as f64;
    let s: Vec<_> = (0..61)
        .map(|i| {
            let body = (0..144)
                // Kotvy k nule se objeví od šestého snímku. První
                // sousední pár spojuje samostatná posunutá skupina bodů.
                .filter(|&j| match j / 48 {
                    0 => i == 0 || i >= 6,
                    1 => i >= 1,
                    _ => i <= 1,
                })
                .map(|j| {
                    let slovo = |k| ((sum(j, k) + 0.5) * u32::MAX as f64) as u64;
                    rysy::Bod {
                        p: [
                            1.5 * sum(j, 1)
                                - posun(i)
                                - if i == 1 && j >= 96 { 8. * pixel } else { 0. }
                                + 0.02 * pixel * sum(j, 2 * i as i32 + 20),
                            0.8 * sum(j, 2) + 0.02 * pixel * sum(j, 2 * i as i32 + 21),
                        ],
                        bunka: j as usize % 48,
                        kod: std::array::from_fn(|k| {
                            let k = 2 * k as i32 + 200;
                            (slovo(k) << 32) | slovo(k + 1)
                        }),
                    }
                })
                .collect();
            Some(Rysy {
                rozmer: [1024, 576],
                body,
            })
        })
        .collect();
    let z = Zadani {
        zkresleni_auto: false,
        ..Z
    };
    let m = zmer(&s, z, || Ok(()), |_, _| {}).unwrap();
    let max = m
        .pozy
        .iter()
        .enumerate()
        .skip(6)
        .map(|(i, p)| (p.x - posun(i)).hypot(p.y) / pixel)
        .fold(0., f64::max);
    eprintln!("max={max:.4} px");
    assert!(max < 1., "max={max:.4} px");
}

const PX: f64 = 1.6 / 1024.;
fn vazba(i: usize, j: usize, x: f64) -> parovani::Par {
    let poza = Poza::ze_slozek([x * PX, 0., 0., 0.]);
    let body = (0..40)
        .map(|k| {
            let a = [sum(k, 1), sum(k, 2)];
            parovani::Shoda {
                a,
                b: zobraz(&poza.matice(0.), a),
                bunka: k as usize,
                vaha: 1.,
            }
        })
        .collect();
    parovani::Par {
        i,
        j,
        poza,
        body,
        druha: None,
        sirka: 1.6,
        pixel: PX,
    }
}

#[test]
fn kroky_se_sumem() {
    let mut pary = Vec::new();
    for i in 1..10usize {
        for j in i.saturating_sub(2)..i {
            let chyba = if (i, j) == (5, 4) {
                8.
            } else {
                0.1 * sum(i as i32, j as i32)
            };
            pary.push(vazba(i, j, 2. * (i - j) as f64 + chyba));
        }
    }
    let (_, kroky) =
        vypocet::vyres(&mut pary, &mut [], &mut vec![0, 10], 0., 0., &|| Ok(())).unwrap();
    assert_eq!(kroky[0], None);
    for p in &kroky[1..] {
        assert!((p.unwrap().x / PX - 2.).abs() < 0.11);
    }
    for g in [0., 0.8] {
        let p = trepani(3);
        let m = p.matice(g);
        let q = vypocet::medoid(Poza::default(), m, m, g, 1.6);
        assert!(parovani::odchylka(&m, &q.matice(g), 1.6) < 1e-12);
    }
}

fn kotvy(chyba: f64) -> (Vec<Poza>, Vec<Poza>) {
    let mut pary = Vec::new();
    for i in 1..=30usize {
        for j in i.saturating_sub(2)..i {
            pary.push(vazba(i, j, 2. * (i - j) as f64));
        }
    }
    for j in 0..15 {
        pary.push(vazba(29, j, 2. * (29 - j) as f64));
        pary.push(vazba(30, j, 2. * (30 - j) as f64 + chyba));
    }
    pary.push(vazba(30, 15, 30.));
    let over = || Ok(());
    let pocet = pary.len();
    parovani::over_dlouhe(&mut pary, 31, 0., &over).unwrap();
    assert_eq!(pary.len(), pocet);
    let pred = vypocet::spocitej(&pary, &[0, 31], 0., &over).unwrap();
    let (po, _) = vypocet::vyres(&mut pary, &mut [], &mut vec![0, 31], 0., 0., &over).unwrap();
    assert!(pary.iter().any(|p| (p.i, p.j) == (30, 15)));
    (pred, po)
}

#[test]
fn opravi_skok_pod_mezi() {
    let (pred, po) = kotvy(2.45);
    let chyba = |p: &[Poza]| ((p[30].x - p[29].x) / PX - 2.).abs();
    eprintln!("skok {:.4} → {:.4} px", chyba(&pred), chyba(&po));
    assert!(chyba(&pred) > 1.5 && chyba(&po) < 0.01);
}

#[test]
fn bez_skoku_beze_zmeny() {
    let (pred, po) = kotvy(0.3);
    assert_eq!(pred, po);
    for (a, b) in pred.iter().zip(po) {
        assert_eq!(a.slozky().map(f64::to_bits), b.slozky().map(f64::to_bits));
    }
}

#[test]
fn dlouhe_viseni() {
    let n = 1500;
    let mut pary = Vec::new();
    for i in 1..n {
        pary.push(vazba(i, i - 1, 0.01));
        if i > 1 {
            pary.push(vazba(i, i - 2, 0.02));
        }
        if i % 15 == 0 {
            pary.push(vazba(i, 0, 0.));
        }
    }
    let (pozy, _) =
        vypocet::vyres(&mut pary, &mut [], &mut vec![0, n], 0., 0., &|| Ok(())).unwrap();
    let max = pozy.iter().map(|p| p.x.abs() / PX).fold(0., f64::max);
    eprintln!("visení {max:.4} px");
    assert!(max < 0.3);
}

// Obě řešení dostanou totožné páry bez předchozí filtrace kotev.
fn srovnej(mut pary: Vec<parovani::Par>, n: usize) -> (Vec<Poza>, Vec<Poza>, f64) {
    let over = || Ok(());
    pary.sort_by_key(|p| (p.i, p.j));
    let pred = vypocet::spocitej(&pary, &[0, n], 0., &over).unwrap();
    let (po, kroky) =
        vypocet::res_kroky(&mut pary, &[], &vec![Some(0); n], &[0, n], 0., &over).unwrap();
    let mut chyby: Vec<_> = (1..n)
        .map(|i| ((pred[i].x - pred[i - 1].x - kroky[i].unwrap().x) / PX).abs())
        .collect();
    chyby.sort_by(f64::total_cmp);
    (pred, po, chyby[n / 2])
}

#[test]
fn viseni_a_mraky() {
    for (n, sigma, mraky) in [
        (1500usize, 0.5, false),
        (1500, 0.7, false),
        (180, 0.2, true),
        (180, 0.5, true),
    ] {
        let mut pary = Vec::new();
        for i in 1..n {
            let kotva = (i - 1) / 15 * 15;
            let mut pridej = |j: usize| {
                // Součet dvanácti nezávislých rovnoměrných chyb má rozptyl 1.
                let sumeni = (0..12)
                    .map(|k| sum(i as i32, 12 * j as i32 + k))
                    .sum::<f64>();
                let posun = if mraky && i - j <= 5 {
                    i.clamp(70, 90) - j.clamp(70, 90)
                } else {
                    0
                };
                pary.push(vazba(i, j, sigma * sumeni + posun as f64));
            };
            for d in [1, 2, 5] {
                if i >= d {
                    pridej(i - d);
                }
            }
            if i - kotva > 5 {
                pridej(kotva);
            }
            if i % 15 == 0 {
                for j in (kotva.saturating_sub(225)..kotva).step_by(15) {
                    pridej(j);
                }
            }
        }
        let (pred, po, _) = srovnej(pary, n);
        let drift = |p: &[Poza]| p.iter().map(|p| p.x.abs() / PX).fold(0., f64::max);
        eprintln!(
            "mraky {mraky} σ {sigma}: {:.4} → {:.4}",
            drift(&pred),
            drift(&po)
        );
        assert!(
            pred.iter()
                .zip(&po)
                .all(|(a, b)| a.slozky().map(f64::to_bits) == b.slozky().map(f64::to_bits))
        );
        assert!(drift(&po) <= drift(&pred) * if mraky { 1.2 } else { 1.3 });
    }
}

#[test]
fn male_skoky_u_kotev() {
    let mut pary = Vec::new();
    for i in 1..=90usize {
        let chyba = if (3..=26).contains(&(i % 30)) {
            0.7 * (-1f64).powi(i as i32) + 0.1 * sum(i as i32, 1)
        } else {
            0.
        };
        pary.push(vazba(i, i - 1, chyba));
        if i > 1 {
            pary.push(vazba(i, i - 2, 0.1 * sum(i as i32, 2)));
        }
        if i > 5 {
            pary.push(vazba(i, i - 5, 0.1 * sum(i as i32, 5)));
        }
        if i % 30 == 0 {
            for j in i - 30..i - 15 {
                pary.push(vazba(i - 1, j, 0.));
                pary.push(vazba(i, j, [1.8, 1.95, 1.8][i / 30 - 1]));
            }
        }
    }
    let opacne = pary
        .iter()
        .map(|p| vazba(90 - p.j, 90 - p.i, -p.poza.x / PX))
        .collect();
    for (vazby, indexy) in [(pary, [30, 60, 90]), (opacne, [61, 31, 1])] {
        let (pred, po, median) = srovnej(vazby, 91);
        assert!((0.38..0.42).contains(&median));
        for i in indexy {
            let skok = |p: &[Poza]| ((p[i].x - p[i - 1].x) / PX).abs();
            eprintln!("{i}: {:.4} → {:.4}", skok(&pred), skok(&po));
            assert!((1.2..=1.6).contains(&skok(&pred)));
            assert!(skok(&po) < 0.5 * skok(&pred));
        }
    }
}

// Nezávislá kontrola na zeleném kanálu, normalizovaná korelace okolí 37 × 37.
fn korelace(a: &[u8], b: &[u8], x: i32, y: i32) -> (f64, i32, i32) {
    let mut nej = (-1., 0, 0);
    for dy in -28..=28 {
        for dx in -70..=70 {
            let (mut u, mut v, mut uu, mut vv, mut uv) = (0., 0., 0., 0., 0.);
            for j in (-18..=18).step_by(3) {
                for i in (-18..=18).step_by(3) {
                    let k = (y + j) * 1024 + x + i;
                    let p = a[k as usize] as f64;
                    let q = b[(k - dy * 1024 - dx) as usize] as f64;
                    u += p;
                    v += q;
                    uu += p * p;
                    vv += q * q;
                    uv += p * q;
                }
            }
            let r = (169. * uv - u * v) / ((169. * uu - u * u) * (169. * vv - v * v)).sqrt();
            if r > nej.0 {
                nej = (r, dx, dy)
            }
        }
    }
    nej
}

#[test]
#[ignore = "Vyžaduje POHYB_DATA s řadami 60 nebo 90 snímků PPM"]
fn pohyb_data() {
    use half::f16;
    let cesta = std::env::var("POHYB_DATA").unwrap();
    let tab: [f16; 256] = std::array::from_fn(|i| {
        let v = i as f32 / 255.;
        f16::from_f32(if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        })
    });
    for sada in [
        "stativ-mraky",
        "stativ-jezero",
        "stativ-hory",
        "stativ-more",
        "stativ-kanal",
        "stativ-namesti",
        "let-jezero",
        "let-krajina",
        "let-hyperlapse",
        "let-cuknuti",
    ] {
        let t = Instant::now();
        let n = if matches!(sada, "stativ-mraky" | "stativ-jezero" | "stativ-hory") {
            60
        } else {
            90
        };
        let s: Vec<_> = (0..n)
            .into_par_iter()
            .map(|i| {
                let d = std::fs::read(format!("{cesta}/{sada}/{i:03}.ppm")).unwrap();
                let mut casti = d.splitn(4, |&b| b == b'\n');
                assert_eq!(casti.next().unwrap(), b"P6");
                let mut rozmery = std::str::from_utf8(casti.next().unwrap())
                    .unwrap()
                    .split_whitespace()
                    .map(|x| x.parse::<u32>().unwrap());
                let sirka = rozmery.next().unwrap();
                let vyska = rozmery.next().unwrap();
                assert_eq!(casti.next().unwrap(), b"255");
                let rgb = casti.next().unwrap();
                assert_eq!(rgb.len(), (sirka * vyska * 3) as usize);
                let data = rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| {
                        [
                            tab[p[0] as usize],
                            tab[p[1] as usize],
                            tab[p[2] as usize],
                            f16::ONE,
                        ]
                    })
                    .collect();
                Some(rysy(&Obraz { sirka, vyska, data }))
            })
            .collect();
        let [w, h] = s[0].as_ref().unwrap().rozmer.map(|v| v as f64);
        let r = 512. * w.hypot(h) / w;
        let t2 = Instant::now();
        let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
        let p = &m.pozy;
        let meritko = p
            .iter()
            .map(|q| ((q.meritko - p[0].meritko).exp() - 1.).abs() * 100.)
            .fold(0., f64::max);
        let roh = p
            .iter()
            .map(|q| {
                let mat = krat(
                    &inverze(&p[0].matice(m.perspektiva)),
                    &q.matice(m.perspektiva),
                );
                let mut max: f64 = 0.;
                for x in [-512., 512.] {
                    for y in [-512. * h / w, 512. * h / w] {
                        let [u, v] = zobraz(&mat, [x / r, y / r]);
                        max = max.max((u * r - x).hypot(v * r - y));
                    }
                }
                max
            })
            .fold(0., f64::max);
        let posun = p
            .iter()
            .map(|q| (q.x - p[0].x).hypot(q.y - p[0].y) * r)
            .fold(0., f64::max);
        let uhel = p
            .iter()
            .map(|q| (q.natoceni - p[0].natoceni).to_degrees().abs())
            .fold(0., f64::max);
        let rms = (p
            .windows(3)
            .map(|a| {
                (a[0].x - 2. * a[1].x + a[2].x).powi(2) + (a[0].y - 2. * a[1].y + a[2].y).powi(2)
            })
            .sum::<f64>()
            / (p.len() - 2) as f64)
            .sqrt()
            * r;
        eprintln!(
            "{sada}: roh {roh:.4} px, {meritko:.5} %, {posun:.4} px, {uhel:.5}°, RMS Δ² {rms:.5} px, celkem {:?}, zmer {:?}",
            t.elapsed(),
            t2.elapsed()
        );
        if std::env::var_os("POHYB_POZY").is_some() {
            eprintln!("POSE {sada} {:?}", p);
        }
        if n == 60 {
            let cti = |i: usize| {
                std::fs::read(format!("{cesta}/{sada}/{i:03}.ppm"))
                    .unwrap()
                    .splitn(4, |&v| v == 10)
                    .nth(3)
                    .unwrap()
                    .iter()
                    .skip(1)
                    .step_by(3)
                    .copied()
                    .collect::<Vec<_>>()
            };
            let a = cti(0);
            for t in [15, 30, 45, 59] {
                let b = cti(t);
                let body = match sada {
                    "stativ-jezero" => [(180, 350), (340, 350), (660, 350)],
                    "stativ-hory" => [(180, 345), (260, 345), (340, 315)],
                    _ => [(740, 610), (820, 634), (900, 610)],
                };
                for (x, y) in body {
                    let (ncc, dx, dy) = korelace(&a, &b, x, y);
                    let k = koeficient(m.zkresleni);
                    let bod = [
                        ((x - dx) as f64 - w / 2.) / r,
                        ((y - dy) as f64 - h / 2.) / r,
                    ];
                    let [u, v] = zkresli(zobraz(&p[t].matice(m.perspektiva), narovnej(bod, k)), k);
                    let chyba = (u * r + w / 2. - x as f64).hypot(v * r + h / 2. - y as f64);
                    eprintln!("NCC {sada} {t} {x} {y} {ncc:.3} {dx} {dy} chyba {chyba:.3}");
                    if sada != "stativ-mraky" {
                        let mez = if sada == "stativ-jezero" { 5. } else { 1.5 };
                        assert!(ncc > 0.85 && chyba < mez, "{sada} {t}: {ncc}, {chyba} px");
                    }
                }
            }
        }
        match sada {
            "stativ-mraky" => assert!(roh < 1.5 && uhel < 0.05 && meritko < 0.1),
            "stativ-jezero" => assert!(roh < 31.),
            "stativ-hory" => assert!(roh < 39.),
            _ if sada.starts_with("stativ-") => assert!(posun < 0.2, "{sada}: {posun} px"),
            _ => {}
        }
    }
}

// Tři body na zemi a sedm v mracích na každých deset bodů.
fn dve_vrstvy(pohyb: impl Fn(f64) -> f64, prach: i32) {
    let s: Vec<_> = (0..46)
        .map(|i| {
            let t = i as f64;
            let mut r = Rysy {
                rozmer: [1024, 768],
                body: Vec::new(),
            };
            for j in 0..600 + prach {
                let x = 100. + 860. * (sum(j, 1) + 0.5);
                let y = if j < 420 {
                    25. + 480. * (sum(j, 2) + 0.5)
                } else {
                    520. + 225. * (sum(j, 2) + 0.5)
                };
                let dx = if j >= 600 {
                    0.
                } else {
                    pohyb(t) + if j < 420 { 0.95 * t } else { 0. }
                };
                let x = x - dx;
                r.body.push(rysy::Bod {
                    p: [(x - 512.) * PX, (y - 384.) * PX],
                    bunka: y as usize / 64 * 16 + x as usize / 64,
                    kod: std::array::from_fn(|k| {
                        ((sum(j, k as i32 + 3) + 0.5) * u64::MAX as f64) as u64
                    }),
                });
            }
            Some(r)
        })
        .collect();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    let chyba = m
        .pozy
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x / PX - pohyb(i as f64)).hypot(p.y / PX))
        .fold(0., f64::max);
    assert!(chyba < 0.25, "{chyba} px");
}
#[test]
fn stativ_pod_mraky() {
    dve_vrstvy(|_| 0., 0)
}
#[test]
fn chveni_pod_mraky() {
    dve_vrstvy(|t| 1.2 * (t * 1.7).sin(), 0)
}
#[test]
fn let_pod_mraky() {
    dve_vrstvy(|t| 0.75 * t, 6)
}

fn pas_u_okraje(pocet: usize) -> Vec<parovani::Par> {
    (10..26)
        .map(|i| {
            let mut p = vazba(i, i - 10, 12.);
            p.druha = Some(Poza::default());
            p.body = (0..192)
                .map(|bunka| {
                    let a = [
                        (bunka % 16) as f64 * 0.1 - 0.75,
                        (bunka / 16) as f64 * 0.1 - 0.55,
                    ];
                    let b = if bunka >= 192 - pocet {
                        a
                    } else {
                        zobraz(&p.poza.matice(0.), a)
                    };
                    parovani::Shoda {
                        a,
                        b,
                        bunka,
                        vaha: 1.,
                    }
                })
                .collect();
            p
        })
        .collect()
}

#[test]
fn kapota_a_stativ() {
    for kapota in [true, false] {
        let mut pary = pas_u_okraje(64);
        if !kapota {
            // Na dlouhých hranách se z mraků zachová jen několik shod.
            for p in &mut pary {
                p.body.retain(|b| b.bunka >= 112);
            }
        }
        parovani::pevne_body(&mut pary, 0., &|| Ok(())).unwrap();
        parovani::vyber_pohyb(&mut pary, 0., &|| Ok(())).unwrap();
        for p in pary {
            let x = if kapota { 12. } else { 0. };
            assert!((p.poza.x / PX - x).abs() < 0.01);
            assert!(p.body.iter().all(|b| (b.bunka < 128) == kapota));
        }
    }
}

#[test]
fn malo_pevnych_bunek_nebo_neuplne_odhady() {
    for malo in [true, false] {
        let mut pary = pas_u_okraje(64);
        // Mimo pevnou oblast není dost podpory pro druhou souvislou scénu.
        for p in &mut pary {
            p.body.retain(|b| b.bunka >= 80);
        }
        if malo {
            for p in &mut pary {
                p.body.retain(|b| b.bunka < 128 || b.bunka % 16 < 9);
            }
        } else {
            for p in &mut pary[..3] {
                p.body.retain(|b| b.bunka < 128);
            }
        }
        parovani::pevne_body(&mut pary, 0., &|| Ok(())).unwrap();
        assert!(pary.iter().all(|p| p.druha.is_some()));
    }
}

fn roh_pod_mraky(leti: bool, chveni: f64, prach: bool) {
    let pohyb = |i: usize| chveni * (i as f64 * 1.7).sin();
    let s: Vec<_> = (0..60)
        .map(|i| {
            let mut r = Rysy {
                rozmer: [1024, 768],
                body: Vec::new(),
            };
            for j in 0..if prach { 546 } else { 600 } {
                let roh = j >= 540;
                let (x, y) = if roh && !prach {
                    (
                        720. + 270. * (sum(j, 1) + 0.5),
                        535. + 210. * (sum(j, 2) + 0.5),
                    )
                } else {
                    (
                        85. + 900. * (sum(j, 1) + 0.5),
                        30. + 700. * (sum(j, 2) + 0.5),
                    )
                };
                let x = x - if roh { pohyb(i) } else { i as f64 };
                // Oblaka po několika snímcích ztratí původní popis, krajina při letu ne.
                let id = if leti || roh {
                    j
                } else {
                    j + 1000 * ((i as i32 + j % 12) / 12)
                };
                r.body.push(rysy::Bod {
                    p: [(x - 512.) * PX, (y - 384.) * PX],
                    bunka: y as usize / 64 * 16 + x as usize / 64,
                    kod: std::array::from_fn(|k| {
                        ((sum(id, k as i32 + 3) + 0.5) * u64::MAX as f64) as u64
                    }),
                });
            }
            Some(r)
        })
        .collect();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    for (i, p) in m.pozy.iter().enumerate() {
        let dx = if leti { i as f64 } else { pohyb(i) };
        assert!((p.x / PX - dx).hypot(p.y / PX) < 0.2, "{i}: {p:?}");
        assert!(p.natoceni.abs() + p.meritko.abs() < 0.0003);
    }
}
#[test]
fn stativ_v_rohu() {
    roh_pod_mraky(false, 0., false)
}
#[test]
fn chveni_v_rohu() {
    roh_pod_mraky(false, 2., false)
}
#[test]
fn drzak_v_rohu_za_letu() {
    roh_pod_mraky(true, 0., false)
}
#[test]
fn prach_za_letu() {
    roh_pod_mraky(true, 0., true)
}

#[derive(Clone, Copy, PartialEq)]
enum ScenaVetru {
    Koruna,
    Klid,
    Cista,
    Zakryta,
}

fn pokus_vitr(scena_vetru: ScenaVetru, jizda: f64) -> [f64; 2] {
    use ScenaVetru::*;
    let strom = matches!(scena_vetru, Koruna | Klid);
    let klid = scena_vetru == Klid;
    let zakryti = scena_vetru == Zakryta;
    let pravda = |i| {
        let p = trepani(i);
        let k = if klid { 0. } else { 0.12 };
        Poza::ze_slozek([p.x * k + jizda * i as f64, p.y * k, p.natoceni * k, 0.])
    };
    let snimky: Vec<_> = (0..16)
        .into_par_iter()
        .map(|i| {
            let p = pravda(i);
            if !strom {
                let mut r = rysy(&scena(1024, i, p, 0., 0., 0.));
                if zakryti {
                    // Jen deset buněk je vidět trvale, ostatní střídavě zakryté.
                    r.body
                        .retain(|b| b.bunka < 10 || sum(b.bunka as i32, i as i32) > 0.06);
                }
                return Some(r);
            }
            let m = p.matice(0.);
            let houpani = 0.016 * (i as f64 * 0.83).sin();
            let o = Obraz::z_funkce(1024, 768, |x, y| {
                let [mut a, b] = zobraz(
                    &m,
                    [(x as f64 + 0.5) / 640. - 0.8, (y as f64 + 0.5) / 640. - 0.6],
                );
                let sum = sum(x as i32 + 113 * i as i32, y as i32);
                if b > 0.32 {
                    return [(0.5 + 0.35 * sum) as f32; 3];
                }
                if ((a + houpani) / 0.72).powi(2) + ((b + 0.23) / 0.50).powi(2) < 1. {
                    a += houpani;
                }
                let jas = 0.5
                    + 0.38 * textura(a * 65., b * 65.)
                    + 0.31 * textura(a * 31., b * 31.)
                    + 0.23 * textura(a * 132., b * 132.);
                [(jas + 0.008 * sum) as f32; 3]
            });
            Some(rysy(&o))
        })
        .collect();
    [false, true].map(|vitr| {
        let m = zmer(
            &snimky,
            Zadani {
                vitr,
                zkresleni_auto: false,
                ..Z
            },
            || Ok(()),
            |_, _| {},
        )
        .unwrap();
        let mut chyba = 0.;
        let mut meritko = 0f64;
        for (i, p) in m.pozy.iter().enumerate() {
            meritko = meritko.max(p.meritko.abs());
            let mat = krat(&inverze(&pravda(i).matice(0.)), &p.matice(m.perspektiva));
            for x in [-0.65, 0., 0.65] {
                for y in [-0.48, 0., 0.48] {
                    let [a, b] = zobraz(&mat, [x, y]);
                    chyba += 640. * (a - x).hypot(b - y);
                }
            }
        }
        chyba /= 9. * snimky.len() as f64;
        eprintln!("vitr={vitr} chyba={chyba:.5} meritko={meritko:.8}");
        if vitr && !zakryti && jizda == 0. {
            assert_eq!(meritko, 0.);
            assert!(m.kroky.iter().flatten().all(|p| p.meritko == 0.));
            assert_eq!((m.perspektiva, m.zkresleni), (0., 0.));
        }
        chyba
    })
}
#[test]
fn vitr_koruna() {
    let [a, b] = pokus_vitr(ScenaVetru::Koruna, 0.);
    assert!(b < 0.5 && b * 2. < a);
}
#[test]
fn vitr_cisty() {
    let [a, b] = pokus_vitr(ScenaVetru::Cista, 0.);
    assert!(b <= a);
}
#[test]
fn vitr_klid() {
    let [_, b] = pokus_vitr(ScenaVetru::Klid, 0.);
    assert!(b < 0.1);
}
#[test]
fn vitr_jizda() {
    let [a, b] = pokus_vitr(ScenaVetru::Cista, 0.012);
    assert_eq!(a, b);
}
#[test]
fn vitr_malo_bunek() {
    let [a, b] = pokus_vitr(ScenaVetru::Zakryta, 0.);
    assert!(b < 0.5);
    assert_eq!(a, b);
}
#[test]
fn vitr_pomala_jizda() {
    let [a, b] = pokus_vitr(ScenaVetru::Cista, 0.003);
    assert_eq!(a, b);
}

/// Skutečné fotky z klidného stativu dostanou známé chvění, takže známe pravdu.
#[test]
#[ignore = "Vyžaduje VITR_DATA se složkami fotek PPM"]
fn vitr_na_skutecnych_fotkach() {
    let cesta = std::env::var("VITR_DATA").unwrap();
    let pravda = |i: usize| {
        let p = trepani(i);
        Poza::ze_slozek([p.x * 0.12, p.y * 0.12, p.natoceni * 0.12, 0.])
    };
    let mut slozky: Vec<_> = std::fs::read_dir(cesta)
        .unwrap()
        .map(|s| s.unwrap().path())
        .collect();
    slozky.sort();
    for slozka in slozky {
        let mut soubory: Vec<_> = std::fs::read_dir(&slozka)
            .unwrap()
            .map(|s| s.unwrap().path())
            .collect();
        soubory.sort();
        let snimky: Vec<_> = soubory
            .par_iter()
            .enumerate()
            .map(|(i, f)| {
                let d = std::fs::read(f).unwrap();
                let mut casti = d.splitn(4, |&b| b == b'\n').skip(1);
                let rozmer = std::str::from_utf8(casti.next().unwrap()).unwrap();
                let (sirka, vyska) = rozmer.split_once(' ').unwrap();
                let [sirka, vyska]: [usize; 2] = [sirka, vyska].map(|x| x.parse().unwrap());
                let data = casti.nth(1).unwrap();
                let vzorek = |x: f64, y: f64| {
                    let x = x.clamp(0., (sirka - 2) as f64);
                    let y = y.clamp(0., (vyska - 2) as f64);
                    let (a, b) = (x as usize, y as usize);
                    let (u, v) = (x - a as f64, y - b as f64);
                    std::array::from_fn(|c| {
                        let bod =
                            |x, y| (f64::from(data[(y * sirka + x) * 3 + c]) / 255.).powf(2.2);
                        ((bod(a, b) * (1. - u) + bod(a + 1, b) * u) * (1. - v)
                            + (bod(a, b + 1) * (1. - u) + bod(a + 1, b + 1) * u) * v)
                            as f32
                    })
                };
                // Vnitřní výřez, aby posunutý obraz neměl prázdné okraje.
                let (w, h) = (1024, 1024 * vyska / sirka);
                let r = (w as f64).hypot(h as f64) / 2.;
                let m = pravda(i).matice(0.);
                let o = Obraz::z_funkce(w as u32, h as u32, |x, y| {
                    let b = [
                        (f64::from(x) + 0.5 - w as f64 / 2.) / r,
                        (f64::from(y) + 0.5 - h as f64 / 2.) / r,
                    ];
                    let [a, b] = zobraz(&m, b);
                    vzorek(
                        sirka as f64 / 2. + a * r - 0.5,
                        vyska as f64 / 2. + b * r - 0.5,
                    )
                });
                Some(rysy(&o))
            })
            .collect();
        for vitr in [false, true] {
            let t = Instant::now();
            let zadani = Zadani {
                vitr,
                zkresleni_auto: false,
                ..Z
            };
            let m = zmer(&snimky, zadani, || Ok(()), |_, _| {}).unwrap();
            let mut chyby = Vec::new();
            for (i, p) in m.pozy.iter().enumerate() {
                let mat = krat(&inverze(&pravda(i).matice(0.)), &p.matice(m.perspektiva));
                for x in [-0.65, 0., 0.65] {
                    for y in [-0.42, 0., 0.42] {
                        let [a, b] = zobraz(&mat, [x, y]);
                        chyby.push(615. * (a - x).hypot(b - y));
                    }
                }
            }
            eprintln!(
                "{:?} vitr={vitr} průměr={:.3} px nejvíc={:.3} px odhad={} pevná={} {:?}",
                slozka.file_name().unwrap(),
                chyby.iter().sum::<f64>() / chyby.len() as f64,
                chyby.iter().copied().fold(0., f64::max),
                m.pozy.iter().filter(|p| p.odhad).count(),
                m.pozy.iter().all(|p| p.meritko == 0.),
                t.elapsed()
            );
        }
    }
}

fn nacti_ppm(cesta: &std::path::Path) -> Obraz {
    let d = std::fs::read(cesta).unwrap();
    let mut casti = d.splitn(4, |&b| b == b'\n').skip(1);
    let rozmer = std::str::from_utf8(casti.next().unwrap()).unwrap();
    let (sirka, vyska) = rozmer.split_once(' ').unwrap();
    let [sirka, vyska]: [u32; 2] = [sirka, vyska].map(|x| x.parse().unwrap());
    let data = casti.nth(1).unwrap();
    Obraz::z_funkce(sirka, vyska, |x, y| {
        let i = (y * sirka + x) as usize * 3;
        std::array::from_fn(|c| (f32::from(data[i + c]) / 255.).powf(2.2))
    })
}

/// Zrychlení skutečných bodů obrazu před vyrovnáním a po něm, nezávisle na modelu
/// kamery. Vrací pro každou trojici snímků medián v bodech videa širokého 1920.
fn zrychleni_bodu(rysy: &[Rysy], plan: &Plan, d: usize) -> Vec<(usize, f64, f64)> {
    (d..rysy.len() - d)
        .into_par_iter()
        .filter_map(|j| {
            let [w, h] = rysy[j].rozmer.map(|x| x as f64);
            let r = w.hypot(h) / 2. * 1920. / w;
            let zpet = parovani::shody(&rysy[j], &rysy[j - d]);
            let dal = parovani::shody(&rysy[j], &rysy[j + d]);
            let (mut pred, mut po) = (Vec::new(), Vec::new());
            for u in &zpet {
                let Some(v) = dal.iter().find(|v| v.a == u.a) else {
                    continue;
                };
                let zrychleni = |a: [f64; 2], q: [f64; 2], b: [f64; 2]| {
                    r * (a[0] - 2. * q[0] + b[0]).hypot(a[1] - 2. * q[1] + b[1])
                };
                pred.push(zrychleni(u.b, u.a, v.b));
                let z = |i: usize, b| plan.zobrazeni[i].z_fotky(b);
                po.push(zrychleni(z(j - d, u.b), z(j, u.a), z(j + d, v.b)));
            }
            if pred.len() < 20 {
                return None;
            }
            let median = |v: &mut Vec<f64>| {
                let n = v.len() / 2;
                *v.select_nth_unstable_by(n, f64::total_cmp).1
            };
            Some((j, median(&mut pred), median(&mut po)))
        })
        .collect()
}

fn uloz_rysy(cesta: &std::path::Path, rysy: &[Rysy]) {
    let mut d = Vec::new();
    let mut pis = |v: u64| d.extend(v.to_le_bytes());
    pis(rysy.len() as u64);
    for r in rysy {
        pis(r.rozmer[0] as u64);
        pis(r.rozmer[1] as u64);
        pis(r.body.len() as u64);
        for b in &r.body {
            pis(b.p[0].to_bits());
            pis(b.p[1].to_bits());
            pis(b.bunka as u64);
            b.kod.iter().for_each(|&k| pis(k));
        }
    }
    std::fs::write(cesta, d).unwrap();
}

fn nacti_rysy(cesta: &std::path::Path) -> Vec<Rysy> {
    let d = std::fs::read(cesta).unwrap();
    let mut cisla = d.as_chunks::<8>().0.iter().map(|&b| u64::from_le_bytes(b));
    let mut cti = || cisla.next().unwrap();
    (0..cti())
        .map(|_| {
            let rozmer = [cti() as usize, cti() as usize];
            let body = (0..cti())
                .map(|_| rysy::Bod {
                    p: [f64::from_bits(cti()), f64::from_bits(cti())],
                    bunka: cti() as usize,
                    kod: [cti(), cti(), cti(), cti()],
                })
                .collect();
            Rysy { rozmer, body }
        })
        .collect()
}

/// Uloží jen nalezené body, bez obrazu. Měření pak opakuje i bez fotek.
#[test]
#[ignore = "Vyžaduje DRON_PPM se složkami snímků a DRON_DATA pro výsledek"]
fn dron_priprav_body() {
    let ven = std::path::PathBuf::from(std::env::var("DRON_DATA").unwrap());
    std::fs::create_dir_all(&ven).unwrap();
    for slozka in std::fs::read_dir(std::env::var("DRON_PPM").unwrap()).unwrap() {
        let slozka = slozka.unwrap().path();
        let mut soubory: Vec<_> = std::fs::read_dir(&slozka)
            .unwrap()
            .map(|s| s.unwrap().path())
            .collect();
        soubory.sort();
        soubory.truncate(100);
        let body: Vec<_> = soubory.par_iter().map(|f| rysy(&nacti_ppm(f))).collect();
        let nazev = slozka.file_name().unwrap().to_string_lossy().into_owned();
        uloz_rysy(&ven.join(format!("{nazev}.body")), &body);
    }
}

/// Jak přesně na sebe podle póz sednou snímky vzdálené `d`, v bodech šířky 1920.
fn zarovnani(rysy: &[Rysy], m: &MereniPohybu, d: usize) -> f64 {
    let k = koeficient(m.zkresleni);
    let mut chyby: Vec<_> = (d..rysy.len())
        .into_par_iter()
        .filter(|&i| !m.strihy.iter().any(|&s| s > i - d && s <= i))
        .filter_map(|i| {
            let [w, h] = rysy[i].rozmer.map(|x| x as f64);
            let r = w.hypot(h) / 2. * 1920. / w;
            let [a, b] = [i, i - d].map(|i| m.pozy[i].matice(m.perspektiva));
            let mat = krat(&inverze(&b), &a);
            let mut v: Vec<_> = parovani::shody(&rysy[i], &rysy[i - d])
                .into_iter()
                .map(|s| s.oprav(k).chyba(&mat).sqrt() * r)
                .collect();
            let n = v.len() / 2;
            (v.len() >= 20).then(|| *v.select_nth_unstable_by(n, f64::total_cmp).1)
        })
        .collect();
    chyby.sort_unstable_by(f64::total_cmp);
    chyby.get(chyby.len() / 2).copied().unwrap_or(0.)
}

#[test]
#[ignore = "Vyžaduje DRON_DATA s body z dron_priprav_body"]
fn dron_na_skutecnych_zaberech() {
    let cesta = std::env::var("DRON_DATA").unwrap();
    let jen = std::env::var("DRON_JEN").unwrap_or_default();
    let mut slozky: Vec<_> = std::fs::read_dir(cesta)
        .unwrap()
        .map(|s| s.unwrap().path())
        .filter(|s| s.to_string_lossy().contains(&jen))
        .collect();
    slozky.sort();
    let mut souhrn = Vec::new();
    let mut vady: Vec<[f64; 2]> = Vec::new();
    let mut vlny = Vec::new();
    let mut energie = Vec::new();
    for slozka in slozky {
        let body = nacti_rysy(&slozka);
        let [w, h] = body[0].rozmer.map(|x| x as u32);
        let fotka = jadro::Fotka {
            cesta: "dron.jpg".into(),
            meta: jadro::Metadata {
                sirka: w * 4,
                vyska: h * 4,
                ..Default::default()
            },
        };
        let mut p = jadro::Projekt::novy("Dron", jadro::seskup(vec![fotka; body.len()], 1).0);
        let snimky: Vec<_> = body.iter().cloned().map(Some).collect();
        let nazev = slozka.file_stem().unwrap().to_string_lossy().into_owned();
        let t = Instant::now();
        let m = match zmer(&snimky, Z, || Ok(()), |_, _| {}) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{nazev:14} NEZMĚŘENO {e}");
                continue;
            }
        };
        let cas = t.elapsed();
        let odhad = m.pozy.iter().filter(|p| p.odhad).count();
        let bez_kroku = m.kroky.iter().skip(1).filter(|k| k.is_none()).count();
        let (g, zk, strihu) = (m.perspektiva, m.zkresleni, m.strihy.len());
        let zarovnani_obou = [3, 10].map(|d| zarovnani(&body, &m, d));
        let mut s = Stabilizace {
            zkresleni: m.zkresleni,
            mereni: Some(m),
            ..Default::default()
        };
        s.nastav_profil(ProfilZaberu::Dron);
        p.stabilizace = Some(s);
        let k = p.nastav_stabilizaci();
        let s = p.stabilizace.as_ref().unwrap();
        let rezim = match (s.zapnuto, s.rezim) {
            (false, _) => "vypnuto",
            (_, RezimStabilizace::Plynule) => "let",
            _ => "visí",
        };
        let plynulost = s.plynulost;
        // I vypnuté vyrovnání změříme, ať je vidět, co by udělalo.
        p.stabilizace.as_mut().unwrap().zapnuto = true;
        let Some(plan) = p.plan_stabilizace() else {
            eprintln!(
                "{nazev:14} bez plánu ({rezim}) odhad={odhad} střihů={strihu} g={g:.2} zk={zk:.0}"
            );
            continue;
        };
        let bodu = zrychleni_bodu(&body, &plan, 1);
        let obdvou = zrychleni_bodu(&body, &plan, 2);
        let kvantil = |z: &[(usize, f64, f64)], f: fn(&(usize, f64, f64)) -> f64, q: f64| {
            let mut v: Vec<_> = z.iter().map(f).collect();
            v.sort_unstable_by(f64::total_cmp);
            v.get(((v.len() as f64 - 1.) * q) as usize)
                .copied()
                .unwrap_or(0.)
        };
        // Pomalé houpání se ukáže až na delším úseku.
        let houpani = zrychleni_bodu(&body, &plan, 8);
        if !houpani.is_empty() {
            let [a, b] = [
                kvantil(&houpani, |b| b.1, 0.5),
                kvantil(&houpani, |b| b.2, 0.5),
            ];
            vlny.push(((b + 0.3) / (a + 0.3)).ln());
        }
        let [a, b, c, d] = [
            kvantil(&bodu, |b| b.1, 0.5),
            kvantil(&bodu, |b| b.2, 0.5),
            kvantil(&bodu, |b| b.1, 0.9),
            kvantil(&bodu, |b| b.2, 0.9),
        ];
        let [e, f] = [
            kvantil(&obdvou, |b| b.1, 0.9),
            kvantil(&obdvou, |b| b.2, 0.9),
        ];
        let [z3, z10] = zarovnani_obou;
        souhrn.push([
            (b + 0.3) / (a + 0.3),
            (d + 0.3) / (c + 0.3),
            (f + 0.3) / (e + 0.3),
            z3 + 0.3,
            z10 + 0.3,
        ]);
        // Celková energie škubání, ve které váží nejvíc právě rychlé otočky.
        let rms = |f: fn(&(usize, f64, f64)) -> f64| {
            (bodu.iter().map(|b| f(b).powi(2)).sum::<f64>() / bodu.len().max(1) as f64).sqrt()
        };
        let (r0, r1) = (rms(|b| b.1), rms(|b| b.2));
        energie.push(((r1 + 0.3) / (r0 + 0.3)).ln());
        let mut horsi: Vec<_> = bodu.iter().filter(|b| b.2 > (1.3 * b.1).max(3.)).collect();
        horsi.sort_by(|a, b| b.2.total_cmp(&a.2));
        let okraju = plan.okraje.iter().filter(|o| **o != [0.; 4]).count();
        let okraj = plan.okraje.iter().flatten().copied().fold(0., f32::max);
        // Kolik procent strany nelze vzít ze sousedů a o kolik se obraz natočí.
        let nekryto = (0..plan.okraje.len())
            .map(|i| {
                let o = plan.okraje[i].iter().copied().fold(0., f32::max);
                100. * o * (1. - plan.pokryti(i))
            })
            .fold(0., f32::max);
        let natoceni = plan
            .zobrazeni
            .iter()
            .map(|z| z.matice[1][0].atan2(z.matice[0][0]).to_degrees().abs())
            .fold(0., f64::max);
        vady.push([f64::from(nekryto), natoceni]);
        let k = k.unwrap_or_default();
        eprintln!(
            "{nazev:14} {rezim:7} pl={plynulost:<3} g={g:.2} zk={zk:<4.0} odhad={odhad:<2} bezkroku={bez_kroku:<2} střihů={strihu} síla={:3.0} zoom={:.3} okraje={okraju}/{:.0}% | kontrola {:5.1}→{:4.1} míst={} | body ½ {a:4.1}→{b:4.1} 90% {c:5.1}→{d:4.1} ob2 {e:5.1}→{f:4.1} RMS {r0:.1}→{r1:.1} sed {z3:.1}/{z10:.1} nekryto {nekryto:.1}% natočí {natoceni:.1}° horších={} {:?} {cas:.1?}",
            plan.sila,
            plan.priblizeni,
            okraj * 100.,
            k.pred,
            k.po,
            k.mista.len(),
            horsi.len(),
            horsi
                .iter()
                .take(3)
                .map(|b| (b.0, b.1.round(), b.2.round()))
                .collect::<Vec<_>>(),
        );
    }
    let n = souhrn.len() as f64;
    let prumer: [f64; 5] =
        std::array::from_fn(|c| (souhrn.iter().map(|v| v[c].ln()).sum::<f64>() / n).exp());
    eprintln!(
        "CELKEM {n} neklid ½ {:.3} 90% {:.3} ob dva {:.3} ob osm {:.3} RMS {:.3} | zarovnání 3: {:.2} 10: {:.2} | nekryto Ø {:.2}% přes 2 %: {} | natočí Ø {:.2}° přes 3°: {}",
        prumer[0],
        prumer[1],
        prumer[2],
        (vlny.iter().sum::<f64>() / vlny.len().max(1) as f64).exp(),
        (energie.iter().sum::<f64>() / energie.len().max(1) as f64).exp(),
        prumer[3] - 0.3,
        prumer[4] - 0.3,
        vady.iter().map(|v| v[0]).sum::<f64>() / n,
        vady.iter().filter(|v| v[0] > 2.).count(),
        vady.iter().map(|v| v[1]).sum::<f64>() / n,
        vady.iter().filter(|v| v[1] > 3.).count()
    );
}

#[test]
fn dve_hloubky_se_stejnym_zrychlenim() {
    let mut a = vazba(1, 0, 0.);
    let mut b = vazba(2, 1, 0.);
    for (i, (u, v)) in a.body.iter_mut().zip(&mut b.body).enumerate() {
        let rychlost = if i % 2 == 0 { -5. } else { 23. };
        u.b[0] += rychlost * PX;
        v.a[0] -= (rychlost + 2.) * PX;
    }
    let p = vypocet::zrychleni(&a, &b).unwrap();
    assert!((p.x / PX - 2.).abs() < 1e-5);
}

#[test]
fn ridke_body_potrebuji_treti_snimek() {
    let rada: Vec<_> = (0..3)
        .map(|i| {
            Some(Rysy {
                rozmer: [1024, 768],
                body: (0..32)
                    .map(|j| rysy::Bod {
                        p: [
                            (j % 8) as f64 * 0.1 - 0.4 - i as f64 * PX,
                            (j / 8) as f64 * 0.2 - 0.3,
                        ],
                        bunka: j / 2,
                        kod: [j as u64; 4],
                    })
                    .collect(),
            })
        })
        .collect();
    assert!(zmer(&rada[..2], Z, || Ok(()), |_, _| {}).is_err());
    let m = zmer(&rada, Z, || Ok(()), |_, _| {}).unwrap();
    assert!((m.pozy[2].x / PX - 2.).abs() < 1e-5);
}

#[test]
fn chyba_zrychleni_nerozjede_drahu() {
    // Stojící kamera: zrychlení má malou stálou chybu, místní kroky šumí.
    let mut pozy: Vec<_> = (0..90)
        .map(|i| Poza::ze_slozek([0.002 * (f64::from(i) * 1.7).sin(), 0., 0., 0.]))
        .collect();
    let puvodni = pozy.clone();
    let kroky: Vec<_> = (0..90)
        .map(|i| Some(Poza::ze_slozek([0.003 * f64::from(i % 3 - 1), 0., 0., 0.])))
        .collect();
    let zmeny: Vec<_> = (0..90)
        .map(|_| Some(Poza::ze_slozek([2e-4, 0., 0., 0.])))
        .collect();
    vypocet::vyrovnej(&mut pozy, &kroky, &zmeny);
    assert_ne!(pozy, puvodni);
    for p in &pozy {
        assert!(p.x.abs() < 0.008, "{}", p.x);
    }
}

/// Dlouhé stání: všechny snímky sdílejí tytéž body s nepřesností polohy.
fn dlouhe_stani(n: usize, bodu: usize) -> (Vec<Option<Rysy>>, Vec<Poza>) {
    let nahoda = |a: usize, b: usize| sum(a as i32, b as i32) - 0.5;
    let pravda: Vec<_> = (0..n)
        .map(|i| {
            let t = i as f64;
            Poza::ze_slozek([
                0.02 * (t / 300.).sin() + 0.004 * (t * 1.7).sin(),
                0.015 * (t / 410.).cos() + 0.003 * (t * 2.3).cos(),
                0.002 * (t / 500.).sin(),
                0.,
            ])
        })
        .collect();
    let kody: Vec<[u64; 4]> = (0..bodu)
        .map(|b| [0, 1, 2, 3].map(|c| (nahoda(b, c + 7) * 1e18).to_bits() ^ nahoda(c, b).to_bits()))
        .collect();
    let snimky = pravda
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let zpet = inverze(&p.matice(0.));
            let body = (0..bodu)
                .map(|b| {
                    let mrizka = [(b % 16) as f64 + 0.5, (b / 16 % 12) as f64 + 0.5];
                    let q = [
                        (mrizka[0] / 16. - 0.5) * 1.55 + 0.08 * nahoda(b, 1),
                        (mrizka[1] / 12. - 0.5) * 1.15 + 0.08 * nahoda(b, 2),
                    ];
                    let [x, y] = zobraz(&zpet, q);
                    rysy::Bod {
                        p: [
                            x + 0.6 * PX * nahoda(i, 3 * b + 5),
                            y + 0.6 * PX * nahoda(i, 3 * b + 6),
                        ],
                        bunka: b % 192,
                        kod: kody[b],
                    }
                })
                .collect();
            Some(Rysy {
                rozmer: [1024, 768],
                body,
            })
        })
        .collect();
    (snimky, pravda)
}

#[test]
#[ignore = "Měří paměť, počet snímků je v DELKA"]
fn pamet_dlouhe_sekvence() {
    let n = std::env::var("DELKA").unwrap().parse().unwrap();
    let (s, pravda) = dlouhe_stani(n, 960);
    let t = std::time::Instant::now();
    let m = zmer(&s, Z, || Ok(()), |_, _| {}).unwrap();
    let prvni = inverze(&pravda[0].matice(0.));
    let mut chyby: Vec<_> = m
        .pozy
        .iter()
        .zip(&pravda)
        .map(|(p, q)| {
            let rozdil = krat(
                &inverze(&krat(&prvni, &q.matice(0.))),
                &p.matice(m.perspektiva),
            );
            let [x, y] = zobraz(&rozdil, [0.5, 0.4]);
            (x - 0.5).hypot(y - 0.4) / PX
        })
        .collect();
    chyby.sort_by(f64::total_cmp);
    println!(
        "{n}: {:.1} s, chyba v bodech ½ {:.4}, nejvíc {:.4}, zkreslení {}",
        t.elapsed().as_secs_f32(),
        chyby[n / 2],
        chyby[n - 1],
        m.zkresleni
    );
}

#[test]
fn kotvy_dlouhe_sekvence_ridnou() {
    let (s, _) = dlouhe_stani(1801, 200);
    let indexy: Vec<_> = (0..s.len()).collect();
    // Čtyři nejbližší hrany a k nim kotvy: všechny do 600 snímků, dál každá druhá a čtvrtá.
    for (i, hran) in [(600, 4 + 39), (1800, 4 + 39 + 20 + 10)] {
        let pary = parovani::spoj(&s, &indexy[..=i], 0., &|| Ok(())).unwrap();
        assert_eq!(pary.len(), hran);
    }
}

/// Neklid hotových snímků podle skutečných bodů, bez vlivu měření a plánu vyrovnání.
/// Vrací medián a 90 % společného cuknutí a medián pohybu ob osm snímků.
fn neklid_exportu(rysy: &[Rysy]) -> [f64; 3] {
    let kvantil = |v: &mut Vec<f64>, q: f64| {
        v.sort_unstable_by(f64::total_cmp);
        v.get((v.len().saturating_sub(1) as f64 * q) as usize)
            .copied()
            .unwrap_or(0.)
    };
    let zrychleni = |d: usize| -> Vec<Option<[f64; 2]>> {
        (d..rysy.len().saturating_sub(d))
            .into_par_iter()
            .map(|j| {
                let [w, h] = rysy[j].rozmer.map(|x| x as f64);
                let r = w.hypot(h) / 2. * 1920. / w;
                let zpet = parovani::shody(&rysy[j], &rysy[j - d]);
                let dal = parovani::shody(&rysy[j], &rysy[j + d]);
                let mut slozky = [Vec::new(), Vec::new()];
                for u in &zpet {
                    if let Some(v) = dal.iter().find(|v| v.a == u.a) {
                        for c in 0..2 {
                            slozky[c].push(r * (u.b[c] - 2. * u.a[c] + v.b[c]));
                        }
                    }
                }
                (slozky[0].len() >= 20).then(|| slozky.map(|mut v| kvantil(&mut v, 0.5)))
            })
            .collect()
    };
    let z = zrychleni(1);
    let mut cuknuti: Vec<_> = z
        .windows(3)
        .filter_map(|w| {
            let [a, b, c] = [w[0]?, w[1]?, w[2]?];
            Some((b[0] - (a[0] + c[0]) / 2.).hypot(b[1] - (a[1] + c[1]) / 2.))
        })
        .collect();
    let mut dlouhe: Vec<_> = zrychleni(8)
        .into_iter()
        .flatten()
        .map(|v| v[0].hypot(v[1]))
        .collect();
    [
        kvantil(&mut cuknuti, 0.5),
        kvantil(&mut cuknuti, 0.9),
        kvantil(&mut dlouhe, 0.5),
    ]
}

/// Porovná exporty téhož záběru, například ze dvou verzí aplikace.
#[test]
#[ignore = "Vyžaduje DRON_EXPORTY, dvě složky s body z dron_priprav_body oddělené čárkou"]
fn dron_hotove_exporty() {
    let cesty = std::env::var("DRON_EXPORTY").unwrap();
    let (a, b) = cesty.split_once(',').unwrap();
    let mut soubory: Vec<_> = std::fs::read_dir(a)
        .unwrap()
        .map(|s| s.unwrap().file_name())
        .collect();
    soubory.sort();
    let mut souhrn = Vec::new();
    for s in soubory {
        let [x, y] = [a, b].map(|c| neklid_exportu(&nacti_rysy(&std::path::Path::new(c).join(&s))));
        eprintln!("EXPORT {s:?} {x:.2?} → {y:.2?}");
        souhrn.push(std::array::from_fn::<f64, 3, _>(|i| {
            ((y[i] + 0.1) / (x[i] + 0.1)).ln()
        }));
    }
    let n = souhrn.len() as f64;
    let p: [f64; 3] = std::array::from_fn(|i| (souhrn.iter().map(|v| v[i]).sum::<f64>() / n).exp());
    eprintln!(
        "EXPORTY {n} poměr cuknutí ½ {:.3} 90% {:.3} ob osm {:.3}",
        p[0], p[1], p[2]
    );
}

#[test]
fn hrube_kroky_spoji_plynuly_zaber() {
    // Známá dráha: 12 snímků, kamera letí, natáčí se a přibližuje.
    let draha: Vec<_> = (0..12)
        .map(|i| {
            let t = f64::from(i);
            Poza::ze_slozek([0.03 * t, 0.01 * t, 0.02 * t, 0.005 * t])
        })
        .collect();
    for g in [0., 0.8] {
        let mezi = |j: usize, i: usize| {
            let rel = krat(&inverze(&draha[j].matice(g)), &draha[i].matice(g));
            let body = [[-0.6, -0.4], [0.6, -0.4], [0.6, 0.4], [-0.6, 0.4], [0.; 2]].map(|a| {
                parovani::Shoda {
                    a,
                    b: zobraz(&rel, a),
                    bunka: 0,
                    vaha: 1.,
                }
            });
            vypocet::dolad(Poza::default(), g, &body, 0.1)
        };
        let krok = |i: usize| Some(mezi(i - 1, i));
        let nezmereno = Poza {
            odhad: true,
            ..Poza::default()
        };
        // Druhá část má vlastní počátek a snímky kolem ní se nezměřily.
        let vychozi = || {
            let mut pozy = draha.clone();
            pozy[2] = nezmereno;
            pozy[5..9].fill(nezmereno);
            for (i, p) in pozy.iter_mut().enumerate().skip(9) {
                *p = mezi(9, i);
            }
            (pozy, vec![None; 12], vec![0, 7, 12])
        };
        let sedi = |pozy: &[Poza]| {
            for (p, q) in pozy.iter().zip(&draha) {
                for b in [[0.; 2], [0.5, 0.3]] {
                    let [x, y] = [p, q].map(|p| zobraz(&p.matice(g), b));
                    let d = (x[0] - y[0]).hypot(x[1] - y[1]);
                    assert!(d < 0.003, "{g}: {x:?} {y:?}");
                }
            }
        };
        let (mut pozy, mut kroky, mut meze) = vychozi();
        vypocet::dopln_hrube(&mut pozy, &mut kroky, &mut meze, &[], g, krok);
        assert_eq!(meze, [0, 12]);
        assert!(pozy.iter().all(|p| !p.odhad) && kroky[5..=9].iter().all(Option::is_some));
        sedi(&pozy);
        // Střih zadaný uživatelem se nespojí.
        let (mut pozy, mut kroky, mut meze) = vychozi();
        vypocet::dopln_hrube(&mut pozy, &mut kroky, &mut meze, &[7], g, krok);
        assert_eq!(meze, [0, 7, 12]);
        assert!(!pozy[6].odhad && pozy[8].odhad && kroky[7].is_none());
        sedi(&pozy[..7]);
        // Bez společných bodů zůstane část samostatná, i když chybí až další krok.
        for (chybi, cekane) in [(7, 7), (9, 9)] {
            let (mut pozy, mut kroky, mut meze) = vychozi();
            vypocet::dopln_hrube(&mut pozy, &mut kroky, &mut meze, &[], g, |i| {
                krok(i).filter(|_| i != chybi)
            });
            assert_eq!(meze, [0, cekane, 12]);
            assert_eq!(pozy[11], mezi(9, 11));
        }
    }
}

#[test]
fn zjemneni_srovna_drobne_chveni_a_nerozjede_drahu() {
    // Rovnoměrný let nad scénou se třemi hloubkami, dráha se o kousek chvěje.
    let n = 40;
    let nahoda = |a: usize, b: usize| sum(a as i32, b as i32) - 0.5;
    for g in [0., 0.8] {
        let pravda: Vec<_> = (0..n)
            .map(|i| Poza::ze_slozek([0.01 * i as f64, 0., 0., 0.]))
            .collect();
        let mut pozy = pravda.clone();
        for (i, p) in pozy.iter_mut().enumerate() {
            p.x += 0.004 * nahoda(i, 1);
            p.y += 0.004 * nahoda(i, 2);
        }
        pozy[30].odhad = true;
        let trojice = |j: usize| -> Vec<_> {
            (0..60)
                .map(|b| {
                    let v = [1.2 * nahoda(b, 3), 0.8 * nahoda(b, 4)];
                    let paralaxa = 0.002 * (b % 3) as f64;
                    [j - 1, j, j + 1].map(|i| {
                        let m = krat(&inverze(&pravda[i].matice(g)), &pravda[j].matice(g));
                        let [x, y] = zobraz(&m, v);
                        [x - paralaxa * (i as f64 - j as f64), y]
                    })
                })
                .collect()
        };
        let chveni = |pozy: &[Poza]| {
            (1..n - 1)
                .filter(|j| !(28..33).contains(j))
                .map(|j| {
                    let d =
                        |f: fn(&Poza) -> f64| f(&pozy[j - 1]) - 2. * f(&pozy[j]) + f(&pozy[j + 1]);
                    d(|p| p.x).hypot(d(|p| p.y))
                })
                .sum::<f64>()
        };
        let pred = pozy.clone();
        vypocet::zjemni(&mut pozy, &[0, n], g, trojice);
        assert!(
            chveni(&pozy) < 0.35 * chveni(&pred),
            "{g}: {} {}",
            chveni(&pozy),
            chveni(&pred)
        );
        assert!(pozy[30].odhad);
        for (p, q) in pozy.iter().zip(&pravda) {
            assert!((p.x - q.x).hypot(p.y - q.y) < 0.006);
        }
    }
}
