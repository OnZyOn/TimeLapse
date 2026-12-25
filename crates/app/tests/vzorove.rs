mod spolecne;

use eframe::egui::{Event, Key, Modifiers, PointerButton, pos2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::Upravy;
use spolecne::*;
use timelapse::aplikace::Krok;

fn pas(h: &mut H, i: usize, modifiers: Modifiers) {
    let bod = if h.state().pohled.krok == Krok::Upravy {
        let j = p(h).klice.range(..=i).count();
        h.get_by_label(&format!("{j}. DSC_{:04}.jpg", 1201 + i))
            .rect()
            .center()
    } else {
        let r = h.state().osa.plocha.unwrap();
        pos2(
            r.left() + r.width() * (i as f32 + 0.5) / h.state().n() as f32,
            r.bottom() - 12.,
        )
    };
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerMoved(bod));
    h.run_steps(1);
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
}

#[test]
fn pas_vybere_jednotlive_fotky_i_rozsah_a_preda_je_ai() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1800., 945.), 1., 10);
    h.state_mut().uprav(|p| p.rozmisti_zachytne(10));
    h.run_steps(3);
    klavesa(&mut h, Modifiers::COMMAND, Key::A);
    assert!(h.state().oznacene().is_empty());
    pas(&mut h, 7, Modifiers::COMMAND);
    assert_eq!(h.state().oznacene(), [7]);
    pas(&mut h, 2, Modifiers::COMMAND);
    assert_eq!(h.state().vzorove_pro_ai(), [2, 7]);
    pas(&mut h, 7, Modifiers::COMMAND);
    assert_eq!(h.state().oznacene(), [2]);
    pas(&mut h, 5, Modifiers::SHIFT);
    assert_eq!(h.state().oznacene(), [5, 6, 7]);
    pas(&mut h, 1, Modifiers::NONE);
    assert_eq!(h.state().pohled.snimek, 1);
    assert_eq!(h.state().vzorove_pro_ai().len(), p(&h).klice.len());
}

fn pas_nabidka(h: &mut H, i: usize) {
    let r = h.state().osa.plocha.unwrap();
    let pos = pos2(
        r.left() + r.width() * (i as f32 + 0.5) / h.state().n() as f32,
        r.bottom() - 12.,
    );
    h.event(Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// Rychlý klik: modifikátor se uvolní dřív než tlačítko myši.
#[test]
fn vyber_prezije_modifikator_pusteny_pred_tlacitkem() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.run_steps(3);
    let mut klik = |i: usize, m: Modifiers| {
        let r = h.state().osa.plocha.unwrap();
        let pos = pos2(
            r.left() + r.width() * (i as f32 + 0.5) / 10.,
            r.bottom() - 12.,
        );
        let tl = |pressed, modifiers| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        h.event(Event::PointerMoved(pos));
        h.run_steps(1);
        h.event(Event::ModifiersChanged(m));
        h.event(tl(true, m));
        h.run_steps(1);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(2);
        h.event(tl(false, Modifiers::NONE));
        h.run_steps(2);
        h.state().oznacene()
    };
    assert_eq!(klik(2, Modifiers::COMMAND), [2]);
    assert_eq!(klik(7, Modifiers::COMMAND), [2, 7]);
    assert_eq!(klik(5, Modifiers::SHIFT), [5, 6, 7]);
    assert!(klik(1, Modifiers::NONE).is_empty());
}

#[test]
fn oznaceni_zachova_vzhled_a_tah_upravi_jen_vybrane_klice() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    let u = Upravy {
        kontrast: 18.,
        ..Default::default()
    };
    h.state_mut().pouzij_vzhled(u.clone());
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.run_steps(3);
    pas(&mut h, 3, Modifiers::COMMAND);
    pas(&mut h, 8, Modifiers::COMMAND);
    // Hromadné označení je v nabídce pásu fotek.
    pas_nabidka(&mut h, 3);
    klepni(&mut h, "Označit jako záchytné");
    assert_eq!(p(&h).klice.len(), 3);
    for i in 0..10 {
        let upravy = p(&h).upravy(i);
        assert!((upravy.kontrast - u.kontrast).abs() < 0.001);
        assert_eq!(upravy.expozice, u.expozice);
    }
    h.state_mut().nastav_krok(Krok::Upravy);
    h.run_steps(3);
    pas(&mut h, 3, Modifiers::COMMAND);
    pas(&mut h, 8, Modifiers::SHIFT);
    assert_eq!(h.state().oznacene(), [3, 8]);
    let r = h.get_by_label("Expozice").rect();
    tahni(&mut h, r.center(), r.center() + vec2(35., 0.));
    assert!(p(&h).klice[&3].expozice > 0.);
    assert_eq!(p(&h).klice[&3], p(&h).klice[&8]);
    assert_eq!(p(&h).klice[&0], u);
    klavesa(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(p(&h).klice.len(), 3);
    assert!(p(&h).klice.values().all(|v| *v == u));
    klavesa(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().vzorove_pro_ai(), [0, 3, 8]);
    pas(&mut h, 3, Modifiers::NONE);
    assert_eq!(h.state().vzorove_pro_ai().len(), p(&h).klice.len());
}

#[test]
fn vlozeni_na_jednu_oznacenou_zachova_pocet_klicu() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    h.state_mut().uprav(|p| {
        p.pridej_zachytnou(4);
    });
    h.run_steps(3);
    pas(&mut h, 4, Modifiers::COMMAND);
    let u = Upravy {
        expozice: 1.,
        ..Default::default()
    };
    h.state_mut()
        .vloz_upravy(Some(&serde_json::to_string(&u).unwrap()));
    assert_eq!(p(&h).klice[&4], u);
    assert_eq!(p(&h).klice[&0], Upravy::default());
    h.run_steps(2);
    assert_eq!(p(&h).klice.len(), 2);
    klepni(&mut h, "Panel: Asistent");
    assert!(h.state().pohled.asistent);
    assert_eq!(h.state().pohled.krok, Krok::Upravy);
}

#[test]
fn odstraneni_blikani_zapne_volbu_a_lze_ho_vratit_i_s_korekcemi() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().uprav(|p| {
        p.deflicker.zapnuto = false;
        p.klice.insert(0, Upravy::default());
    });
    h.run_steps(3);
    h.get_by_label("Dál: Rozpočítání");
    assert!(h.query_by_label("Na všechny záchytné").is_none());
    assert!(h.query_by_label("Upravit pomocí AI").is_none());
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.run_steps(3);
    klepni(&mut h, "Odstranit blikání");
    for _ in 0..40 {
        if h.state().deflicker_plati() == Some(true) {
            break;
        }
        cekej(&mut h);
    }
    assert_eq!(h.state().pohled.krok, Krok::Deflicker);
    assert_eq!(h.state().deflicker_plati(), Some(true));
    assert!(p(&h).deflicker.zapnuto);
    h.state_mut().zpet(false);
    assert!(!p(&h).deflicker.zapnuto);
    assert!(p(&h).korekce.is_empty());
    assert_eq!(p(&h).klice.len(), 1);
}

#[test]
fn vlozeni_vzhled_i_reset_nahradi_cely_vyber() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    h.state_mut().uprav(|p| {
        p.pridej_zachytnou(3);
        p.pridej_zachytnou(8);
    });
    h.run_steps(3);
    pas(&mut h, 3, Modifiers::COMMAND);
    pas(&mut h, 8, Modifiers::COMMAND);
    let u = Upravy {
        masky: vec![jadro::Maska {
            id: 37,
            tvar: jadro::Tvar::Prechod {
                stred: [0.5; 2],
                uhel: 0.,
                sirka: 0.1,
            },
            mekkost: 50.,
            sila: 100.,
            obratit: false,
            jas: None,
            upravy: jadro::Mistni::default(),
        }],
        ..Default::default()
    };
    for krok in 0..3 {
        h.state_mut().uprav(|p| {
            p.klice.insert(
                3,
                Upravy {
                    kontrast: 42.,
                    ..Default::default()
                },
            );
            p.klice.insert(
                8,
                if krok == 2 {
                    Upravy::default()
                } else {
                    u.clone()
                },
            );
        });
        h.run_steps(2);
        match krok {
            0 => h
                .state_mut()
                .vloz_upravy(Some(&serde_json::to_string(&u).unwrap())),
            1 => h.state_mut().pouzij_vzhled(u.clone()),
            _ => klepni(&mut h, "Vynulovat"),
        }
        let cil = if krok == 2 {
            Upravy::default()
        } else {
            u.clone()
        };
        assert_eq!(p(&h).klice[&3], cil);
        assert_eq!(p(&h).klice[&8], cil);
    }
}

/// Ťuknutí na trackpad pošle stisk i puštění v jediném snímku.
#[test]
fn kratke_tuknuti_nastavi_posuvnik() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    let pos = h.get_by_label("Expozice").rect().center() + vec2(35., 0.);
    h.event(Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run_steps(3);
    assert!(p(&h).upravy(h.state().pohled.snimek).expozice > 0.);
}
