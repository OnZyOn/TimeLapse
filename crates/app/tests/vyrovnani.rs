mod spolecne;

use egui_kittest::kittest::Queryable;
use jadro::{MereniPohybu, Poza, ProfilZaberu, RezimStabilizace, Stabilizace};
use spolecne::*;
use timelapse::aplikace::{Aplikace, Krok};

#[test]
fn stare_nastaveni_ma_odvozeny_profil_a_zmena_nezrusi_blikani() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().uprav(|p| {
        p.stabilizace = Some(Stabilizace {
            rezim: RezimStabilizace::Plynule,
            dokresleni: false,
            zkresleni_auto: false,
            sila: 72.,
            mereni: Some(MereniPohybu {
                pozy: vec![Poza::default(); p.snimky.len()],
                ..Default::default()
            }),
            ..Default::default()
        });
        p.korekce = vec![Default::default(); p.snimky.len()];
    });
    let otisk = Aplikace::otisk(p(&h));
    h.state_mut().otevreny.as_mut().unwrap().bok.otisk = Some(otisk);
    h.state_mut().nastav_krok(Krok::Vyrovnani);
    h.run_steps(3);
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().profil_zaberu(),
        ProfilZaberu::Kolejnice
    );
    let pred = p(&h).stabilizace.clone();
    klepni(&mut h, "Kolejnice");
    assert_eq!(p(&h).stabilizace, pred);
    for (popis, profil, rezim) in [
        (
            "Stativ",
            ProfilZaberu::Stativ,
            Some(RezimStabilizace::Zamknout),
        ),
        (
            "Kolejnice",
            ProfilZaberu::Kolejnice,
            Some(RezimStabilizace::Plynule),
        ),
        (
            "Stativ ve větru",
            ProfilZaberu::StativVitr,
            Some(RezimStabilizace::Zamknout),
        ),
        ("Dron", ProfilZaberu::Dron, None),
    ] {
        klepni(&mut h, popis);
        let s = p(&h).stabilizace.as_ref().unwrap();
        assert_eq!(s.profil, Some(profil));
        assert!(rezim.is_none_or(|r| r == s.rezim));
        assert_eq!(s.dokresleni, profil == ProfilZaberu::Dron);
        assert_eq!(s.zkresleni_auto, profil == ProfilZaberu::Dron);
        assert_eq!(s.sila, 72.);
        assert_eq!(h.state().deflicker_plati(), Some(true));
        // Vítr měří pohyb jinak, výsledek ostatních profilů se s ním nesdílí.
        let vitr = profil == ProfilZaberu::StativVitr;
        assert_eq!(s.mereni.is_none(), vitr);
        if vitr {
            h.state_mut()
                .uprav(|p| p.stabilizace.as_mut().unwrap().mereni = pred.clone().unwrap().mereni);
            h.state_mut()
                .uprav(|p| p.stabilizace.as_mut().unwrap().profil = Some(ProfilZaberu::Stativ));
            h.run_steps(2);
        }
    }
    h.get_by_label("Dokreslit okraje pomocí AI");
    klepni(&mut h, "Nevyrovnávat");
    assert!(!p(&h).stabilizace.as_ref().unwrap().zapnuto);
    assert!(h.query_by_label("Dokreslit okraje pomocí AI").is_none());
    assert_eq!(h.state().deflicker_plati(), Some(true));
    klepni(&mut h, "Vynulovat: Stabilizace");
    h.get_by_label("Poznat pohyb automaticky");
    klepni(&mut h, "Stativ");
    assert!(h.query_by_label("Poznat pohyb automaticky").is_none());
}

#[test]
fn otisk_ignoruje_i_zmereny_pohyb() {
    let mut p = jadro::Projekt::novy("test", vec![]);
    let pred = Aplikace::otisk(&p);
    p.stabilizace = Some(Stabilizace {
        mereni: Some(MereniPohybu::default()),
        ..Default::default()
    });
    assert_eq!(Aplikace::otisk(&p), pred);
}

#[test]
fn stary_otisk_se_pri_otevreni_prevede() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use timelapse::soubory::Bok;

    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let mut p = projekt(d.path(), 3);
    p.dopln_zachytnou();
    p.korekce = vec![Default::default(); 3];
    p.stabilizace = Some(Stabilizace {
        mereni: Some(MereniPohybu {
            pozy: vec![Poza::default(); 3],
            ..Default::default()
        }),
        ..Default::default()
    });
    let mut d = p.deflicker.clone();
    d.zapnuto = true;
    let mut h131 = DefaultHasher::new();
    serde_json::to_string(&(&p.klice, &p.geometrie, &d, p.snimky.len()))
        .unwrap()
        .hash(&mut h131);
    serde_json::to_string(p.stabilizace.as_ref().unwrap())
        .unwrap()
        .hash(&mut h131);
    for s in &p.snimky {
        s.reference.hash(&mut h131);
        s.jen_reference.hash(&mut h131);
        s.fotky.len().hash(&mut h131);
        for f in &s.fotky {
            f.cesta.hash(&mut h131);
        }
    }
    let stary = h131.finish();
    let novy = Aplikace::otisk(&p);
    assert_ne!(stary, novy);
    h.state_mut().otevri_projekt(
        p,
        None,
        Bok {
            otisk: Some(stary),
            ..Default::default()
        },
    );
    assert_eq!(h.state().otevreny.as_ref().unwrap().bok.otisk, Some(novy));
    assert_eq!(h.state().deflicker_plati(), Some(true));
}
