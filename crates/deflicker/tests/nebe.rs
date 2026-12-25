use deflicker::{najdi_nebe, zmer_s_maskou};
use jadro::Obraz;

fn krajina(x: u32, y: u32) -> [f32; 3] {
    if (x / 3 + y / 3).is_multiple_of(2) {
        [0.09, 0.21, 0.06]
    } else {
        [0.22, 0.38, 0.11]
    }
}

fn scena(druh: u32, w: u32, h: u32) -> Obraz {
    Obraz::z_funkce(w, h, |x, y| {
        if y >= h / 2 && !(druh == 5 && y > 3 * h / 4) {
            return krajina(x, y);
        }
        let t = y as f32 / h as f32;
        match druh {
            1 => [0.35 + t, 0.05 + t * 0.35, 0.12 + t * 0.08],
            2 => {
                let mrak = ((x as f32 / 13.).sin() * (y as f32 / 11.).cos() + 1.) / 2.;
                [0.15 + 0.31 * mrak, 0.28 + 0.25 * mrak, 0.48 + 0.10 * mrak]
            }
            3 if (x * 19 + y * 31).is_multiple_of(157) => [0.65; 3],
            3 => [0.003, 0.005, 0.009],
            4 if x.abs_diff(w / 2) <= 1 && y > h / 10 => [0.025; 3],
            6 => [0.32 + t * 0.12; 3],
            _ => [0.13, 0.31, 0.54],
        }
    })
}

#[test]
fn ruzne_oblohy() {
    for druh in 0..=6 {
        let (w, h) = if druh == 6 { (96, 160) } else { (160, 96) };
        let obraz = scena(druh, w, h);
        let maska = najdi_nebe(&[&obraz]).unwrap_or_else(|| panic!("Obloha {druh} chybí"));
        assert_eq!((maska.sirka, maska.vyska), (w, h));
        let vaha = |x, y| maska.vahy[(y * w + x) as usize];
        assert!(vaha(w / 4, h / 4) > 0.8, "Obloha {druh}");
        assert_eq!(vaha(w / 4, 7 * h / 8), 0.);
        if druh == 4 {
            assert_eq!(vaha(w / 2, h / 4), 0.);
        }
    }
}

#[test]
fn bez_oblohy() {
    let les = Obraz::z_funkce(160, 96, krajina);
    let dron = Obraz::z_funkce(160, 96, |x, y| {
        if x < 80 {
            [0.22, 0.32, 0.16]
        } else {
            krajina(x, y)
        }
    });
    let plocha = Obraz::z_funkce(160, 96, |_, _| [0.4; 3]);
    let prazdny = Obraz::z_funkce(0, 0, |_, _| [0.; 3]);
    assert!(najdi_nebe(&[]).is_none());
    for obraz in [&les, &dron, &plocha, &prazdny] {
        assert!(najdi_nebe(&[obraz]).is_none());
    }
}

#[test]
fn meri_jednou_maskou() {
    let snimek = |nebe: f32, zem: f32| {
        Obraz::z_funkce(320, 192, |x, y| {
            if y < 96 {
                [0.13 * nebe, 0.31 * nebe, 0.54 * nebe]
            } else {
                krajina(x, y).map(|p| p * zem)
            }
        })
    };
    let a = snimek(1., 1.);
    let b = snimek(2., 1.);
    let c = snimek(1., 2.);
    let odlisny = Obraz::z_funkce(320, 192, krajina);
    let maska = najdi_nebe(&[&a, &b, &c, &odlisny]).unwrap();
    assert_eq!(maska.sirka, 256);
    let a = zmer_s_maskou(&a, &maska);
    let b = zmer_s_maskou(&b, &maska);
    let c = zmer_s_maskou(&c, &maska);
    assert!((b.median - a.median - 1.).abs() < 1e-5);
    assert_eq!(a.median, c.median);
    assert_eq!(a.platnost, 1.);
}

#[test]
fn uzky_pruh_nestaci() {
    let obraz = Obraz::z_funkce(160, 96, |x, y| {
        if y < 3 {
            [0.13, 0.31, 0.54]
        } else {
            krajina(x, y)
        }
    });
    assert!(najdi_nebe(&[&obraz]).is_none());
}

#[test]
fn podily_jsou_vazene() {
    let maska = deflicker::MaskaNebe {
        sirka: 3,
        vyska: 1,
        vahy: vec![1., 0.5, 0.],
    };
    let obraz = Obraz::z_funkce(3, 1, |x, _| [[0.25; 3], [1.; 3], [0.5; 3]][x as usize]);
    let mereni = zmer_s_maskou(&obraz, &maska);
    assert_eq!(mereni.platnost, 2. / 3.);
    assert_eq!(mereni.prepaly, 1. / 3.);
    assert!((mereni.median + 2.).abs() < 1e-5);
}
