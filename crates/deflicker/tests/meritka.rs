use deflicker::{
    synteza::{OBLAST, Scena},
    *,
};
use jadro::{NastaveniDeflickeru, Obraz};

const POCET: usize = 300;

fn kontrola(pohyb: bool, zapad: bool, skoky: bool) -> (f64, f64, f64) {
    let mut s = Scena::nova(120, 54, POCET, 20261224);
    s.pohyb = pohyb;
    for i in 0..POCET {
        if zapad {
            s.trend[i] = -6. * i as f64 / 299.
        }
        if skoky {
            s.fotoaparat[i] = (i / 60) as f64;
        }
    }
    let n = NastaveniDeflickeru::default();
    let exif: Vec<_> = s.fotoaparat.iter().copied().map(Some).collect();
    let ziskej = |ev: &[f64]| {
        let m: Vec<_> = ev
            .iter()
            .enumerate()
            .map(|(i, &e)| zmer(&s.snimek(i, e), &[OBLAST]))
            .collect();
        krivka(&m, &[])
    };
    let skok = vyrovnej_skoky(&ziskej(&[0.; POCET]), &exif, &n);
    if skoky {
        for i in [60, 120, 180, 240] {
            let zbytek = (1. + skok[i] - skok[i - 1]).abs();
            println!("skok {i} po prvním kroku {zbytek:.7}");
            assert!(zbytek <= 0.03);
        }
    }
    let mut z = Zjemneni::novy(&ziskej(&skok), &n);
    while !z.hotovo() {
        let ev: Vec<_> = skok.iter().zip(z.korekce()).map(|(a, b)| a + b).collect();
        let k = ziskej(&ev);
        let nova: Vec<_> = z
            .ke_kresleni()
            .into_iter()
            .map(|i| (i, k.ev[i], k.barva[i]))
            .collect();
        z.dalsi(&nova);
    }
    let mut chyba = 0.;
    let mut zbytek: f64 = 0.;
    let mut minula = 0.;
    let mut nove = 0;
    let mut puvodni = 0;
    let mut pocet = 0;
    for i in 0..POCET {
        let pred = s.snimek(i, 0.);
        let po = s.snimek(i, skok[i] + z.korekce()[i]);
        let pravda = s.snimek(i, -s.fotoaparat[i] - s.blikani[i]);
        let mut suma = 0.;
        for y in 0..54 {
            for x in 100..120 {
                let jas = po.jas(x, y);
                suma += (jas as f64 / pravda.jas(x, y) as f64).log2();
                if pred.jas(x, y) >= 0.98 {
                    puvodni += 1;
                }
                if jas >= 0.98 && pred.jas(x, y) < 0.98 {
                    nove += 1
                }
                pocet += 1;
            }
        }
        let odchylka = suma / 1080.;
        chyba += odchylka.powi(2);
        if i > 0 && s.fotoaparat[i] != s.fotoaparat[i - 1] {
            zbytek = zbytek.max((odchylka - minula).abs())
        }
        minula = odchylka;
    }
    let rms = (chyba / POCET as f64).sqrt();
    let prepaly = 100. * nove as f64 / pocet as f64;
    println!(
        "pohyb {pohyb}, západ {zapad}, skoky {skoky}, RMS {rms:.7}, skok {zbytek:.7}, nové přepaly {prepaly:.7} p. b."
    );
    if !zapad {
        assert!(puvodni > 0);
    }
    assert!(prepaly <= 0.1);
    (rms, zbytek, prepaly)
}

#[test]
fn cista() {
    assert!(kontrola(false, false, false).0 <= 0.01)
}
#[test]
fn pohyb() {
    assert!(kontrola(true, false, false).0 <= 0.025)
}
#[test]
fn zapad() {
    assert!(kontrola(false, true, false).0 <= 0.02)
}
#[test]
fn skoky() {
    assert!(kontrola(false, true, true).1 <= 0.03)
}

#[test]
fn delka() {
    let m = zmer(&Obraz::z_funkce(1, 1, |_, _| [0.25; 3]), &[]);

    let mer = vec![m; 5000];
    for n in [0, 1, 2, 3, 5000] {
        let zacatek = std::time::Instant::now();
        let k = krivka(&mer[..n], &[]);
        println!("{n} snímků za {:?}", zacatek.elapsed());
        assert_eq!(k.ev.len(), n);
        assert!(Zjemneni::novy(&k, &Default::default()).hotovo());
    }
}

#[test]
fn nelinearni() {
    let vykresli = |i: usize, ev: f64| {
        let x = 0.2 * (((i % 2) as f64 - 0.5) * 0.8 + ev).exp2();
        zmer(
            &Obraz::z_funkce(8, 8, |_, _| [(x / (x + 0.2)) as f32; 3]),
            &[],
        )
        .median
    };
    let k = Krivka {
        ev: (0..80).map(|i| vykresli(i, 0.)).collect(),
        ..Default::default()
    };
    let mut z = Zjemneni::novy(&k, &Default::default());
    let cil = z.cil().to_vec();
    let mut rms = 1.;
    while !z.hotovo() {
        let nova: Vec<_> = z
            .ke_kresleni()
            .into_iter()
            .map(|i| (i, vykresli(i, z.korekce()[i]), [0.; 2]))
            .collect();
        rms = z.dalsi(&nova);
    }
    assert_eq!(cil, z.cil());
    assert!(rms <= 0.01, "{rms}");
}
