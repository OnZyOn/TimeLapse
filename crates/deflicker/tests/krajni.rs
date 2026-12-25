//! 0 až 3 snímky, totožné, černé a bílé, výkyv na kraji a prudké změny.
use deflicker::*;
use jadro::{NastaveniDeflickeru, Obraz};

fn mer(jas: f32) -> Mereni {
    zmer(&Obraz::z_funkce(64, 36, |_, _| [jas; 3]), &[])
}

fn projdi(jasy: &[f32], n: &NastaveniDeflickeru) -> Vec<f64> {
    let m: Vec<_> = jasy.iter().map(|&j| mer(j)).collect();
    let k = krivka(&m, &n.strihy);
    let exif = vec![None; m.len()];
    let skoky = vyrovnej_skoky(&k, &exif, n);
    najdi_skoky(&k, &exif, n);
    let mut z = Zjemneni::novy(&k, n);
    while !z.hotovo() {
        let nova: Vec<_> = z
            .ke_kresleni()
            .into_iter()
            .map(|i| (i, k.ev[i] + z.korekce()[i], [0.; 2]))
            .collect();
        assert!(z.dalsi(&nova).is_finite());
    }
    let ven: Vec<_> = skoky.iter().zip(z.korekce()).map(|(a, b)| a + b).collect();
    assert_eq!(ven.len(), jasy.len());
    assert!(ven.iter().all(|v| v.is_finite()), "{jasy:?}: {ven:?}");
    ven
}

#[test]
fn krajni_sekvence() {
    let n = NastaveniDeflickeru {
        barva: true,
        ..Default::default()
    };
    for pocet in 0..=3 {
        for jas in [0., 0.2, 1.] {
            let v = projdi(&vec![jas; pocet], &n);
            assert!(v.iter().all(|v| v.abs() < 1e-6), "{pocet}×{jas}: {v:?}");
        }
    }
    projdi(&[0., 1., 0.], &n);
    projdi(&[1., 0., 0.2, 0., 1.], &n);
    let mut vykyv = [0.2; 40];
    vykyv[0] = 0.8;
    vykyv[39] = 0.05;
    projdi(&vykyv, &n);
    let stridavy: Vec<_> = (0..40).map(|i| [0.1, 0.4][i % 2]).collect();
    projdi(&stridavy, &n);
    let zapad: Vec<_> = (0..60).map(|i| 0.9 * 0.85f32.powi(i)).collect();
    projdi(&zapad, &n);
    // Sousední, prázdné a neplatné scény.
    let strihy = NastaveniDeflickeru {
        strihy: vec![0, 1, 2, 2, 39, 40, 999],
        rucni_skoky: vec![0, 1, 39, 999],
        chranene: vec![[0, 999], [30, 2]],
        ..n
    };
    projdi(&stridavy, &strihy);
    projdi(&[], &strihy);
}
