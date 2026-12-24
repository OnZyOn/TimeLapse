mod spolecne;

use egui_kittest::kittest::Queryable;
use jadro::{Geometrie, Upravy};
use spolecne::*;
use timelapse::aplikace::Aplikace;
use timelapse::soubory::{nacti_vzhledy, nazev_vzhledu, smaz_vzhled, uloz_vzhled};

#[test]
fn logika_uprav_prenasi_absolutni_hodnoty_a_cele_parametry() {
    let zaklad = Upravy {
        expozice: 2.,
        kontrast: 15.,
        ..Default::default()
    };
    let mut aktualni = zaklad.clone();
    aktualni.expozice = 0.;
    aktualni.krivka[1] = 0.3;
    aktualni.hsl[0][1] = 20.;
    let mut cil = Upravy {
        expozice: -3.,
        kontrast: -10.,
        ..Default::default()
    };
    cil.krivka[3] = 0.9;
    cil.hsl[4][2] = 40.;
    let u = Aplikace::sluc_upravy(&cil, &zaklad, &aktualni);
    assert_eq!(u.expozice, 0.);
    assert_eq!(u.kontrast, -10.);
    assert_eq!(u.krivka, aktualni.krivka);
    // Barvy se slučují po složkách, cizí úprava jiné barvy zůstane.
    let mut hsl = cil.hsl;
    hsl[0][1] = 20.;
    assert_eq!(u.hsl, hsl);
    assert_eq!(Aplikace::sluc_upravy(&cil, &zaklad, &zaklad), cil);
}

#[test]
fn logika_uprav_vzhledy_potrebuji_potvrzeni_a_preskoci_poskozene_soubory() {
    let d = tempfile::tempdir().unwrap();
    let nazev = "../Večer\\teplo";
    let jmeno = nazev_vzhledu(nazev);
    let u = Upravy {
        expozice: 2.,
        ..Default::default()
    };
    assert!(uloz_vzhled(d.path(), nazev, &u, false).unwrap());
    assert!(
        d.path()
            .join("vzhledy")
            .join(format!("{jmeno}.json"))
            .is_file()
    );
    std::fs::write(d.path().join("vzhledy/poškozený.json"), b"{").unwrap();
    let nahrada = Upravy::default();
    assert!(!uloz_vzhled(d.path(), nazev, &nahrada, false).unwrap());
    assert_eq!(nacti_vzhledy(d.path()), vec![(jmeno.clone(), u)]);
    assert!(uloz_vzhled(d.path(), nazev, &nahrada, true).unwrap());
    assert_eq!(nacti_vzhledy(d.path()), vec![(jmeno.clone(), nahrada)]);
    smaz_vzhled(d.path(), &jmeno).unwrap();
    assert!(nacti_vzhledy(d.path()).is_empty());
}

#[test]
fn pouziti_na_klice_a_vzhled_maji_samostatne_kroky_zpet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 12);
    let prvni = Upravy {
        expozice: 1.,
        kontrast: 10.,
        ..Default::default()
    };
    let druhy = Upravy {
        expozice: -1.,
        kontrast: -10.,
        ..Default::default()
    };
    let geometrie = Geometrie {
        orez: [0.1, 0.2, 0.8, 0.9],
        narovnani: 3.,
        ctvrtky: 1,
    };
    h.state_mut().uprav(|p| {
        p.klice = [(0, prvni.clone()), (8, druhy.clone())].into();
        p.geometrie = geometrie.clone();
    });
    h.state_mut().jdi(8);
    h.run_steps(2);
    h.state_mut().jdi(0);
    h.run_steps(2);
    let u = Upravy {
        expozice: 0.,
        ..prvni
    };
    h.state_mut().zapis_upravy(u.clone());
    h.state_mut().pouzij_upravy_na_klice();
    let p = h.state().projekt().unwrap();
    assert_eq!(p.klice[&8].expozice, 0.);
    assert_eq!(p.klice[&8].kontrast, druhy.kontrast);
    assert_eq!(p.geometrie, geometrie);
    h.state_mut().pouzij_upravy_na_klice();
    assert_eq!(
        h.state().projekt().unwrap().klice[&8].kontrast,
        druhy.kontrast
    );
    h.state_mut().zpet(false);
    let p = h.state().projekt().unwrap();
    assert_eq!(p.klice[&0], u);
    assert_eq!(p.klice[&8], druhy);
    h.state_mut().pouzij_vzhled(Upravy::default());
    let p = h.state().projekt().unwrap();
    assert_eq!(p.klice[&0], Upravy::default());
    assert_eq!(p.klice[&8], druhy);
    assert_eq!(p.geometrie, geometrie);
    h.state_mut().zpet(false);
    assert_eq!(h.state().projekt().unwrap().klice[&0], u);
}

#[test]
fn logika_uprav_nazev_vzhledu_je_idempotentni() {
    for s in [
        "..",
        ". .",
        " a.",
        "a/b",
        "🌇",
        &"a".repeat(200),
        ".. Sunset",
    ] {
        let nazev = nazev_vzhledu(s);
        assert!(!nazev.is_empty());
        assert_eq!(nazev_vzhledu(&nazev), nazev, "{s}");
    }
    assert_eq!(nazev_vzhledu(".. Sunset"), "Sunset");
    assert_eq!(nazev_vzhledu(" a."), "a");
    assert_eq!(nazev_vzhledu("a/b"), "a-b");
}

#[test]
fn krivka_upravuje_jen_vybrany_kanal_a_reset_vsechny() {
    use eframe::egui::vec2;
    use jadro::t;

    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 12);
    let mut u = Upravy {
        expozice: 0.5,
        ..Default::default()
    };
    u.krivka[2] = 0.45;
    u.krivky_rgb.0[1][2] = 0.6;
    h.state_mut().zapis_upravy(u.clone());
    h.run_steps(2);
    klepni(&mut h, t!("Světlo", "Light"));
    klepni(&mut h, t!("Křivka", "Curve"));
    klepni(&mut h, t!("Kanál křivky: R", "Curve channel: R"));
    let bod = h
        .get_by_label(t!("Křivka R: Střední tóny", "R curve: Midtones"))
        .rect()
        .center();
    tahni(&mut h, bod, bod - vec2(0., 18.));
    let nove = p(&h).upravy(0);
    assert!(nove.krivky_rgb.0[0][2] > 0.5);
    assert_eq!(nove.krivky_rgb.0[1..], u.krivky_rgb.0[1..]);
    assert_eq!(nove.krivka, u.krivka);
    klepni(&mut h, t!("Vynulovat: Křivka", "Reset Curve"));
    assert_eq!(
        p(&h).upravy(0),
        Upravy {
            expozice: 0.5,
            ..Default::default()
        }
    );
}

#[test]
fn tonovani_kolo_meni_zvoleny_rozsah_a_resetuje_sekci() {
    use eframe::egui::vec2;
    use jadro::t;

    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(VELKE.x, 1200.), 1., 12);
    klepni(&mut h, t!("Světlo", "Light"));
    klepni(&mut h, t!("Barva", "Color"));
    klepni(&mut h, t!("Barevné tónování", "Color grading"));
    klepni(
        &mut h,
        t!("Rozsah tónování: Celek", "Grading range: Global"),
    );
    let stred = h
        .get_by_label(t!("Kolo odstínu a sytosti", "Hue and saturation wheel"))
        .rect()
        .center();
    tahni(&mut h, stred, stred + vec2(0., 45.));
    let tonovani = p(&h).upravy(0).tonovani;
    assert!((tonovani.kola[3].odstin - 90.).abs() < 1.);
    assert!(tonovani.kola[3].sytost > 60.);
    assert_eq!(tonovani.kola[..3], [jadro::Kolo::default(); 3]);
    klepni(
        &mut h,
        t!("Vynulovat: Barevné tónování", "Reset Color grading"),
    );
    assert_eq!(p(&h).upravy(0).tonovani, jadro::Tonovani::default());
}

#[test]
fn reset_detailu_a_efektu_maji_vlastni_hodnoty() {
    use jadro::t;

    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 12);
    let mut u = Upravy {
        vinetace: -20.,
        ..Default::default()
    };
    u.detail.textura = 10.;
    u.detail.polomer = 2.;
    u.detail.zrno = 15.;
    u.detail.velikost_zrna = 40.;
    u.detail.vinetace_stred = 70.;
    h.state_mut().zapis_upravy(u.clone());
    h.run_steps(2);
    klepni(&mut h, t!("Světlo", "Light"));
    klepni(&mut h, t!("Barva", "Color"));
    klepni(&mut h, t!("Vynulovat: Detail", "Reset Detail"));
    u.detail.textura = 0.;
    u.detail.polomer = 1.;
    assert_eq!(p(&h).upravy(0), u);

    klepni(&mut h, t!("Efekty", "Effects"));
    h.get_by_label(t!("Střed", "Midpoint"));
    h.get_by_label(t!("Velikost zrna", "Grain size"));
    klepni(&mut h, t!("Vynulovat: Efekty", "Reset Effects"));
    assert_eq!(p(&h).upravy(0), Upravy::default());
    assert!(h.query_by_label(t!("Střed", "Midpoint")).is_none());
    assert!(
        h.query_by_label(t!("Velikost zrna", "Grain size"))
            .is_none()
    );
}
