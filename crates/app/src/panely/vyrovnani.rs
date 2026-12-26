use crate::aplikace::Aplikace;
use crate::ikony::Ikona;
use crate::prvky::{Tl, odstavec, sirka, text_do};
use crate::vzhled::*;
use eframe::egui::{
    Align2, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use jadro::{ProfilZaberu, t};

impl Aplikace {
    pub(super) fn panel_vyrovnani(&mut self, ui: &mut Ui) {
        use ProfilZaberu::*;
        self.zprava_poskozene(ui);
        let Some(p) = self.projekt() else { return };
        let aktualni = p
            .stabilizace
            .as_ref()
            .filter(|s| s.zapnuto)
            .map(|s| s.profil_zaberu());
        let volby = [
            (
                None,
                t!("Nevyrovnávat", "No stabilization"),
                t!("Záběr zůstane, jak je.", "Leave the footage as it is."),
            ),
            (
                Some(Stativ),
                t!("Stativ", "Tripod"),
                t!("Kamera stojí na místě.", "The camera stays in place."),
            ),
            (
                Some(Kolejnice),
                t!("Kolejnice", "Slider"),
                t!("Kamera se plynule pohybuje.", "The camera moves smoothly."),
            ),
            (
                Some(StativVitr),
                t!("Stativ ve větru", "Tripod in wind"),
                t!(
                    "Kamera se chvěje, listí a voda se hýbou samy.",
                    "The camera shakes while leaves and water move on their own."
                ),
            ),
            (
                Some(Dron),
                t!("Dron", "Drone"),
                t!(
                    "Let nebo visení ve vzduchu.",
                    "The drone is flying or hovering."
                ),
            ),
        ];
        let mut volba = aktualni;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            for (profil, nazev, popis) in volby {
                let vybrano = aktualni == profil;
                let (r, o) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
                let p = ui.painter();
                let vypln = if o.hovered() {
                    PRVEK_NAD
                } else if vybrano {
                    PRVEK_VYBRANY
                } else if o.has_focus() {
                    PRVEK_NAD
                } else {
                    PRVEK
                };
                let okraj = if vybrano || o.has_focus() {
                    MODRA_SVETLA
                } else {
                    LINKA
                };
                p.rect(r, RADIUS, vypln, Stroke::new(1., okraj), StrokeKind::Inside);
                let stred = pos2(r.left() + 16., r.center().y);
                p.circle_stroke(
                    stred,
                    6.,
                    Stroke::new(1.5, if vybrano { MODRA_SVETLA } else { TEXT2 }),
                );
                if vybrano {
                    p.circle_filled(stred, 3., MODRA_SVETLA);
                }
                let x = r.left() + 30.;
                text_do(
                    p,
                    pos2(x, r.top() + 13.),
                    Align2::LEFT_CENTER,
                    nazev,
                    tucne(13.),
                    TEXT,
                    r.right() - x - 8.,
                );
                let sirka_popisu = r.right() - x - 8.;
                let popis = if profil == Some(StativVitr) && sirka(ui, popis, male()) > sirka_popisu
                {
                    t!(
                        "Kamera se chvěje, listí i voda se hýbou.",
                        "Camera shakes. Leaves and water move freely."
                    )
                } else {
                    popis
                };
                text_do(
                    p,
                    pos2(x, r.top() + 31.),
                    Align2::LEFT_CENTER,
                    popis,
                    male(),
                    TEXT2,
                    sirka_popisu,
                );
                o.widget_info(|| {
                    WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), vybrano, nazev)
                });
                if o.clicked() {
                    volba = profil;
                }
            }
        });
        if volba != aktualni {
            self.zrus_mereni_pohybu();
            self.uprav(|p| {
                if let Some(profil) = volba {
                    let s = p.stabilizace.get_or_insert_with(Default::default);
                    s.nastav_profil(profil);
                    s.zapnuto = true;
                    if profil != Dron {
                        s.zkresleni = 0.;
                    }
                    if profil == Dron && p.pohyb_zmeren() {
                        let leti = p.dron_leti();
                        p.stabilizace.as_mut().unwrap().rezim = if leti {
                            jadro::RezimStabilizace::Plynule
                        } else {
                            jadro::RezimStabilizace::Zamknout
                        };
                    }
                } else if let Some(s) = &mut p.stabilizace {
                    s.zapnuto = false;
                }
            });
            self.zmer_pohyb_profilu();
        }
        ui.add_space(8.);
        if self.projekt().is_some_and(|p| p.stabilizace.is_none()) {
            if Tl::nove(t!(
                "Poznat pohyb automaticky",
                "Detect motion automatically"
            ))
            .sirka(ui.available_width())
            .povoleno(self.lze_zmerit_pohyb())
            .ukaz(ui)
            .clicked()
            {
                self.zmer_pohyb();
            }
            odstavec(
                ui,
                t!(
                    "Aplikace změří pohyb a vybere profil sama.",
                    "The app measures motion and chooses a profile automatically."
                ),
            );
        }
        self.obsah_dronu(ui);
        if self.projekt().is_some_and(|p| p.stabilizace.is_some()) {
            ui.add_space(12.);
            if Tl::nove(t!("Vynulovat: Stabilizace", "Reset: Stabilization"))
                .ikona(Ikona::Vynulovat)
                .sirka(ui.available_width())
                .ukaz(ui)
                .clicked()
            {
                self.zrus_mereni_pohybu();
                self.uprav(|p| p.stabilizace = None);
            }
        }
    }
}
