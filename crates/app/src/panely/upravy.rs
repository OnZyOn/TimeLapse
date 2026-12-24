//! Krok Úpravy: histogram, posuvníky, křivka, barvy a geometrie.
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::ikony::{self, Ikona};
use crate::nahled::{Pomer, otoc, s_pomerem};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{
    self, Color32, CornerRadius, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use jadro::{BARVY, Geometrie, Upravy};

const VZORKY: [Color32; 8] = [
    Color32::from_rgb(226, 72, 68),
    Color32::from_rgb(236, 142, 54),
    Color32::from_rgb(232, 206, 70),
    Color32::from_rgb(92, 184, 92),
    Color32::from_rgb(72, 190, 200),
    Color32::from_rgb(74, 128, 232),
    Color32::from_rgb(144, 98, 220),
    Color32::from_rgb(214, 88, 176),
];

/// Monotónní průběh pěti bodů křivky pro kreslení.
fn hladce(k: &[f32; 5], x: f32) -> f32 {
    let i = ((x * 4.) as usize).min(3);
    let t = x * 4. - i as f32;
    let d = |i: usize| k[i + 1] - k[i];
    let sklon = |i: usize| {
        if i == 0 {
            d(0)
        } else if i == 4 {
            d(3)
        } else if d(i - 1) * d(i) <= 0. {
            0.
        } else {
            2. * d(i - 1) * d(i) / (d(i - 1) + d(i))
        }
    };
    let (t2, t3) = (t * t, t * t * t);
    ((2. * t3 - 3. * t2 + 1.) * k[i]
        + (t3 - 2. * t2 + t) * sklon(i)
        + (3. * t2 - 2. * t3) * k[i + 1]
        + (t3 - t2) * sklon(i + 1))
    .clamp(0., 1.)
}

fn editor_krivky(ui: &mut Ui, k: &mut [f32; 5]) -> bool {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.62).min(190.)), Sense::hover());
    let v = r.shrink2(vec2(10., 10.));
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(RADIUS), POLE);
    let jemna = Stroke::new(1., Color32::from_rgb(38, 38, 36));
    for i in 0..5 {
        let t = i as f32 / 4.;
        p.vline(egui::lerp(v.x_range(), t).round() + 0.5, v.y_range(), jemna);
        p.hline(v.x_range(), egui::lerp(v.y_range(), t).round() + 0.5, jemna);
    }
    p.line_segment(
        [v.left_bottom(), v.right_top()],
        Stroke::new(1., PRVEK_VYBRANY),
    );
    let bod = |x: f32, y: f32| pos2(v.left() + x * v.width(), v.bottom() - y * v.height());
    let b = (0..=80)
        .map(|i| i as f32 / 80.)
        .map(|x| bod(x, hladce(k, x)))
        .collect();
    p.add(Shape::line(b, Stroke::new(1.75, TEXT)));
    let pred = *k;
    for i in 0..5 {
        let c = bod(i as f32 / 4., k[i]);
        let o = ui.interact(
            Rect::from_center_size(c, Vec2::splat(22.)),
            ui.scope_id().with(("bod-krivky", i)),
            Sense::click_and_drag(),
        );
        if o.double_clicked() {
            k[i] = i as f32 / 4.;
        } else if o.dragged()
            && let Some(m) = o.interact_pointer_pos()
        {
            k[i] = (v.bottom() - m.y) / v.height();
        }
        let dole = if i > 0 { k[i - 1] } else { 0. };
        let nahore = if i < 4 { k[i + 1] } else { 1. };
        k[i] = k[i].clamp(dole.min(nahore), nahore);
        let nad = o.hovered() || o.dragged();
        let p = ui.painter();
        p.circle_filled(c, if nad { 6.5 } else { 5. }, POLE);
        p.circle_filled(
            c,
            if nad { 5.5 } else { 4. },
            if nad { MODRA_SVETLA } else { TEXT },
        );
        let popis = ["Černá", "Stíny", "Střední tóny", "Světla", "Bílá"][i];
        o.widget_info(|| WidgetInfo::slider(true, k[i] as f64, format!("Křivka: {popis}")));
        o.on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(format!("{popis}: {} %", (k[i] * 100.).round()));
    }
    *k != pred
}

impl Aplikace {
    fn histogram_ui(&mut self, ui: &mut Ui) {
        let klic = (self.pohled.snimek, self.klic_obrazu());
        if self.panel.histogram_klic != Some(klic) && self.pohled.hraje.is_none() {
            self.panel.histogram_klic = Some(klic);
            if let Some(h) = self.stroj.histogram(self.pohled.snimek) {
                self.panel.histogram = Some(h);
            }
        }
        let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 92.), Sense::hover());
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, CornerRadius::same(RADIUS), POLE);
        let v = Rect::from_min_max(r.min + vec2(6., 8.), r.max - vec2(6., 1.));
        for k in 1..4 {
            p.vline(
                egui::lerp(v.x_range(), k as f32 / 4.).round() + 0.5,
                r.y_range(),
                Stroke::new(1., Color32::from_rgb(32, 32, 30)),
            );
        }
        o.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Histogram"));
        let Some(h) = &self.panel.histogram else {
            return;
        };
        // Měřítko podle vnitřních hodnot, aby jediný sloupec přepalů nesrazil zbytek.
        let mut vse: Vec<u32> = h.iter().flat_map(|k| k[2..254].iter().copied()).collect();
        let q = vse.len() * 995 / 1000;
        let max = (*vse.select_nth_unstable(q).1).max(1) as f32;
        let vyska = |x: u32| (x as f32 / max).min(1.).sqrt() * v.height();
        let hodnoty = |k: usize| (0..256).map(move |i| (i, h[k][i]));
        let x = |i: usize| v.left() + i as f32 / 255. * v.width();
        for (k, b) in [
            (3, Color32::from_gray(82)),
            (0, Color32::from_rgba_unmultiplied(226, 72, 68, 70)),
            (1, Color32::from_rgba_unmultiplied(92, 184, 92, 62)),
            (2, Color32::from_rgba_unmultiplied(74, 128, 232, 80)),
        ] {
            let mut m = Mesh::default();
            for (i, c) in hodnoty(k) {
                m.colored_vertex(pos2(x(i), v.bottom() - vyska(c)), b);
                m.colored_vertex(pos2(x(i), v.bottom()), b);
                if i > 0 {
                    let a = 2 * i as u32;
                    m.add_triangle(a - 2, a - 1, a);
                    m.add_triangle(a - 1, a, a + 1);
                }
            }
            p.add(Shape::mesh(m));
            let cara: Vec<Pos2> = hodnoty(k)
                .map(|(i, c)| pos2(x(i), v.bottom() - vyska(c)))
                .collect();
            p.add(Shape::line(
                cara,
                Stroke::new(
                    1.,
                    Color32::from_rgb(b.r().max(82), b.g().max(82), b.b().max(82))
                        .gamma_multiply(if k == 3 { 1.6 } else { 0.9 }),
                ),
            ));
        }
    }

    /// Řádek, který vždy říká, čeho se úprava dotkne.
    fn dosah(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let i = self.pohled.snimek;
        let klicu = p.klice.len();
        let je = p.klice.contains_key(&i);
        let poradi = p.klice.range(..=i).count();
        let (ikona, barva, s, d) = match (klicu, je) {
            (0 | 1, _) => (
                Ikona::Klic,
                TEXT2,
                "Úpravy platí pro celou sekvenci".to_owned(),
                "Další klíč (K) dovolí plynulou změnu v čase.",
            ),
            (_, true) => (
                Ikona::KlicPlny,
                MODRA_SVETLA,
                format!("Upravujete klíč {poradi} na snímku {}", i + 1),
                "Mezi klíči se hodnoty mění plynule.",
            ),
            _ => (
                Ikona::Klic,
                VAROVANI,
                format!("Úprava vytvoří klíč na snímku {}", i + 1),
                "Teď vidíte hodnoty dopočítané mezi klíči.",
            ),
        };
        let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
        let q = ui.painter();
        q.rect_filled(r, CornerRadius::same(RADIUS), PRVEK.gamma_multiply(0.55));
        ikony::kresli(
            q,
            ikony::stred(Rect::from_center_size(
                pos2(r.left() + 20., r.center().y),
                Vec2::splat(20.),
            )),
            ikona,
            barva,
        );
        let w = r.width() - 48.;
        text_do(
            q,
            pos2(r.left() + 38., r.center().y - 9.),
            egui::Align2::LEFT_CENTER,
            &s,
            zaklad(),
            TEXT,
            w,
        );
        text_do(
            q,
            pos2(r.left() + 38., r.center().y + 9.),
            egui::Align2::LEFT_CENTER,
            d,
            pismo(11.5),
            TEXT2,
            w,
        );
        o.widget_info(|| WidgetInfo::labeled(Role::Status, true, &s));
    }

    pub(super) fn panel_upravy(&mut self, ui: &mut Ui) {
        if self.pohled.orez.is_some() {
            self.panel_orez(ui);
            return;
        }
        self.histogram_ui(ui);
        ui.add_space(8.);
        self.dosah(ui);
        ui.add_space(12.);
        let Some(p) = self.projekt() else { return };
        let mut u = p.upravy(self.pohled.snimek);
        let pred = u.clone();
        let raw = p.raw.is_some();
        let geo = p.geometrie.clone();
        let v = Upravy::default();
        const EV: Rozsah = Rozsah {
            od: -5.,
            do_: 5.,
            krok: 0.05,
            desetin: 2,
            ..Rozsah::STO
        };

        let zm = u.expozice != 0. || [u.kontrast, u.svetla, u.stiny, u.bila, u.cerna] != [0.; 5];
        if sekce(ui, "Světlo", true, zm, |ui| {
            posuvnik(ui, "Expozice", &mut u.expozice, EV);
            posuvnik(ui, "Kontrast", &mut u.kontrast, Rozsah::STO);
            posuvnik(ui, "Světla", &mut u.svetla, Rozsah::STO);
            posuvnik(ui, "Stíny", &mut u.stiny, Rozsah::STO);
            posuvnik(ui, "Bílá", &mut u.bila, Rozsah::STO);
            posuvnik(ui, "Černá", &mut u.cerna, Rozsah::STO);
        }) {
            (u.expozice, u.kontrast, u.svetla, u.stiny, u.bila, u.cerna) = (0., 0., 0., 0., 0., 0.);
        }
        if sekce(ui, "Křivka", false, u.krivka != v.krivka, |ui| {
            editor_krivky(ui, &mut u.krivka);
        }) {
            u.krivka = v.krivka;
        }
        let zm = u.teplota != v.teplota || [u.odstin, u.zivost, u.sytost] != [0.; 3];
        if sekce(ui, "Barva", true, zm, |ui| {
            posuvnik(
                ui,
                "Teplota",
                &mut u.teplota,
                Rozsah {
                    od: 2000.,
                    do_: 12000.,
                    vychozi: 6500.,
                    krok: 50.,
                    znamenko: false,
                    jednotka: "\u{a0}K",
                    od_vychozi: true,
                    ..Rozsah::STO
                },
            );
            posuvnik(ui, "Odstín", &mut u.odstin, Rozsah::STO);
            posuvnik(ui, "Živost", &mut u.zivost, Rozsah::STO);
            posuvnik(ui, "Sytost", &mut u.sytost, Rozsah::STO);
            if !raw {
                ui.add_space(4.);
                odstavec(
                    ui,
                    "U JPG je teplota jen relativní, vyvážení bílé už použil fotoaparát. 6500 K nic nemění.",
                );
            }
        }) {
            (u.teplota, u.odstin, u.zivost, u.sytost) = (v.teplota, 0., 0., 0.);
        }
        if sekce(ui, "Jednotlivé barvy", false, u.hsl != v.hsl, |ui| {
            let w = ui.available_width();
            prepinac(
                ui,
                "Vlastnost barvy",
                &mut self.pohled.hsl,
                &[(0, "Odstín"), (1, "Sytost"), (2, "Jas")],
                w,
            );
            ui.add_space(6.);
            let k = self.pohled.hsl;
            for (i, b) in BARVY.iter().enumerate() {
                posuvnik_id(
                    ui,
                    &format!("{b}{k}"),
                    b,
                    &mut u.hsl[i][k],
                    Rozsah::STO,
                    Some(VZORKY[i]),
                );
            }
        }) {
            u.hsl = v.hsl;
        }
        let zm = [u.zretelnost, u.opar, u.doostreni, u.sum, u.vinetace] != [0.; 5];
        if sekce(ui, "Detail", false, zm, |ui| {
            posuvnik(ui, "Zřetelnost", &mut u.zretelnost, Rozsah::STO);
            posuvnik(ui, "Odstranit opar", &mut u.opar, Rozsah::STO);
            posuvnik(ui, "Doostření", &mut u.doostreni, Rozsah::KLADNY);
            posuvnik(ui, "Redukce šumu", &mut u.sum, Rozsah::KLADNY);
            posuvnik(ui, "Vinětace", &mut u.vinetace, Rozsah::STO);
        }) {
            (u.zretelnost, u.opar, u.doostreni, u.sum, u.vinetace) = (0., 0., 0., 0., 0.);
        }
        let mut orez = false;
        let mut otaceni = None;
        if sekce(ui, "Geometrie", false, geo != Geometrie::default(), |ui| {
            let w = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                orez = Tl::nove("Oříznout a narovnat")
                    .ikona(Ikona::Orez)
                    .sirka(w - 72.)
                    .ukaz(ui)
                    .clicked();
                if IkonaTl::nova(Ikona::OtocitVlevo, "Otočit doleva")
                    .ukaz(ui)
                    .clicked()
                {
                    otaceni = Some(false);
                }
                if IkonaTl::nova(Ikona::OtocitVpravo, "Otočit doprava")
                    .ukaz(ui)
                    .clicked()
                {
                    otaceni = Some(true);
                }
            });
            ui.add_space(6.);
            odstavec(ui, "Ořez a otočení jsou společné pro celou sekvenci.");
        }) {
            self.uprav(|p| p.geometrie = Geometrie::default());
        }
        if orez {
            self.prepni_orez();
        }
        if let Some(v) = otaceni {
            self.uprav(|p| otoc(p, v));
        }
        if u != pred {
            self.zapis_upravy(u);
        }
    }

    pub(super) fn pata_uprav(&mut self, ui: &mut Ui) {
        if self.pohled.orez.is_some() {
            let w = (ui.available_width() - 8.) / 2.;
            if Tl::nove("Zrušit").vyska(36.).sirka(w).ukaz(ui).clicked()
                && let Some(o) = self.pohled.orez.take()
            {
                self.uprav(|p| p.geometrie = o.puvodni);
            }
            if Tl::hlavni("Použít ořez")
                .vyska(36.)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                self.pohled.orez = None;
            }
            return;
        }
        ui.spacing_mut().item_spacing.x = 4.;
        if IkonaTl::nova(Ikona::Kopirovat, "Kopírovat úpravy (⌘C)")
            .velikost(36.)
            .ukaz(ui)
            .clicked()
        {
            self.kopiruj_upravy();
        }
        if IkonaTl::nova(Ikona::Vlozit, "Vložit úpravy (⌘V)")
            .velikost(36.)
            .povoleno(self.schranka.is_some())
            .ukaz(ui)
            .clicked()
        {
            self.vloz_upravy(None);
        }
        let upraveno = self.projekt().is_some_and(|p| !p.klice.is_empty());
        if IkonaTl::nova(Ikona::Vynulovat, "Vynulovat všechny úpravy na tomto snímku")
            .velikost(36.)
            .povoleno(upraveno)
            .ukaz(ui)
            .clicked()
        {
            self.zapis_upravy(Upravy::default());
        }
        let w = ui.available_width();
        if Tl::nove("Navrhnout klíče…")
            .ikona(Ikona::KlicPlus)
            .vyska(36.)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            self.dialog = Some(Dialog::Pruvodce { pocet: 5 });
        }
    }

    fn panel_orez(&mut self, ui: &mut Ui) {
        let (Some(o), Some(p)) = (self.pohled.orez.clone(), self.projekt()) else {
            return;
        };
        let mut g = p.geometrie.clone();
        let cely = self.rozmery(true).unwrap_or(vec2(3., 2.));
        nadpis(ui, "Poměr stran");
        let w = (ui.available_width() - 16.) / 3.;
        let mut novy = None;
        for r in Pomer::VSE.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for (p, s) in r {
                    let mut a = *p == o.pomer;
                    if prepinac(ui, &format!("Poměr {s}"), &mut a, &[(true, *s)], w) {
                        novy = Some(*p);
                    }
                }
            });
            ui.add_space(8.);
        }
        if let Some(n) = novy {
            self.pohled.orez = Some(crate::nahled::Orez { pomer: n, ..o });
            if let Some(k) = n.podil(cely) {
                g.orez = s_pomerem(g.orez, k);
            }
        }
        delitko(ui);
        posuvnik(
            ui,
            "Narovnání",
            &mut g.narovnani,
            Rozsah {
                od: -45.,
                do_: 45.,
                krok: 0.1,
                desetin: 1,
                jednotka: "\u{a0}°",
                ..Rozsah::STO
            },
        );
        ui.add_space(8.);
        let mut otaceni = None;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.) / 2.;
            if Tl::nove("Doleva")
                .ikona(Ikona::OtocitVlevo)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                otaceni = Some(false);
            }
            if Tl::nove("Doprava")
                .ikona(Ikona::OtocitVpravo)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                otaceni = Some(true);
            }
        });
        ui.add_space(8.);
        let w = ui.available_width();
        if Tl::nove("Vrátit celý snímek")
            .ikona(Ikona::Vynulovat)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            g = Geometrie::default();
        }
        ui.add_space(12.);
        odstavec(
            ui,
            "Tažením za rohy a okraje upravíte výřez. Tažením uvnitř ho posunete.",
        );
        if self.projekt().is_some_and(|p| p.geometrie != g) {
            self.uprav(|p| p.geometrie = g);
        }
        if let Some(v) = otaceni {
            self.uprav(|p| otoc(p, v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hladce;
    #[test]
    fn krivka_prochazi_body_a_neklesa() {
        let k = [0., 0.1, 0.5, 0.5, 1.];
        let mut m = 0.;
        for i in 0..=400 {
            let y = hladce(&k, i as f32 / 400.);
            assert!(y >= m - 1e-5);
            m = y;
        }
        for (i, b) in k.iter().enumerate() {
            assert!((hladce(&k, i as f32 / 4.) - b).abs() < 1e-5);
        }
    }
}
