use jadro::Obraz;
use obraz::*;
fn scena(x: i32, y: i32) -> f32 {
    if (90..145).contains(&x) && (64..135).contains(&y) {
        1.1 + (x - 90) as f32 / 42.
    } else {
        0.035
            + 0.12 * (1. + (x as f32 * 0.13).sin())
            + 0.08 * (1. + (y as f32 * 0.17).cos())
            + 0.04 * ((x * 17 + y * 23).rem_euclid(5) as f32)
    }
}
fn serie(posun: i32, pohyb: bool) -> Vec<Obraz> {
    [0.26, 1., 4.]
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            Obraz::z_funkce(320, 216, |x, y| {
                let dx = (i as i32 - 1) * posun;
                let (x, y) = (x as i32 - dx, y as i32 + dx / 2);
                let a = if pohyb && (20..45).contains(&y) && (30..65).contains(&(x - i as i32 * 40))
                {
                    0.79
                } else {
                    scena(x, y)
                };
                [a, 0.8 * a, 0.6 * a].map(|v| (e * v).min(1.))
            })
        })
        .collect()
}
#[test]
fn zarovnani_a_stalost() {
    let mut pred = None;
    for (dx, pohyb) in [(0, false), (9, false), (-7, false), (6, true)] {
        let fotky = serie(dx, pohyb);
        let o = sluc_hdr(
            &fotky,
            if dx < 0 {
                &[]
            } else {
                &[Some(-2.), Some(0.), Some(2.)]
            },
            1,
        )
        .unwrap();
        let mut chyba = 0f32;
        let mut suma = 0.;
        for y in 0..216 {
            for x in 0..320 {
                let a = if pohyb && (20..45).contains(&y) && (70..105).contains(&x) {
                    0.79
                } else {
                    scena(x, y)
                };
                let b = o.rgb(x as u32, y as u32);
                for (v, c) in b.into_iter().zip([a, 0.8 * a, 0.6 * a]) {
                    chyba = chyba.max((v / c - 1.).abs())
                }
                suma += b[0] as f64;
            }
        }
        eprintln!("posun {dx}, pohyb {pohyb}, maximum {:.5} %", chyba * 100.);
        assert!(chyba <= 0.03);
        if !pohyb {
            if let Some(minuly) = pred {
                let zmena: f64 = suma / minuly;
                eprintln!("změna {} EV", zmena.log2());
                assert!(zmena.log2().abs() <= 0.01);
            }
            pred = Some(suma);
        }
    }
}
#[test]
fn okraje() {
    let a = Obraz::z_funkce(1, 1, |_, _| [0.3; 3]);
    let b = Obraz::z_funkce(3, 2, |_, _| [0.2; 3]);
    assert_eq!(sluc_hdr(std::slice::from_ref(&a), &[], 0).unwrap(), a);
    assert!(sluc_hdr(&[a, b], &[], 0).is_err());
    assert!(sluc_hdr(&[], &[], 0).is_err());
    let o = Obraz::z_funkce(
        100,
        100,
        |x, y| if x == y { [1000.; 3] } else { [0.6, 0.7, 0.8] },
    );
    assert_eq!(opar_svetlo(&o), o.rgb(0, 1));
    let h = histogram(&Vystup {
        sirka: 1,
        vyska: 1,
        data: vec![[65535, 0, 0, 65535]],
    });
    assert_eq!((h[0][255], h[1][0], h[3][54]), (1, 1, 1));
}
#[test]
#[ignore]
fn cas_hdr() {
    let fotky: Vec<_> = [0.25, 1., 4.]
        .into_iter()
        .map(|e| {
            Obraz::z_funkce(6000, 4000, |x, y| {
                [(scena((x % 320) as i32, (y % 216) as i32) * e).min(1.); 3]
            })
        })
        .collect();
    let cas = std::time::Instant::now();
    let o = sluc_hdr(&fotky, &[Some(-2.), Some(0.), Some(2.)], 1).unwrap();
    eprintln!("24 Mpx {:?}", cas.elapsed());
    assert!(o.rgb(100, 100)[0] > 1.);
}

#[test]
fn odmitne_nepravdepodobny_pomer() {
    let a = Obraz::z_funkce(20, 20, |x, _| if x < 5 { [0.5; 3] } else { [0.2; 3] });
    let b = Obraz::z_funkce(20, 20, |x, _| if x < 5 { [1.; 3] } else { [0.3; 3] });
    let o = sluc_hdr(&[a, b], &[Some(-2.), Some(0.)], 1).unwrap();
    assert!((o.jas(2, 2) - 2.).abs() < 0.01);
}
