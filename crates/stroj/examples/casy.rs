//! Kde se ztrácí čas: casy <složka>. Složku jen čte.
use jadro::*;
use rayon::prelude::*;
use std::time::Instant;
fn main() {
    let f = najdi_fotky(std::env::args().nth(1).unwrap().as_ref()).unwrap();
    let raw = apple::volby_raw(&f[0]).unwrap();
    let mut od = 0;
    for max in [None, Some(3840), Some(1024)] {
        for vlaken in [1, 3, 6, 9] {
            let n = vlaken * if max == Some(1024) { 4 } else { 2 };
            let b = rayon::ThreadPoolBuilder::new()
                .num_threads(vlaken)
                .build()
                .unwrap();
            b.install(|| {
                (0..vlaken)
                    .into_par_iter()
                    .for_each(|i| drop(apple::nacti(&f[i], Some(64), raw.as_ref())))
            });
            let t = Instant::now();
            b.install(|| {
                f[od..od + n]
                    .par_iter()
                    .for_each(|c| drop(apple::nacti(c, max, raw.as_ref()).unwrap()))
            });
            od += n;
            println!(
                "nacti {max:?}, {vlaken} vláken: {:.0} ms na fotku",
                t.elapsed().as_secs_f64() * 1e3 / n as f64
            );
        }
    }
    let o: Vec<_> = f[600..603]
        .iter()
        .map(|c| apple::nacti(c, None, raw.as_ref()).unwrap())
        .collect();
    let ev: Vec<_> = f[600..603]
        .iter()
        .map(|c| apple::metadata(c).unwrap().ev())
        .collect();
    let mer = |co: &str, g: &mut dyn FnMut()| {
        g();
        let t = Instant::now();
        for _ in 0..4 {
            g()
        }
        println!("{co}: {:.0} ms", t.elapsed().as_secs_f64() * 250.);
    };
    let h = obraz::sluc_hdr(&o, &ev, 1).unwrap();
    mer("sluc_hdr 24 Mpx", &mut || {
        drop(obraz::sluc_hdr(&o, &ev, 1).unwrap())
    });
    let m = obraz::Motor::samostatny().unwrap();
    let z = m.nahraj(&h);
    mer("nahraj 24 Mpx", &mut || drop(m.nahraj(&h)));
    for max in [None, Some(3840)] {
        let q = obraz::Parametry {
            max_strana: max,
            raw: true,
            upravy: Upravy {
                kontrast: 10.,
                opar: 10.,
                zretelnost: 10.,
                ..Default::default()
            },
            ..Default::default()
        };
        mer(&format!("vykresli {max:?}"), &mut || {
            drop(m.vykresli(&z, &q).unwrap())
        });
        mer(&format!("vykresli_texturu {max:?}"), &mut || {
            drop(m.vykresli_texturu(&z, &q).unwrap())
        });
    }
    let v = m
        .vykresli(
            &z,
            &obraz::Parametry {
                max_strana: Some(3840),
                raw: true,
                ..Default::default()
            },
        )
        .unwrap();
    let d = tempfile::tempdir().unwrap();
    for format in [Format::H264, Format::Hevc10, Format::ProRes422Hq] {
        let mut film = apple::Video::novy(
            &d.path().join(format!("{format:?}.mov")),
            format,
            v.sirka,
            v.vyska & !1,
            25,
            85,
        )
        .unwrap();
        let n = (v.sirka * (v.vyska & !1)) as usize;
        let t = Instant::now();
        for _ in 0..12 {
            film.pridej(&v.data[..n]).unwrap()
        }
        film.dokonci().unwrap();
        println!(
            "video {format:?} 4K: {:.0} ms na snímek",
            t.elapsed().as_secs_f64() * 1e3 / 12.
        );
    }
    let mut g = |k: u32| {
        let c = d.path().join(format!("{k}.jpg"));
        apple::uloz_jpg(&c, v.sirka, v.vyska, &v.data, 90).unwrap()
    };
    let t = Instant::now();
    (0..4).for_each(&mut g);
    println!("JPG 4K: {:.0} ms", t.elapsed().as_secs_f64() * 250.);
}
