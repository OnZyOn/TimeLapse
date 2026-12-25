//! Zarovnání ikon a textu změřené ze skutečně vykreslených bodů.
use eframe::egui::{self, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use timelapse::{ikony::*, prvky::*, vzhled};

fn uloz(o: &image::RgbaImage, nazev: &str) {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/obrazovky");
    std::fs::create_dir_all(&d).unwrap();
    o.save(d.join(nazev)).unwrap();
}

/// Obdélník bodů, které se liší od pozadí v levém horním rohu výřezu. V bodech rozhraní.
fn inkoust(o: &image::RgbaImage, r: Rect, k: f32) -> Rect {
    let (x0, y0) = ((r.left() * k) as u32, (r.top() * k) as u32);
    let (x1, y1) = ((r.right() * k) as u32, (r.bottom() * k) as u32);
    let z = o.get_pixel(x0, y0).0;
    let mut v = Rect::NOTHING;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = o.get_pixel(x, y).0;
            if (0..3).any(|c| p[c].abs_diff(z[c]) > 60) {
                v.extend_with(egui::pos2(x as f32 / k, y as f32 / k));
                v.extend_with(egui::pos2((x + 1) as f32 / k, (y + 1) as f32 / k));
            }
        }
    }
    v
}

#[test]
fn ikony_maji_stred_a_vejdou_se_do_ctverce() {
    const K: f32 = 4.;
    let mut h = Harness::builder()
        .with_size(vec2(560., 380.))
        .with_pixels_per_point(K)
        .with_context_setup(vzhled::nastav)
        .wgpu()
        .build_ui(|ui| {
            ui.spacing_mut().item_spacing = vec2(12., 12.);
            for r in VSECHNY.chunks(10) {
                ui.horizontal(|ui| {
                    for &i in r {
                        IkonaTl::nova(i, &format!("{i:?}")).velikost(40.).ukaz(ui);
                    }
                });
            }
        });
    h.run_steps(3);
    let o = h.render().unwrap();
    uloz(&o, "ikony.png");
    for i in VSECHNY {
        let r = h.get_by_label(&format!("{i:?}")).rect();
        let v = inkoust(&o, r.shrink(1.), K);
        let d = v.center() - r.center();
        println!(
            "{i:?} {:.2} {:.2}  {:.1}x{:.1}",
            d.x,
            d.y,
            v.width(),
            v.height()
        );
        assert!(
            v.width() <= 18. && v.height() <= 18.,
            "{i:?} je velká: {v:?}"
        );
        // Trojúhelníky přehrávání mají těžiště úmyslně posunuté doprava.
        let mez = if matches!(i, Ikona::Hrat) { 1.5 } else { 0.76 };
        assert!(
            d.x.abs() <= mez && d.y.abs() <= 0.76,
            "{i:?} mimo střed o {d:?}"
        );
    }
}

#[test]
fn text_a_ikona_v_tlacitku_maji_spolecny_stred() {
    for k in [1., 2., 3.] {
        let mut h = Harness::builder()
            .with_size(vec2(360., 420.))
            .with_pixels_per_point(k)
            .with_context_setup(vzhled::nastav)
            .wgpu()
            .build_ui(|ui| {
                for v in [28., 32., 36., 40.] {
                    Tl::nove("HHH")
                        .ikona(Ikona::Plus)
                        .vyska(v)
                        .sirka(v * 4.)
                        .ukaz(ui);
                    Tl::hlavni("EEE")
                        .ikona(Ikona::Krizek)
                        .vyska(v)
                        .sirka(v * 4.)
                        .ukaz(ui);
                }
            });
        h.run_steps(3);
        let o = h.render().unwrap();
        uloz(&o, &format!("tlacitka-{k}x.png"));
        for s in ["HHH", "EEE"] {
            for n in h.get_all_by_label(s) {
                let r = n.rect();
                let v = inkoust(&o, r.shrink(1.), k);
                let ikona = inkoust(
                    &o,
                    Rect::from_min_max(
                        egui::pos2(v.left() - 1., r.top() + 2.),
                        egui::pos2(v.left() + 17., r.bottom() - 2.),
                    ),
                    k,
                );
                let text = inkoust(
                    &o,
                    Rect::from_min_max(
                        egui::pos2(v.left() + 18., r.top() + 2.),
                        egui::pos2(v.right() + 2., r.bottom() - 2.),
                    ),
                    k,
                );
                let d = ikona.center().y - text.center().y;
                assert!(
                    d.abs() <= 0.5,
                    "{s} při {k}×, výška {}: ikona {ikona:?}, text {text:?}",
                    r.height()
                );
                assert!(
                    (text.center().y - r.center().y).abs() <= 0.5,
                    "{s} {k}× není ve středu: {text:?} {r:?}"
                );
            }
        }
    }
}

#[test]
fn galerie() {
    let mut e = 0.35f32;
    let mut a = -20f32;
    let mut b = true;
    let mut c = false;
    let mut z = 1;
    let mut t = String::new();
    let mut h = Harness::builder()
        .with_size(vec2(336., 760.))
        .with_pixels_per_point(2.)
        .with_context_setup(vzhled::nastav)
        .wgpu()
        .build_ui(move |ui| {
            ui.painter()
                .rect_filled(ui.max_rect().expand(20.), 0., vzhled::PANEL);
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(8, 0))
                .show(ui, |ui| {
                    prepinac(
                        ui,
                        "Panel",
                        &mut z,
                        &[(1, "Úpravy"), (2, "Asistent")],
                        ui.available_width(),
                    );
                    sekce(ui, "Světlo", true, true, |ui| {
                        posuvnik(
                            ui,
                            "Expozice",
                            &mut e,
                            Rozsah {
                                od: -5.,
                                do_: 5.,
                                krok: 0.05,
                                desetin: 2,
                                ..Rozsah::STO
                            },
                        );
                        posuvnik(ui, "Světla", &mut a, Rozsah::STO);
                        posuvnik(ui, "Zřetelnost", &mut 0., Rozsah::STO);
                        posuvnik(
                            ui,
                            "Teplota",
                            &mut 5500.,
                            Rozsah {
                                od: 2000.,
                                do_: 12000.,
                                vychozi: 6500.,
                                krok: 50.,
                                znamenko: false,
                                jednotka: "\u{a0}K",
                                ..Rozsah::STO
                            },
                        );
                        posuvnik_id(
                            ui,
                            "hsl",
                            "Červená",
                            &mut 12.,
                            Rozsah::STO,
                            Some(vzhled::CHYBA),
                        );
                        radek_vyber(ui, "Formát", "HEVC 10 bitů", &[("H.264".into(), None)]);
                        vypinac(ui, "Vyrovnat skoky expozice", &mut b);
                        vypinac(ui, "Vyhladit i barvy", &mut c);
                        zaskrtnuti(
                            ui,
                            &mut b,
                            "Souhlasím s odesláním zmenšených náhledů bez metadat zvolené službě.",
                        );
                    });
                    sekce(ui, "Křivka", false, false, |_| {});
                    ui.horizontal(|ui| {
                        Tl::hlavni("Odstranit blikání").ikona(Ikona::Skok).ukaz(ui);
                        Tl::nove("Vynulovat").ukaz(ui);
                        odznak(ui, "Nová verze", vzhled::MODRA_SVETLA);
                    });
                    udaj(ui, "Snímků", "860");
                    pruh(ui, 0.4);
                    zprava(
                        ui,
                        Ikona::Varovani,
                        vzhled::VAROVANI,
                        "Úpravy se změnily. Spusťte odstranění blikání znovu, aby výsledek seděl.",
                    );
                    pole(ui, "Zadání", &mut t, "Popište, jaký má být výsledek", 3);
                    ui.label("ěščřžýáíéúůďťňó ĚŠČŘŽÝÁÍÉÚŮĎŤŇ −12,50 +3 „ano“ · › 3 × 2");
                });
        });
    h.run_steps(3);
    uloz(&h.render().unwrap(), "galerie.png");
}

mod spolecne;

fn tlacitko(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn kratky_tah(h: &mut Harness<'_, impl Sized>, od: egui::Pos2, do_: egui::Pos2) {
    h.input_mut().events.extend([
        tlacitko(od, true),
        egui::Event::PointerMoved(do_),
        tlacitko(do_, false),
    ]);
    h.step();
}

#[test]
fn kratky_tah_posuvniku_je_jeden_krok_zpet() {
    use spolecne::*;
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 4);
    let stred = h.get_by_label("Expozice").rect().center();
    assert_eq!(p(&h).klice.len(), 1);
    assert_eq!(p(&h).klice[&0], jadro::Upravy::default());
    kratky_tah(&mut h, stred + vec2(5., 0.), stred + vec2(35., 0.));
    let expozice = p(&h).upravy(0).expozice;
    assert!(expozice > 0.3);
    h.state_mut().zpet(false);
    assert_eq!(p(&h).klice.len(), 1);
    assert_eq!(p(&h).klice[&0], jadro::Upravy::default());
    h.state_mut().zpet(true);
    assert_eq!(p(&h).upravy(0).expozice, expozice);
    h.state_mut().zpet(true);
    assert_eq!(p(&h).upravy(0).expozice, expozice);
}

fn zkusebni_posuvnik(povolen: bool, prekryti: Option<egui::Order>) -> Harness<'static, f32> {
    let mut h = Harness::builder()
        .with_size(vec2(400., 160.))
        .with_step_dt(0.05)
        .build_ui_state(
            move |ui, v| {
                ui.add_enabled_ui(povolen, |ui| {
                    posuvnik(ui, "Zkouška", v, Rozsah::STO);
                });
                if let Some(poradi) = prekryti {
                    egui::Area::new(egui::Id::unique("Překrytí"))
                        .order(poradi)
                        .fixed_pos(egui::pos2(190., 0.))
                        .show(ui.ctx(), |ui| {
                            ui.allocate_exact_size(vec2(100., 40.), egui::Sense::click());
                        });
                }
            },
            0.,
        );
    h.run_steps(3);
    h
}

#[test]
fn kratky_tah_zachova_uchop_a_pousti_i_mimo_drazku() {
    let mut h = zkusebni_posuvnik(true, None);
    let r = h.get_by_label("Zkouška").rect().shrink2(vec2(6., 0.));
    let stisk = r.center() + vec2(8., 0.);
    kratky_tah(&mut h, stisk, stisk + vec2(r.width() / 4., 0.));
    assert_eq!(*h.state(), 50.);
    let stisk = stisk + vec2(r.width() / 4., 0.);
    kratky_tah(&mut h, stisk, stisk + vec2(r.width() / 8., 40.));
    assert_eq!(*h.state(), 75.);
    let od = r.center() - vec2(r.width() / 4., 0.);
    h.input_mut()
        .events
        .extend([tlacitko(od, true), tlacitko(r.center(), false)]);
    h.step();
    assert_eq!(*h.state(), 0.);
}

#[test]
fn kratky_tah_vyzaduje_stisk_na_povolenem_neprekrytem_posuvniku() {
    for (povolen, prekryti) in [
        (false, None),
        (true, Some(egui::Order::Middle)),
        (true, Some(egui::Order::Foreground)),
    ] {
        let mut h = zkusebni_posuvnik(povolen, prekryti);
        let r = h.get_by_label("Zkouška").rect();
        kratky_tah(&mut h, r.center(), r.right_center() - vec2(12., 0.));
        assert_eq!(*h.state(), 0., "{povolen}, {prekryti:?}");
    }
    let mut h = zkusebni_posuvnik(true, None);
    let r = h.get_by_label("Zkouška").rect();
    let vedle = r.left_center() - vec2(12., 0.);
    kratky_tah(&mut h, vedle, r.center() + vec2(40., 0.));
    assert_eq!(*h.state(), 0.);
    h.event(tlacitko(r.left_center() - vec2(12., 0.), true));
    h.step();
    h.event(tlacitko(r.center() + vec2(40., 0.), false));
    h.step();
    assert_eq!(*h.state(), 0.);
}

#[test]
fn posuvnik_zachova_tuknuti_dvojklik_a_bezny_tah() {
    let mut h = zkusebni_posuvnik(true, None);
    let r = h.get_by_label("Zkouška").rect().shrink2(vec2(6., 0.));
    let stred = r.center();
    kratky_tah(&mut h, stred + vec2(8., 0.), stred + vec2(8., 0.));
    assert_eq!(*h.state(), 0.);

    h.run_steps(8);
    let bod = stred + vec2(r.width() / 4., 0.);
    kratky_tah(&mut h, bod, bod);
    assert_eq!(*h.state(), 50.);
    kratky_tah(&mut h, bod, bod);
    assert_eq!(*h.state(), 0.);

    h.event(tlacitko(stred + vec2(8., 0.), true));
    h.step();
    assert_eq!(*h.state(), 0.);
    h.event(egui::Event::PointerMoved(bod + vec2(8., 0.)));
    h.step();
    assert_eq!(*h.state(), 50.);
    h.event(tlacitko(bod + vec2(8., 0.), false));
    h.step();
    assert_eq!(*h.state(), 50.);
}

#[test]
fn kratky_tah_i_tuknuti_na_okraji_jako_bezne() {
    // Stisk na vnější polovině jezdce na začátku drážky.
    let mut h = zkusebni_posuvnik(true, None);
    let r = h.get_by_label("Zkouška").rect();
    let kraj = r.left_center() + vec2(2., 0.);
    let cil = r.center() + vec2(40., 0.);
    kratky_tah(&mut h, kraj, cil);
    let kratky = *h.state();
    let mut h = zkusebni_posuvnik(true, None);
    for e in [
        tlacitko(kraj, true),
        egui::Event::PointerMoved(cil),
        tlacitko(cil, false),
    ] {
        h.event(e);
        h.step();
    }
    assert!(kratky > 0.);
    assert_eq!(*h.state(), kratky);

    // Ťuknutí těsně pod posuvníkem patří podle egui ještě jemu.
    let mut h = zkusebni_posuvnik(true, None);
    let pod = egui::pos2(r.center().x + 80., r.bottom() + 3.);
    kratky_tah(&mut h, pod, pod);
    assert!(*h.state() > 0.);
}
