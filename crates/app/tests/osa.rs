mod spolecne;

use eframe::egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;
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
    let _cip = spolecne::cip();
    let slozka = tempfile::tempdir().unwrap();
    let mut h = spolecne::s_projektem(slozka.path(), spolecne::VELKE, 1., 12);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Zachytne);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(3);
    let klepni =
        |h: &mut spolecne::H, radek: &str, m| klepni_na_radek(h, radek, PointerButton::Primary, m);
    klepni(&mut h, "Snímek 2,", Modifiers::NONE);
    assert_eq!(h.state().pohled.snimek, 1);
    assert!(h.state().oznacene().is_empty());
    klepni(&mut h, "Snímek 4,", Modifiers::SHIFT);
    assert_eq!(h.state().oznacene(), [1, 2, 3]);
    // Další klepnutí se Shiftem drží stejný začátek výběru.
    klepni(&mut h, "Snímek 3,", Modifiers::SHIFT);
    assert_eq!(h.state().oznacene(), [1, 2]);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.state().oznacene().is_empty());

    klepni(&mut h, "Snímek 4,", Modifiers::COMMAND);
    klepni(&mut h, "Snímek 1,", Modifiers::COMMAND);
    assert_eq!(h.state().oznacene(), [0, 3]);
    spolecne::klavesa(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(h.state().oznacene(), (0..12).collect::<Vec<_>>());
}

#[test]
fn nabidka_vynecha_a_vrati_jen_nesouvisly_vyber() {
    let _cip = spolecne::cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = spolecne::s_projektem(d.path(), spolecne::VELKE, 1., 5);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Zachytne);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(3);
    for s in ["Snímek 2,", "Snímek 4,"] {
        klepni_na_radek(&mut h, s, PointerButton::Primary, Modifiers::COMMAND);
    }
    for (akce, stav) in [("Vynechat vybrané", true), ("Vrátit vybrané", false)] {
        klepni_na_radek(
            &mut h,
            "Snímek 2,",
            PointerButton::Secondary,
            Modifiers::NONE,
        );
        spolecne::klepni(&mut h, akce);
        let vynechane: Vec<_> = spolecne::p(&h).snimky.iter().map(|s| s.vynechan).collect();
        assert_eq!(vynechane, [false, stav, false, stav, false]);
    }
    h.state_mut().zpet(false);
    assert!(spolecne::p(&h).snimky[1].vynechan && spolecne::p(&h).snimky[3].vynechan);
}

fn klepni_na_radek(h: &mut spolecne::H, radek: &str, button: PointerButton, modifiers: Modifiers) {
    let pos = h.get_by_label_contains(radek).rect().center();
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        });
        h.run_steps(1);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}
