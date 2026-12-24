//! cargo run -p stroj --example dron -- [--video <path>] [photos...]
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use stroj::{Stroj, Udalost, Uloha};

fn cekej(s: &Stroj, uloha: Uloha, hotovo: impl Fn(&Udalost) -> bool) -> Udalost {
    loop {
        for u in s.udalosti() {
            match &u {
                Udalost::Chyba { uloha: a, text } if *a == uloha => panic!("{text}"),
                Udalost::Zruseno(a) if *a == uloha => {
                    panic!(
                        "{}",
                        jadro::t!("Úloha byla zrušena.", "The task was canceled.")
                    )
                }
                _ if hotovo(&u) => return u,
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn synteticke(slozka: &Path) -> Vec<PathBuf> {
    let scena = image::RgbImage::from_fn(880, 660, |x, y| {
        let zrno = (x.wrapping_mul(1237) ^ y.wrapping_mul(631)).wrapping_mul(2654435761);
        let blok = ((x / 23).wrapping_mul(73) ^ (y / 19).wrapping_mul(131)) % 180;
        let v = (blok + (zrno >> 26)) as u8;
        image::Rgb([v, v, v])
    });
    (0..24)
        .map(|i| {
            let x = 20 + (11. * (i as f64 * 1.7).sin()) as i32;
            let y = 20 + (9. * (i as f64 * 2.3).cos()) as i32;
            let cesta = slozka.join(format!("dron-{i:03}.png"));
            image::imageops::crop_imm(&scena, x as u32, y as u32, 840, 620)
                .to_image()
                .save(&cesta)
                .unwrap();
            cesta
        })
        .collect()
}

fn main() {
    let mut cesty = vec![];
    let mut video = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--video" {
            video = Some(PathBuf::from(args.next().expect(jadro::t!(
                "Za --video zadejte cestu.",
                "Specify a path after --video."
            ))));
        } else {
            cesty.push(PathBuf::from(a));
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    if cesty.is_empty() {
        cesty = synteticke(tmp.path());
    }
    let s = Stroj::novy(
        obraz::Motor::samostatny().unwrap(),
        tmp.path().join("mezipamet"),
        Box::new(|| ()),
    );
    s.importuj(cesty);
    let Udalost::Importovano(import) =
        cekej(&s, Uloha::Import, |u| matches!(u, Udalost::Importovano(_)))
    else {
        unreachable!()
    };
    let (mut p, _) = import.projekt(1);
    s.nastav(&p);
    let t = Instant::now();
    s.zmer_pohyb();
    let Udalost::Stabilizace(m) = cekej(&s, Uloha::Stabilizace, |u| {
        matches!(u, Udalost::Stabilizace(_))
    }) else {
        unreachable!()
    };
    println!(
        "{}",
        jadro::tf!(
            "Měření {:.2} s, perspektiva {:.4}, zkreslení {:.2}, odhadnuté snímky {}",
            "Measurement {:.2} s, perspective {:.4}, distortion {:.2}, estimated frames {}",
            t.elapsed().as_secs_f32(),
            m.perspektiva,
            m.zkresleni,
            m.pozy.iter().filter(|p| p.odhad).count()
        )
    );
    p.stabilizace = Some(jadro::Stabilizace {
        zkresleni: m.zkresleni,
        mereni: Some(m),
        ..Default::default()
    });
    let plan = p.plan_stabilizace().expect(jadro::t!(
        "Chybí plán stabilizace.",
        "The stabilization plan is missing."
    ));
    println!(
        "{}",
        jadro::tf!(
            "Přiblížení {:.4}×, síla {:.1} %",
            "Zoom {:.4}×, strength {:.1} %",
            plan.priblizeni,
            plan.sila
        )
    );
    if let Some(cil) = video {
        s.nastav(&p);
        s.exportuj(cil, None);
        cekej(&s, Uloha::Export, |u| matches!(u, Udalost::Exportovano(..)));
    }
    s.ukonci(Duration::from_secs(2));
}
