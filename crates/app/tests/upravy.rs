mod spolecne;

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
    assert_eq!(u.hsl, aktualni.hsl);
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
