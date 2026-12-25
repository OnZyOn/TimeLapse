//! Výběr vzorových fotek.
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::prvky::*;
use crate::vzhled::{PRVEK, RADIUS};
use eframe::egui::{self, Ui};
use jadro::{t, tf};
impl Aplikace {
    pub fn oznacene(&self) -> Vec<usize> {
        self.osa.vyber().range(..self.n()).copied().collect()
    }

    pub fn vzorove_pro_ai(&self) -> Vec<usize> {
        let mut vyber = self.oznacene();
        let i = self.pohled.snimek;
        if vyber.is_empty()
            && self
                .projekt()
                .is_some_and(|p| p.klice.len() >= 2 && p.klice.contains_key(&i))
        {
            vyber.push(i);
        }
        vyber
    }

    pub(crate) fn oznac_vzorove(&mut self, vyber: &[usize]) {
        let Some(p) = self.projekt() else { return };
        let nove: Vec<_> = vyber
            .iter()
            .copied()
            .filter(|i| *i < p.snimky.len() && !p.klice.contains_key(i))
            .map(|i| (i, p.upravy(i)))
            .collect();
        if !nove.is_empty() {
            self.uprav(|p| p.klice.extend(nove));
        }
    }

    pub(super) fn karta_oznacenych(&mut self, ui: &mut Ui) {
        egui::Frame::new()
            .fill(PRVEK.gamma_multiply(0.45))
            .corner_radius(RADIUS)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                self.obsah_vzorovych(ui);
            });
    }

    fn obsah_vzorovych(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let i = self.pohled.snimek;
        let n = self.n();
        let k = p.klice.len();
        let vzor = p.klice.contains_key(&i);
        let w = ui.available_width();
        nadpis(ui, t!("Vzorové fotky", "Reference photos"));
        if k < 2 {
            odstavec(
                ui,
                t!(
                    "Úpravy platí pro celou sekvenci.",
                    "Edits apply to the whole sequence."
                ),
            );
            if Tl::nove(t!(
                "Měnit úpravy v průběhu videa…",
                "Vary edits throughout the video…"
            ))
            .sirka(w)
            .povoleno(n > 1)
            .ukaz(ui)
            .clicked()
            {
                self.dialog = Some(Dialog::Pruvodce { pocet: n.min(5) });
            }
            return;
        }

        odstavec(
            ui,
            t!(
                "Mezi vzorovými fotkami se úpravy plynule mění.",
                "Edits blend smoothly between reference photos."
            ),
        );
        if vzor {
            let j = p.klice.range(..=i).count();
            odstavec(
                ui,
                tf!("Vzorová fotka {j} z {k}", "Reference photo {j} of {k}"),
            );
        } else {
            odstavec(
                ui,
                t!(
                    "Tahle fotka se dopočítává ze sousedních vzorových. Úpravou se stane vzorovou.",
                    "Calculated from nearby references. Editing makes this photo a reference."
                ),
            );
        }
        ui.horizontal(|ui| {
            let sirka = (w - ui.spacing().item_spacing.x) / 2.;
            for (vpred, popis) in [
                (false, t!("← Předchozí", "← Previous")),
                (true, t!("Další →", "Next →")),
            ] {
                let cil = self.sousedni_klic(vpred);
                if Tl::nove(popis)
                    .sirka(sirka)
                    .povoleno(cil.is_some())
                    .ukaz(ui)
                    .clicked()
                    && let Some(j) = cil
                {
                    self.jdi(j);
                }
            }
        });
        if Tl::nove(t!("Upravit pomocí AI", "Edit with AI"))
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            self.pohled.asistent = true;
        }
    }
}
