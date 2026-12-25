use crate::aplikace::Aplikace;
use crate::prvky::odstavec;
use eframe::egui::Ui;
use jadro::{ProfilZaberu, t};

impl Aplikace {
    pub(super) fn panel_vyrovnani(&mut self, ui: &mut Ui) {
        use ProfilZaberu::*;
        let Some(p) = self.projekt() else { return };
        let aktualni = p
            .stabilizace
            .as_ref()
            .filter(|s| s.zapnuto)
            .map(|s| s.profil_zaberu());
        let volby = [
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
                    "Kamera stojí, ale chvěje se.",
                    "The camera stays in place but shakes."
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
        for (profil, nazev, popis) in volby {
            if ui.selectable_label(aktualni == profil, nazev).clicked() {
                volba = profil;
            }
            odstavec(ui, popis);
        }
        if ui
            .selectable_label(aktualni.is_none(), t!("Nevyrovnávat", "No stabilization"))
            .clicked()
        {
            volba = None;
        }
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
        self.obsah_dronu(ui);
    }
}
