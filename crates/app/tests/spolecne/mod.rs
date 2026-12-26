//! Aplikace bez okna pro zkoušky: příprava projektu, ovládání a snímky obrazovek.
#![allow(dead_code, unused_imports)]
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use jadro::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use timelapse::aplikace::*;
use timelapse::dialogy::Dialog;
use timelapse::prvky::{Zaznam, id_zaznamu};
use timelapse::soubory::*;

pub type H = Harness<'static, Aplikace>;
pub const MALE: Vec2 = Vec2::new(1100., 700.);
pub const VELKE: Vec2 = Vec2::new(1512., 945.);

/// Zkoušky sdílejí grafický čip, proto běží po jedné.
pub static CIP: Mutex<()> = Mutex::new(());
pub fn cip() -> MutexGuard<'static, ()> {
    CIP.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn aplikace(slozka: &Path, velikost: Vec2, k: f32) -> H {
    let p = Prostredi {
        data: slozka.join("data"),
        mezipamet: slozka.join("mezipamet"),
        offline: true,
    };
    let mut h = Harness::builder()
        .with_size(velikost)
        .with_pixels_per_point(k)
        .with_context_setup(timelapse::vzhled::nastav)
        .wgpu()
        .build_eframe(move |cc| Aplikace::nova(cc, p, Default::default()));
    h.state_mut().bez_dialogu = true;
    h.run_steps(3);
    h
}

pub fn fotky(slozka: &Path, n: usize) -> Vec<Fotka> {
    let d = slozka.join(t!("Západ nad jezerem", "Sunset over the lake"));
    std::fs::create_dir_all(&d).unwrap();
    (0..n)
        .map(|i| {
            let cesta = d.join(format!("DSC_{:04}.jpg", 1201 + i));
            image::RgbImage::from_fn(96, 64, |x, y| {
                image::Rgb([
                    90 + x as u8,
                    70 + y as u8 + (i % 5) as u8 * 3,
                    120 - y as u8,
                ])
            })
            .save(&cesta)
            .unwrap();
            Fotka {
                cesta,
                meta: Metadata {
                    cas: Some(1_760_000_000. + i as f64 * 8.),
                    zaverka: Some(if i < n / 2 { 1. / 60. } else { 1. / 30. }),
                    clona: Some(8.),
                    iso: Some(100.),
                    fotoaparat: "NIKON Z 6II".into(),
                    objektiv: "NIKKOR Z 24-70mm f/4 S".into(),
                    sirka: 6048,
                    vyska: 4024,
                    ..Default::default()
                },
            }
        })
        .collect()
}
pub fn projekt(slozka: &Path, n: usize) -> Projekt {
    Projekt::novy(
        t!("Západ nad jezerem", "Sunset over the lake"),
        seskup(fotky(slozka, n), 1).0,
    )
}
pub fn s_projektem(slozka: &Path, velikost: Vec2, k: f32, n: usize) -> H {
    let mut h = aplikace(slozka, velikost, k);
    let p = projekt(slozka, n);
    h.state_mut().otevri_projekt(p, None, Bok::default());
    h.state_mut().nastav_krok(Krok::Upravy);
    cekej(&mut h);
    h
}
/// Nechá doběhnout práci na pozadí, ale nečeká donekonečna.
pub fn cekej(h: &mut H) {
    for _ in 0..12 {
        h.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
}
pub fn uloz(h: &mut H, nazev: &str) {
    let mut d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/obrazovky");
    if jadro::anglicky() {
        d = d.join("en");
        bez_cestiny(h, nazev);
    }
    std::fs::create_dir_all(&d).unwrap();
    let o = h.render().unwrap();
    o.save(d.join(format!("{nazev}.png"))).unwrap();
}
/// V anglické verzi nesmí být vykreslený ani přečtený žádný český text.
fn bez_cestiny(h: &H, nazev: &str) {
    fn texty(s: &eframe::egui::Shape, v: &mut Vec<String>) {
        match s {
            eframe::egui::Shape::Text(t) => v.push(t.galley.text().into()),
            eframe::egui::Shape::Vec(w) => w.iter().for_each(|s| texty(s, v)),
            _ => {}
        }
    }
    let mut v = vec![];
    h.output()
        .shapes
        .iter()
        .for_each(|s| texty(&s.shape, &mut v));
    for n in h.root().children_recursive() {
        let n = n.accesskit_node();
        v.extend(n.label().into_iter().chain(n.value()));
    }
    v.retain(|s| {
        s.replace("Čeština", "")
            .to_lowercase()
            .contains(|c| "áčďéěíňóřšťúůýž„".contains(c))
    });
    assert!(
        v.is_empty(),
        "{nazev}: v anglické verzi zůstala čeština {v:#?}"
    );
}
pub fn klavesa(h: &mut H, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run_steps(2);
}
pub fn mys(h: &mut H, bod: Pos2, dole: bool) {
    h.event(Event::PointerMoved(bod));
    h.event(Event::PointerButton {
        pos: bod,
        button: PointerButton::Primary,
        pressed: dole,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
}
pub fn tahni(h: &mut H, od: Pos2, kam: Pos2) {
    h.event(Event::PointerMoved(od));
    h.run_steps(1);
    mys(h, od, true);
    for k in 1..=6 {
        h.event(Event::PointerMoved(od + (kam - od) * (k as f32 / 6.)));
        h.run_steps(1);
    }
    mys(h, kam, false);
    h.run_steps(2);
}
pub fn klepni(h: &mut H, popis: &str) {
    let mut b = h.get_by_label(popis).rect().center();
    // Otevíraná sekce tlačítko ještě posouvá.
    for _ in 0..60 {
        h.event(Event::PointerMoved(b));
        h.run_steps(1);
        let nove = h.get_by_label(popis).rect().center();
        if nove == b {
            break;
        }
        b = nove;
    }
    mys(h, b, true);
    mys(h, b, false);
    h.run_steps(2);
}
pub fn p(h: &H) -> &Projekt {
    h.state().projekt().unwrap()
}
pub fn navrh() -> asistent::Navrh {
    let u = |e: f32, t: f32| Upravy {
        expozice: e,
        teplota: t,
        svetla: -35.,
        stiny: 28.,
        zivost: 16.,
        ..Default::default()
    };
    asistent::Navrh {
        vysvetleni: t!("Západ jsem oteplil a zklidnil přepálenou oblohu. Popředí dostalo víc světla, aby byla vidět hladina, a blikání se vyhladí o něco silněji.", "I warmed the sunset and calmed the blown-out sky. The foreground got more light so the water shows, and flicker is smoothed a little more.").into(),
        klice: Some(BTreeMap::from([(0, u(0.2, 7200.)), (59, u(0.55, 6800.))])),
        deflicker: Some(NastaveniDeflickeru { perioda: 45., ..Default::default() }),
        export: Some(NastaveniExportu { rozliseni: Rozliseni::K4, fps: 30, ..Default::default() }),
        ..Default::default()
    }
}
pub fn import(slozka: &Path) -> stroj::Import {
    let mut f = fotky(slozka, 62);
    let vzor = [1. / 60., 1. / 250., 1. / 15.];
    for (i, f) in f.iter_mut().enumerate() {
        f.meta.zaverka = Some(vzor[i % 3]);
    }
    stroj::Import {
        nazev: t!("Západ nad jezerem", "Sunset over the lake").into(),
        fotky: f,
        serie: Some(Serie {
            delka: 3,
            neuplne: vec![],
        }),
        raw: None,
        vadne: vec![(
            PathBuf::from("DSC_1263.NEF"),
            t!("Soubor je useknutý.", "The file is truncated.").into(),
        )],
        upozorneni: vec![],
    }
}

pub fn obrazovky() {
    let _c = cip();
    nove_casti();
    for (s, v) in [("1100", MALE), ("1512", VELKE)] {
        let d = tempfile::tempdir().unwrap();
        let mut h = aplikace(d.path(), v, 1.);
        uloz(&mut h, &format!("uvod-prazdny-{s}"));
        h.state_mut().nastaveni.nedavne = [
            (t!("Západ nad jezerem", "Sunset over the lake"), 860, 600),
            (
                t!("Hvězdy nad Šumavou", "Stars over the hills"),
                1240,
                90_000,
            ),
            ("Stavba mostu", 5012, 900_000),
        ]
        .map(|(n, k, t)| Nedavny {
            cesta: d.path().join(format!("{n}.timelapse")),
            nazev: n.into(),
            snimku: k,
            cas: ted() - t,
        })
        .into();
        h.run_steps(3);
        uloz(&mut h, &format!("uvod-{s}"));
        h.state_mut().dialog = Some(Dialog::novy_import(import(d.path())));
        h.run_steps(3);
        uloz(&mut h, &format!("import-{s}"));
        let mut bez_serii = import(d.path());
        bez_serii.serie = None;
        h.state_mut().dialog = Some(Dialog::novy_import(bez_serii));
        h.run_steps(3);
        uloz(&mut h, &format!("import-bez-serii-{s}"));
        h.state_mut().dialog = Some(Dialog::Nastaveni);
        cekej(&mut h);
        uloz(&mut h, &format!("nastaveni-{s}"));
        if s == "1100" {
            for (d, n) in [
                (Dialog::Zkratky, "zkratky"),
                (Dialog::OAplikaci, "o-aplikaci"),
                (Dialog::Ucty, "ucty"),
                (Dialog::Neulozeno(Dalsi::Nic), "neulozeno"),
            ] {
                h.state_mut().dialog = Some(d);
                h.run_steps(3);
                uloz(&mut h, n);
            }
        }
    }
    for (s, v, k) in [
        ("1100", MALE, 1.),
        ("1512", VELKE, 1.),
        ("1512-2x", VELKE, 2.),
        ("1100-2x", MALE, 2.),
    ] {
        let d = tempfile::tempdir().unwrap();
        let mut h = s_projektem(d.path(), v, k, 60);
        h.state_mut().uprav(|p| {
            let u = Upravy {
                expozice: 0.35,
                svetla: -40.,
                stiny: 25.,
                teplota: 7100.,
                ..Default::default()
            };
            p.klice = BTreeMap::from([
                (0, u.clone()),
                (
                    24,
                    Upravy {
                        expozice: 0.8,
                        ..u.clone()
                    },
                ),
                (59, u),
            ]);
        });
        h.state_mut().jdi(24);
        cekej(&mut h);
        uloz(&mut h, &format!("upravy-{s}"));
        let tri = p(&h).klice.clone();
        h.state_mut().uprav(|p| p.klice.retain(|i, _| *i == 0));
        cekej(&mut h);
        uloz(&mut h, &format!("upravy-jeden-vzor-{s}"));
        h.state_mut().uprav(|p| p.klice = tri);
        cekej(&mut h);
        if s == "1512-2x" {
            let v = t!("Vzhledy", "Looks");
            klepni(&mut h, v);
            cekej(&mut h);
            uloz(&mut h, "vzhledy-prazdne");
            klepni(&mut h, t!("Uložit aktuální…", "Save current…"));
            h.run_steps(3);
            uloz(&mut h, "vzhledy-nazev");
            h.key_press(Key::Escape);
            h.run_steps(3);
            let data = d.path().join("data");
            for n in [
                t!("Teplý západ", "Warm sunset"),
                t!("Noční obloha", "Night sky"),
            ] {
                timelapse::soubory::uloz_vzhled(&data, n, &Upravy::default(), false).unwrap();
            }
            klepni(&mut h, v);
            cekej(&mut h);
            uloz(&mut h, "vzhledy");
            h.key_press(Key::Escape);
            h.run_steps(3);
        }
        if k == 1. {
            h.state_mut().prepni_orez();
            h.run_steps(3);
            uloz(&mut h, &format!("orez-{s}"));

            for (krok, n) in [(Krok::Import, "krok-import"), (Krok::Hdr, "krok-hdr")] {
                h.state_mut().nastav_krok(krok);
                h.run_steps(3);
                uloz(&mut h, &format!("{n}-{s}"));
            }
            h.state_mut().pohled.tabulka = true;
            h.run_steps(3);
            uloz(&mut h, &format!("tabulka-{s}"));
            h.state_mut().pohled.tabulka = false;
        }
        h.state_mut().nastav_krok(Krok::Deflicker);
        h.run_steps(3);
        uloz(&mut h, &format!("deflicker-pred-{s}"));
        h.state_mut().uprav(|p| {
            p.deflicker.oblasti = vec![[0.1, 0.08, 0.55, 0.4]];
            p.deflicker.chranene = vec![[36, 41]];
            p.korekce = vec![Korekce::default(); 60];
        });
        let otisk = Aplikace::otisk(p(&h));
        let o = h.state_mut().otevreny.as_mut().unwrap();
        o.bok = Bok {
            otisk: Some(otisk),
            rms_pred: Some(0.142),
            rms_po: Some(0.006),
            pruchody: 2,
            ..Default::default()
        };
        h.state_mut().pohled.oblast = Some(0);
        cekej(&mut h);
        // Obrázek má ukázat i změřenou křivku.
        for _ in 0..400 {
            let k = &h.state().krivky;
            if k.cil.len() == 60 && k.puvodni.iter().chain(&k.cil).all(|x| x.is_finite()) {
                break;
            }
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        uloz(&mut h, &format!("deflicker-{s}"));
        klepni(&mut h, t!("Upřesnit", "Advanced"));
        cekej(&mut h);
        uloz(&mut h, &format!("blikani-upresnit-{s}"));
        klepni(&mut h, t!("Upřesnit", "Advanced"));
        h.state_mut().nastav_krok(Krok::Export);
        cekej(&mut h);
        uloz(&mut h, &format!("export-{s}"));
        // Smyčka a vystřižená část na časové ose.
        h.state_mut().uprav(|p| {
            p.export.prolnuti = 1;
            p.snimky[30..38].iter_mut().for_each(|s| s.vynechan = true);
        });
        cekej(&mut h);
        uloz(&mut h, &format!("export-smycka-{s}"));
        h.state_mut().zpet(false);
        // Čtvercový výstup z širokého snímku: náhled ukáže, co se ořízne.
        h.state_mut().uprav(|p| p.export.cil = CilExportu::Ctverec);
        cekej(&mut h);
        uloz(&mut h, &format!("export-orez-{s}"));
        h.state_mut().uprav(|p| p.korekce.clear());
        cekej(&mut h);
        uloz(&mut h, &format!("export-chybi-blikani-{s}"));
        h.state_mut().nastav_krok(Krok::Upravy);
        h.state_mut().pohled.asistent = true;
        h.state_mut().asist.claude = Some(asistent::Stav::Prihlasen("ucet@example.com".into()));
        h.run_steps(3);
        uloz(&mut h, &format!("asistent-{s}"));
        h.state_mut().prijmi_navrh(navrh());
        cekej(&mut h);
        uloz(&mut h, &format!("asistent-navrh-{s}"));
    }
}

/// Úpravy, masky, záchytné fotky, lokální AI a velké rozlišení.
fn nove_casti() {
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 1500.), 1., 60);
    h.state_mut().uprav(|p| {
        let mut u = Upravy::default();
        for (i, k) in u.tonovani.kola.iter_mut().enumerate() {
            k.odstin = 70. * i as f32 + 30.;
            k.sytost = 40.;
        }
        p.klice = BTreeMap::from([(0, u.clone()), (24, u.clone()), (59, u)]);
    });
    h.state_mut().jdi(24);
    cekej(&mut h);
    h.state_mut().nastav_krok(Krok::Zachytne);
    cekej(&mut h);
    uloz(&mut h, "zachytne");
    h.state_mut().nastav_krok(Krok::Upravy);
    cekej(&mut h);
    klepni(&mut h, t!("Světlo", "Light"));
    klepni(&mut h, t!("Barva", "Color"));
    klepni(&mut h, t!("Barevné tónování", "Color grading"));
    klepni(&mut h, t!("Detail", "Detail"));
    klepni(&mut h, t!("Efekty", "Effects"));
    cekej(&mut h);
    uloz(&mut h, "tonovani-detail-efekty");
    for s in [
        t!("Barevné tónování", "Color grading"),
        t!("Detail", "Detail"),
        t!("Efekty", "Effects"),
        t!("Masky", "Masks"),
    ] {
        klepni(&mut h, s);
    }
    klepni(&mut h, t!("Elipsa", "Ellipse"));
    cekej(&mut h);
    uloz(&mut h, "maska-elipsa");
    klepni(&mut h, t!("Přechod", "Gradient"));
    cekej(&mut h);
    uloz(&mut h, "maska-prechod");
    klepni(&mut h, t!("Masky", "Masks"));
    klepni(&mut h, t!("Skvrny na snímači", "Sensor dust"));
    klepni(&mut h, t!("Odstranit skvrny", "Remove spots"));
    let r = h.state().nahled.obraz.unwrap();
    mys(&mut h, r.center(), true);
    mys(&mut h, r.center(), false);
    cekej(&mut h);
    uloz(&mut h, "skvrny");
    klepni(&mut h, t!("Skvrny na snímači", "Sensor dust"));
    h.state_mut().nastav_krok(Krok::Vyrovnani);
    cekej(&mut h);
    uloz(&mut h, "dron-pred");
    h.state_mut().uprav(|p| {
        let pozy: Vec<_> = (0..p.snimky.len())
            .map(|i| {
                let t = i as f64;
                let mut q = jadro::Poza::ze_slozek([
                    0.02 * (t * 1.7).sin(),
                    0.01 * t.cos(),
                    0.03 * t.sin(),
                    0.,
                ]);
                q.odhad = i < 3;
                q
            })
            .collect();
        // Pro malé pohyby stačí rozdíl složek, jeden krok se liší a ukáže cuknutí.
        let kroky = (0..pozy.len())
            .map(|i| {
                let (a, b) = (pozy.get(i.checked_sub(1)?)?.slozky(), pozy[i].slozky());
                let navic = if i == 7 { 0.01 } else { 0. };
                Some(jadro::Poza::ze_slozek(std::array::from_fn(|k| {
                    b[k] - a[k] + navic
                })))
            })
            .collect();
        p.skvrny.clear();
        p.stabilizace = Some(jadro::Stabilizace {
            rezim: jadro::RezimStabilizace::Plynule,
            mereni: Some(jadro::MereniPohybu {
                pozy,
                kroky,
                ..Default::default()
            }),
            ..Default::default()
        });
    });
    cekej(&mut h);
    uloz(&mut h, "dron");
    h.state_mut().uprav(|p| p.stabilizace = None);
    let mut e = p(&h).export.clone();
    e.rozliseni = Rozliseni::K16;
    h.state_mut().uprav(|p| p.export = e);
    h.state_mut().nastav_krok(Krok::Export);
    cekej(&mut h);
    uloz(&mut h, "export-16k");
    h.state_mut().nastav_krok(Krok::Upravy);
    h.state_mut().pohled.asistent = true;
    h.state_mut().nastaveni.sluzba = asistent::Sluzba::Lokalni;
    h.run_steps(3);
    uloz(&mut h, "lokalni-ai");
}
