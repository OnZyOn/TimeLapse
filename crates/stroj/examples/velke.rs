//! Vzorové fotky, masky, skvrny a export 8K i 16K: velke <složka> <od> <počet> <výstup> <8|16>. Složku jen čte.
use jadro::*;
use std::time::{Duration, Instant};
use stroj::*;
fn cekej(s: &Stroj, konec: impl Fn(&Udalost) -> bool) -> Udalost {
    loop {
        for u in s.udalosti() {
            if let Udalost::Chyba { text, .. } = &u {
                panic!("{text}");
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
    let f = najdi_fotky(a[1].as_ref()).unwrap();
    let f = f.into_iter().skip(od).take(n).collect();
    let s = Stroj::novy(
        obraz::Motor::samostatny().unwrap(),
        vystup.join("mezipamet"),
        Box::new(|| ()),
    );
    s.importuj(f);
    let Udalost::Importovano(i) = cekej(&s, |u| matches!(u, Udalost::Importovano(_))) else {
        unreachable!()
    };
    let delka = i.serie.as_ref().map_or(1, |s| s.delka);
    let (mut p, _) = i.projekt(delka);
    let n = p.snimky.len();
    let mut u = Upravy {
        kontrast: 15.,
        stiny: 25.,
        ..Default::default()
    };
    u.tonovani.kola[0].odstin = 220.;
    u.tonovani.kola[0].sytost = 25.;
    u.detail.zrno = 20.;
    u.masky.push(Maska {
        id: 1,
        tvar: Tvar::Elipsa {
            stred: [0.48, 0.35],
            polomery: [0.12, 0.2],
            uhel: 0.,
        },
        mekkost: 50.,
        sila: 100.,
        obratit: false,
        jas: None,
        upravy: Mistni {
            expozice: 0.8,
            ..Default::default()
        },
    });
    let mut konec = u.clone();
    konec.expozice = 0.6;
    konec.masky[0].tvar = Tvar::Elipsa {
        stred: [0.6, 0.35],
        polomery: [0.12, 0.2],
        uhel: 0.,
    };
    p.klice = [(0, u), (p.snimky.len() - 1, konec)].into();
    p.skvrny.push(Skvrna {
        cil: [0.3, 0.1],
        zdroj: [0.33, 0.1],
        polomer: 0.008,
    });
    p.deflicker.oblasti = vec![[0.05, 0.03, 0.95, 0.4]];
    s.nastav(&p);
    klid(&s);
    let t = Instant::now();
    s.deflickeruj();
    let Udalost::Deflicker { korekce, rms, .. } =
        cekej(&s, |u| matches!(u, Udalost::Deflicker { .. }))
    else {
        unreachable!()
    };
    println!(
        "dopočet {:.1} s, RMS {rms:.4} EV",
        t.elapsed().as_secs_f32()
    );
    p.korekce = korekce;
    let velke = a[5] == "16";
    p.export = NastaveniExportu {
        format: if velke {
            Format::ProRes422Hq
        } else {
            Format::Hevc10
        },
        rozliseni: if velke { Rozliseni::K16 } else { Rozliseni::K8 },
        ..Default::default()
    };
    s.nastav(&p);
    println!("rozměry {:?}", s.rozmery_exportu(&p.export));
    let cil = vystup.join(if velke { "16k.mov" } else { "8k.mp4" });
    let _ = std::fs::remove_file(&cil);
    let _ = std::fs::remove_file(cil.with_extension("jpg"));
    let t = Instant::now();
    s.exportuj(cil.clone(), None);
    cekej(&s, |u| matches!(u, Udalost::Exportovano(..)));
    println!(
        "export {:.1} s, {:?}, {} MB",
        t.elapsed().as_secs_f32(),
        apple::info_videa(&cil),
        std::fs::metadata(&cil).unwrap().len() / 1_000_000
    );
    let (w, h, px) = apple::snimek_videa(&cil, n as u32 / 2).unwrap();
    let okraj = |x: u32| {
        (0..h)
            .map(|y| px[(y * w + x) as usize][1] as u64)
            .sum::<u64>()
            / h as u64
    };
    println!(
        "{w}×{h}, jas sloupců vlevo {} {}, vpravo {} {}",
        okraj(0),
        okraj(8),
        okraj(w - 9),
        okraj(w - 1)
    );
    let maly: Vec<_> = (0..h / 10)
        .flat_map(|y| (0..w / 10).map(move |x| (x, y)))
        .map(|(x, y)| {
            let q = px[(y * 10 * w + x * 10) as usize];
            [
                q[0] as u16 * 257,
                q[1] as u16 * 257,
                q[2] as u16 * 257,
                65535,
            ]
        })
        .collect();
    apple::uloz_jpg(&cil.with_extension("jpg"), w / 10, h / 10, &maly, 90).unwrap();
    s.ukonci(Duration::from_secs(2));
}
