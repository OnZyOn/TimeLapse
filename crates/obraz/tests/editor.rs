use jadro::{Obraz, Upravy};
use obraz::*;
use std::time::Instant;

fn linearni(x: f64) -> f64 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn lab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = [
        (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047,
        0.2126729 * r + 0.7151522 * g + 0.072175 * b,
        (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883,
    ]
    .map(|v| {
        if v > 216. / 24389. {
            v.cbrt()
        } else {
            (24389. / 27. * v + 16.) / 116.
        }
    });
    [116. * y - 16., 500. * (x - y), 200. * (y - z)]
}

fn de00([l, a, b]: [f64; 3], [m, d, e]: [f64; 3]) -> f64 {
    let pomer = |c: f64| (c.powi(7) / (c.powi(7) + 25f64.powi(7))).sqrt();
    let k = 1.5 - 0.5 * pomer((a.hypot(b) + d.hypot(e)) / 2.);
    let (c, f) = ((k * a).hypot(b), (k * d).hypot(e));
    let u = b.atan2(k * a).to_degrees().rem_euclid(360.);
    let v = e.atan2(k * d).to_degrees().rem_euclid(360.);
    let (dh, h) = if c * f == 0. {
        (0., u + v)
    } else if (v - u).abs() <= 180. {
        (v - u, (u + v) / 2.)
    } else {
        (
            (v - u + 180.).rem_euclid(360.) - 180.,
            ((u + v) / 2. + 180.).rem_euclid(360.),
        )
    };
    let cos = |x: f64| x.to_radians().cos();
    let t = 1. - 0.17 * cos(h - 30.) + 0.24 * cos(2. * h) + 0.32 * cos(3. * h + 6.)
        - 0.20 * cos(4. * h - 63.);
    let y = ((l + m) / 2. - 50.).powi(2);
    let q = (c + f) / 2.;
    let dl = (m - l) / (1. + 0.015 * y / (20. + y).sqrt());
    let dc = (f - c) / (1. + 0.045 * q);
    let ds = 2. * (c * f).sqrt() * (dh / 2.).to_radians().sin() / (1. + 0.015 * q * t);
    let rt = -2.
        * pomer(q)
        * (60. * (-((h - 275.) / 25.).powi(2)).exp())
            .to_radians()
            .sin();
    (dl * dl + dc * dc + ds * ds + rt * dc * ds).sqrt()
}
#[test]
fn kontrola_de00() {
    assert!((de00([50., 2.6772, -79.7751], [50., 0., -82.7485]) - 2.0425).abs() < 0.0001);
}
fn typicke() -> Parametry {
    let mut p = Parametry {
        opar_svetlo: Some([0.71, 0.8, 0.85]),
        upravy: Upravy {
            teplota: 7100.,
            odstin: 5.,
            expozice: 0.23,
            stiny: 23.,
            svetla: -35.,
            kontrast: 12.,
            opar: 9.,
            sum: 30.,
            zivost: 16.,
            sytost: 4.,
            vinetace: -15.,
            doostreni: 32.,
            zretelnost: 20.,
            ..Default::default()
        },
        ..Default::default()
    };
    p.upravy.hsl[5] = [8., -10., 5.];
    p
}
fn motiv(w: u32, h: u32) -> Obraz {
    Obraz::z_funkce(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let z = 0.07
            + 0.09 * (1. + (u * 45.).cos() * (v * 29.).sin())
            + 0.012 * ((x * 23 + y * 19) as f32).sin();
        [z + 0.45 * u, z + 0.39 * v, z + 0.35 * (1. - u)]
    })
}
fn shoda(m: &Motor) {
    let z = m.nahraj(&motiv(768, 512));
    let mut p = typicke();
    p.geometrie.narovnani = 3.;
    let a = m.vykresli(&z, &p).unwrap();
    p.max_strana = Some(384);
    let b = m.vykresli(&z, &p).unwrap();
    assert_eq!((b.sirka, b.vyska), (384, 256));
    let rgb = |v: &Vystup, i: usize, k: usize| linearni(v.data[i][k] as f64 / 65535.);
    let mut rozdily: Vec<_> = (0..b.data.len())
        .map(|i| {
            let j = i / 384 * 1536 + i % 384 * 2;
            let velky = lab(std::array::from_fn(|k| {
                [0, 1, 768, 769]
                    .map(|d| rgb(&a, j + d, k))
                    .iter()
                    .sum::<f64>()
                    / 4.
            }));
            de00(velky, lab(std::array::from_fn(|k| rgb(&b, i, k))))
        })
        .collect();
    rozdily.sort_by(f64::total_cmp);
    let prumer = rozdily.iter().sum::<f64>() / rozdily.len() as f64;
    let p99 = rozdily[rozdily.len() * 99 / 100];
    eprintln!("ΔE00 průměr {prumer}, p99 {p99}");
    assert!(prumer <= 0.5 && p99 <= 2.);
}
fn neutralita(m: &Motor) {
    let vzorek = |x: u32, y: u32| [x, y * 17, (x * 11 + y * 7) % 256];
    let o = Obraz::z_funkce(256, 16, |x, y| {
        let [r, g, b] = vzorek(x, y).map(|v| linearni(v as f64 / 255.) as f32);
        [
            0.627404 * r + 0.329283 * g + 0.043313 * b,
            0.069097 * r + 0.919540 * g + 0.011363 * b,
            0.0163916 * r + 0.0880132 * g + 0.8955952 * b,
        ]
    });
    let z = m.nahraj(&o);
    let a = m.vykresli(&z, &Parametry::default()).unwrap();
    let mut chyba = 0.;
    for (i, p) in a.data.iter().enumerate() {
        for (v, c) in p.iter().zip(vzorek(i as u32 % 256, i as u32 / 256)) {
            chyba = f64::max(chyba, (*v as f64 / 257. - c as f64).abs());
        }
    }
    eprintln!("Největší odchylka {chyba}/255");
    assert!(chyba <= 2.);
    let t = m.vykresli_texturu(&z, &Default::default()).unwrap();
    assert_eq!(t.format(), wgpu::TextureFormat::Rgba8Unorm);
    assert!(
        t.usage()
            .contains(wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC)
    );
}
fn geometrie(m: &Motor) {
    let z = m.nahraj(&Obraz::z_funkce(3, 2, |x, y| {
        [(1 + x + 3 * y) as f32 / 10.; 3]
    }));
    let mut p = Parametry::default();
    for (i, hodnoty) in [
        [1, 2, 3, 4, 5, 6],
        [4, 1, 5, 2, 6, 3],
        [6, 5, 4, 3, 2, 1],
        [3, 6, 2, 5, 1, 4],
    ]
    .iter()
    .enumerate()
    {
        p.geometrie.ctvrtky = i as u8;
        let a = m.vykresli_linearne(&z, &p).unwrap();
        assert_eq!(a.sirka, if i % 2 == 0 { 3 } else { 2 });
        for (b, c) in a.data.iter().zip(hodnoty) {
            assert!((f32::from(b[0]) * 10. - *c as f32).abs() < 0.01)
        }
    }
    let z = m.nahraj(&Obraz::z_funkce(100, 50, |_, _| [0.4; 3]));
    p.geometrie.narovnani = -31.;
    let a = m.vykresli_linearne(&z, &p).unwrap();
    assert!(a.data.iter().all(|v| f32::from(v[0]) > 0.39));
    p.geometrie.orez = [0.1, 0.2, 0.9, 0.8];
    let a = m.vykresli(&z, &p).unwrap();
    assert_eq!((a.sirka, a.vyska), (40, 60));
    p.max_strana = Some(30);
    let a = m.vykresli(&z, &p).unwrap();
    assert_eq!((a.sirka, a.vyska), (20, 30));
}
fn odolnost(m: &Motor) {
    for (w, h) in [(1, 1), (3, 2), (79, 49)] {
        let z = m.nahraj(&Obraz::z_funkce(w, h, |x, _| {
            [
                f32::INFINITY,
                -100.,
                if x % 2 == 0 { 65504. } else { f32::NAN },
            ]
        }));
        for v in [-100., 100.] {
            let p = Parametry {
                upravy: Upravy {
                    expozice: v,
                    kontrast: v,
                    svetla: v,
                    stiny: v,
                    bila: v,
                    cerna: v,
                    teplota: if v > 0. { 12000. } else { 2000. },
                    odstin: v,
                    zivost: v,
                    sytost: v,
                    hsl: [[v; 3]; 8],
                    zretelnost: v,
                    opar: v,
                    doostreni: 100.,
                    sum: 100.,
                    vinetace: v,
                    ..Default::default()
                },
                ..Default::default()
            };
            let o = m.vykresli_linearne(&z, &p).unwrap();
            assert!(o.data.iter().flatten().all(|x| x.is_finite()));
        }
    }
    let z = m.nahraj(&motiv(23, 15));
    std::thread::scope(|s| {
        for i in [0., 1.] {
            let z = z.clone();
            let m = m.clone();
            s.spawn(move || {
                let mut p = typicke();
                p.upravy.expozice = i;
                let vzor = m.vykresli(&z, &p).unwrap();
                for _ in 0..50 {
                    assert_eq!(m.vykresli(&z, &p).unwrap().data, vzor.data)
                }
            });
        }
    });
}
fn smer(m: &Motor) {
    let o = Obraz::z_funkce(9, 9, |x, y| {
        if x == 4 && y == 4 {
            [0.28; 3]
        } else {
            [0.23; 3]
        }
    });
    let z = m.nahraj(&o);
    let rostouci = |nazev: &str, hodnoty: [f32; 3]| {
        assert!(
            hodnoty[0] < hodnoty[1] && hodnoty[1] < hodnoty[2],
            "{nazev} {hodnoty:?}"
        )
    };
    for nazev in [
        "expozice",
        "kontrast",
        "svetla",
        "stiny",
        "bila",
        "cerna",
        "krivka",
        "teplota",
        "odstin",
        "zretelnost",
        "opar",
        "vinetace",
        "doostreni",
        "sum",
        "skok",
        "blikani",
        "r",
        "b",
        "zivost",
        "sytost",
    ] {
        let zaklad = match nazev {
            "cerna" => [0.055; 3],
            "bila" | "svetla" => [0.65; 3],
            "zivost" | "sytost" => [0.31, 0.22, 0.18],
            _ => [0.26; 3],
        };
        let zdroj = if matches!(nazev, "zretelnost" | "doostreni" | "sum") {
            z.clone()
        } else {
            m.nahraj(&Obraz::z_funkce(9, 9, |_, _| zaklad))
        };
        rostouci(
            nazev,
            [-1., 0., 1.].map(|t| {
                let mut p = Parametry::default();
                let u = &mut p.upravy;
                let v = t * 55.;
                match nazev {
                    "expozice" => u.expozice = t,
                    "kontrast" => u.kontrast = v,
                    "svetla" => u.svetla = v,
                    "stiny" => u.stiny = v,
                    "bila" => u.bila = v,
                    "cerna" => u.cerna = v,
                    "krivka" => u.krivka[1] += t * 0.1,
                    "teplota" => u.teplota += t * 2000.,
                    "odstin" => u.odstin = v,
                    "zretelnost" => u.zretelnost = v,
                    "opar" => u.opar = v,
                    "vinetace" => u.vinetace = v,
                    "doostreni" => u.doostreni = 50. + 50. * t,
                    "sum" => u.sum = 50. + 50. * t,
                    "skok" => p.korekce.skok = t,
                    "blikani" => p.korekce.blikani = t,
                    "r" => p.korekce.barva[0] = t,
                    "b" => p.korekce.barva[1] = t,
                    "zivost" => u.zivost = v,
                    "sytost" => u.sytost = v,
                    _ => unreachable!(),
                }
                let a = m.vykresli_linearne(&zdroj, &p).unwrap();
                let [r, g, b] = a.rgb(4, 4);
                if t == 0. && nazev == "teplota" {
                    assert!((r - b).abs() < 0.001 && (g - 0.26).abs() < 0.001)
                }
                match nazev {
                    "sum" | "opar" => -g,
                    "vinetace" => a.jas(0, 0),
                    "teplota" | "zivost" | "sytost" => r - b,
                    "odstin" => r + b - 2. * g,
                    "r" => r,
                    "b" => b,
                    _ => g,
                }
            }),
        );
    }
    // Osm barev s nízkou chromatičností uvnitř gamutu displeje.
    for (i, h) in [29f32, 55., 105., 145., 195., 264., 300., 338.]
        .into_iter()
        .enumerate()
    {
        let (b, a) = h.to_radians().sin_cos();
        let (a, b) = (a * 0.05, b * 0.05);
        let [l, n, s] = [
            0.62 + 0.39633778 * a + 0.21580376 * b,
            0.62 - 0.10556135 * a - 0.06385417 * b,
            0.62 - 0.08948418 * a - 1.2914855 * b,
        ]
        .map(|x| x.powi(3));
        let (r, g, b) = (
            4.076742 * l - 3.307712 * n + 0.23097 * s,
            -1.268438 * l + 2.609757 * n - 0.341319 * s,
            -0.004196 * l - 0.703419 * n + 1.707615 * s,
        );
        let z = m.nahraj(&Obraz::z_funkce(1, 1, |_, _| {
            [
                0.627404 * r + 0.329283 * g + 0.043313 * b,
                0.069097 * r + 0.919540 * g + 0.011363 * b,
                0.0163916 * r + 0.0880132 * g + 0.8955952 * b,
            ]
        }));
        for k in 0..3 {
            let hodnoty = [-45., 0., 45.].map(|t| {
                let mut p = Parametry::default();
                p.upravy.hsl[i][k] = t;
                let o = m.vykresli(&z, &p).unwrap();
                let [l, a, b] = lab(std::array::from_fn(|j| {
                    linearni(o.data[0][j] as f64 / 65535.)
                }));
                [b.atan2(a), a.hypot(b), l][k] as f32
            });
            if k == 0 {
                rostouci(jadro::BARVY[i], hodnoty.map(|v| (v - hodnoty[1]).sin()))
            } else {
                rostouci(jadro::BARVY[i], hodnoty)
            }
        }
    }
}
#[test]
fn raw_kotvy_a_monotonie() {
    assert_eq!(raw_krivka(0.), 0.);
    assert!((raw_krivka(0.0001) / 0.0001 - 0.8).abs() < 0.002);
    assert!((raw_krivka(0.18) - 0.22).abs() < 0.001);
    assert!((raw_krivka(0.7) - 0.7).abs() < 0.015);
    assert!((0.95..0.99).contains(&raw_krivka(4.)));
    assert!(raw_krivka(8.) < 1.);
    for ev in [-1_f32, 0., 1.] {
        let krok = 0.001 * ev.exp2();
        for i in 0..8000 {
            assert!(raw_krivka(i as f32 * krok) < raw_krivka((i + 1) as f32 * krok));
        }
    }
}

fn raw_na_gpu(m: &Motor) {
    let hodnoty = [
        0., 0.002, 0.01, 0.09, 0.18, 0.36, 0.7, 0.99, 1., 1.5, 2., 3., 4., 8.,
    ];
    let z = m.nahraj(&Obraz::z_funkce(hodnoty.len() as u32, 1, |x, _| {
        [hodnoty[x as usize]; 3]
    }));
    let mut p = Parametry::default();
    let puvodni = m.vykresli(&z, &p).unwrap();
    for (&x, pixel) in hodnoty.iter().zip(&puvodni.data) {
        let x = half::f16::from_f32(x).to_f32();
        let nad = (x - 0.99).max(0.);
        let ocekavany = x.min(0.99) + nad / (1. + 100. * nad);
        assert!((linearni(f64::from(pixel[1]) / 65535.) - f64::from(ocekavany)).abs() < 0.0006);
    }

    p.raw = true;
    for ev in [-1_f32, 0., 1.] {
        p.upravy.expozice = ev;
        let obraz = m.vykresli(&z, &p).unwrap();
        assert!(
            obraz
                .data
                .windows(2)
                .all(|dvojice| dvojice[0][1] < dvojice[1][1])
        );
        for (&x, &[r, g, b, _]) in hodnoty.iter().zip(&obraz.data) {
            assert!(r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1);
            let x = half::f16::from_f32(x).to_f32() * ev.exp2();
            assert!((linearni(f64::from(g) / 65535.) - f64::from(raw_krivka(x))).abs() < 0.00006);
        }
    }
    p.raw = false;
    p.upravy.expozice = 0.;
    assert_eq!(m.vykresli(&z, &p).unwrap().data, puvodni.data);

    // Tónová úprava před výstupní křivkou zachová rozdíly nad bílou.
    let z = m.nahraj(&Obraz::z_funkce(2, 1, |x, _| [1. + x as f32 * 0.5; 3]));
    p.raw = true;
    p.upravy.krivka[4] = 0.875;
    let obraz = m.vykresli(&z, &p).unwrap();
    for (&pixel, x) in obraz.data.iter().zip([0.875, 1.125]) {
        assert!(
            (linearni(f64::from(pixel[1]) / 65535.) - f64::from(raw_krivka(x))).abs() < 0.00006
        );
    }
    p.upravy.krivka[4] = 1.;

    // Silný kontrast nesmí přetečením mezitextury změnit bílou na černou.
    let z = m.nahraj(&Obraz::z_funkce(1, 1, |_, _| [65504.; 3]));
    p.raw = true;
    p.upravy.kontrast = 100.;
    assert!(m.vykresli_linearne(&z, &p).unwrap().jas(0, 0) > 0.99);
}

fn dokresleny_okraj(m: &Motor) {
    let scena = motiv(320, 240);
    let z = m.nahraj(&scena);
    let posun = |r: f64| jadro::Zobrazeni {
        matice: jadro::Poza::ze_slozek([12. / r, -7. / r, 0.08, 0.]).matice(0.),
        k: 0.,
    };
    let mut p = Parametry {
        zobrazeni: Some(posun(200.)),
        ..Default::default()
    };
    let cela = m.vykresli_linearne(&z, &p).unwrap();
    p.okraj = [32, 24, 32, 24];
    p.zobrazeni = Some(posun(160.));
    let cast = m.vykresli_linearne(&z, &p).unwrap();
    assert_eq!([cast.sirka, cast.vyska], [256, 192]);
    for y in 0..192 {
        for x in 0..256 {
            let a = cast.rgb(x, y);
            let b = cela.rgb(x + 32, y + 24);
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() < 0.002, "{x},{y}: {a:?} {b:?}");
            }
        }
    }

    let foto = m.nahraj(&Obraz::z_funkce(256, 192, |x, y| scena.rgb(x + 17, y + 27)));
    let mut p = Parametry::default();
    let puvodni = m.vykresli(&foto, &p).unwrap().data;
    p.okraj = [0; 4];
    assert_eq!(m.vykresli(&foto, &p).unwrap().data, puvodni);
    p.okraj = [17, 27, 47, 21];
    assert_eq!(m.vykresli(&z, &p).unwrap().data, puvodni);
}

fn stabilizace(m: &Motor) {
    let (w, h) = (480, 320);
    let rozmer = [w as f32, h as f32];
    // Málo syté barvy, aby je nezměnilo stlačení do rozsahu Rec.709.
    let motiv = |[u, v]: [f32; 2]| {
        [
            0.4 + 0.07 * (u * 11.).sin(),
            0.4 + 0.08 * (v * 9.).cos(),
            0.4 + 0.07 * ((u + v) * 7.).sin(),
        ]
    };
    let stred =
        |x: u32, y: u32, w: u32, h: u32| [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32];
    let zdroj = m.nahraj(&Obraz::z_funkce(w, h, |x, y| motiv(stred(x, y, w, h))));
    let mut p = Parametry::default();
    let puvodni = m.vykresli_linearne(&zdroj, &p).unwrap();
    p.zobrazeni = Some(jadro::Zobrazeni::default());
    let jednotkove = m.vykresli_linearne(&zdroj, &p).unwrap();
    for (a, b) in puvodni.data.iter().zip(&jednotkove.data) {
        for k in 0..3 {
            assert!((f32::from(a[k]) - f32::from(b[k])).abs() < 0.002);
        }
    }

    let z = jadro::Zobrazeni {
        matice: jadro::Poza::ze_slozek([0.08, -0.06, 5f64.to_radians(), 0.]).matice(0.7),
        k: -0.08,
    };
    p.zobrazeni = Some(z);
    for (max_strana, geometrie) in [
        (None, jadro::Geometrie::default()),
        (Some(120), jadro::Geometrie::default()),
        (
            None,
            jadro::Geometrie {
                orez: [0.12, 0.2, 0.94, 0.8],
                narovnani: 13.,
                ctvrtky: 1,
            },
        ),
    ] {
        p.max_strana = max_strana;
        p.geometrie = geometrie;
        let obraz = m.vykresli_linearne(&zdroj, &p).unwrap();
        let mut overeno = 0;
        for (i, skutecne) in obraz.data.iter().enumerate() {
            let (x, y) = (i as u32 % obraz.sirka, i as u32 / obraz.sirka);
            let uv = stred(x, y, obraz.sirka, obraz.vyska);
            let bod = if p.geometrie.ctvrtky == 0 {
                let r = f64::from(rozmer[0]).hypot(f64::from(rozmer[1])) * 0.5;
                let b =
                    std::array::from_fn(|k| (f64::from(uv[k]) - 0.5) * f64::from(rozmer[k]) / r);
                let b = z.na_fotku(b);
                std::array::from_fn(|k| (0.5 + b[k] * r / f64::from(rozmer[k])) as f32)
            } else {
                z.na_podil(rozmer, jadro::na_zdroj(&p.geometrie, rozmer, uv))
            };
            // Okolí filtru za hranou fotky schová přiblížení, stačí platné hodnoty.
            let okraj = 3. * rozmer[0].max(rozmer[1]) / obraz.sirka.max(obraz.vyska) as f32;
            if (0..2).any(|k| (bod[k] - 0.5).abs() * rozmer[k] > rozmer[k] / 2. - okraj) {
                assert!(skutecne.iter().all(|x| x.is_finite()));
                continue;
            }
            overeno += 1;
            let ocekavane = motiv(bod);
            for k in 0..3 {
                assert!(
                    (f32::from(skutecne[k]) - ocekavane[k]).abs() < 0.002,
                    "({x}, {y}) → {bod:?}, {k}: {:?} != {}",
                    skutecne[k],
                    ocekavane[k]
                );
            }
        }
        assert!(overeno * 10 > obraz.data.len() * 7);
    }
}

#[test]
fn editor_na_gpu() {
    let m = match Motor::samostatny() {
        Ok(m) => m,
        Err(e) if e.to_string().contains("No suitable graphics adapter") => {
            eprintln!("Přeskakuji obrazové testy GPU. {e}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    pokrocile(&m);
    raw_na_gpu(&m);
    neutralita(&m);
    geometrie(&m);
    stabilizace(&m);
    dokresleny_okraj(&m);
    shoda(&m);
    smer(&m);
    odolnost(&m);
}
#[test]
#[ignore]
fn cas_2048() {
    let a =
        pollster::block_on(wgpu::Instance::default().request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(a.request_device(&wgpu::DeviceDescriptor {
        required_limits: a.limits(),
        ..Default::default()
    }))
    .unwrap();
    let m = Motor::ze_zarizeni(d.clone(), q);
    let z = m.nahraj(&motiv(2048, 1365));
    for raw in [false, true] {
        let mut p = typicke();
        p.raw = raw;
        let mut casy = vec![];
        for i in 0..23 {
            p.upravy.expozice = i as f32 * 0.01;
            let zacatek = Instant::now();
            let _t = m.vykresli_texturu(&z, &p).unwrap();
            d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            if i >= 3 {
                casy.push(zacatek.elapsed().as_secs_f64() * 1000.);
            }
        }
        casy.sort_by(f64::total_cmp);
        eprintln!(
            "2048 px, RAW {raw}, průměr {:.3} ms, medián {:.3} ms",
            casy.iter().sum::<f64>() / 20.,
            casy[10]
        );
    }
}

fn pokrocile(m: &Motor) {
    let z = m.nahraj(&Obraz::z_funkce(101, 101, |x, y| {
        if x == 50 && y == 50 {
            [0.; 3]
        } else {
            [0.15 + x as f32 * 0.001; 3]
        }
    }));
    let obraz = |p: &Parametry| m.vykresli(&z, p).unwrap().data;
    let mereni = |p: &Parametry| m.vykresli_linearne(&z, p).unwrap();
    let mut p = Parametry::default();
    let vzor = obraz(&p);
    let jas = mereni(&p);
    p.upravy.tonovani.kola[1].odstin = 45.;
    p.upravy.tonovani.vyvazeni = 15.;
    assert_eq!(obraz(&p), vzor);
    p.upravy.detail.zrno = 75.;
    let zrno = obraz(&p);
    assert_ne!(zrno, vzor);
    assert_eq!(zrno, obraz(&p));
    let mut cpu = vzor.clone();
    for (y, radek) in cpu.chunks_mut(101).enumerate() {
        zrno_radku(radek, y, 101, &p.upravy.detail, p.zrno_semeno);
    }
    // CPU dostává už zaokrouhlené sRGB. GPU zaokrouhlí až po přidání zrna.
    let odchylka: u64 = cpu
        .iter()
        .zip(&zrno)
        .map(|(a, b)| u64::from(a[0].abs_diff(b[0])))
        .sum();
    assert!(odchylka < 5 * cpu.len() as u64);
    p.upravy.detail.velikost_zrna = 95.;
    assert_ne!(zrno, obraz(&p));
    p.upravy.detail.velikost_zrna = 25.;
    p.zrno_semeno = 1;
    assert_ne!(zrno, obraz(&p));
    assert_eq!(mereni(&p).data, jas.data);
    p.bez_zrna = true;
    assert_eq!(obraz(&p), vzor);
    p.skvrny.push(jadro::Skvrna {
        cil: [0.5; 2],
        zdroj: [0.25, 0.5],
        polomer: 0.07,
    });
    assert!((mereni(&p).jas(50, 50) - 0.2).abs() < 0.002);
    p.upravy.masky.push(jadro::Maska {
        id: 1,
        tvar: jadro::Tvar::Prechod {
            stred: [0.5; 2],
            uhel: 0.,
            sirka: 0.1,
        },
        sila: 100.,
        mekkost: 0.,
        jas: None,
        obratit: false,
        upravy: jadro::Mistni {
            expozice: 1.,
            ..Default::default()
        },
    });
    let prechod = mereni(&p);
    let rozsireny = m.nahraj(&Obraz::z_funkce(130, 123, |x, y| {
        if x == 63 && y == 59 {
            [0.; 3]
        } else {
            [0.15 + (x as f32 - 13.) * 0.001; 3]
        }
    }));
    p.okraj = [13, 9, 16, 13];
    let s_okrajem = m.vykresli_linearne(&rozsireny, &p).unwrap();
    p.okraj = [0; 4];
    assert_eq!(s_okrajem.data.len(), prechod.data.len());
    for (a, b) in s_okrajem.data.iter().zip(&prechod.data) {
        assert!((f32::from(a[0]) - f32::from(b[0])).abs() < 0.002);
    }
    assert_eq!(prechod.jas(10, 20), jas.jas(10, 20));
    assert!(prechod.jas(90, 20) > 1.95 * jas.jas(90, 20));
    p.upravy.masky[0].jas = Some(jadro::RozsahJasu {
        od: 0.4,
        do_: 0.6,
        mekkost: 0.02,
    });
    assert_eq!(mereni(&p).jas(90, 20), jas.jas(90, 20));
    p.korekce.skok = 1.;
    assert!(mereni(&p).jas(90, 20) > 3.9 * jas.jas(90, 20));
    p.korekce.skok = 0.;
    p.upravy.masky[0].jas = None;
    p.masky = Some(vec![]);
    assert_eq!(mereni(&p).jas(90, 20), jas.jas(90, 20));
    p = Parametry::default();
    for i in 0..3 {
        p.upravy.krivky_rgb.0[i][1] = 0.4;
        assert!(obraz(&p)[100][i] > vzor[100][i]);
        p.upravy.krivky_rgb = Default::default();
    }
    p.upravy.tonovani.kola[2].jas = 50.;
    let zaklad = mereni(&p).jas(50, 20);
    p.upravy.tonovani.vyvazeni = 80.;
    assert!(mereni(&p).jas(50, 20) > zaklad);
    p.upravy.tonovani.vyvazeni = 0.;
    p.upravy.tonovani.prolnuti = 100.;
    assert!(mereni(&p).jas(50, 20) > zaklad);
    p.upravy.tonovani = Default::default();
    p.upravy.tonovani.kola[3].jas = 50.;
    assert!(mereni(&p).jas(20, 20) > jas.jas(20, 20));
    p.upravy.tonovani.kola[3].jas = 0.;
    p.upravy.tonovani.kola[3].sytost = 50.;
    assert!(obraz(&p)[100][0] > vzor[100][0]);
    p = Parametry::default();
    p.upravy.vinetace = -60.;
    let roh = mereni(&p).jas(10, 10);
    p.upravy.detail.vinetace_stred = 80.;
    assert!(mereni(&p).jas(10, 10) > roh);
    p.upravy.detail.vinetace_stred = 50.;
    p.upravy.detail.vinetace_mekkost = 80.;
    assert!(mereni(&p).jas(10, 10) < roh);
    p.upravy.detail.vinetace_mekkost = 50.;
    p.upravy.detail.vinetace_kulatost = -50.;
    assert!(mereni(&p).jas(10, 10) > roh);

    let z = m.nahraj(&Obraz::z_funkce(21, 21, |x, y| {
        if x == 10 && y == 10 {
            [0.27, 0.21, 0.21]
        } else {
            [0.2; 3]
        }
    }));
    let stred = |p: &Parametry| m.vykresli_linearne(&z, p).unwrap();
    p = Parametry::default();
    let a = stred(&p);
    p.upravy.detail.barevny_sum = 100.;
    let b = stred(&p);
    assert!(b.data[220][0] < a.data[220][0]);
    assert!((a.jas(10, 10) - b.jas(10, 10)).abs() < 0.001);
    p.upravy.detail.barevny_sum = 0.;
    p.upravy.detail.textura = 80.;
    assert!(stred(&p).jas(10, 10) > a.jas(10, 10));
    p.upravy.detail.textura = 0.;
    p.upravy.doostreni = 80.;
    let ostre = stred(&p);
    p.upravy.detail.maskovani = 100.;
    assert!(stred(&p).jas(10, 10) < ostre.jas(10, 10));
    p.upravy.detail.maskovani = 0.;
    p.upravy.detail.polomer = 2.;
    assert_ne!(stred(&p).data, ostre.data);
}
