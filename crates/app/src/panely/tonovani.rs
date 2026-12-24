use eframe::egui::{Color32, Mesh, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, ecolor::Hsva};
use jadro::Kolo;
use std::f32::consts::TAU;

fn smer(odstin: f32) -> Vec2 {
    Vec2::angled(odstin / 360. * TAU)
}

fn nastav(kolo: &mut Kolo, posun: Vec2) {
    let vzdalenost = posun.length();
    if vzdalenost > 0. {
        kolo.odstin = posun.angle().to_degrees().rem_euclid(360.);
    }
    kolo.sytost = vzdalenost.min(1.) * 100.;
}

pub(super) fn kolo_ui(ui: &mut Ui, kolo: &mut Kolo) {
    let velikost = ui.available_width().clamp(0., 150.);
    let (radek, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), velikost), Sense::hover());
    let plocha = eframe::egui::Rect::from_center_size(radek.center(), Vec2::splat(velikost));
    let o = ui.interact(
        plocha,
        ui.make_persistent_id("barevne-kolo"),
        Sense::click_and_drag(),
    );
    let stred = plocha.center();
    let polomer = (velikost * 0.5 - 6.).max(1.);
    let pred = *kolo;
    if o.double_clicked() {
        *kolo = Kolo::default();
    } else if (o.dragged() || o.clicked())
        && let Some(bod) = o.interact_pointer_pos()
    {
        nastav(kolo, (bod - stred) / polomer);
    }

    let mut sit = Mesh::default();
    let bile = Color32::from_gray(230);
    sit.colored_vertex(stred, bile);
    const DILU: u32 = 96;
    for i in 0..DILU {
        let t = i as f32 / DILU as f32;
        sit.colored_vertex(
            stred + smer(t * 360.) * polomer,
            Hsva::new(t, 1., 0.9, 1.).into(),
        );
        sit.add_triangle(0, i + 1, (i + 1) % DILU + 1);
    }
    let p = ui.painter();
    p.add(Shape::mesh(sit));
    p.circle_stroke(stred, polomer, Stroke::new(1., Color32::from_gray(100)));
    let bod = stred + smer(kolo.odstin) * (polomer * kolo.sytost / 100.);
    p.circle_stroke(bod, 5., Stroke::new(3., Color32::BLACK));
    p.circle_stroke(bod, 5., Stroke::new(1.5, Color32::WHITE));
    let mut o = o;
    if *kolo != pred {
        o.mark_changed();
    }
    let nazev = jadro::t!("Kolo odstínu a sytosti", "Hue and saturation wheel");
    o.widget_info(|| WidgetInfo::slider(true, f64::from(kolo.sytost), nazev));
    o.on_hover_cursor(eframe::egui::CursorIcon::Crosshair)
        .on_hover_text(jadro::t!(
            "Dvojklikem vynulujete tónování v tomto rozsahu.",
            "Double-click to reset grading for this range."
        ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dvojklik_vynuluje_kolo() {
        use egui_kittest::{Harness, kittest::Queryable};

        let mut h = Harness::builder()
            .with_size(Vec2::new(320., 180.))
            .with_step_dt(0.02)
            .build_ui_state(
                kolo_ui,
                Kolo {
                    odstin: 90.,
                    sytost: 50.,
                    jas: 20.,
                },
            );
        let nazev = jadro::t!("Kolo odstínu a sytosti", "Hue and saturation wheel");
        h.get_by_label(nazev).click();
        h.run_steps(3);
        assert_eq!(h.state().jas, 20.);
        h.get_by_label(nazev).click();
        h.run_steps(3);
        assert_eq!(*h.state(), Kolo::default());
    }

    #[test]
    fn kolo_omezi_sytost_a_zachova_jas() {
        let mut kolo = Kolo {
            jas: 20.,
            ..Default::default()
        };
        nastav(&mut kolo, Vec2::new(0., -2.));
        assert_eq!((kolo.odstin, kolo.sytost, kolo.jas), (270., 100., 20.));
        nastav(&mut kolo, Vec2::ZERO);
        assert_eq!((kolo.odstin, kolo.sytost), (270., 0.));
    }
}
