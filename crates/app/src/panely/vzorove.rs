//! Výběr vzorových fotek a dopočet sekvence.
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{self, Ui};
use jadro::{t, tf};
use stroj::Uloha;

fn poznamka_k_vzoru(k: usize, vzor: bool) -> Option<&'static str> {
    match (k, vzor) {
        (0, _) | (1, true) => Some(t!(
            "Jediný vzor platí pro všechny fotky.",
            "One reference applies to all photos."
        )),
        (1, false) => Some(t!(
            "Úpravou vznikne druhá vzorová fotka, ostatní mezi nimi plynule přejdou.",
            "Editing adds a second reference; photos between them will blend."
        )),
        _ => None,
    }
}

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
        let zapnuto = p.deflicker.zapnuto;
        let vyber = self.oznacene();
        let w = ui.available_width();
        nadpis(
            ui,
            t!("Vzorové fotky (klíče)", "Reference photos (keyframes)"),
        );
        if !vyber.is_empty() {
            if vyber.contains(&i) {
                let fotky = pocet(
                    vyber.len(),
                    ["označenou fotku", "označené fotky", "označených fotek"],
                    ["selected photo", "selected photos"],
                );
                odstavec(ui, tf!("Upravujete {fotky}", "Editing {fotky}"));
                if vyber.len() == 1
                    && let Some(text) = poznamka_k_vzoru(k, vzor)
                {
                    odstavec(ui, text);
                }
            } else {
                odstavec(
                    ui,
                    t!(
                        "Aktuální fotka je mimo výběr. AI upraví výběr.",
                        "Editing outside the selection. AI uses the selection."
                    ),
                );
            }
            if vyber.iter().any(|j| !p.klice.contains_key(j))
                && Tl::nove(t!("Označit jako vzorové", "Mark as references"))
                    .sirka(w)
                    .ukaz(ui)
                    .clicked()
            {
                self.oznac_vzorove(&vyber);
            }
        } else if k <= 1 {
            odstavec(
                ui,
                t!(
                    "Úpravy platí pro všechny fotky",
                    "Edits apply to all photos"
                ),
            );
            odstavec(
                ui,
                t!(
                    "Fotky označíte klepnutím s ⌘ v pásu nebo tabulce.",
                    "⌘-click photos in the filmstrip or table to select them."
                ),
            );
            if Tl::nove(t!("Vybrat vzorové automaticky", "Pick automatically"))
                .sirka(w)
                .povoleno(n > 1)
                .ukaz(ui)
                .clicked()
            {
                self.dialog = Some(Dialog::Pruvodce { pocet: n.min(5) });
            }
        } else {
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
        }
        let popis_ai = if vyber.is_empty() && !vzor {
            t!(
                "Upravit pomocí AI (celá sekvence)",
                "Edit with AI (entire sequence)"
            )
        } else {
            t!("Upravit pomocí AI", "Edit with AI")
        };
        if (!vyber.is_empty() || k > 1) && Tl::nove(popis_ai).sirka(w).ukaz(ui).clicked() {
            self.pohled.asistent = true;
        }
        if self.prubeh_ui(ui, Uloha::Deflicker, t!("Zrušit", "Cancel")) {
            return;
        }
        match self.deflicker_plati() {
            Some(true) if zapnuto && k > 0 => {
                let zbytek = n.saturating_sub(k);
                let vzory = pocet(k, ["vzoru", "vzorů", "vzorů"], ["reference", "references"]);
                odstavec(
                    ui,
                    tf!(
                        "Upraveno {zbytek} z {n} fotek podle {vzory}. Jas je vyrovnaný.",
                        "Edited {zbytek} of {n} photos using {vzory}. Brightness is even."
                    ),
                );
            }
            Some(false) => {
                odstavec(
                    ui,
                    t!(
                        "Úpravy se změnily. Spusťte dopočet znovu.",
                        "Edits changed. Run again to update."
                    ),
                );
            }
            _ => {
                odstavec(
                    ui,
                    t!(
                        "Úpravy mezi vzory plynule přecházejí a dopočet vyrovná jas.",
                        "Edits blend smoothly between references. Processing evens out brightness."
                    ),
                );
            }
        }
        if !zapnuto {
            odstavec(
                ui,
                t!(
                    "Dopočet zapne odstranění blikání.",
                    "Processing will turn on flicker removal."
                ),
            );
        }
        if Tl::hlavni(t!("Dopočítat zbytek", "Edit the rest"))
            .sirka(w)
            .povoleno(n > 1 && k > 0)
            .ukaz(ui)
            .clicked()
        {
            self.deflickeruj();
        }
    }
}

#[test]
fn vzorove_poznamka_upozorni_na_druhy_vzor() {
    assert_eq!(poznamka_k_vzoru(0, false), poznamka_k_vzoru(1, true));
    let text = poznamka_k_vzoru(1, false).unwrap();
    assert!(text.contains("druhá") || text.contains("second reference"));
    assert!(poznamka_k_vzoru(2, false).is_none());
}
