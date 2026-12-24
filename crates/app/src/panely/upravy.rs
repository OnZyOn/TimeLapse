//! Krok Úpravy: histogram, posuvníky, křivka, barvy a geometrie.
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::ikony::{self, Ikona};
use crate::nahled::{Pomer, otoc, s_pomerem};
use crate::prvky::*;
use crate::soubory::{nacti_vzhledy, nazev_vzhledu, smaz_vzhled, uloz_vzhled};
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use jadro::{BARVY, Geometrie, Upravy, nazvy_barev};

#[derive(Clone, Default)]
enum StavVzhledu {
    #[default]
    Seznam,
    Nazev(String),
    Ukladani(String, Upravy),
    Nahradit(String, Upravy),
    Smazat(String),
}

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

const BARVY_KRIVEK: [Color32; 4] = [TEXT, VZORKY[0], VZORKY[3], VZORKY[5]];

fn editor_krivky(ui: &mut Ui, krivky: &mut [[f32; 5]; 4], kanal: usize, nazev: &str) {
    let barva = BARVY_KRIVEK[kanal];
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
    let cara = |k: &[f32; 5]| {
        (0..=80)
            .map(|i| i as f32 / 80.)
            .map(|x| bod(x, hladce(k, x)))
            .collect()
    };
    for (i, k) in krivky.iter().enumerate() {
        if i != kanal {
            p.add(Shape::line(
                cara(k),
                Stroke::new(1., BARVY_KRIVEK[i].gamma_multiply(0.35)),
            ));
        }
    }
    let k = &mut krivky[kanal];
    p.add(Shape::line(cara(k), Stroke::new(1.75, barva)));
    for i in 0..5 {
        let c = bod(i as f32 / 4., k[i]);
        let o = ui.interact(
            Rect::from_center_size(c, Vec2::splat(22.)),
            ui.scope_id().with(("bod-krivky", kanal, i)),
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
            if nad { Color32::WHITE } else { barva },
        );
        let popis = [
            jadro::t!("Černá", "Blacks"),
            jadro::t!("Stíny", "Shadows"),
            jadro::t!("Střední tóny", "Midtones"),
            jadro::t!("Světla", "Highlights"),
            jadro::t!("Bílá", "Whites"),
        ][i];
        o.widget_info(|| {
            WidgetInfo::slider(
                true,
                k[i] as f64,
                jadro::tf!("Křivka {nazev}: {popis}", "{nazev} curve: {popis}"),
            )
        });
        o.on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(jadro::tf!(
                "{popis}: {} %",
                "{popis}: {}%",
                (k[i] * 100.).round()
            ));
    }
}

fn auto_povoleno(oznaceno: usize, jas: Option<&[u32; 256]>) -> bool {
    oznaceno <= 1 && jas.is_some_and(|h| h.iter().any(|&n| n != 0))
}

fn auto_ton(h: &[u32; 256], u: &Upravy) -> Upravy {
    let mut nove = u.clone();
    let pocet: u64 = h.iter().map(|&n| u64::from(n)).sum();
    if pocet == 0 {
        return nove;
    }
    let percentil = |podil: u64| {
        let poradi = (pocet * podil).div_ceil(1000);
        let mut soucet = 0;
        h.iter()
            .position(|&n| {
                soucet += u64::from(n);
                soucet >= poradi
            })
            .unwrap_or(255) as f32
            / 255.
    };
    let linearni = |x: f32| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let displej = |x: f32| {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    };
    let (c, m, b) = (percentil(5), percentil(500), percentil(995));
    let expozice = if (m - 0.45).abs() <= 0.025 {
        0.
    } else {
        (linearni(0.45) / linearni(m.max(1. / 255.)))
            .log2()
            .clamp(-1.5, 1.5)
    };
    nove.expozice = (u.expozice + expozice).clamp(-5., 5.);
    // Krajní tóny odhadneme po změně expozice. Kolem cíle necháme toleranci.
    let zisk = (nove.expozice - u.expozice).exp2();
    let (dolni, horni) = (displej(linearni(c) * zisk), displej(linearni(b) * zisk));
    let dopln = |hodnota: f32, delta: f32| (hodnota + delta.clamp(-12., 12.)).clamp(-100., 100.);
    let prepal = (horni - 0.98).max(0.);
    nove.bila = dopln(u.bila, 30. * (0.90 - horni).max(0.) - 55. * prepal);
    nove.cerna = dopln(u.cerna, -35. * (dolni - 0.08).max(0.));
    nove.svetla = dopln(u.svetla, -30. * prepal);
    nove.stiny = dopln(u.stiny, 45. * (0.025 - dolni).max(0.));
    nove.kontrast = dopln(u.kontrast, 18. * (0.68 - (horni - dolni)).max(0.));
    nove
}

impl Aplikace {
    fn histogram_ui(&mut self, ui: &mut Ui) {
        let klic = (self.pohled.snimek, self.klic_obrazu());
        if self.panel.histogram_klic != Some(klic)
            && self.pohled.hraje.is_none()
            && let Some(h) = self.stroj.histogram(self.pohled.snimek)
        {
            self.panel.histogram_klic = Some(klic);
            self.panel.histogram = Some(h);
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

    pub(super) fn panel_upravy(&mut self, ui: &mut Ui) {
        self.sleduj_vyber_uprav();
        if self.pohled.orez.is_some() {
            self.panel_orez(ui);
            return;
        }
        self.histogram_ui(ui);
        ui.add_space(8.);
        self.karta_oznacenych(ui);
        ui.add_space(12.);
        let Some(p) = self.projekt() else { return };
        let mut u = p.upravy(self.pohled.snimek);
        let pred = u.clone();
        let histogram = self.panel.histogram.as_ref().filter(|_| {
            self.pohled.hraje.is_none()
                && self.panel.histogram_klic == Some((self.pohled.snimek, self.klic_obrazu()))
        });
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
        if sekce_s_id(
            ui,
            "Světlo",
            jadro::t!("Světlo", "Light"),
            true,
            zm,
            |ui| {
                let oznaceno = self.osa.vyber().len();
                let auto = Tl::nove(jadro::t!("Automaticky", "Auto"))
                    .povoleno(auto_povoleno(oznaceno, histogram.map(|h| &h[3])))
                    .ukaz(ui);
                if oznaceno > 1 {
                    auto.on_disabled_hover_text(jadro::t!(
                        "Funguje pro jednu fotku.",
                        "Works on one photo at a time."
                    ));
                } else if auto.clicked()
                    && let Some(h) = histogram
                {
                    u = auto_ton(&h[3], &u);
                }
                ui.add_space(6.);
                posuvnik_s_popisem(
                    ui,
                    "Expozice",
                    jadro::t!("Expozice", "Exposure"),
                    &mut u.expozice,
                    EV,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Kontrast",
                    jadro::t!("Kontrast", "Contrast"),
                    &mut u.kontrast,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Světla",
                    jadro::t!("Světla", "Highlights"),
                    &mut u.svetla,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Stíny",
                    jadro::t!("Stíny", "Shadows"),
                    &mut u.stiny,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Bílá",
                    jadro::t!("Bílá", "Whites"),
                    &mut u.bila,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Černá",
                    jadro::t!("Černá", "Blacks"),
                    &mut u.cerna,
                    Rozsah::STO,
                    None,
                );
            },
        ) {
            (u.expozice, u.kontrast, u.svetla, u.stiny, u.bila, u.cerna) = (0., 0., 0., 0., 0., 0.);
        }
        if sekce_s_id(
            ui,
            "Křivka",
            jadro::t!("Křivka", "Curve"),
            false,
            u.krivka != v.krivka || u.krivky_rgb != v.krivky_rgb,
            |ui| {
                let volby = [(0, jadro::t!("Jas", "Luma")), (1, "R"), (2, "G"), (3, "B")];
                let kanal = vyber_index(
                    ui,
                    "Kanál křivky",
                    jadro::t!("Kanál křivky", "Curve channel"),
                    &volby,
                );
                ui.add_space(6.);
                let [r, g, b] = u.krivky_rgb.0;
                let mut krivky = [u.krivka, r, g, b];
                editor_krivky(ui, &mut krivky, kanal, volby[kanal].1);
                let [jas, r, g, b] = krivky;
                u.krivka = jas;
                u.krivky_rgb.0 = [r, g, b];
            },
        ) {
            u.krivka = v.krivka;
            u.krivky_rgb = v.krivky_rgb;
        }
        let zm = u.teplota != v.teplota || [u.odstin, u.zivost, u.sytost] != [0.; 3];
        if sekce_s_id(ui, "Barva", jadro::t!("Barva", "Color"), true, zm, |ui| {
            posuvnik_s_popisem(
                ui,
                "Teplota",
                jadro::t!("Teplota", "Temperature"),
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
                None,
            );
            posuvnik_s_popisem(
                ui,
                "Odstín",
                jadro::t!("Odstín", "Tint"),
                &mut u.odstin,
                Rozsah::STO,
                None,
            );
            posuvnik_s_popisem(
                ui,
                "Živost",
                jadro::t!("Živost", "Vibrance"),
                &mut u.zivost,
                Rozsah::STO,
                None,
            );
            posuvnik_s_popisem(
                ui,
                "Sytost",
                jadro::t!("Sytost", "Saturation"),
                &mut u.sytost,
                Rozsah::STO,
                None,
            );
            if !raw {
                ui.add_space(4.);
                odstavec(
                    ui,
                    jadro::t!(
                        "U JPG je teplota jen relativní, vyvážení bílé už použil fotoaparát. 6500 K nic nemění.",
                        "The camera already applied white balance to JPEGs. Temperature is relative, and 6500 K leaves it unchanged."
                    ),
                );
            }
        }) {
            (u.teplota, u.odstin, u.zivost, u.sytost) = (v.teplota, 0., 0., 0.);
        }
        if sekce_s_id(
            ui,
            "Jednotlivé barvy",
            jadro::t!("Jednotlivé barvy", "Color mixer"),
            false,
            u.hsl != v.hsl,
            |ui| {
                let w = ui.available_width();
                prepinac_s_id(
                    ui,
                    "Vlastnost barvy",
                    jadro::t!("Vlastnost barvy", "Color property"),
                    &mut self.pohled.hsl,
                    &[
                        (0, jadro::t!("Odstín", "Hue")),
                        (1, jadro::t!("Sytost", "Saturation")),
                        (2, jadro::t!("Jas", "Luminance")),
                    ],
                    w,
                );
                ui.add_space(6.);
                let k = self.pohled.hsl;
                let nazvy = nazvy_barev();
                for (i, b) in BARVY.iter().enumerate() {
                    posuvnik_s_popisem(
                        ui,
                        &format!("{b}{k}"),
                        nazvy[i],
                        &mut u.hsl[i][k],
                        Rozsah::STO,
                        Some(VZORKY[i]),
                    );
                }
            },
        ) {
            u.hsl = v.hsl;
        }
        sekce_tonovani(ui, &mut u, &v);
        if sekce_s_id(
            ui,
            "Detail",
            jadro::t!("Detail", "Detail"),
            false,
            u.zretelnost != v.zretelnost
                || u.opar != v.opar
                || u.detail.textura != v.detail.textura
                || u.doostreni != v.doostreni
                || u.detail.polomer != v.detail.polomer
                || u.detail.maskovani != v.detail.maskovani
                || u.sum != v.sum
                || u.detail.barevny_sum != v.detail.barevny_sum,
            |ui| {
                posuvnik_s_popisem(
                    ui,
                    "Zřetelnost",
                    jadro::t!("Zřetelnost", "Clarity"),
                    &mut u.zretelnost,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Odstranit opar",
                    jadro::t!("Odstranit opar", "Dehaze"),
                    &mut u.opar,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Textura",
                    jadro::t!("Textura", "Texture"),
                    &mut u.detail.textura,
                    Rozsah::STO,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Doostření",
                    jadro::t!("Doostření", "Sharpening"),
                    &mut u.doostreni,
                    Rozsah::KLADNY,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Poloměr",
                    jadro::t!("Poloměr", "Radius"),
                    &mut u.detail.polomer,
                    Rozsah {
                        od: 0.5,
                        do_: 3.,
                        vychozi: 1.,
                        krok: 0.1,
                        desetin: 1,
                        jednotka: "\u{a0}×",
                        od_vychozi: true,
                        ..Rozsah::KLADNY
                    },
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Maskování",
                    jadro::t!("Maskování", "Masking"),
                    &mut u.detail.maskovani,
                    Rozsah::KLADNY,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Redukce šumu",
                    jadro::t!("Redukce šumu", "Noise reduction"),
                    &mut u.sum,
                    Rozsah::KLADNY,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Barevný šum",
                    jadro::t!("Barevný šum", "Color noise"),
                    &mut u.detail.barevny_sum,
                    Rozsah::KLADNY,
                    None,
                );
            },
        ) {
            u.zretelnost = v.zretelnost;
            u.opar = v.opar;
            u.detail.textura = v.detail.textura;
            u.doostreni = v.doostreni;
            u.detail.polomer = v.detail.polomer;
            u.detail.maskovani = v.detail.maskovani;
            u.sum = v.sum;
            u.detail.barevny_sum = v.detail.barevny_sum;
        }
        if sekce_s_id(
            ui,
            "Efekty",
            jadro::t!("Efekty", "Effects"),
            false,
            u.vinetace != v.vinetace
                || u.detail.vinetace_stred != v.detail.vinetace_stred
                || u.detail.vinetace_kulatost != v.detail.vinetace_kulatost
                || u.detail.vinetace_mekkost != v.detail.vinetace_mekkost
                || u.detail.zrno != v.detail.zrno
                || u.detail.velikost_zrna != v.detail.velikost_zrna,
            |ui| {
                posuvnik_s_popisem(
                    ui,
                    "Vinětace",
                    jadro::t!("Vinětace", "Vignette"),
                    &mut u.vinetace,
                    Rozsah::STO,
                    None,
                );
                if u.vinetace != 0. {
                    posuvnik_s_popisem(
                        ui,
                        "Střed",
                        jadro::t!("Střed", "Midpoint"),
                        &mut u.detail.vinetace_stred,
                        Rozsah {
                            vychozi: 50.,
                            od_vychozi: true,
                            ..Rozsah::KLADNY
                        },
                        None,
                    );
                    posuvnik_s_popisem(
                        ui,
                        "Kulatost",
                        jadro::t!("Kulatost", "Roundness"),
                        &mut u.detail.vinetace_kulatost,
                        Rozsah::STO,
                        None,
                    );
                    posuvnik_s_popisem(
                        ui,
                        "Měkkost",
                        jadro::t!("Měkkost", "Feather"),
                        &mut u.detail.vinetace_mekkost,
                        Rozsah {
                            vychozi: 50.,
                            od_vychozi: true,
                            ..Rozsah::KLADNY
                        },
                        None,
                    );
                }
                posuvnik_s_popisem(
                    ui,
                    "Zrno",
                    jadro::t!("Zrno", "Grain"),
                    &mut u.detail.zrno,
                    Rozsah::KLADNY,
                    None,
                );
                if u.detail.zrno != 0. {
                    posuvnik_s_popisem(
                        ui,
                        "Velikost zrna",
                        jadro::t!("Velikost zrna", "Grain size"),
                        &mut u.detail.velikost_zrna,
                        Rozsah {
                            vychozi: 25.,
                            od_vychozi: true,
                            ..Rozsah::KLADNY
                        },
                        None,
                    );
                }
            },
        ) {
            u.vinetace = v.vinetace;
            u.detail.vinetace_stred = v.detail.vinetace_stred;
            u.detail.vinetace_kulatost = v.detail.vinetace_kulatost;
            u.detail.vinetace_mekkost = v.detail.vinetace_mekkost;
            u.detail.zrno = v.detail.zrno;
            u.detail.velikost_zrna = v.detail.velikost_zrna;
        }
        self.sekce_masek(ui, &mut u);
        self.sekce_skvrn(ui);
        self.sekce_dronu(ui);
        let mut orez = false;
        let mut otaceni = None;
        if sekce_s_id(
            ui,
            "Geometrie",
            jadro::t!("Geometrie", "Geometry"),
            false,
            geo != Geometrie::default(),
            |ui| {
                let w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    orez = Tl::nove(jadro::t!("Oříznout a narovnat", "Crop and straighten"))
                        .ikona(Ikona::Orez)
                        .sirka(w - 72.)
                        .ukaz(ui)
                        .clicked();
                    if IkonaTl::nova(
                        Ikona::OtocitVlevo,
                        jadro::t!("Otočit doleva", "Rotate left"),
                    )
                    .ukaz(ui)
                    .clicked()
                    {
                        otaceni = Some(false);
                    }
                    if IkonaTl::nova(
                        Ikona::OtocitVpravo,
                        jadro::t!("Otočit doprava", "Rotate right"),
                    )
                    .ukaz(ui)
                    .clicked()
                    {
                        otaceni = Some(true);
                    }
                });
                ui.add_space(6.);
                odstavec(
                    ui,
                    jadro::t!(
                        "Ořez a otočení jsou společné pro celou sekvenci.",
                        "Crop and rotation apply to the entire sequence."
                    ),
                );
            },
        ) {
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
            if Tl::nove(jadro::t!("Zrušit", "Cancel"))
                .vyska(36.)
                .sirka(w)
                .ukaz(ui)
                .clicked()
                && let Some(o) = self.pohled.orez.take()
            {
                self.uprav(|p| p.geometrie = o.puvodni);
            }
            if Tl::hlavni(jadro::t!("Použít ořez", "Apply crop"))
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
        if IkonaTl::nova(
            Ikona::Kopirovat,
            jadro::t!(
                crate::platforma("Kopírovat úpravy (⌘C)", "Kopírovat úpravy (Ctrl+C)"),
                crate::platforma("Copy edits (⌘C)", "Copy edits (Ctrl+C)")
            ),
        )
        .velikost(36.)
        .ukaz(ui)
        .clicked()
        {
            self.kopiruj_upravy();
        }
        if IkonaTl::nova(
            Ikona::Vlozit,
            jadro::t!(
                crate::platforma("Vložit úpravy (⌘V)", "Vložit úpravy (Ctrl+V)"),
                crate::platforma("Paste edits (⌘V)", "Paste edits (Ctrl+V)")
            ),
        )
        .velikost(36.)
        .povoleno(self.schranka.is_some())
        .ukaz(ui)
        .clicked()
        {
            self.vloz_upravy(None);
        }
        let upraveno = self.projekt().is_some_and(|p| !p.klice.is_empty());
        if IkonaTl::nova(
            Ikona::Vynulovat,
            jadro::t!(
                "Vynulovat všechny úpravy na tomto snímku",
                "Reset all edits on this frame"
            ),
        )
        .velikost(36.)
        .povoleno(upraveno)
        .ukaz(ui)
        .clicked()
        {
            self.nahrad_upravy(Upravy::default());
        }
        if IkonaTl::nova(
            Ikona::VsechnyKlice,
            jadro::t!("Použít na všechny klíče", "Apply to all keyframes"),
        )
        .velikost(36.)
        .povoleno(self.projekt().is_some_and(|p| p.klice.len() >= 2))
        .ukaz(ui)
        .clicked()
        {
            self.pouzij_upravy_na_klice();
        }
        self.menu_vzhledu(ui);
        let popis = jadro::t!("Navrhnout klíče…", "Suggest keyframes…");
        let w = ui.available_width();
        let tl = if w >= sirka(ui, popis, zaklad()) + 44. {
            Tl::nove(popis)
                .ikona(Ikona::KlicPlus)
                .vyska(36.)
                .sirka(w)
                .ukaz(ui)
        } else {
            IkonaTl::nova(Ikona::KlicPlus, popis).velikost(36.).ukaz(ui)
        };
        if tl.clicked() {
            self.dialog = Some(Dialog::Pruvodce { pocet: 5 });
        }
    }

    fn menu_vzhledu(&mut self, ui: &mut Ui) {
        use StavVzhledu::*;

        let tl = IkonaTl::nova(Ikona::Vzhledy, jadro::t!("Vzhledy", "Looks"))
            .velikost(36.)
            .ukaz(ui);
        let id = tl.id.with("vzhledy");
        let mut stav = ui
            .ctx()
            .data_mut(|d| d.get_temp::<StavVzhledu>(id))
            .unwrap_or_default();
        let data = self.prostredi.data.clone();
        if let Some(vysledek) = self.prace_vzhledu.as_ref().and_then(|p| p.hotovo()) {
            self.prace_vzhledu = None;
            match vysledek {
                Some(Ok((seznam, ulozeno))) => {
                    self.vzhledy = seznam;
                    if let Ukladani(nazev, u) = stav {
                        stav = if ulozeno { Seznam } else { Nahradit(nazev, u) };
                    }
                }
                _ => {
                    self.chyba(jadro::t!(
                        "Vzhled se nepodařilo uložit nebo smazat.",
                        "Couldn’t save or delete the look."
                    ));
                    stav = Seznam;
                }
            }
        }
        let popup = egui::Popup::menu(&tl)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .layout(egui::Layout::top_down(egui::Align::LEFT))
            .width(248.);
        let bylo_otevreno = egui::Popup::is_id_open(ui.ctx(), popup.get_id());
        if tl.clicked() && !bylo_otevreno && self.prace_vzhledu.is_none() {
            stav = Seznam;
            self.prace_vzhledu = Some(crate::prace::Prace::spust(ui.ctx(), move |_| {
                Ok((nacti_vzhledy(&data), true))
            }));
        }
        let popup_id = popup.get_id();
        popup.show(|ui| {
            // Pevná šířka: nabídka jinak zúží obsah podle nejkratšího textu.
            ui.set_width(248.);
            if self.prace_vzhledu.is_some() {
                odstavec(ui, jadro::t!("Pracuji…", "Working…"));
                return;
            }
            let mut dalsi = None;
            match &mut stav {
                Seznam => {
                    if self.vzhledy.is_empty() {
                        odstavec(
                            ui,
                            jadro::t!(
                                "Uložte si úpravy a použijte je i v jiném projektu.",
                                "Save your edits to reuse them in other projects."
                            ),
                        );
                    }
                    let mut pouzit = None;
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .show(ui, |ui| {
                            for (nazev, u) in &self.vzhledy {
                                ui.push_id(nazev, |ui| {
                                    ui.horizontal(|ui| {
                                        let w = ui.available_width()
                                            - RADEK
                                            - ui.spacing().item_spacing.x;
                                        ui.scope(|ui| {
                                            ui.set_width(w);
                                            if crate::osa::polozka(ui, nazev) {
                                                pouzit = Some(u.clone());
                                            }
                                        });
                                        if IkonaTl::nova(
                                            Ikona::Kos,
                                            jadro::t!("Smazat vzhled", "Delete look"),
                                        )
                                        .ukaz(ui)
                                        .clicked()
                                        {
                                            dalsi = Some(Smazat(nazev.clone()));
                                        }
                                    })
                                });
                            }
                        });
                    if let Some(u) = pouzit {
                        self.pouzij_vzhled(u);
                        egui::Popup::close_id(ui.ctx(), popup_id);
                    } else if Tl::nove(jadro::t!("Uložit aktuální…", "Save current…"))
                        .sirka(ui.available_width())
                        .ukaz(ui)
                        .clicked()
                    {
                        dalsi = Some(Nazev(String::new()));
                    }
                }
                Nazev(nazev) => {
                    let popis = jadro::t!("Název vzhledu", "Look name");
                    let o = pole(ui, popis, nazev, popis, 1);
                    if ui.memory(|m| m.focused().is_none()) {
                        o.request_focus();
                    }
                    if let Some((k, _)) = nazev.char_indices().nth(60) {
                        nazev.truncate(k);
                    }
                    match volba(ui, jadro::t!("Uložit", "Save"), !nazev.trim().is_empty()) {
                        Some(true) => {
                            if let Some(p) = self.projekt() {
                                let jmeno = nazev_vzhledu(nazev);
                                let u = p.upravy(self.pohled.snimek);
                                self.uloz_vzhled_na_pozadi(jmeno.clone(), u.clone(), false);
                                dalsi = Some(Ukladani(jmeno, u));
                            }
                        }
                        Some(false) => dalsi = Some(Seznam),
                        None => {}
                    }
                }
                Nahradit(nazev, u) => {
                    odstavec(
                        ui,
                        jadro::tf!("Nahradit vzhled „{nazev}“?", "Replace “{nazev}”?"),
                    );
                    match volba(ui, jadro::t!("Nahradit", "Replace"), true) {
                        Some(true) => {
                            self.uloz_vzhled_na_pozadi(nazev.clone(), u.clone(), true);
                            dalsi = Some(Seznam);
                        }
                        Some(false) => dalsi = Some(Seznam),
                        None => {}
                    }
                }
                Smazat(nazev) => {
                    odstavec(
                        ui,
                        jadro::tf!("Smazat vzhled „{nazev}“?", "Delete “{nazev}”?"),
                    );
                    match volba(ui, jadro::t!("Smazat", "Delete"), true) {
                        Some(true) => {
                            let data = self.prostredi.data.clone();
                            let nazev = nazev.clone();
                            self.prace_vzhledu =
                                Some(crate::prace::Prace::spust(ui.ctx(), move |_| {
                                    smaz_vzhled(&data, &nazev)?;
                                    Ok((nacti_vzhledy(&data), true))
                                }));
                            dalsi = Some(Seznam);
                        }
                        Some(false) => dalsi = Some(Seznam),
                        None => {}
                    }
                }
                Ukladani(..) => {}
            }
            if let Some(d) = dalsi {
                stav = d;
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, stav));
    }

    fn uloz_vzhled_na_pozadi(&mut self, nazev: String, u: Upravy, nahradit: bool) {
        let data = self.prostredi.data.clone();
        self.prace_vzhledu = Some(crate::prace::Prace::spust(&self.ctx, move |_| {
            let ulozeno = uloz_vzhled(&data, &nazev, &u, nahradit)?;
            Ok((nacti_vzhledy(&data), ulozeno))
        }));
    }

    fn panel_orez(&mut self, ui: &mut Ui) {
        let (Some(o), Some(p)) = (self.pohled.orez.clone(), self.projekt()) else {
            return;
        };
        let mut g = p.geometrie.clone();
        let cely = self.rozmery(true).unwrap_or(vec2(3., 2.));
        nadpis(ui, jadro::t!("Poměr stran", "Aspect ratio"));
        let w = (ui.available_width() - 16.) / 3.;
        let mut novy = None;
        for r in Pomer::VSE.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for (p, s) in r {
                    let mut a = *p == o.pomer;
                    if prepinac_s_id(
                        ui,
                        &format!("Poměr {s}"),
                        &jadro::tf!("Poměr {s}", "Aspect ratio {s}"),
                        &mut a,
                        &[(true, *s)],
                        w,
                    ) {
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
        posuvnik_s_popisem(
            ui,
            "Narovnání",
            jadro::t!("Narovnání", "Straighten"),
            &mut g.narovnani,
            Rozsah {
                od: -45.,
                do_: 45.,
                krok: 0.1,
                desetin: 1,
                jednotka: "\u{a0}°",
                ..Rozsah::STO
            },
            None,
        );
        ui.add_space(8.);
        let mut otaceni = None;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.) / 2.;
            if Tl::nove(jadro::t!("Doleva", "Left"))
                .ikona(Ikona::OtocitVlevo)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                otaceni = Some(false);
            }
            if Tl::nove(jadro::t!("Doprava", "Right"))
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
        if Tl::nove(jadro::t!("Vrátit celý snímek", "Restore full frame"))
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
            jadro::t!(
                "Tažením za rohy a okraje upravíte výřez. Tažením uvnitř ho posunete.",
                "Drag the corners or edges to resize the crop. Drag inside it to move it."
            ),
        );
        if self.projekt().is_some_and(|p| p.geometrie != g) {
            self.uprav(|p| p.geometrie = g);
        }
        if let Some(v) = otaceni {
            self.uprav(|p| otoc(p, v));
        }
    }
}

fn vyber_index(ui: &mut Ui, klic: &str, nazev: &str, volby: &[(usize, &str)]) -> usize {
    let id = ui.make_persistent_id(klic);
    let mut index = ui.data_mut(|d| *d.get_temp_mut_or(id, 0));
    if prepinac_s_id(ui, klic, nazev, &mut index, volby, ui.available_width()) {
        ui.data_mut(|d| d.insert_temp(id, index));
    }
    index
}

fn sekce_tonovani(ui: &mut Ui, u: &mut Upravy, v: &Upravy) {
    if sekce_s_id(
        ui,
        "Barevné tónování",
        jadro::t!("Barevné tónování", "Color grading"),
        false,
        u.tonovani != v.tonovani,
        |ui| {
            let k = vyber_index(
                ui,
                "Rozsah tónování",
                jadro::t!("Rozsah tónování", "Grading range"),
                &[
                    (0, jadro::t!("Stíny", "Shadows")),
                    (1, jadro::t!("Střední", "Midtones")),
                    (2, jadro::t!("Světla", "Highlights")),
                    (3, jadro::t!("Celek", "Global")),
                ],
            );
            ui.add_space(8.);
            let kolo = &mut u.tonovani.kola[k];
            ui.push_id(k, |ui| {
                super::tonovani::kolo_ui(ui, kolo);
                ui.add_space(4.);
                posuvnik_s_popisem(
                    ui,
                    "Odstín tónování",
                    jadro::t!("Odstín", "Hue"),
                    &mut kolo.odstin,
                    Rozsah {
                        do_: 360.,
                        jednotka: "\u{a0}°",
                        ..Rozsah::KLADNY
                    },
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Sytost tónování",
                    jadro::t!("Sytost", "Saturation"),
                    &mut kolo.sytost,
                    Rozsah::KLADNY,
                    None,
                );
                posuvnik_s_popisem(
                    ui,
                    "Jas tónování",
                    jadro::t!("Jas", "Luminance"),
                    &mut kolo.jas,
                    Rozsah::STO,
                    None,
                );
            });
            posuvnik_s_popisem(
                ui,
                "Vyvážení",
                jadro::t!("Vyvážení", "Balance"),
                &mut u.tonovani.vyvazeni,
                Rozsah::STO,
                None,
            );
            posuvnik_s_popisem(
                ui,
                "Prolnutí",
                jadro::t!("Prolnutí", "Blending"),
                &mut u.tonovani.prolnuti,
                Rozsah {
                    vychozi: 50.,
                    od_vychozi: true,
                    ..Rozsah::KLADNY
                },
                None,
            );
        },
    ) {
        u.tonovani = v.tonovani;
    }
}

pub(super) fn sekce_s_id(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    otevrena: bool,
    upraveno: bool,
    obsah: impl FnOnce(&mut Ui),
) -> bool {
    sekce_se_stavem(ui, klic, nazev, otevrena, (upraveno, upraveno), obsah)
}

pub(super) fn sekce_se_stavem(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    otevrena: bool,
    (aktivni, lze_vynulovat): (bool, bool),
    obsah: impl FnOnce(&mut Ui),
) -> bool {
    let id = ui.make_persistent_id(("sekce", klic));
    let mut ot = ui.data_mut(|d| *d.get_temp_mut_or(id, otevrena));
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    ui.painter().hline(
        r.left() - OKRAJ..=r.right() + OKRAJ,
        r.top(),
        Stroke::new(1., LINKA),
    );
    let mut vynulovat = false;
    if lze_vynulovat {
        let k = Rect::from_center_size(pos2(r.right() - 8., r.center().y), Vec2::splat(RADEK));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(k));
        vynulovat = IkonaTl::nova(
            Ikona::Vynulovat,
            &jadro::tf!("Vynulovat: {nazev}", "Reset {nazev}"),
        )
        .barva(TEXT2)
        .ukaz(&mut c)
        .clicked();
    }
    if o.clicked() {
        ot = !ot;
        ui.data_mut(|d| d.insert_temp(id, ot));
    }
    let p = ui.painter();
    let c = ikony::stred(Rect::from_center_size(
        pos2(r.left() + 5., r.center().y),
        Vec2::splat(20.),
    ));
    ikony::kresli(
        p,
        c,
        if ot { Ikona::Dolu } else { Ikona::Vpravo },
        if o.hovered() { TEXT } else { TEXT2 },
    );
    let t = text(
        p,
        pos2(r.left() + 18., r.center().y),
        Align2::LEFT_CENTER,
        nazev,
        tucne(13.),
        TEXT,
    );
    if aktivni {
        p.circle_filled(pos2(t.right() + 9., r.center().y + 0.5), 2.5, MODRA_SVETLA);
    }
    ramecek_vyberu(ui, &o, r, 4);
    o.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, ot, nazev));
    if ot {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            obsah(ui);
        });
        ui.add_space(12.);
    }
    vynulovat
}

pub(super) fn prepinac_s_id<T: PartialEq + Copy>(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    hodnota: &mut T,
    volby: &[(T, &str)],
    w: f32,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(w, RADEK), Sense::hover());
    let id = ui.make_persistent_id(("prepinac", klic));
    ui.painter()
        .rect_filled(r, CornerRadius::same(RADIUS), POLE);
    let krok = (w - 4.) / volby.len() as f32;
    let mut zmena = false;
    for (k, (v, s)) in volby.iter().enumerate() {
        let c = Rect::from_min_size(
            pos2(r.left() + 2. + k as f32 * krok, r.top() + 2.),
            vec2(krok, RADEK - 4.),
        );
        let o = ui.interact(c, id.with(k), Sense::click());
        let vybrano = v == hodnota;
        let pod = if vybrano {
            PRVEK_VYBRANY
        } else {
            vypln(&o, Color32::TRANSPARENT, PRVEK, PRVEK_NAD)
        };
        let p = ui.painter();
        p.rect_filled(c, CornerRadius::same(5), pod);
        let barva = if !ui.is_enabled() {
            TEXT3
        } else if vybrano || o.hovered() {
            TEXT
        } else {
            TEXT2
        };
        text_do(
            p,
            c.center(),
            Align2::CENTER_CENTER,
            s,
            zaklad(),
            barva,
            krok - 4.,
        );
        ramecek_vyberu(ui, &o, c, 5);
        let povoleno = ui.is_enabled();
        o.widget_info(|| {
            WidgetInfo::selected(Role::Button, povoleno, vybrano, format!("{nazev}: {s}"))
        });
        if o.clicked() && !vybrano {
            *hodnota = *v;
            zmena = true;
        }
    }
    zmena
}

fn ramecek_vyberu(ui: &Ui, o: &Response, r: Rect, z: u8) {
    if o.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.),
            CornerRadius::same(z + 2),
            Stroke::new(1.5, MODRA_SVETLA),
            StrokeKind::Middle,
        );
    }
}

fn vypln(o: &Response, zaklad: Color32, nad: Color32, stisk: Color32) -> Color32 {
    if o.is_pointer_button_down_on() {
        stisk
    } else if o.hovered() || o.has_focus() {
        nad
    } else {
        zaklad
    }
}

pub(super) fn posuvnik_s_popisem(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    hodnota: &mut f32,
    rozsah: Rozsah,
    vzorek: Option<Color32>,
) {
    let id = ui.make_persistent_id(("posuvnik", klic));
    let pole = id.with("pole");
    let psani = ui.data(|d| d.get_temp::<String>(pole).is_some());
    posuvnik_id(ui, klic, nazev, hodnota, rozsah, vzorek);
    if jadro::anglicky() {
        let (id, popis) = if psani {
            (pole, format!("{nazev}, value"))
        } else {
            (id.with("hodnota"), format!("Enter value for {nazev}"))
        };
        ui.ctx()
            .accesskit_node_builder(id, |uzel| uzel.set_label(popis));
    }
}

/// Dvojice tlačítek malé nabídky. Some(true) potvrzuje, Some(false) ruší.
fn volba(ui: &mut Ui, ano: &str, povoleno: bool) -> Option<bool> {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        let zrusit = Tl::nove(jadro::t!("Zrušit", "Cancel"))
            .sirka(w)
            .ukaz(ui)
            .clicked();
        let potvrdit = Tl::hlavni(ano)
            .sirka(w)
            .vyska(RADEK)
            .povoleno(povoleno)
            .ukaz(ui)
            .clicked();
        if potvrdit {
            Some(true)
        } else {
            zrusit.then_some(false)
        }
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::{auto_povoleno, auto_ton, hladce};
    use jadro::Upravy;

    #[test]
    fn vzorove_auto_jen_pro_jednu_fotku_s_histogramem() {
        let jas = [1; 256];
        assert!(auto_povoleno(0, Some(&jas)));
        assert!(auto_povoleno(1, Some(&jas)));
        assert!(!auto_povoleno(2, Some(&jas)));
        assert!(!auto_povoleno(1, None));
        assert!(!auto_povoleno(0, Some(&[0; 256])));
    }

    #[test]
    fn auto_ton_prazdny_a_vyvazeny_histogram() {
        let u = Upravy {
            expozice: 0.5,
            kontrast: 10.,
            ..Default::default()
        };
        assert_eq!(auto_ton(&[0; 256], &u), u);
        let mut h = [0; 256];
        h[0] = 1;
        h[10] = u32::MAX;
        h[115] = u32::MAX;
        h[243] = u32::MAX;
        h[255] = 1;
        assert_eq!(auto_ton(&h, &u), u);
    }

    #[test]
    fn auto_ton_omezi_expozici_a_meni_jen_svetlo() {
        let u = Upravy {
            sytost: 15.,
            ..Default::default()
        };
        let mut h = [0; 256];
        h[2] = 100;
        let tmavy = auto_ton(&h, &u);
        assert_eq!(tmavy.expozice, 1.5);
        assert!(tmavy.bila > 0. && tmavy.stiny > 0. && tmavy.kontrast > 0.);
        assert_eq!(
            Upravy {
                expozice: u.expozice,
                bila: u.bila,
                stiny: u.stiny,
                kontrast: u.kontrast,
                ..tmavy
            },
            u
        );

        h[2] = 0;
        h[250] = 100;
        let svetly = auto_ton(&h, &u);
        assert!(svetly.expozice < 0. && svetly.expozice >= -1.5);
        assert!(svetly.cerna < 0.);

        h[250] = 0;
        h[115] = 100;
        h[255] = 1;
        let prepal = auto_ton(&h, &u);
        assert!(prepal.svetla < 0. && prepal.bila < 0.);
    }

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
