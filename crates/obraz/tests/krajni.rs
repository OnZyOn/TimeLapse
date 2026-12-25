//! Mezní hodnoty všech úprav naráz. NaN ani nekonečno nesmí projít do obrazu.
use jadro::*;
use obraz::*;

fn extremni(v: f32) -> Upravy {
    let maska = |id, tvar| Maska {
        id,
        tvar,
        mekkost: v,
        sila: v,
        obratit: id % 2 == 0,
        jas: Some(RozsahJasu {
            od: v,
            do_: v,
            mekkost: v,
        }),
        upravy: Mistni {
            expozice: v,
            kontrast: v,
            svetla: v,
            stiny: v,
            teplota: v,
            odstin: v,
            sytost: v,
            zretelnost: v,
        },
    };
    let mut u = Upravy {
        expozice: v,
        kontrast: v,
        svetla: v,
        stiny: v,
        bila: v,
        cerna: v,
        krivka: [v; 5],
        teplota: v,
        odstin: v,
        zivost: v,
        sytost: v,
        hsl: [[v; 3]; 8],
        zretelnost: v,
        opar: v,
        doostreni: v,
        sum: v,
        vinetace: v,
        krivky_rgb: KrivkyRgb([[v; 5]; 3]),
        detail: Detail {
            textura: v,
            polomer: v,
            maskovani: v,
            barevny_sum: v,
            zrno: v,
            velikost_zrna: v,
            vinetace_stred: v,
            vinetace_kulatost: v,
            vinetace_mekkost: v,
        },
        ..Default::default()
    };
    u.tonovani.vyvazeni = v;
    u.tonovani.prolnuti = v;
    u.tonovani.kola = [Kolo {
        odstin: v,
        sytost: v,
        jas: v,
    }; 4];
    for id in 0..3 {
        u.masky.push(maska(
            id * 2,
            Tvar::Prechod {
                stred: [v; 2],
                uhel: v,
                sirka: v,
            },
        ));
        u.masky.push(maska(
            id * 2 + 1,
            Tvar::Elipsa {
                stred: [v; 2],
                uhel: v,
                polomery: [v; 2],
            },
        ));
    }
    u
}

#[test]
fn mezni_upravy_nevytvori_nan() {
    let motor = match Motor::samostatny() {
        Ok(m) => m,
        Err(e) => return eprintln!("Přeskakuji. {e}"),
    };
    let barvy = [0., 1., 0.18, 60000., f32::NAN, f32::INFINITY, -1., 1e-7];
    let mut chyby = vec![];
    for (w, h) in [(1, 1), (2, 3), (64, 48)] {
        let o = Obraz::z_funkce(w, h, |x, y| {
            let i = (x + 3 * y) as usize;
            [barvy[i % 8], barvy[(i / 2) % 8], barvy[(i / 3) % 8]]
        });
        let z = motor.nahraj(&o);
        for v in [
            0.,
            1e9,
            -1e9,
            100.,
            -100.,
            1.,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            for raw in [false, true] {
                let q = Parametry {
                    upravy: extremni(v),
                    raw,
                    opar_svetlo: Some([v; 3]),
                    korekce: Korekce {
                        skok: v,
                        blikani: v,
                        barva: [v; 2],
                    },
                    ..Default::default()
                };
                let a = motor.vykresli_linearne(&z, &q).unwrap();
                if !a.data.iter().flatten().all(|c| c.is_finite()) {
                    chyby.push(format!("{w}×{h}, hodnota {v}, raw {raw}"));
                }
                motor.vykresli(&z, &q).unwrap();
            }
        }
    }
    assert!(chyby.is_empty(), "{chyby:#?}");
}

#[test]
fn hdr_cerne_bile_a_shodne_expozice() {
    for p in [0., 1.] {
        let o = Obraz::z_funkce(64, 48, |_, _| [p; 3]);
        for n in [1, 2, 9] {
            let serie = vec![o.clone(); n];
            for ev in [vec![], vec![Some(0.); n], vec![Some(f64::INFINITY); n]] {
                let v = sluc_hdr(&serie, &ev, 0).unwrap();
                assert!(v.data.iter().flatten().all(|c| c.is_finite()));
                assert!((v.rgb(5, 5)[0] - p).abs() < 1e-3, "{p} {n}");
            }
        }
    }
    let o = Obraz::z_funkce(4, 4, |_, _| [0.5; 3]);
    let jiny = Obraz::z_funkce(4, 5, |_, _| [0.5; 3]);
    assert!(sluc_hdr(&[o.clone(), jiny], &[], 0).is_err());
    assert!(sluc_hdr(&[], &[], 0).is_err());
    assert!(sluc_hdr(&[o], &[], 1).is_err());
}
