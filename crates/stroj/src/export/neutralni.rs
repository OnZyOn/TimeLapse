//! Přímý výstup na softwarovém adaptéru bez přenosů přes WARP.
//! Odpovídá geometrie → ton → vystup → srgb v editor.wgsl.
use super::*;
use half::f16;

#[cfg(any(windows, test))]
pub(super) fn lze(o: &Obraz, p: &Parametry) -> bool {
    !p.raw
        && p.zobrazeni.is_none()
        && p.okraj == [0; 4]
        && p.geometrie == Geometrie::default()
        && p.max_strana.is_none_or(|m| m >= o.sirka.max(o.vyska))
        && p.skvrny.is_empty()
        && p.masky.as_ref().is_none_or(Vec::is_empty)
        && p.korekce == Korekce::default()
        && p.upravy == Upravy::default()
        && o.sirka.min(o.vyska) > 0
        && o.data.len() == o.sirka as usize * o.vyska as usize
}

fn jas([r, g, b]: [f32; 3]) -> f32 {
    JAS[0] * r + JAS[1] * g + JAS[2] * b
}

fn pixel(p: &[f16; 4]) -> [u16; 4] {
    let [r, g, b, _] = *p;
    let mut a = [r, g, b].map(|v| {
        if v.is_finite() {
            v.to_f32().max(0.)
        } else {
            0.
        }
    });
    // Pod ramenem křivky se po uložení do rgba16float vrátí původní hodnoty.
    let mut y = jas(a);
    if y > 0.99 {
        let nad = y - 0.99;
        let t = 0.99 + nad / (1. + 100. * nad);
        a = a.map(|v| f16::from_f32((v / y) * t).to_f32());
        y = jas(a);
    }
    let [r, g, b] = a;
    let mut rgb = [
        1.660491 * r - 0.587641 * g - 0.072850 * b,
        -0.124550 * r + 1.1329 * g - 0.008350 * b,
        -0.018151 * r - 0.100579 * g + 1.11873 * b,
    ];
    let [r, g, b] = rgb;
    let min = r.min(g).min(b);
    let max = r.max(g).max(b);
    let presah = (-min).max(max - 1.);
    if presah > 0. {
        let y = y.min(1.);
        let u = (presah / 0.09).min(1.);
        let k = (y / (y - min).max(0.000001)).min((1. - y) / (max - y).max(0.000001));
        let v = u * u * (3. - 2. * u) * (1. - k.clamp(0., 1.));
        rgb = rgb.map(|c| c * (1. - v) + y * v);
    }
    let [r, g, b] = rgb.map(|c| srgb(c.clamp(0., 1.)));
    [r, g, b, 65535]
}

pub(crate) fn vykresli(o: &Obraz) -> Vystup {
    Vystup {
        sirka: o.sirka,
        vyska: o.vyska,
        data: o.data.par_iter().with_min_len(4096).map(pixel).collect(),
    }
}

#[test]
fn jen_bez_uprav() {
    let o = Obraz::z_funkce(3, 1, |x, _| [x as f32; 3]);
    let mut q = Parametry {
        max_strana: Some(3),
        masky: Some(vec![]),
        zrno_semeno: 17,
        ..Default::default()
    };
    assert!(lze(&o, &q));
    q.korekce.skok = 0.01;
    assert!(!lze(&o, &q));
    q.korekce.skok = 0.;
    q.max_strana = Some(2);
    assert!(!lze(&o, &q));
    q.max_strana = None;
    q.upravy.doostreni = 1.;
    assert!(!lze(&o, &q));
    q.upravy.doostreni = 0.;
    q.raw = true;
    assert!(!lze(&o, &q));
    let v = vykresli(&o);
    assert_eq!(v.data[0], [0, 0, 0, 65535]);
    assert_eq!(v.data[1][0], srgb(f16::from_f32(0.995).to_f32()));
    assert!(v.data[2][0] > v.data[1][0]);
}

// Stejný vzorek a mez jako neutralita v obraz/tests/editor.rs.
#[test]
fn neutralita_srgb() {
    let vzorek = |x: u32, y: u32| [x, y * 17, (x * 11 + y * 7) % 256];
    let o = Obraz::z_funkce(256, 16, |x, y| {
        let [r, g, b] = vzorek(x, y).map(|v| linear(v as f32 / 255.));
        [
            0.627404 * r + 0.329283 * g + 0.043313 * b,
            0.069097 * r + 0.919540 * g + 0.011363 * b,
            0.0163916 * r + 0.0880132 * g + 0.8955952 * b,
        ]
    });
    let v = vykresli(&o);
    for (i, p) in v.data.iter().enumerate() {
        for (&a, b) in p.iter().zip(vzorek(i as u32 % 256, i as u32 / 256)) {
            assert!(u32::from(a).abs_diff(257 * b) <= 2 * 257);
        }
        assert_eq!(p[3], 65535);
    }
    assert_eq!(
        pixel(&[f16::NAN, f16::INFINITY, f16::NEG_ONE, f16::ZERO]),
        [0, 0, 0, 65535]
    );
}

#[cfg(test)]
fn vzor(w: u32, h: u32) -> Obraz {
    Obraz::z_funkce(w, h, |x, y| {
        [
            x as f32 / w as f32,
            y as f32 / h as f32,
            ((x + y) % 128) as f32 / 100.,
        ]
    })
}

#[test]
fn shoda_se_shaderem() {
    let Ok(m) = Motor::samostatny() else {
        eprintln!("Přeskakuji zkoušku GPU.");
        return;
    };
    let porovnej = |o: &Obraz, svetlo: bool| {
        let gpu = m
            .vykresli(&m.nahraj(o), &Parametry::default())
            .unwrap()
            .data;
        let cpu = vykresli(o).data;
        let hodnota = |v: u16| {
            let v = v as f32 / 65535.;
            if svetlo { linear(v) } else { v }
        };
        gpu.iter()
            .flatten()
            .zip(cpu.iter().flatten())
            .map(|(&a, &b)| (hodnota(a) - hodnota(b)).abs())
            .fold(0., f32::max)
    };
    // Barvy mimo sRGB: zaokrouhlení mezitextury zesílí srgb křivka v nejtmavším kanálu,
    // proto rozhoduje lineární světlo. O jednu hodnotu f16 jinak zaokrouhlené barvy dají 0,0044.
    assert!(porovnej(&vzor(257, 193), true) < 0.006);
    // Barvy, které může obsahovat běžná fotka: stejná mez jako u neutrality.
    let bezne = Obraz::z_funkce(256, 192, |x, y| {
        let [r, g, b] = [x, y * 4 / 3, (x * 11 + y * 7) % 256].map(|v| linear(v as f32 / 255.));
        [
            0.627404 * r + 0.329283 * g + 0.043313 * b,
            0.069097 * r + 0.919540 * g + 0.011363 * b,
            0.0163916 * r + 0.0880132 * g + 0.8955952 * b,
        ]
    });
    let rozdil = porovnej(&bezne, false);
    assert!(rozdil <= 2. / 255., "{rozdil}");
}

#[test]
#[ignore = "Měření v režimu release"]
fn rychlost_neutralni() {
    let o = vzor(1500, 1000);
    for n in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        pool.install(|| {
            std::hint::black_box(vykresli(&o));
            let od = Instant::now();
            for _ in 0..30 {
                std::hint::black_box(vykresli(&o));
            }
            eprintln!("{n} vláken: {:?}/snímek", od.elapsed() / 30);
        });
    }
}
