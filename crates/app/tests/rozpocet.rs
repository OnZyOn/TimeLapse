mod spolecne;

use egui_kittest::kittest::{NodeT, Queryable};
use spolecne::*;
use timelapse::aplikace::Krok;

#[test]
fn jedna_zachytna_ukazuje_jen_vysvetleni() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().nastav_krok(Krok::Rozpocet);
    h.run_steps(3);
    h.get_by_label("Máte jednu záchytnou fotku, její úpravy platí pro celé video.");
    assert!(h.query_by_label("Rozpočítání: AI").is_none());
}

#[test]
fn skript_smaze_rozlozeni_jednim_krokem() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().uprav(|p| {
        p.klice.insert(
            4,
            jadro::Upravy {
                expozice: 2.,
                ..Default::default()
            },
        );
        p.nastav_rozlozeni(0, [0.1, 0.3, 0.6]);
    });
    h.state_mut().nastav_krok(Krok::Rozpocet);
    h.run_steps(3);
    let pred = p(&h).rozlozeni.clone();
    assert_eq!(pred.len(), 1);
    klepni(&mut h, "Rozpočítání: Skript");
    assert!(p(&h).rozlozeni.is_empty());
    h.state_mut().zpet(false);
    assert_eq!(p(&h).rozlozeni, pred);
}

#[test]
fn shodne_upravy_vypnou_ai_rozpocet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().uprav(|p| {
        let upravy = p.klice[&0].clone();
        p.klice.insert(4, upravy);
    });
    h.state_mut().nastav_krok(Krok::Rozpocet);
    h.run_steps(3);
    klepni(&mut h, "Rozpočítání: AI");
    h.get_by_label("Všechny záchytné fotky mají stejné úpravy, není co rozpočítávat.");
    assert!(
        h.get_by_label("Rozpočítat pomocí AI")
            .accesskit_node()
            .is_disabled()
    );
}
