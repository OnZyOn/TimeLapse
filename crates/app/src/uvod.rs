//! Úvodní obrazovka: přetažení fotografií, otevření projektu, ukázka a nedávné projekty.
use crate::aplikace::{Aplikace, Dalsi};
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::soubory::{nazev_souboru, pred};
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use stroj::Uloha;

/// Velké tlačítko s ikonou vlevo a šipkou vpravo.
fn karta(ui: &mut Ui, ikona: Ikona, s: &str, w: f32) -> bool {
    let (r, o) = ui.allocate_exact_size(vec2(w, 52.), Sense::click());
    let p = ui.painter();
    let b = if o.is_pointer_button_down_on() {
        PRVEK_VYBRANY
    } else if o.hovered() || o.has_focus() {
        PRVEK_NAD
    } else {
        PRVEK
    };
    p.rect_filled(r, CornerRadius::same(RADIUS_KARTY), b);
    let y = r.center().y;
    ikony::kresli(p, pos2(r.left() + 26., y), ikona, MODRA_SVETLA);
    text(
        p,
        pos2(r.left() + 48., y),
        Align2::LEFT_CENTER,
        s,
        pismo(14.),
        TEXT,
    );
    ikony::kresli(p, pos2(r.right() - 22., y), Ikona::Vpravo, TEXT2);
    o.widget_info(|| WidgetInfo::labeled(Role::Button, true, s));
    o.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl Aplikace {
    pub fn uvod(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let w = 600f32.min(r.width() - 64.);
        let nedavne: Vec<_> = self
            .nastaveni
            .nedavne
            .iter()
            .take(if r.height() < 700. { 3 } else { 5 })
            .cloned()
            .collect();
        let vyska_zony = if r.height() < 700. { 200. } else { 240. };
        let vyska = 96.
            + vyska_zony
            + 12.
            + 52.
            + if nedavne.is_empty() {
                0.
            } else {
                60. + 44. * nedavne.len() as f32
            };
        let y0 = r.top() + ((r.height() - vyska) * 0.45).max(16.);
        let c = Rect::from_min_size(
            pos2((r.center().x - w / 2.).round(), y0.round()),
            vec2(w, vyska),
        );
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(c));
        let ui = &mut u;
        ui.spacing_mut().item_spacing = vec2(12., 0.);

        let (h, o) = ui.allocate_exact_size(vec2(w, 96.), Sense::hover());
        let p = ui.painter();
        text(
            p,
            pos2(h.center().x, h.top() + 22.),
            Align2::CENTER_CENTER,
            jadro::t!(
                "Hladký časosběr bez blikání",
                "Smooth, flicker-free timelapse"
            ),
            tucne(28.),
            TEXT,
        );
        text(
            p,
            pos2(h.center().x, h.top() + 54.),
            Align2::CENTER_CENTER,
            jadro::t!(
                "Začněte složkou fotografií. Originály se nikdy nemění.",
                "Start with a folder of photos. Your originals stay intact."
            ),
            pismo(14.),
            TEXT2,
        );
        o.widget_info(|| {
            WidgetInfo::labeled(
                Role::Heading,
                true,
                jadro::t!(
                    "Hladký časosběr bez blikání",
                    "Smooth, flicker-free timelapse"
                ),
            )
        });

        // Plocha pro přetažení, celá klikací.
        let (z, o) = ui.allocate_exact_size(vec2(w, vyska_zony), Sense::click());
        let import = self.uloha(Uloha::Import);
        let bezi = self.importuje || self.ukazka.is_some();
        let p = ui.painter();
        let nad = o.hovered() && !bezi;
        p.rect_filled(
            z,
            CornerRadius::same(14),
            if nad {
                Color32::from_rgb(38, 38, 35)
            } else {
                PANEL
            },
        );
        let okraj = z.shrink(0.75);
        let k = 14.;
        let mut body = vec![];
        for (s, a) in [
            (okraj.right_top() + vec2(-k, k), -90f32),
            (okraj.right_bottom() + vec2(-k, -k), 0.),
            (okraj.left_bottom() + vec2(k, -k), 90.),
            (okraj.left_top() + vec2(k, k), 180.),
        ] {
            for i in 0..=8 {
                let u = (a + 90. * i as f32 / 8.).to_radians();
                body.push(s + k * vec2(u.cos(), u.sin()));
            }
        }
        body.push(body[0]);
        p.extend(Shape::dashed_line(
            &body,
            Stroke::new(1.5, if nad { MODRA_SVETLA } else { PRVEK_VYBRANY }),
            6.,
            5.,
        ));
        let x = z.center().x;
        let y = z.center().y;
        if bezi {
            let s = match &import {
                Some(q) if q.celkem > 0 => jadro::tf!(
                    "Čtou se fotografie, {} z {}",
                    "Reading photos, {} of {}",
                    cislo(q.hotovo as f64, 0),
                    cislo(q.celkem as f64, 0)
                ),
                _ if self.ukazka.is_some() => {
                    jadro::t!("Připravuje se ukázka…", "Preparing sample…").into()
                }
                _ => jadro::t!("Čtou se fotografie…", "Reading photos…").into(),
            };
            text(
                p,
                pos2(x, y - 34.),
                Align2::CENTER_CENTER,
                &s,
                tucne(16.),
                TEXT,
            );
            let b = Rect::from_center_size(pos2(x, y), vec2(280., 6.));
            let mut c = ui.new_child(egui::UiBuilder::new().id_salt("pruh").max_rect(b));
            pruh(&mut c, import.map_or(0., |q| q.podil()));
            let b = Rect::from_center_size(pos2(x, y + 40.), vec2(100., 32.));
            let mut c = ui.new_child(egui::UiBuilder::new().id_salt("zrusit").max_rect(b));
            if Tl::nove(jadro::t!("Zrušit", "Cancel"))
                .vyska(32.)
                .sirka(100.)
                .ukaz(&mut c)
                .clicked()
            {
                self.stroj.zrus(Uloha::Import);
                self.ukazka = None;
                self.importuje = false;
            }
            self.ctx.request_repaint_after_secs(0.1);
        } else {
            let s = Rect::from_center_size(pos2(x, y - 50.), Vec2::splat(48.));
            p.circle_filled(s.center(), 24., PRVEK);
            ikony::kresli(p, s.center(), Ikona::Slozka, MODRA_SVETLA);
            text(
                p,
                pos2(x, y - 6.),
                Align2::CENTER_CENTER,
                jadro::t!(
                    "Přetáhněte sem složku s fotografiemi",
                    "Drop a folder of photos here"
                ),
                tucne(16.),
                TEXT,
            );
            text(
                p,
                pos2(x, y + 17.),
                Align2::CENTER_CENTER,
                jadro::t!(
                    "RAW, JPG, TIFF, PNG nebo HEIC",
                    "RAW, JPG, TIFF, PNG, or HEIC"
                ),
                zaklad(),
                TEXT2,
            );
            let b = Rect::from_center_size(pos2(x, y + 58.), vec2(268., 36.));
            let mut c = ui.new_child(egui::UiBuilder::new().id_salt("otevrit").max_rect(b));
            let t = Tl::hlavni(jadro::t!(
                "Otevřít složku s fotografiemi",
                "Open a folder of photos"
            ))
            .vyska(36.)
            .sirka(268.)
            .ukaz(&mut c);
            o.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Group,
                    true,
                    jadro::t!("Plocha pro přetažení fotografií", "Photo drop area"),
                )
            });
            if t.clicked() || o.clicked() {
                self.vyber_fotografie();
            }
        }

        ui.add_space(12.);
        ui.add_enabled_ui(!bezi, |ui| {
            ui.horizontal(|ui| {
                let w = (w - 12.) / 2.;
                if karta(
                    ui,
                    Ikona::Projekt,
                    jadro::t!("Otevřít projekt", "Open project"),
                    w,
                ) {
                    self.vyber_projekt();
                }
                if karta(
                    ui,
                    Ikona::Ukazka,
                    jadro::t!("Vyzkoušet ukázku", "Try a sample"),
                    w,
                ) {
                    self.prejdi(Dalsi::Ukazka);
                }
            });
        });
        if nedavne.is_empty() {
            return;
        }
        ui.add_space(28.);
        popisek(
            ui,
            jadro::t!("Nedávné projekty", "Recent projects"),
            tucne(13.),
            TEXT2,
        );
        ui.add_space(4.);
        let mut otevrit = None;
        let mut zapomenout = None;
        for (k, n) in nedavne.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(w, 44.), Sense::hover());
            let o = ui.interact(r, ui.scope_id().with(("nedavny", k)), Sense::click());
            let p = ui.painter();
            if k > 0 {
                p.hline(r.x_range(), r.top(), Stroke::new(1., LINKA));
            }
            if o.hovered() || o.has_focus() {
                p.rect_filled(
                    r.expand2(vec2(10., 0.)),
                    CornerRadius::same(8),
                    PRVEK.gamma_multiply(0.7),
                );
            }
            let y = r.center().y;
            ikony::kresli(p, pos2(r.left() + 10., y), Ikona::Projekt, TEXT2);
            let vpravo = if o.hovered() { 32. } else { 0. };
            let t = text(
                p,
                pos2(r.right() - vpravo, y),
                Align2::RIGHT_CENTER,
                &pred(n.cas),
                zaklad(),
                TEXT2,
            );
            let q = text_do(
                p,
                pos2(r.left() + 32., y),
                Align2::LEFT_CENTER,
                &n.nazev,
                pismo(14.),
                TEXT,
                w * 0.5,
            );
            let s = pocet(
                n.snimku,
                ["snímek", "snímky", "snímků"],
                ["frame", "frames"],
            );
            text_do(
                p,
                pos2(q.right() + 14., y),
                Align2::LEFT_CENTER,
                &s,
                zaklad(),
                TEXT3,
                t.left() - q.right() - 28.,
            );
            o.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    jadro::tf!("Otevřít projekt {}", "Open project {}", n.nazev),
                )
            });
            let mut zavrit = false;
            if ui.rect_contains_pointer(r) {
                let b = Rect::from_center_size(pos2(r.right() - 12., y), Vec2::splat(24.));
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("zapomenout", k))
                        .max_rect(b),
                );
                zavrit = IkonaTl::nova(
                    Ikona::Krizek,
                    jadro::t!("Odebrat ze seznamu", "Remove from list"),
                )
                .velikost(24.)
                .barva(TEXT2)
                .ukaz(&mut c)
                .clicked();
            }
            if zavrit {
                zapomenout = Some(n.cesta.clone());
            } else if o
                .on_hover_text(format!(
                    "{}\n{}",
                    nazev_souboru(&n.cesta),
                    n.cesta.display()
                ))
                .clicked()
            {
                otevrit = Some(n.cesta.clone());
            }
        }
        if let Some(c) = zapomenout {
            self.nastaveni.nedavne.retain(|n| n.cesta != c);
            self.nastaveni.uloz(&self.prostredi);
        }
        if let Some(c) = otevrit {
            self.prejdi(Dalsi::Otevrit(c));
        }
    }
}
