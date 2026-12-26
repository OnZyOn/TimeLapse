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

/// Rozhýbe jednu fotku známým pohybem, soudkem a změnami expozice.
fn rozhybej(m: &obraz::Motor, fotka: &Path, slozka: &Path, let_: bool) -> Vec<PathBuf> {
    let o = apple::nacti(fotka, Some(3000), None).unwrap();
    let z = m.nahraj(&o);
    (0..60)
        .map(|i| {
            let t = f64::from(i);
            let q = jadro::Poza::ze_slozek([
                0.02 * (t * 1.7).sin()
                    + 0.01 * (t * 0.13).sin()
                    + if let_ { 0.002 * t } else { 0. },
                0.015 * (t * 2.3).cos(),
                0.035 * (t * 0.21).sin() + 0.01 * (t * 1.9).cos(),
                0.02 * (t * 0.17).sin(),
            ]);
            let mut v = m
                .vykresli(
                    &z,
                    &obraz::Parametry {
                        geometrie: jadro::Geometrie {
                            orez: [0.14, 0.14, 0.86, 0.86],
                            ..Default::default()
                        },
                        zobrazeni: Some(jadro::Zobrazeni {
                            matice: q.matice(0.7),
                            k: -0.06,
                        }),
                        korekce: jadro::Korekce {
                            blikani: 0.3 * (t * 2.9).sin() as f32,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
                .unwrap();
            let cesta = slozka.join(format!("dron-{i:03}.jpg"));
            let b: Vec<u8> = v
                .data
                .drain(..)
                .flat_map(|p| [p[0], p[1], p[2]].map(|x| (x >> 8) as u8))
                .collect();
            image::RgbImage::from_raw(v.sirka, v.vyska, b)
                .unwrap()
                .save(&cesta)
                .unwrap();
            cesta
        })
        .collect()
}

/// Zbylý pohyb rohů mezi sousedními snímky v bodech obrazu širokého 1920.
fn neklid(m: &jadro::MereniPohybu) -> (f64, f64) {
    use jadro::stabilizace::zobraz;
    let v: Vec<_> = m.pozy.iter().map(|p| p.matice(m.perspektiva)).collect();
    let mut max = 0f64;
    let mut suma = 0.;
    let mut n = 0.;
    for w in v.windows(3) {
        for b in [
            [-0.75, -0.55],
            [0.75, -0.55],
            [0.75, 0.55],
            [-0.75, 0.55],
            [0., 0.],
        ] {
            let [a, c, d] = [0, 1, 2].map(|i| zobraz(&w[i], b));
            // Druhá diference vynechá rovnoměrný let.
            let r = (a[0] - 2. * c[0] + d[0]).hypot(a[1] - 2. * c[1] + d[1]) * 1200.;
            max = max.max(r);
            suma += r * r;
            n += 1.;
        }
    }
    ((suma / n).sqrt(), max)
}

/// Uloží zmenšené fotky a převody mezi nimi, aby šlo dokreslení měřit proti pravdě.
fn data(p: &jadro::Projekt, plan: &jadro::Plan, kam: &Path) {
    std::fs::create_dir_all(kam).unwrap();
    let n = p.snimky.len();
    let uloz = |i: usize, max: u32| {
        let cesta = kam.join(format!("{i:05}-{max}.f16"));
        if !cesta.exists() {
            let o = apple::nacti(&p.snimky[i].hlavni().cesta, Some(max), p.raw.as_ref()).unwrap();
            let mut b: Vec<u8> = [o.sirka, o.vyska]
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect();
            b.extend(o.data.iter().flatten().flat_map(|x| x.to_le_bytes()));
            std::fs::write(cesta, b).unwrap();
        }
    };
    for k in 0..24 {
        uloz(k * (n - 1) / 23, 1024);
    }
    // SNIMKY=44,69 uloží vybrané snímky v plné velikosti.
    let vybrane: Vec<usize> = std::env::var("SNIMKY")
        .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
        .unwrap_or_default();
    let max = if vybrane.is_empty() { 2048 } else { 8192 };
    let cile = if vybrane.is_empty() {
        (0..6).map(|k| (2 * k + 1) * n / 12).collect()
    } else {
        vybrane
    };
    let mut popis = String::new();
    for i in cile {
        uloz(i, max);
        popis += &format!("okraj {:?}\n", plan.okraje[i]);
        popis += &format!("cil {i} {}\n", plan.zobrazeni[i].k);
        for (j, m) in plan.sousede(i, 3) {
            uloz(j, max);
            popis += &format!("zdroj {j} {m:?}\n");
        }
    }
    std::fs::write(kam.join("popis.txt"), popis).unwrap();
}

fn main() {
    let mut cesty = vec![];
    let mut video = None;
    let mut rozhybat = false;
    let mut let_ = false;
    let mut sam = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--video" {
            video = Some(PathBuf::from(args.next().expect(jadro::t!(
                "Za --video zadejte cestu.",
                "Specify a path after --video."
            ))));
        } else if a == "--rozhybej" {
            rozhybat = true;
        } else if a == "--sam" {
            sam = true;
        } else if a == "--let" {
            let_ = true;
        } else {
            cesty.push(PathBuf::from(a));
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    if cesty.is_empty() {
        cesty = synteticke(tmp.path());
    }
    if rozhybat {
        let motor = obraz::Motor::samostatny().unwrap();
        // Volitelná složka nechá rozhýbané fotky na disku pro zkoušku v aplikaci.
        let kam = std::env::var_os("SLOZKA").map_or(tmp.path().to_owned(), PathBuf::from);
        std::fs::create_dir_all(&kam).unwrap();
        cesty = rozhybej(&motor, &cesty[0], &kam, let_);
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
    // Expoziční řady spojí jako aplikace, SERIE=1 je nechá zvlášť.
    let serie = std::env::var("SERIE")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(import.serie.as_ref().map(|s| s.delka))
        .unwrap_or(1);
    println!("Fotek na snímek: {serie}");
    let (mut p, _) = import.projekt(serie);
    if let Some(kam) = std::env::var_os("PROJEKT") {
        p.uloz(Path::new(&kam)).unwrap();
    }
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
    if std::env::var_os("DRAHA").is_some() {
        for (i, q) in m.pozy.iter().enumerate() {
            let [x, y, r, z] = q.slozky();
            println!(
                "{i} x {:.1} y {:.1} natočení {:.2}° měřítko {:.2} % {}",
                x * 1200.,
                y * 1200.,
                r.to_degrees(),
                z * 100.,
                q.odhad
            );
        }
    }
    let (rms, max) = neklid(&m);
    println!("Neklid před: RMS {rms:.2}, nejvíc {max:.2} bodu");
    let mut m = m;
    // POSKOZENE=1 nahradí poškozené fotky dopočtenými a změří pohyb znovu. POSKOZENE=jen je jen vypíše.
    if std::env::var_os("POSKOZENE").is_some() {
        p.nastav_podezrele(&s.vezmi_podezrele(Uloha::Stabilizace).unwrap_or_default());
        println!("Podezřelé {:?}", p.podezrele());
        if std::env::var_os("POSKOZENE").is_some_and(|v| v == "jen") {
            return;
        }
        println!("Nahrazeno {}", p.nahrad_podezrele());
        s.nastav(&p);
        s.zmer_pohyb();
        let Udalost::Stabilizace(nove) = cekej(&s, Uloha::Stabilizace, |u| {
            matches!(u, Udalost::Stabilizace(_))
        }) else {
            unreachable!()
        };
        m = nove;
        let (rms, max) = neklid(&m);
        println!("Neklid po nahrazení: RMS {rms:.2}, nejvíc {max:.2} bodu");
        let mut q = p.clone();
        q.stabilizace = Some(jadro::Stabilizace {
            zkresleni: m.zkresleni,
            mereni: Some(m.clone()),
            ..Default::default()
        });
        q.stabilizace
            .as_mut()
            .unwrap()
            .nastav_profil(jadro::ProfilZaberu::Dron);
        println!("Kontrola po nahrazení {:?}", q.nastav_stabilizaci());
        println!("Velké otočky po nahrazení {:?}", q.velke_otocky());
    }
    p.stabilizace = Some(jadro::Stabilizace {
        rezim: if let_ {
            jadro::RezimStabilizace::Plynule
        } else {
            jadro::RezimStabilizace::Zamknout
        },
        zkresleni: m.zkresleni,
        mereni: Some(m),
        ..Default::default()
    });
    if sam {
        println!("Kontrola {:?}", p.nastav_stabilizaci());
    }
    // STRIH=1 vystřihne velké otočky jako FullAuto.
    if std::env::var_os("STRIH").is_some() {
        p.stabilizace
            .as_mut()
            .unwrap()
            .nastav_profil(jadro::ProfilZaberu::Dron);
        println!("Velké otočky {:?}", p.velke_otocky());
        if p.vystrihni_velke_otocky() > 0 {
            println!("Kontrola {:?}", p.nastav_stabilizaci());
        }
        s.nastav(&p);
    }
    // OTOCKY=1 vloží do rychlých otoček dopočtené snímky jako tlačítko v aplikaci.
    if std::env::var_os("OTOCKY").is_some() {
        p.stabilizace
            .as_mut()
            .unwrap()
            .nastav_profil(jadro::ProfilZaberu::Dron);
        let otocky = p.rychle_otocky();
        println!("Otočky {otocky:?}");
        if !otocky.is_empty() {
            let pred = p.clone();
            let neklid = |p: &jadro::Projekt| {
                let plan = p.plan_stabilizace()?;
                Some(p.kontrola_stabilizace(&plan)?.po)
            };
            for &(za, n) in otocky.iter().rev() {
                p.vloz_dopoctene(za, n);
            }
            s.nastav(&p);
            s.zmer_pohyb();
            let Udalost::Stabilizace(m) = cekej(&s, Uloha::Stabilizace, |u| {
                matches!(u, Udalost::Stabilizace(_))
            }) else {
                unreachable!()
            };
            p.stabilizace.as_mut().unwrap().mereni = Some(m);
            println!("Kontrola {:?}", p.nastav_stabilizaci());
            // Stejná pojistka jako v aplikaci: nepomohlo, vrátit.
            if neklid(&p).is_none_or(|po| neklid(&pred).is_some_and(|q| po >= q + 0.1)) {
                println!("Otočky nepomohly");
                p = pred;
                s.nastav(&p);
            }
        }
    }
    println!("Režim {:?}", p.stabilizace.as_ref().unwrap().rezim);
    if let Some(v) = std::env::var("PLYNULOST").ok().and_then(|v| v.parse().ok()) {
        p.stabilizace.as_mut().unwrap().plynulost = v;
    }
    if std::env::var_os("VYPNOUT").is_some() {
        p.stabilizace.as_mut().unwrap().sila = 0.;
    }
    if let Ok(v) = std::env::var("DOKRESLIT") {
        p.stabilizace.as_mut().unwrap().dokresleni = match v.as_str() {
            "1" => true,
            "0" => false,
            _ => panic!("DOKRESLIT=0|1"),
        };
    }
    let plan = p.plan_stabilizace();
    if let Some(plan) = &plan {
        println!(
            "{}",
            jadro::tf!(
                "Přiblížení {:.4}×, síla {:.1} %",
                "Zoom {:.4}×, strength {:.1} %",
                plan.priblizeni,
                plan.sila
            )
        );
        let n = p.snimky.len() as f32;
        let okraje = plan.okraje.iter().filter(|o| **o != [0.; 4]).count() as f32;
        let pokryti: f32 = (0..plan.zobrazeni.len()).map(|i| plan.pokryti(i)).sum();
        println!(
            "Snímky s okrajem {:.2} %, průměrné pokrytí {:.2} %",
            100. * okraje / n,
            100. * pokryti / n
        );
    } else {
        println!("Vyrovnání vypnuto, záběr ho nepotřebuje.");
    }
    if let Some(kam) = std::env::var_os("DATA") {
        data(&p, plan.as_ref().unwrap(), Path::new(&kam));
        return;
    }
    if let Some(cil) = video {
        // SIT=Reels OTOCIT=1 POSUN=0.3 vyzkouší export pro sociální sítě.
        if let Ok(sit) = std::env::var("SIT") {
            p.export.cil = serde_json::from_value(sit.into()).unwrap();
            p.export.fps = 30;
        }
        let cislo = |j: &str| std::env::var(j).ok().and_then(|v| v.parse::<f32>().ok());
        p.export.otoceni = cislo("OTOCIT").unwrap_or(0.) as u8;
        p.export.posun = cislo("POSUN").unwrap_or(0.5);
        if std::env::var_os("OSM_K").is_some() {
            p.export.rozliseni = jadro::Rozliseni::K8;
            p.export.format = jadro::Format::Hevc10;
        }
        s.nastav(&p);
        s.exportuj(cil, None);
        cekej(&s, Uloha::Export, |u| matches!(u, Udalost::Exportovano(..)));
    }
    p.export = jadro::NastaveniExportu::default();
    // Kontrola na hotových snímcích: vyrovnané fotky změříme znovu.
    p.export.format = jadro::Format::Jpg;
    p.export.rozliseni = jadro::Rozliseni::FullHd;
    if let Some(v) = std::env::var("PROLNUTI").ok().and_then(|v| v.parse().ok()) {
        p.export.prolnuti = v;
    }
    s.nastav(&p);
    let ven = std::env::var_os("VEN").map_or_else(|| tmp.path().join("vyrovnane"), PathBuf::from);
    let start = Instant::now();
    s.exportuj(ven.clone(), None);
    cekej(&s, Uloha::Export, |u| matches!(u, Udalost::Exportovano(..)));
    println!(
        "Export {:.1} ms/snímek",
        start.elapsed().as_secs_f32() * 1000. / p.snimky.len() as f32
    );
    s.importuj(vec![ven]);
    let Udalost::Importovano(import) =
        cekej(&s, Uloha::Import, |u| matches!(u, Udalost::Importovano(_)))
    else {
        unreachable!()
    };
    s.nastav(&import.projekt(1).0);
    s.zmer_pohyb();
    let Udalost::Stabilizace(m) = cekej(&s, Uloha::Stabilizace, |u| {
        matches!(u, Udalost::Stabilizace(_))
    }) else {
        unreachable!()
    };
    let (rms, max) = neklid(&m);
    println!("Neklid po: RMS {rms:.2}, nejvíc {max:.2} bodu");
    s.ukonci(Duration::from_secs(2));
}
