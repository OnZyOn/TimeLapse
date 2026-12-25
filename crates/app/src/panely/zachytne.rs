use crate::{aplikace::Aplikace, ikony::Ikona, prvky::*, vzhled::*};
use eframe::egui::{Align2, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, vec2};
use jadro::{MAX_ZACHYTNYCH, t, tf};
impl Aplikace {
    pub fn oznacene(&self) -> Vec<usize> {
        self.osa.vyber().range(..self.n()).copied().collect()
    }
    pub fn vzorove_pro_ai(&self) -> Vec<usize> {
        let Some(p) = self.projekt() else {
            return vec![];
        };
        cile(p, self.osa.vyber())
    }
    pub(crate) fn oznac_vzorove(&mut self, vyber: &[usize]) {
        let Some(p) = self.projekt() else { return };
        if vyber.iter().filter(|i| !p.klice.contains_key(i)).count() + p.klice.len()
            > MAX_ZACHYTNYCH
        {
            self.hlaska(t!(
                "Můžete vybrat nejvýše 10 záchytných fotek.",
                "You can choose up to 10 keyframes."
            ));
            return;
        }
        self.uprav(|p| {
            for &i in vyber {
                p.pridej_zachytnou(i);
            }
        });
    }
    pub(crate) fn nazev_fotky(&self, i: usize) -> String {
        self.projekt()
            .and_then(|p| p.snimky.get(i))
            .and_then(|s| s.fotky.get(s.reference)?.cesta.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
    pub(super) fn panel_zachytne(&mut self, ui: &mut Ui) {
        odstavec(
            ui,
            t!(
                "Tyto fotografie v dalším kroku upravíte. Ostatní se dopočítají podle nich.",
                "You’ll edit these photos in the next step. The other frames will use those edits."
            ),
        );
        ui.add_space(12.);
        nadpis(ui, t!("Počet záchytných fotek", "Number of keyframes"));
        let Some(p) = self.projekt() else { return };
        let mut pocet = p.klice.len();
        let volby: Vec<_> = (1..=self.n().min(MAX_ZACHYTNYCH))
            .zip(["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"])
            .collect();
        if !volby.is_empty()
            && prepinac(
                ui,
                t!("Počet záchytných fotek", "Number of keyframes"),
                &mut pocet,
                &volby,
                ui.available_width(),
            )
        {
            self.uprav(|p| p.rozmisti_zachytne(pocet));
        }
        ui.add_space(12.);
        let klice: Vec<_> = self.projekt().unwrap().klice.keys().copied().collect();
        let ted = self.pohled.snimek;
        let je = klice.contains(&ted);
        let plno = klice.len() >= MAX_ZACHYTNYCH;
        if Tl::nove(if je {
            t!("Odebrat ze záchytných", "Remove from keyframes")
        } else {
            t!("Přidat jako záchytnou", "Add as keyframe")
        })
        .povoleno(if je { klice.len() > 1 } else { !plno })
        .sirka(ui.available_width())
        .ukaz(ui)
        .clicked()
        {
            self.prepni_klic();
        }
        if plno {
            odstavec(
                ui,
                t!(
                    "Nejvýše 10 záchytných fotek. Pro přidání další nejprve jednu odeberte.",
                    "The limit is 10 keyframes. Remove one before adding another."
                ),
            );
        }
        delitko(ui);
        for (j, &i) in klice.iter().enumerate() {
            let nazev = format!("{}. {}", j + 1, self.nazev_fotky(i));
            ui.horizontal(|ui| {
                let (r, o) = ui.allocate_exact_size(
                    vec2((ui.available_width() - 40.).max(0.), RADEK),
                    Sense::click(),
                );
                let vybrana = i == ted;
                let vypln = if vybrana {
                    PRVEK_VYBRANY
                } else if o.hovered() || o.has_focus() {
                    PRVEK_NAD
                } else {
                    PRVEK
                };
                let p = ui.painter();
                p.rect_filled(r, RADIUS, vypln);
                if vybrana {
                    p.rect_stroke(r, RADIUS, Stroke::new(1., MODRA_SVETLA), StrokeKind::Inside);
                }
                text_do(
                    p,
                    r.left_center() + vec2(10., 0.),
                    Align2::LEFT_CENTER,
                    &nazev,
                    zaklad(),
                    TEXT,
                    r.width() - 20.,
                );
                o.widget_info(|| {
                    WidgetInfo::selected(Role::Button, ui.is_enabled(), vybrana, &nazev)
                });
                if o.on_hover_text(&nazev).clicked() {
                    self.jdi(i);
                }
                if IkonaTl::nova(
                    Ikona::Krizek,
                    &tf!("Odebrat fotku {}", "Remove keyframe {}", j + 1),
                )
                .povoleno(klice.len() > 1)
                .ukaz(ui)
                .clicked()
                {
                    self.uprav(|p| {
                        p.odeber_zachytnou(i);
                    });
                }
            });
            ui.add_space(4.);
        }
    }
}
pub(super) fn cile(p: &jadro::Projekt, vyber: &std::collections::BTreeSet<usize>) -> Vec<usize> {
    p.klice
        .keys()
        .copied()
        .filter(|i| vyber.is_empty() || vyber.contains(i))
        .collect()
}
