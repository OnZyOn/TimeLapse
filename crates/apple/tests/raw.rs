#![cfg(target_os = "macos")]
use apple::{nacti, volby_raw};
use jadro::VolbyRaw;
use std::path::Path;

fn kratka(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn dlouha(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn dng(cesta: &Path, expozice: u16) {
    const S: u32 = 512;
    let mut tagy = vec![
        (254, 4, 1, dlouha(&[0])),
        (256, 4, 1, dlouha(&[S])),
        (257, 4, 1, dlouha(&[S])),
        (258, 3, 1, kratka(&[16])),
        (259, 3, 1, kratka(&[1])),
        (262, 3, 1, kratka(&[32803])),
        (271, 2, 10, b"TimeLapse\0".to_vec()),
        (272, 2, 11, b"Test Bayer\0".to_vec()),
        (273, 4, 1, dlouha(&[0])),
        (274, 3, 1, kratka(&[1])),
        (277, 3, 1, kratka(&[1])),
        (278, 4, 1, dlouha(&[S])),
        (279, 4, 1, dlouha(&[S * S * 2])),
        (284, 3, 1, kratka(&[1])),
        (33421, 3, 2, kratka(&[2, 2])),
        (33422, 1, 4, vec![0, 1, 1, 2]),
        (50706, 1, 4, vec![1, 4, 0, 0]),
        (50707, 1, 4, vec![1, 1, 0, 0]),
        (50708, 2, 11, b"Test Bayer\0".to_vec()),
        (50710, 1, 3, vec![0, 1, 2]),
        (50711, 3, 1, kratka(&[1])),
        (50713, 3, 2, kratka(&[1, 1])),
        (50714, 3, 1, kratka(&[0])),
        (50717, 4, 1, dlouha(&[65535])),
        (
            50721,
            10,
            9,
            dlouha(&[1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1]),
        ),
        (50728, 5, 3, dlouha(&[1, 1, 1, 1, 1, 1])),
        (50730, 10, 1, dlouha(&[0, 1])),
        (50778, 3, 1, kratka(&[21])),
        (50829, 4, 4, dlouha(&[0, 0, S, S])),
    ];
    tagy.sort_by_key(|t| t.0);
    let zacatek = 8 + 2 + tagy.len() * 12 + 4;
    let delka: usize = tagy
        .iter()
        .filter(|t| t.3.len() > 4)
        .map(|t| t.3.len().next_multiple_of(2))
        .sum();
    let mut hlavicka = b"II\x2a\0\x08\0\0\0".to_vec();
    hlavicka.extend(kratka(&[tagy.len() as u16]));
    let mut hodnoty = Vec::new();
    for (tag, typ, pocet, mut data) in tagy {
        hlavicka.extend(kratka(&[tag, typ]));
        hlavicka.extend(dlouha(&[pocet]));
        if tag == 273 {
            hlavicka.extend(dlouha(&[(zacatek + delka) as u32]));
        } else if data.len() > 4 {
            hlavicka.extend(dlouha(&[(zacatek + hodnoty.len()) as u32]));
            data.resize(data.len().next_multiple_of(2), 0);
            hodnoty.extend(data);
        } else {
            data.resize(4, 0);
            hlavicka.extend(data);
        }
    }
    hlavicka.extend([0; 4]);
    hlavicka.extend(hodnoty);
    for y in 0..S {
        for x in 0..S {
            let hodnota = match (x % 2, y % 2) {
                (0, 0) => 4000_u16,
                (1, 1) => 2500,
                _ => 3300,
            };
            hlavicka.extend((hodnota * expozice).to_le_bytes());
        }
    }
    std::fs::write(cesta, hlavicka).unwrap();
}

#[test]
fn raw_opakovatelnost_a_linearita() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("jednou.dng");
    let b = d.path().join("dvakrát.dng");
    dng(&a, 1);
    dng(&b, 2);
    let verze = volby_raw(&a).unwrap().unwrap();
    let jina = VolbyRaw {
        dekoder: "neexistující".into(),
        ..verze.clone()
    };
    assert!(
        nacti(&a, None, Some(&jina))
            .unwrap_err()
            .to_string()
            .contains("verze")
    );
    let prvni = nacti(&a, None, Some(&verze)).unwrap();
    let stejny = nacti(&a, None, Some(&verze)).unwrap();
    assert_eq!(prvni, stejny);
    let druhy = nacti(&b, None, Some(&verze)).unwrap();
    for (a, b) in prvni.rgb(256, 256).into_iter().zip(druhy.rgb(256, 256)) {
        assert!(a > 0. && (b / (2. * a) - 1.).abs() <= 0.02, "{a} {b}");
    }
}
