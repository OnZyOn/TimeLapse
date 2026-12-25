//! Celá aplikace bez okna: snímky obrazovek, zarovnání sloupců a chování. Bez sítě.
mod spolecne;
use eframe::egui::{Event, Key, Modifiers, Rect, pos2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::*;
use spolecne::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use timelapse::aplikace::*;
use timelapse::dialogy::Dialog;
use timelapse::prvky::{Zaznam, id_zaznamu};
use timelapse::soubory::*;

#[test]
fn snimky_obrazovek() {
    obrazovky();
}

#[test]
fn rozbalene_casti_panelu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1100., 1800.), 2., 60);
    for s in ["Křivka", "Jednotlivé barvy", "Detail"] {
        klepni(&mut h, s);
    }
    uloz(&mut h, "upravy-rozbalene");
    h.state_mut().uprav(|p| {
        p.deflicker.chranene = vec![[36, 41]];
        p.deflicker.strihy = vec![20];
        p.deflicker.dlouhodoba = BTreeMap::from([(0, 0.), (40, 0.5)]);
    });
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.run_steps(3);
    klepni(&mut h, "Upřesnit");
    klepni(&mut h, "Úseky a střihy");
    klepni(&mut h, "Chránit od tohoto snímku");
    uloz(&mut h, "deflicker-rozbaleny");
}

#[test]
fn sloupce_v_panelech_jsou_zarovnane() {
    let _c = cip();
    for v in [MALE, VELKE] {
        let d = tempfile::tempdir().unwrap();
        let mut h = s_projektem(d.path(), v, 2., 30);
        for k in [Krok::Import, Krok::Upravy, Krok::Deflicker, Krok::Export] {
            h.state_mut().nastav_krok(k);
            h.run_steps(3);
            // Posuvníky blikání jsou ve sbalené části.
            if k == Krok::Deflicker {
                klepni(&mut h, "Upřesnit");
                h.run_steps(20);
            }
            h.ctx
                .data_mut(|d| d.insert_temp(id_zaznamu(), Zaznam::default()));
            h.run_steps(1);
            let z = h
                .ctx
                .data_mut(|d| d.remove_temp::<Zaznam>(id_zaznamu()))
                .unwrap()
                .0;
            let sloupec = |druh: &str, f: fn(&Rect) -> f32| {
                let x: Vec<f32> = z.iter().filter(|z| z.0 == druh).map(|z| f(&z.2)).collect();
                if let (Some(a), Some(b)) = (
                    x.iter().copied().reduce(f32::min),
                    x.iter().copied().reduce(f32::max),
                ) {
                    assert!(
                        b - a <= 0.51,
                        "{k:?}: sloupec {druh} se rozchází o {}: {z:?}",
                        b - a
                    );
                }
                x.len()
            };
            let n = sloupec("popisek", Rect::left);
            sloupec("hodnota", Rect::right);
            sloupec("udaj", Rect::right);
            // Hodnoty posuvníků a údaje končí na téže svislici.
            let konec = |d: &str| z.iter().find(|z| z.0 == d).map(|z| z.2.right());
            if let (Some(a), Some(b)) = (konec("hodnota"), konec("udaj")) {
                assert!((a - b).abs() <= 0.51, "{k:?}: hodnoty {a}, údaje {b}");
            }
            assert!(n >= 3, "{k:?} nemá popisky");
        }
    }
}

#[test]
fn prvni_uprava_zachova_klic_a_tah_je_jeden_krok_zpet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 40);
    h.state_mut().jdi(12);
    h.run_steps(2);
    assert_eq!(p(&h).klice.len(), 1);
    let r = h.get_by_label("Expozice").rect();
    tahni(&mut h, r.center(), r.center() + vec2(30., 0.));
    assert_eq!(
        p(&h).klice.keys().copied().collect::<Vec<_>>(),
        [0],
        "první klíč platí od začátku"
    );
    assert!(p(&h).upravy(12).expozice > 0.3);
    klavesa(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(p(&h).klice[&0], Upravy::default(), "celý tah je jeden krok");
    klavesa(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(p(&h).klice.len(), 1);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().jdi(12);
    klavesa(&mut h, Modifiers::NONE, Key::K);
    assert_eq!(p(&h).klice.len(), 2);
    h.state_mut().jdi(25);
    h.state_mut().nastav_krok(Krok::Upravy);
    assert_eq!(h.state().pohled.snimek, 12);
    h.run_steps(2);
    let r = h.get_by_label("Expozice").rect();
    tahni(&mut h, r.center(), r.center() - vec2(30., 0.));
    assert_eq!(p(&h).klice.keys().copied().collect::<Vec<_>>(), [0, 12]);
}

#[test]
fn klic_jde_pretahnout_a_osa_hleda() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 40);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().uprav(|p| {
        p.klice.insert(0, Upravy::default());
        p.klice.insert(
            10,
            Upravy {
                expozice: 1.,
                ..Default::default()
            },
        );
    });
    h.run_steps(3);
    let osa = h.state().osa.plocha.unwrap();
    let x = |i: usize| osa.left() + (i as f32 + 0.5) / 40. * osa.width();
    let y = h.state().osa.radek_klicu.unwrap().center().y;
    tahni(&mut h, pos2(x(10), y), pos2(x(20), y));
    assert_eq!(p(&h).klice.keys().copied().collect::<Vec<_>>(), [0, 20]);
    assert_eq!(p(&h).klice[&20].expozice, 1.);
    klavesa(&mut h, Modifiers::COMMAND, Key::Z);
    assert!(p(&h).klice.contains_key(&10));
    let b = pos2(x(31), osa.top() + 30.);
    mys(&mut h, b, true);
    mys(&mut h, b, false);
    assert_eq!(h.state().pohled.snimek, 31);
    klavesa(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(h.state().pohled.snimek, 32);
    klavesa(&mut h, Modifiers::NONE, Key::End);
    assert_eq!(h.state().pohled.snimek, 39);
    klavesa(&mut h, Modifiers::NONE, Key::Space);
    assert!(h.state().pohled.hraje.is_some());
    klavesa(&mut h, Modifiers::NONE, Key::Space);
    assert!(h.state().pohled.hraje.is_none());
}

#[test]
fn navrh_se_prijme_jednim_krokem() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 60);
    h.state_mut().pohled.asistent = true;
    let pred = p(&h).clone();
    h.state_mut().prijmi_navrh(navrh());
    h.run_steps(3);
    assert_eq!(*p(&h), pred, "návrh se do projektu sám nezapíše");
    klepni(&mut h, "Přijmout");
    assert_eq!(p(&h).klice.len(), 2);
    assert_eq!(p(&h).export.fps, 30);
    assert!(matches!(h.state().dialog, Some(Dialog::SpustitDeflicker)));
    klepni(&mut h, "Později");
    assert!(h.state().dialog.is_none());
    klavesa(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(*p(&h), pred);
    // Zahození nic nezmění.
    h.state_mut().prijmi_navrh(navrh());
    h.run_steps(3);
    klepni(&mut h, "Zahodit");
    assert!(h.state().asist.navrh.is_none());
    assert_eq!(*p(&h), pred);
}

#[test]
fn oblast_se_nakresli_a_smaze() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 20);
    h.state_mut().nastav_krok(Krok::Deflicker);
    cekej(&mut h);
    let o = h.state().nahled.obraz.unwrap();
    tahni(
        &mut h,
        o.lerp_inside(vec2(0.2, 0.2)),
        o.lerp_inside(vec2(0.6, 0.5)),
    );
    let a = p(&h).deflicker.oblasti.clone();
    assert_eq!(a.len(), 1);
    for (x, y) in a[0].iter().zip([0.2, 0.2, 0.6, 0.5]) {
        assert!((x - y).abs() < 0.02, "{a:?}");
    }
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert!(p(&h).deflicker.oblasti.is_empty());
}

#[test]
fn projekt_se_uklada_sam_a_po_padu_se_obnovi() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), MALE, 1., 12);
    h.state_mut().zapis_upravy(Upravy {
        expozice: 0.7,
        ..Default::default()
    });
    h.run_steps(2);
    // Odklad je v čase aplikace, který v testu běží rychleji než skutečný.
    for _ in 0..200 {
        h.run_steps(1);
        let o = h.state().otevreny.as_ref().unwrap();
        if o.ulozena_revize == o.revize {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let o = h.state().otevreny.as_ref().unwrap();
    assert_eq!(o.ulozena_revize, o.revize, "uložilo se bez zásahu");
    let kde = o.rozpracovana.clone();
    assert!(kde.starts_with(d.path().join("data/Rozpracované")));
    // Pád: aplikace zmizí bez ukončení, nová nabídne obnovu.
    drop(h);
    let mut h = aplikace(d.path(), MALE, 1.);
    assert!(matches!(h.state().dialog, Some(Dialog::Obnova(_))));
    uloz(&mut h, "obnova");
    klepni(&mut h, "Pokračovat");
    assert_eq!(p(&h).upravy(0).expozice, 0.7);
    // Uložení na vlastní místo rozpracovanou kopii uklidí.
    let cil = d.path().join("Můj západ");
    assert!(h.state_mut().uloz_do(&cil));
    let cil = d.path().join("Můj západ.timelapse");
    assert_eq!(Projekt::otevri(&cil).unwrap().upravy(0).expozice, 0.7);
    assert!(!kde.exists());
    // Originály zůstaly.
    assert!(p(&h).chybejici().is_empty());
}

#[test]
fn import_vytvori_hdr_projekt_a_preskupeni_nic_neztrati() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    h.state_mut().dialog = Some(Dialog::novy_import(import(d.path())));
    h.run_steps(3);
    uloz(&mut h, "import-fullauto");
    klepni(&mut h, "Vytvořit projekt");
    assert_eq!(p(&h).snimky.len(), 20);
    assert_eq!(h.state().pohled.krok, Krok::Hdr);
    uloz(&mut h, "krok-hdr-serie");
    h.state_mut().preskup(1);
    h.run_steps(3);
    assert_eq!(p(&h).snimky.len(), 62);
    h.state_mut().preskup(5);
    h.state_mut().preskup(2);
    // Dvojice nespojí konec jedné série se začátkem další. Zbytek se odloží, ale neztratí.
    assert_eq!(p(&h).snimky.len(), 21);
    let zbytek = h.state().otevreny.as_ref().unwrap().bok.zbytek.len();
    assert_eq!(p(&h).snimky.len() * 2 + zbytek, 62);
}

#[test]
fn deflicker_pozna_zmenene_upravy() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 60);
    h.state_mut()
        .uprav(|p| p.korekce = vec![Korekce::default(); 60]);
    let o = Aplikace::otisk(p(&h));
    h.state_mut().otevreny.as_mut().unwrap().bok.otisk = Some(o);
    assert_eq!(h.state().deflicker_plati(), Some(true));
    h.state_mut().uprav(|p| p.export.fps = 60);
    assert_eq!(
        h.state().deflicker_plati(),
        Some(true),
        "export výsledek nemění"
    );
    h.state_mut().zapis_upravy(Upravy {
        kontrast: 20.,
        ..Default::default()
    });
    assert_eq!(h.state().deflicker_plati(), Some(false));
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.run_steps(3);
    uloz(&mut h, "deflicker-zmena");
}

#[test]
fn dlouha_sekvence_drzi_v_pameti_jen_viditelne_nahledy() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let mut q = projekt(d.path(), 4);
    let vzor = q.snimky[0].clone();
    q.snimky = vec![vzor; 5000];
    h.state_mut().otevri_projekt(q, None, Bok::default());
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.run_steps(4);
    let t = std::time::Instant::now();
    for k in 0..40 {
        h.state_mut().jdi(k * 120);
        h.run_steps(1);
    }
    let na_snimek = t.elapsed().as_secs_f64() * 1000. / 40.;
    println!("{na_snimek:.1} ms na překreslení");
    assert!(h.state().osa.v_pameti() <= 320);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(2);
    assert!(na_snimek < 200., "{na_snimek} ms");
}

/// Obrazovky se skutečnými fotkami. Složku jen čte:
/// TIMELAPSE_FOTKY=/cesta TIMELAPSE_OD=600 TIMELAPSE_POCET=240 cargo test --release -p timelapse -- --ignored skutecne
#[test]
#[ignore = "potřebuje složku skutečných fotografií"]
fn skutecne_fotky() {
    let _c = cip();
    let cislo = |k: &str, v: usize| {
        std::env::var(k)
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(v)
    };
    let zdroj = PathBuf::from(std::env::var_os("TIMELAPSE_FOTKY").expect("TIMELAPSE_FOTKY"));
    let (od, n) = (cislo("TIMELAPSE_OD", 0), cislo("TIMELAPSE_POCET", 120));
    let fotky: Vec<_> = najdi_fotky(&zdroj)
        .unwrap()
        .into_iter()
        .skip(od)
        .take(n)
        .collect();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 2.);
    let dokud = |h: &mut H, co: &str, f: &dyn Fn(&Aplikace) -> bool| {
        let t = std::time::Instant::now();
        while !f(h.state()) {
            assert!(t.elapsed().as_secs() < 120, "{co} trvá moc dlouho");
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        println!("{co}: {:.2} s", t.elapsed().as_secs_f32());
    };
    let obraz = |h: &mut H, s: &str| {
        for _ in 0..90 {
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        uloz(h, &format!("skutecne-{s}"));
    };
    h.state_mut().prijmi(fotky);
    dokud(&mut h, "import", &|a| a.dialog.is_some());
    obraz(&mut h, "1-import");
    klepni(&mut h, "Vytvořit projekt");
    dokud(&mut h, "příprava", &|a| {
        a.uloha(stroj::Uloha::Nahledy).is_none() && a.krivky.puvodni.iter().all(|x| x.is_finite())
    });
    let n = h.state().n();
    h.state_mut().jdi(n / 2);
    obraz(&mut h, "2-hdr");
    h.state_mut().nastav_krok(Krok::Upravy);
    h.state_mut().uprav(|p| {
        let u = |e: f32| Upravy {
            expozice: e,
            kontrast: 22.,
            svetla: -45.,
            stiny: 18.,
            cerna: -18.,
            teplota: 6700.,
            zivost: 28.,
            zretelnost: 22.,
            opar: 14.,
            doostreni: 25.,
            ..Default::default()
        };
        p.klice = BTreeMap::from([(0, u(-0.35)), (n / 2, u(-0.45)), (n - 1, u(-0.3))]);
    });
    obraz(&mut h, "3-upravy");
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.state_mut()
        .uprav(|p| p.deflicker.oblasti = vec![[0.52, 0.06, 0.95, 0.4]]);
    obraz(&mut h, "4-deflicker-pred");
    dokud(&mut h, "měření", &|a| {
        a.uloha(stroj::Uloha::Nahledy).is_none()
    });
    h.state_mut().deflickeruj();
    dokud(&mut h, "deflicker", &|a| a.deflicker_plati().is_some());
    obraz(&mut h, "5-deflicker");
    h.state_mut().nastav_krok(Krok::Export);
    obraz(&mut h, "6-export");
}

#[test]
#[cfg(unix)]
fn chyba_zapisu_zastavi_ukonceni_i_prechod() {
    use std::os::unix::fs::PermissionsExt;
    struct Prava(PathBuf, std::fs::Permissions);
    impl Drop for Prava {
        fn drop(&mut self) {
            std::fs::set_permissions(&self.0, self.1.clone()).unwrap();
        }
    }

    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    let cil = d.path().join("Původní.timelapse");
    assert!(h.state_mut().uloz_do(&cil));
    let prava = Prava(cil.clone(), std::fs::metadata(&cil).unwrap().permissions());
    std::fs::set_permissions(&cil, std::fs::Permissions::from_mode(0o555)).unwrap();
    let a = h.state_mut();
    a.hlasky.clear();
    a.uprav(|p| p.export.fps = 30);
    assert!(!a.uloz(false));
    assert!(!a.hlasky.iter().any(|h| h.text.contains("Uloženo")));
    assert!(matches!(a.dialog, Some(Dialog::ChybaUlozeni(..))));
    a.dialog = None;
    a.prejdi(Dalsi::UkonceniAplikace);
    assert!(!a.smi_zavrit);
    assert!(matches!(
        a.dialog,
        Some(Dialog::ChybaUlozeni(_, _, Dalsi::UkonceniAplikace))
    ));
    h.run_steps(3);
    klepni(&mut h, "Zrušit");
    assert_eq!(p(&h).export.fps, 30);
    h.state_mut().prejdi(Dalsi::Zavrit);
    assert!(h.state().otevreny.is_some());
    assert_eq!(Projekt::otevri(&cil).unwrap().export.fps, 25);
    drop(prava);
    h.run_steps(3);
    klepni(&mut h, "Zkusit znovu");
    assert!(h.state().otevreny.is_none());
    assert_eq!(Projekt::otevri(&cil).unwrap().export.fps, 30);
}

#[test]
fn doplnena_pripona_vyzaduje_souhlas() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), MALE, 1., 3);
    let cil = d.path().join("Západ.timelapse");
    p(&h).uloz(&cil).unwrap();
    h.state_mut().uprav(|p| p.export.fps = 50);
    let kratka = d.path().join("Západ");
    assert!(!h.state_mut().uloz_do(&kratka));
    assert!(matches!(&h.state().dialog, Some(Dialog::Nahradit(c, _)) if c == &cil));
    h.run_steps(3);
    klepni(&mut h, "Zrušit");
    assert_eq!(Projekt::otevri(&cil).unwrap().export.fps, 25);
    assert!(!h.state_mut().uloz_do(&kratka));
    h.run_steps(3);
    klepni(&mut h, "Nahradit");
    assert_eq!(Projekt::otevri(&cil).unwrap().export.fps, 50);
}

#[test]
fn potvrzeni_importu_dopise_pozdni_upravy() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), MALE, 1., 3);
    let cil = d.path().join("Původní.timelapse");
    let a = h.state_mut();
    assert!(a.uloz_do(&cil));
    let i = import(&d.path().join("Nové"));
    a.uprav(|p| p.export.fps = 60);
    a.potvrd_import(i, 3, false);
    assert_eq!(Projekt::otevri(&cil).unwrap().export.fps, 60);
    assert_eq!(p(&h).snimky.len(), 20);
}

#[test]
fn pri_exportu_nelze_ulozit_jediny_snimek() {
    use egui_kittest::kittest::NodeT;
    use timelapse::nabidka::Prikaz;
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1400., 1500.), 1., 3);
    let a = h.state_mut();
    a.uprav(|p| {
        let mut s = p.snimky[0].clone();
        s.fotky[0].meta.sirka = 960;
        s.fotky[0].meta.vyska = 640;
        p.snimky = vec![s; 600];
    });
    a.nastaveni.slozka_exportu = Some(d.path().join("výstup"));
    std::fs::create_dir(d.path().join("výstup")).unwrap();
    a.nastav_krok(Krok::Upravy);
    a.exportuj();
    // Ve Windows se nejdřív zjišťuje, co kodér umí. S novou fází exportu
    // se začátek měří znovu, proto se čeká až na samotné snímky.
    for _ in 0..500 {
        if h.state()
            .uloha(stroj::Uloha::Export)
            .is_some_and(|p| p.popis == "Export snímků")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.run_steps(1);
    }
    let a = h.state_mut();
    let zacatek = a.uloha(stroj::Uloha::Export).unwrap().zacatek;
    a.prikaz(Prikaz::Snimek);
    assert_eq!(a.pohled.krok, Krok::Upravy);
    a.nastav_krok(Krok::Export);
    h.run_steps(2);
    assert!(
        h.get_by_label("Uložit tento snímek…")
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(
        h.state().uloha(stroj::Uloha::Export).unwrap().zacatek,
        zacatek
    );
    h.state().stroj.zrus(stroj::Uloha::Export);
    h.state().stroj.ukonci(std::time::Duration::from_secs(5));
}

/// Klávesa tak, jak ji pošle macOS: význam podle rozložení a poloha zvlášť.
fn ceska_klavesa(h: &mut H, m: Modifiers, vyznam: Key, poloha: Key) {
    for pressed in [true, false] {
        h.event(Event::Key {
            key: vyznam,
            physical_key: Some(poloha),
            pressed,
            repeat: false,
            modifiers: m,
        });
    }
    h.run_steps(2);
}

#[test]
fn zkratky_na_ceske_klavesnici() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 945.), 1., 8);
    cekej(&mut h);
    let cmd = Modifiers::COMMAND;
    // Klávesa 1 píše na české klávesnici plus, ostatní číslice písmena s háčky.
    ceska_klavesa(&mut h, cmd, Key::Plus, Key::Num1);
    assert_eq!(h.state().pohled.krok, Krok::VSE[0]);
    for (i, k) in [
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
    ]
    .into_iter()
    .enumerate()
    {
        ceska_klavesa(&mut h, cmd, k, k);
        assert_eq!(h.state().pohled.krok, h.state().viditelne_kroky()[i + 1]);
    }
    // Samotné plus ani ⇧⌘ krok nemění.
    ceska_klavesa(&mut h, Modifiers::NONE, Key::Plus, Key::Num1);
    ceska_klavesa(&mut h, cmd.plus(Modifiers::SHIFT), Key::Num1, Key::Num1);
    assert_eq!(h.state().pohled.krok, Krok::Export);

    // Kopírování a vložení úprav na jiný snímek.
    ceska_klavesa(&mut h, cmd, Key::Num3, Key::Num3);
    h.state_mut().zapis_upravy(Upravy {
        expozice: 1.,
        ..Default::default()
    });
    klavesa(&mut h, Modifiers::NONE, Key::End);
    klavesa(&mut h, Modifiers::NONE, Key::K);
    h.state_mut().zapis_upravy(Upravy::default());
    klavesa(&mut h, Modifiers::NONE, Key::Home);
    h.event(Event::Copy);
    h.run_steps(2);
    klavesa(&mut h, Modifiers::NONE, Key::End);
    assert_eq!(p(&h).upravy(7).expozice, 0.);
    // Cizí text ve schránce zkopírované úpravy nepřebije.
    h.event(Event::Paste("něco cizího".into()));
    h.run_steps(2);
    assert_eq!(p(&h).upravy(7).expozice, 1.);
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(p(&h).klice.keys().copied().collect::<Vec<_>>(), [0]);

    // Pohled před úpravami přepíná B i zpětné lomítko.
    for k in [Key::B, Key::Backslash] {
        klavesa(&mut h, Modifiers::NONE, k);
        assert!(h.state().pohled.pred);
        klavesa(&mut h, Modifiers::NONE, k);
        assert!(!h.state().pohled.pred);
    }

    // Nastavení a přehled zkratek.
    klavesa(&mut h, cmd, Key::Comma);
    assert!(matches!(h.state().dialog, Some(Dialog::Nastaveni)));
    klavesa(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().dialog.is_none());
    h.event(Event::Text("?".into()));
    cekej(&mut h);
    assert!(matches!(h.state().dialog, Some(Dialog::Zkratky)));
    uloz(&mut h, "zkratky");
    klavesa(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().dialog.is_none());
}

/// Celý postup FullAuto na skutečných fotkách s místní AI. Složku jen čte, nic neodesílá:
/// TIMELAPSE_FOTKY=/cesta TIMELAPSE_POCET=120 cargo test --release -p timelapse -- --ignored fullauto_na
#[test]
#[ignore = "potřebuje složku skutečných fotografií a místní AI"]
fn fullauto_na_skutecnych_fotkach() {
    let _c = cip();
    let zdroj = PathBuf::from(std::env::var_os("TIMELAPSE_FOTKY").expect("TIMELAPSE_FOTKY"));
    let n: usize = std::env::var("TIMELAPSE_POCET")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(120);
    let stitek = std::env::var("TIMELAPSE_STITEK").unwrap_or_else(|_| "auto".into());
    let fotky: Vec<_> = najdi_fotky(&zdroj).unwrap().into_iter().take(n).collect();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 2.);
    let zacatek = std::time::Instant::now();
    let krok = |h: &mut H| {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    // Bez výslovného výběru jen místní AI, aby skutečné fotky neopustily počítač.
    h.state_mut().nastaveni.sluzba = match std::env::var("TIMELAPSE_AI").as_deref() {
        Ok("claude") => asistent::Sluzba::Claude,
        Ok("chatgpt") => asistent::Sluzba::ChatGpt,
        _ => asistent::Sluzba::Lokalni,
    };
    h.state_mut().prostredi.offline = false;
    h.state_mut().obnov_ucty();
    h.state_mut().prijmi(fotky);
    while h.state().dialog.is_none() {
        assert!(zacatek.elapsed().as_secs() < 120, "import trvá moc dlouho");
        krok(&mut h);
    }
    h.run_steps(3);
    klepni(&mut h, "FullAuto");
    for _ in 0..150 {
        krok(&mut h);
    }
    uloz(&mut h, &format!("{stitek}-00-import"));
    klepni(&mut h, "Vytvořit projekt");
    let mut posledni = None;
    let mut poradi = 1;
    while h.query_by_label("Upravit ručně").is_none() {
        assert!(
            zacatek.elapsed().as_secs() < 1500,
            "FullAuto trvá moc dlouho"
        );
        krok(&mut h);
        let k = h.state().pohled.krok;
        if posledni != Some(k) {
            for _ in 0..40 {
                krok(&mut h);
            }
            println!("{:>6.1} s {k:?}", zacatek.elapsed().as_secs_f32());
            uloz(&mut h, &format!("{stitek}-{poradi:02}-beh-{k:?}"));
            poradi += 1;
            posledni = Some(k);
        }
        if h.query_by_label("Zkusit znovu").is_some() {
            uloz(&mut h, &format!("{stitek}-chyba"));
            panic!("FullAuto skončil chybou, viz obrázek {stitek}-chyba");
        }
    }
    println!("{:>6.1} s porovnání", zacatek.elapsed().as_secs_f32());
    assert!(h.state().uloha(stroj::Uloha::Export).is_none());
    let stred = h.state().n() / 2;
    h.state_mut().jdi(stred);
    for _ in 0..120 {
        krok(&mut h);
    }
    uloz(&mut h, &format!("{stitek}-20-porovnani"));
    println!("záchytné {:?}", p(&h).klice.keys().collect::<Vec<_>>());
    println!("rozložení {:?}", p(&h).rozlozeni);
    for (i, u) in &p(&h).klice {
        println!(
            "úpravy {i}: exp {} kon {} svě {} stí {} bílá {} čer {} tep {} živ {} zře {} opar {}",
            u.expozice,
            u.kontrast,
            u.svetla,
            u.stiny,
            u.bila,
            u.cerna,
            u.teplota,
            u.zivost,
            u.zretelnost,
            u.opar
        );
    }
    println!(
        "profil {:?}",
        p(&h)
            .stabilizace
            .as_ref()
            .map(|s| (s.zapnuto, s.profil_zaberu()))
    );
    let bok = &h.state().otevreny.as_ref().unwrap().bok;
    println!("blikání {:?} -> {:?}", bok.rms_pred, bok.rms_po);
    // Obloha jako zdroj jasu: maska se má najít a ukázat v náhledu.
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.state_mut().uprav(|p| p.deflicker.nebe = true);
    let hledani = std::time::Instant::now();
    loop {
        krok(&mut h);
        if matches!(
            h.state().stroj.stav_nebe(),
            Some(stroj::StavNebe::Nalezena(_) | stroj::StavNebe::Nenalezena)
        ) {
            break;
        }
        assert!(
            hledani.elapsed().as_secs() < 60,
            "hledání oblohy trvá dlouho"
        );
    }
    println!(
        "nebe: {} za {:.1} s",
        matches!(
            h.state().stroj.stav_nebe(),
            Some(stroj::StavNebe::Nalezena(_))
        ),
        hledani.elapsed().as_secs_f32()
    );
    for _ in 0..90 {
        krok(&mut h);
    }
    uloz(&mut h, &format!("{stitek}-21-nebe"));
    h.state_mut().zpet(false);
    for (i, k) in Krok::VSE.into_iter().enumerate() {
        if k == Krok::Hdr {
            continue;
        }
        h.state_mut().nastav_krok(k);
        for _ in 0..90 {
            krok(&mut h);
        }
        uloz(&mut h, &format!("{stitek}-3{i}-krok-{k:?}"));
    }
}
