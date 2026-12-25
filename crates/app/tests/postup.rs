mod spolecne;
use eframe::egui::{Key, Modifiers, Rect, pos2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::{Jazyk, Upravy};
use spolecne::*;
use timelapse::aplikace::{Aplikace, Krok, rozmisteni_kroku};
use timelapse::soubory::Bok;

#[test]
fn lista_se_vejde_v_obou_jazycich() {
    let _c = cip();
    let jazyk = jadro::jazyk();
    for j in [Jazyk::Cestina, Jazyk::Anglictina] {
        jadro::nastav_jazyk(j);
        let mut h = egui_kittest::Harness::builder()
            .with_size(MALE)
            .with_context_setup(timelapse::vzhled::nastav)
            .build_ui(|ui| {
                for hdr in [false, true] {
                    let kroky: Vec<_> = Krok::VSE
                        .into_iter()
                        .filter(|k| hdr || *k != Krok::Hdr)
                        .collect();
                    let r = Rect::from_min_size(pos2(0., 0.), vec2(MALE.x, 48.));
                    let mut x = 84.;
                    let polohy = rozmisteni_kroku(ui, r, &kroky);
                    assert_eq!(polohy.len(), kroky.len());
                    for (k, c) in kroky.iter().zip(polohy) {
                        assert!(c.left() >= x && c.right() <= MALE.x - 180., "{k:?} {c:?}");
                        let w =
                            timelapse::prvky::sirka(ui, k.nazev(), timelapse::vzhled::tucne(13.));
                        assert!(
                            c.width()
                                >= w + if matches!(k, Krok::Export | Krok::Deflicker) {
                                    31.
                                } else {
                                    0.
                                }
                        );
                        x = c.right();
                    }
                }
            });
        h.run_steps(2);
    }
    jadro::nastav_jazyk(jazyk);
}

#[test]
fn dal_projde_vsechny_kroky_i_se_seriemi() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    for delka in [1, 3] {
        let q = jadro::Projekt::novy("test", jadro::seskup(fotky(d.path(), 18), delka).0);
        h.state_mut().otevri_projekt(q, None, Bok::default());
        assert_eq!(
            h.state().pohled.krok,
            if delka == 1 { Krok::Orez } else { Krok::Hdr }
        );
        h.state_mut().nastav_krok(Krok::Import);
        cekej(&mut h);
        for k in Krok::VSE
            .into_iter()
            .skip(1)
            .filter(|k| delka > 1 || *k != Krok::Hdr)
        {
            let label = format!("Dál: {}", k.nazev());
            assert!(h.get_by_label(&label).rect().bottom() <= MALE.y);
            klepni(&mut h, &label);
            assert_eq!(h.state().pohled.krok, k);
            assert_eq!(
                h.query_by_label("Panel: Asistent").is_some(),
                k == Krok::Upravy
            );
        }
        assert!(h.query_by_label_contains("Dál: ").is_none());
        if delka > 1 {
            klavesa(&mut h, Modifiers::COMMAND, Key::Num1);
            klavesa(&mut h, Modifiers::COMMAND, Key::Num9);
            assert_eq!(h.state().pohled.krok, Krok::Export);
        }
    }
}

#[test]
fn pocet_zachytnych_upravy_a_navrat_zpet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 21);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.run_steps(3);
    assert_eq!(p(&h).klice.len(), 1);
    klepni(&mut h, "Odebrat ze záchytných");
    h.state_mut().prepni_klic();
    assert_eq!(p(&h).klice.len(), 1);
    assert!(!h.state().otevreny.as_ref().unwrap().historie.lze_zpet());
    klepni(&mut h, "Počet záchytných fotek: 5");
    assert_eq!(h.state().vzorove_pro_ai(), [0, 5, 10, 15, 20]);
    klepni(&mut h, "Počet záchytných fotek: 2");
    assert_eq!(h.state().vzorove_pro_ai(), [0, 20]);
    h.state_mut().jdi(17);
    klepni(&mut h, "Dál: Úpravy");
    assert_eq!(h.state().pohled.snimek, 20);
    klavesa(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(h.state().pohled.snimek, 0);
    klavesa(&mut h, Modifiers::NONE, Key::ArrowRight);
    klavesa(&mut h, Modifiers::NONE, Key::Space);
    assert!(h.state().pohled.hraje.is_none());
    h.state_mut().zapis_upravy(Upravy {
        expozice: 1.,
        ..Default::default()
    });
    assert_eq!(p(&h).klice[&20].expozice, 1.);
    assert_eq!(p(&h).klice.len(), 2);
    for _ in 0..3 {
        h.state_mut().zpet(false);
        assert!(p(&h).klice.contains_key(&h.state().pohled.snimek));
    }
    assert_eq!(h.state().pohled.snimek, 0);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.run_steps(3);
    klepni(&mut h, "Počet záchytných fotek: 10");
    h.state_mut().jdi(1);
    h.state_mut().prepni_klic();
    assert_eq!(p(&h).klice.len(), 10);
}

#[test]
fn orez_prvni_nevynechane_plati_pro_cele_video() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 10);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().nastav_vynechani(0..2, true);
    h.state_mut().jdi(8);
    h.run_steps(3);
    klavesa(&mut h, Modifiers::NONE, Key::C);
    assert_eq!(h.state().pohled.krok, Krok::Orez);
    assert_eq!(h.state().pohled.snimek, 2);
    assert!(h.state().osa.plocha.is_none());
    klepni(&mut h, "Poměr 1 : 1: 1 : 1");
    let g = p(&h).geometrie.clone();
    assert_ne!(g.orez, [0., 0., 1., 1.]);
    klepni(&mut h, "Dál: Záchytné");
    assert_eq!(h.state().pohled.snimek, 8);
    assert!(h.state().pohled.orez.is_none());
    for i in 2..10 {
        h.state_mut().jdi(i);
        let v = h.state().rozmery(false).unwrap();
        assert!((v.x / v.y - 1.).abs() < 0.01);
    }
    assert_eq!(p(&h).geometrie, g);
}

#[test]
fn otevreni_stareho_projektu_zachova_blikani_a_cistou_historii() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    let mut q = projekt(d.path(), 6);
    q.korekce = vec![jadro::Korekce::default(); 6];
    let bok = Bok {
        otisk: Some(Aplikace::otisk(&q)),
        snimek: 4,
        ..Default::default()
    };
    h.state_mut()
        .otevri_projekt(q, Some(d.path().join("test.timelapse")), bok);
    let a = h.state();
    assert_eq!(a.pohled.krok, Krok::Upravy);
    assert_eq!(a.pohled.snimek, 0);
    assert_eq!(a.deflicker_plati(), Some(true));
    let o = a.otevreny.as_ref().unwrap();
    assert_eq!(o.revize, o.ulozena_revize);
    assert!(!o.historie.lze_zpet());
}
