mod spolecne;

use eframe::egui::{Key, Modifiers, pos2};
use spolecne::*;
use timelapse::aplikace::Krok;

#[test]
fn poloha_cary_zustava_v_mezich() {
    let mut p = timelapse::panely::porovnani::Porovnani::default();
    assert_eq!(p.poloha(), 0.5);
    p.posun_carou(-0.2);
    assert_eq!(p.poloha(), 0.);
    p.posun_carou(1.2);
    assert_eq!(p.poloha(), 1.);
    p.posun_carou(f32::NAN);
    assert_eq!(p.poloha(), 1.);
}

#[test]
fn otevreni_zavreni_a_zmena_kroku() {
    let _cip = cip();
    let d = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    assert!(h.state().pohled.porovnani.is_none());

    h.state_mut().otevri_porovnani();
    assert_eq!(h.state().pohled.porovnani.as_ref().unwrap().poloha(), 0.5);
    h.state_mut().zavri_porovnani();
    assert!(h.state().pohled.porovnani.is_none());

    h.state_mut().otevri_porovnani();
    h.run_steps(2);
    klavesa(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().pohled.porovnani.is_none());

    h.state_mut().otevri_porovnani();
    h.state_mut().nastav_krok(Krok::Deflicker);
    assert!(h.state().pohled.porovnani.is_none());
}

#[test]
fn cara_se_da_tahnout_k_obema_okrajum() {
    let _cip = cip();
    let d = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().otevri_porovnani();
    h.run_steps(3);

    let r = h.state().nahled.obraz.unwrap();
    let y = r.center().y;
    tahni(&mut h, r.center(), pos2(r.left() - 20., y));
    assert_eq!(h.state().pohled.porovnani.as_ref().unwrap().poloha(), 0.);
    tahni(&mut h, pos2(r.left(), y), pos2(r.right() + 20., y));
    assert_eq!(h.state().pohled.porovnani.as_ref().unwrap().poloha(), 1.);
}

#[test]
fn dal_otevre_nastaveni_exportu_bez_spusteni() {
    let _cip = cip();
    let d = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().otevri_porovnani();
    h.run_steps(2);
    klepni(&mut h, jadro::t!("Dál: export", "Next: export"));
    assert!(h.state().pohled.porovnani.is_none());
    assert_eq!(h.state().pohled.krok, Krok::Export);
    assert!(h.state().uloha(stroj::Uloha::Export).is_none());
    assert!(h.state().dialog.is_none());
}

#[test]
fn po_zavreni_se_neprepise_zachytna_mezihodnotou() {
    let _cip = cip();
    let d = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 9);
    h.state_mut().uprav(|p| {
        let u = |expozice| jadro::Upravy {
            expozice,
            ..Default::default()
        };
        p.klice = [(0, u(0.)), (8, u(1.))].into();
    });
    h.state_mut().nastav_krok(Krok::Upravy);
    h.state_mut().otevri_porovnani();
    h.state_mut().jdi(3);
    assert_eq!(h.state().pohled.snimek, 3);
    h.state_mut().zavri_porovnani();
    assert_eq!(h.state().pohled.snimek, 0);
    let mut u = p(&h).upravy(h.state().pohled.snimek);
    u.stiny = 20.;
    h.state_mut().zapis_upravy(u);
    assert_eq!(p(&h).klice[&0].expozice, 0.);
    assert_eq!(p(&h).klice[&8].expozice, 1.);
    assert_eq!(p(&h).klice.len(), 2);
}
