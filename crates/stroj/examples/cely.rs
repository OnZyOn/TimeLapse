//! Celý postup bez okna: cely <složka> <od> <počet> <výstup>. Zdrojovou složku jen čte.
use jadro::*;
use std::time::{Duration, Instant};
use stroj::*;
fn cekej(s: &Stroj, konec: impl Fn(&Udalost) -> bool) -> Udalost {
    loop {
        for u in s.udalosti() {
            if let Udalost::Chyba { text, .. } = &u {
                panic!("{text}");
            }
            if let Udalost::Upozorneni(t) = &u {
                println!("upozornění: {t}");
            }
            if konec(&u) {
                return u;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn klid(s: &Stroj) {
    while !s.prubeh().is_empty() || s.krivky().puvodni.iter().any(|x| x.is_nan()) {
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (od, n): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let vystup = std::path::PathBuf::from(&a[4]);
    let f: Vec<_> = najdi_fotky(a[1].as_ref())
        .unwrap()
        .into_iter()
        .skip(od)
        .take(n)
        .collect();
    let t = Instant::now();
    let krok = |t: &Instant, co: &str| println!("{co}: {:.2} s", t.elapsed().as_secs_f32());
    let s = Stroj::novy(
        obraz::Motor::samostatny().unwrap(),
        vystup.join("mezipamet"),
        Box::new(|| ()),
    );
    s.importuj(f);
    let Udalost::Importovano(i) = cekej(&s, |u| matches!(u, Udalost::Importovano(_))) else {
        unreachable!()
    };
    krok(&t, "import");
    println!("upozornění {:?}, série {:?}", i.upozorneni, i.serie);
    let delka = i.serie.as_ref().map_or(1, |s| s.delka);
    println!(
        "EV {:?}",
        i.fotky
            .iter()
            .take(6)
            .map(|f| f.meta.ev())
            .collect::<Vec<_>>()
    );
    let (mut p, _) = i.projekt(delka);
    // Pátý argument „stred“ použije ze série jen prostřední expozici.
    if a.get(5).is_some_and(|x| x == "stred") {
        p.snimky.iter_mut().for_each(|s| s.jen_reference = true);
    }
    let n = p.snimky.len();
    p.klice.insert(
        0,
        Upravy {
            expozice: 0.1,
            kontrast: 15.,
            svetla: -30.,
            stiny: 25.,
            zivost: 20.,
            opar: 10.,
            zretelnost: 15.,
            ..Default::default()
        },
    );
    p.deflicker.oblasti = vec![[0.05, 0.03, 0.95, 0.4]];
    p.export = NastaveniExportu {
        format: Format::Hevc10,
        rozliseni: Rozliseni::K4,
        ..Default::default()
    };
    let t = Instant::now();
    s.nastav(&p);
    while s.nahled(n / 2, Rezim::Po, 1600).is_none() {
        std::thread::sleep(Duration::from_millis(5));
    }
    krok(&t, "první náhled");
    while s.nahled(n / 2, Rezim::Po, 1600).is_none_or(|n| n.docasny) {
        std::thread::sleep(Duration::from_millis(5));
    }
    krok(&t, "ostrý náhled");
    klid(&s);
    krok(&t, "příprava a křivka");
    let t = Instant::now();
    p.klice.get_mut(&0).unwrap().expozice = 0.2;
    s.nastav(&p);
    klid(&s);
    std::thread::sleep(Duration::from_millis(500));
    klid(&s);
    krok(&t, "nová křivka po změně úprav (z toho 0,5 s čekání)");
    let t = Instant::now();
    s.deflickeruj();
    let Udalost::Deflicker {
        korekce,
        rms,
        pruchody,
    } = cekej(&s, |u| matches!(u, Udalost::Deflicker { .. }))
    else {
        unreachable!()
    };
    krok(&t, "deflicker");
    println!(
        "RMS {rms:.4} EV, průchodů {pruchody}, největší korekce {:.3}",
        korekce.iter().map(|k| k.blikani.abs()).fold(0., f32::max)
    );
    let v = |x: &[f32]| {
        (x.windows(3)
            .map(|w| (w[0] - 2. * w[1] + w[2]).powi(2))
            .sum::<f32>()
            / x.len() as f32)
            .sqrt()
    };
    p.korekce = korekce;
    s.nastav(&p);
    let k = s.krivky();
    println!(
        "chvění před {:.4}, cíl {:.4}, po {:.4} EV; skoky {:?}",
        v(&k.puvodni),
        v(&k.cil),
        v(&k.po),
        k.skoky
    );
    let t = Instant::now();
    // Cíl na jiném disku jde zadat proměnnou CIL.
    let kam = std::env::var_os("CIL").map_or(vystup.clone(), Into::into);
    let cil = kam.join(format!("video-{od}-{n}.mp4"));
    let _ = std::fs::remove_file(&cil);
    s.exportuj(cil.clone(), None);
    cekej(&s, |u| matches!(u, Udalost::Exportovano(..)));
    krok(&t, "export");
    println!(
        "{:?} {} MB",
        apple::info_videa(&cil),
        std::fs::metadata(&cil).unwrap().len() / 1_000_000
    );
    s.uloz_snimek(0, {
        let c = kam.join("snimek.jpg");
        let _ = std::fs::remove_file(&c);
        c
    });
    cekej(&s, |u| matches!(u, Udalost::Exportovano(..)));
    p.export.format = Format::Jpg;
    s.nastav(&p);
    let slozka = kam.join("sekvence");
    s.exportuj(slozka.clone(), None);
    cekej(&s, |u| matches!(u, Udalost::Exportovano(..)));
    println!(
        "sekvence JPG: {} souborů",
        std::fs::read_dir(slozka).unwrap().count()
    );
}
