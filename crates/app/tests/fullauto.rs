use timelapse::{
    aplikace::Krok,
    panely::auto::{Faze::*, FullAuto, pocet_zachytnych},
};

#[test]
fn pocet_podle_jasu() {
    assert_eq!(pocet_zachytnych(&[]), 0);
    assert_eq!(pocet_zachytnych(&[0.]), 1);
    assert_eq!(pocet_zachytnych(&[2.; 60]), 1);
    assert_eq!(pocet_zachytnych(&[2.; 61]), 2);
    assert_eq!(pocet_zachytnych(&[0., 0.35, 0.7]), 2);
    assert_eq!(pocet_zachytnych(&[0., 0.4, 0.8]), 3);
    assert_eq!(pocet_zachytnych(&[0., 30.]), 2);
    assert_eq!(
        pocet_zachytnych(&(0..100).map(|i| i as f32).collect::<Vec<_>>()),
        10
    );
    assert_eq!(
        pocet_zachytnych(&[0., 0., 0., 1., 1., 1., 1., 1., 0., 0., 0.]),
        4
    );
}

#[test]
fn postup_konci_porovnanim_bez_exportu() {
    let mut a = FullAuto::novy();
    for f in [
        Nacteni, Orez, Zachytne, Upravy, Rozpocet, Blikani, Pohyb, Porovnani,
    ] {
        assert_eq!(a.faze(), Some(f));
        assert_ne!(f.krok(), Some(Krok::Export));
        assert!(a.bezi());
        a.dokonci(3);
    }
    assert_eq!(a.faze(), None);
    assert!(!a.bezi());
}

#[test]
fn jedna_zachytna_nepotrebuje_rozpocet() {
    let mut a = FullAuto::novy();
    for _ in 0..4 {
        a.dokonci(1);
    }
    assert_eq!(a.faze(), Some(Blikani));
    assert!(a.preskoceno(Rozpocet));
}

#[test]
fn chyba_opakovani_a_preskoceni() {
    let mut a = FullAuto::novy();
    for _ in 0..3 {
        a.dokonci(2);
    }
    a.selhani("AI".into());
    a.dokonci(2);
    assert!(!a.bezi());
    a.pokracuj();
    assert!(a.bezi());
    assert_eq!(a.faze(), Some(Upravy));
    a.selhani("AI".into());
    a.bez_kroku(2);
    assert!(a.preskoceno(Upravy));
    assert_eq!(a.faze(), Some(Rozpocet));
}

#[test]
fn rucni_zmena_zastavi_a_zavreni_zrusi() {
    let mut a = FullAuto::novy();
    a.dokonci(2);
    a.zastav(true);
    a.dokonci(2);
    assert!(!a.bezi());
    assert_eq!(a.faze(), Some(Orez));
    a.pokracuj();
    assert!(a.bezi());
    assert_eq!(a.faze(), Some(Orez));
    a.zavri();
    a.pokracuj();
    assert!(!a.bezi());
    assert_eq!(a.faze(), None);
}

#[test]
fn ceka_na_celou_krivku() {
    use timelapse::panely::auto::zmereno;
    let mut k = stroj::Krivky::default();
    assert!(!zmereno(&k, 2));
    k.puvodni = vec![0., f32::NAN];
    k.cil = vec![0., 1.];
    assert!(!zmereno(&k, 2));
    k.puvodni[1] = 1.;
    assert!(zmereno(&k, 2));
    k.cil[0] = f32::NAN;
    assert!(!zmereno(&k, 2));
}

#[test]
fn profil_podle_pohybu_a_fotoaparatu() {
    use jadro::{Fotka, Metadata, ProfilZaberu, Projekt, RezimStabilizace, Stabilizace, seskup};
    use timelapse::panely::auto::profil;
    let f = Fotka {
        cesta: "1.jpg".into(),
        meta: Metadata::default(),
    };
    let mut p = Projekt::novy("test", seskup(vec![f], 1).0);
    let mut s = Stabilizace::default();
    profil(&p, &mut s, true, true);
    assert!(!s.zapnuto);
    s.rezim = RezimStabilizace::Plynule;
    profil(&p, &mut s, false, true);
    assert_eq!(s.profil, Some(ProfilZaberu::Kolejnice));
    s.rezim = RezimStabilizace::Zamknout;
    profil(&p, &mut s, false, true);
    assert_eq!(s.profil, Some(ProfilZaberu::StativVitr));
    p.snimky[0].fotky[0].meta.fotoaparat = "DJI Mavic".into();
    profil(&p, &mut s, true, true);
    assert!(s.zapnuto);
    assert_eq!(s.profil, Some(ProfilZaberu::Dron));
}

#[test]
fn shodne_upravy_preskoci_rozpocet() {
    let mut a = FullAuto::novy();
    for _ in 0..4 {
        a.dokonci(2);
    }
    let mut p = jadro::Projekt::novy("test", vec![]);
    p.klice = [(0, jadro::Upravy::default()), (1, jadro::Upravy::default())].into();
    p.klice.get_mut(&1).unwrap().expozice = 1.;
    assert!(!a.preskoc_stejne_upravy(&p));
    assert_eq!(a.faze(), Some(Rozpocet));
    p.klice.get_mut(&1).unwrap().expozice = 0.;
    assert!(a.preskoc_stejne_upravy(&p));
    assert!(a.preskoceno(Rozpocet));
    assert_eq!(a.faze(), Some(Blikani));
}

#[test]
fn rozpocet_po_jednom_opakovani_pokracuje_skriptem() {
    let mut a = FullAuto::novy();
    for _ in 0..4 {
        a.dokonci(2);
    }
    assert!(a.opakuj_rozpocet());
    assert!(a.bezi());
    assert_eq!(a.faze(), Some(Rozpocet));
    assert!(!a.skript_rozpoctu());
    assert!(!a.opakuj_rozpocet());
    assert!(a.skript_rozpoctu());
    a.dokonci(2);
    assert_eq!(a.faze(), Some(Blikani));
    assert!(a.bezi());
    assert!(!a.preskoceno(Rozpocet));
}
