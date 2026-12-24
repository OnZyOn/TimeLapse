mod spolecne;

use spolecne::projekt;
use timelapse::osa::lze_nastavit_vynechani;

#[test]
fn vynechani_musi_ponechat_snimek() {
    let slozka = tempfile::tempdir().unwrap();
    let mut p = projekt(slozka.path(), 5);
    assert!(lze_nastavit_vynechani(&p, &(0..2), true));
    assert!(lze_nastavit_vynechani(&p, &(3..5), true));
    assert!(!lze_nastavit_vynechani(&p, &(0..5), true));
    assert!(!lze_nastavit_vynechani(&p, &(0..5), false));
    p.snimky[0].vynechan = true;
    p.snimky[4].vynechan = true;
    assert!(!lze_nastavit_vynechani(&p, &(1..4), true));
    assert!(lze_nastavit_vynechani(&p, &(1..3), true));
    assert!(lze_nastavit_vynechani(&p, &(0..2), false));
    assert!(lze_nastavit_vynechani(&p, &(0..5), false));
    assert!(!lze_nastavit_vynechani(&p, &(4..6), false));
    p.snimky[1].vynechan = true;
    p.snimky[2].vynechan = true;
    assert!(!lze_nastavit_vynechani(&p, &(3..4), true));
    assert!(lze_nastavit_vynechani(&p, &(0..5), false));
}

#[test]
fn hromadne_vynechani_a_obnova_maji_po_jednom_kroku_zpet() {
    let _cip = spolecne::cip();
    let slozka = tempfile::tempdir().unwrap();
    let mut h = spolecne::s_projektem(slozka.path(), spolecne::MALE, 1., 5);
    let vynechane = |h: &spolecne::H| {
        spolecne::p(h)
            .snimky
            .iter()
            .map(|s| s.vynechan)
            .collect::<Vec<_>>()
    };
    h.state_mut().nastav_vynechani(0..3, true);
    assert_eq!(vynechane(&h), [true, true, true, false, false]);
    h.run_steps(1);
    h.state_mut().nastav_vynechani(0..5, false);
    assert_eq!(vynechane(&h), [false; 5]);
    h.state_mut().zpet(false);
    assert_eq!(vynechane(&h), [true, true, true, false, false]);
    h.state_mut().zpet(false);
    assert_eq!(vynechane(&h), [false; 5]);
}

#[test]
fn klepnuti_a_shift_vyberou_rozsah_v_tabulce() {
    use eframe::egui::{Event, Key, Modifiers, PointerButton};
    use egui_kittest::kittest::Queryable;
    let _cip = spolecne::cip();
    let slozka = tempfile::tempdir().unwrap();
    let mut h = spolecne::s_projektem(slozka.path(), spolecne::VELKE, 1., 12);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(3);
    let klepni = |h: &mut spolecne::H, radek: &str, modifiers: Modifiers| {
        let bod = h.get_by_label_contains(radek).rect().center();
        h.event(Event::ModifiersChanged(modifiers));
        h.event(Event::PointerMoved(bod));
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos: bod,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
            h.run_steps(1);
        }
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(2);
    };
    klepni(&mut h, "Snímek 2,", Modifiers::NONE);
    assert_eq!(h.state().pohled.snimek, 1);
    assert_eq!(h.state().osa.vyber(), None);
    klepni(&mut h, "Snímek 4,", Modifiers::SHIFT);
    assert_eq!(h.state().osa.vyber(), Some(&(1..4)));
    // Další klepnutí se Shiftem drží stejný začátek výběru.
    klepni(&mut h, "Snímek 3,", Modifiers::SHIFT);
    assert_eq!(h.state().osa.vyber(), Some(&(1..3)));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().osa.vyber(), None);
}
