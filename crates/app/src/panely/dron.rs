use super::upravy::{posuvnik_s_popisem, prepinac_s_id, sekce_se_stavem};
use crate::aplikace::{Aplikace, neklid_obrazu};
use crate::prvky::*;
use crate::vzhled::pocet;
use eframe::egui::Ui;
use jadro::{RezimStabilizace, Stabilizace, t, tf};
use stroj::Uloha;

impl Aplikace {
    pub(super) fn sekce_dronu(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let upraveno = p.stabilizace.is_some();
        let aktivni = p
            .stabilizace
            .as_ref()
            .is_some_and(|s| s.zapnuto && p.pohyb_zmeren());
        if sekce_se_stavem(
            ui,
            "Dron",
            t!("Stabilizace", "Stabilization"),
            false,
            (aktivni, upraveno),
            |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                self.obsah_dronu(ui);
            },
        ) {
            self.zrus_mereni_pohybu();
            self.uprav(|p| p.stabilizace = None);
        }
    }

    fn obsah_dronu(&mut self, ui: &mut Ui) {
        if self.meri_pohyb.is_some()
            && self.prubeh_ui(ui, Uloha::Stabilizace, t!("Zrušit", "Cancel"))
        {
            return;
        }
        let Some(p) = self.projekt() else { return };
        let puvodni = p.stabilizace.as_ref();
        let vychozi = Stabilizace::default();
        let mut s = puvodni.cloned().unwrap_or_default();
        let w = ui.available_width();
        let zmereno = p.pohyb_zmeren();
        if zmereno {
            if !s.zapnuto && self.kontrola_dronu().is_some_and(|k| k.klidny) {
                odstavec(
                    ui,
                    t!(
                        "Záběr je klidný, vyrovnání nepotřebuje.",
                        "The shot is steady; it needs no stabilization."
                    ),
                );
            }
            zaskrtnuti(
                ui,
                &mut s.zapnuto,
                t!("Vyrovnání zapnuté", "Stabilization on"),
            );
        } else if puvodni.is_some() {
            odstavec(
                ui,
                t!(
                    "Snímky se změnily, změřte pohyb znovu.",
                    "The frames changed. Measure motion again."
                ),
            );
        } else {
            odstavec(
                ui,
                t!(
                    "Vyrovná natáčení, posuny a zkreslení. Pomůže i stativu ve větru a kolejnici. Aplikace sama pozná, jestli kamera stála, nebo jela.",
                    "Corrects rotation, drift, and distortion. It also helps with a tripod in the wind and a slider. The app detects whether the camera was still or moving."
                ),
            );
        }

        if puvodni.is_some() {
            prepinac_s_id(
                ui,
                "Let",
                t!("Pohyb kamery", "Camera motion"),
                &mut s.rezim,
                &[
                    (RezimStabilizace::Zamknout, t!("Kamera stojí", "Still")),
                    (RezimStabilizace::Plynule, t!("Kamera jede", "Moving")),
                ],
                w,
            );
        }

        let mut dalsi_misto = None;
        if let Some(m) = s.mereni.as_ref().filter(|_| zmereno) {
            let procenta = Rozsah {
                jednotka: " %",
                ..Rozsah::KLADNY
            };
            posuvnik_s_popisem(
                ui,
                "SilaDronu",
                t!("Síla", "Strength"),
                &mut s.sila,
                Rozsah {
                    vychozi: vychozi.sila,
                    ..procenta
                },
                None,
            );
            if s.rezim == RezimStabilizace::Plynule {
                posuvnik_s_popisem(
                    ui,
                    "PlynulostDronu",
                    t!("Plynulost", "Smoothness"),
                    &mut s.plynulost,
                    Rozsah {
                        od: 5.,
                        do_: 200.,
                        vychozi: vychozi.plynulost,
                        jednotka: t!(" sn.", " fr"),
                        ..Rozsah::KLADNY
                    },
                    None,
                );
            }
            let mut zoom = s.max_priblizeni * 100.;
            posuvnik_s_popisem(
                ui,
                "PriblizeniDronu",
                t!("Max. přiblížení", "Maximum zoom"),
                &mut zoom,
                Rozsah {
                    od: 100.,
                    do_: 200.,
                    vychozi: vychozi.max_priblizeni * 100.,
                    ..procenta
                },
                None,
            );
            if zoom != s.max_priblizeni * 100. {
                s.max_priblizeni = zoom / 100.;
            }
            let zkresleni = s.zkresleni;
            posuvnik_s_popisem(
                ui,
                "ZkresleniDronu",
                t!("Zkreslení", "Lens distortion"),
                &mut s.zkresleni,
                Rozsah::STO,
                None,
            );
            if s.zkresleni != zkresleni {
                s.zkresleni_auto = false;
            }
            zaskrtnuti(
                ui,
                &mut s.dokresleni,
                t!("Dokreslit okraje", "Fill in edges"),
            );
            if let stroj::StavDokresleni::Uceni(q) = self.stroj.stav_dokresleni() {
                let x = (100. * q.podil()).round() as u32;
                odstavec(
                    ui,
                    tf!(
                        "Učím se záběr pro dokreslení… {x} %",
                        "Learning the shot to fill in edges… {x}%"
                    ),
                );
            }
            if let Some(plan) = self.plan_dronu() {
                let (n, nejvic) = self.okraje_dronu();
                if !s.dokresleni || plan.okraje.is_empty() {
                    let zoom = (plan.priblizeni_bez_dokresleni * 100.).round() as u32;
                    odstavec(
                        ui,
                        tf!(
                            "Obraz je přiblížený na {zoom} %.",
                            "The image is zoomed to {zoom}%."
                        ),
                    );
                } else if n == 0 {
                    odstavec(
                        ui,
                        t!(
                            "Nic nechybí, dokreslovat není třeba.",
                            "Nothing is missing, so nothing needs filling in."
                        ),
                    );
                } else {
                    odstavec(
                        ui,
                        t!(
                            crate::platforma(
                                "Chybějící okraj se doplní ze sousedních snímků, zbytek domaluje vlastní AI v tomto Macu. Obraz zůstane celý.",
                                "Chybějící okraj se doplní ze sousedních snímků, zbytek domaluje vlastní AI v tomto počítači. Obraz zůstane celý."
                            ),
                            crate::platforma(
                                "Missing edges come from neighboring frames and the app’s own AI on this Mac paints the rest. The picture stays whole.",
                                "Missing edges come from neighboring frames and the app’s own AI on this PC paints the rest. The picture stays whole."
                            )
                        ),
                    );
                    let snimky = pocet(n, ["snímku", "snímcích", "snímcích"], ["frame", "frames"]);
                    let nejvic = (nejvic * 100.).round() as u32;
                    udaj(
                        ui,
                        t!("Dokresluje se", "Filled in"),
                        &tf!(
                            "na {snimky}, nejvíc {nejvic} % strany",
                            "on {snimky}, up to {nejvic}% of a side"
                        ),
                    );
                }
                if s.zapnuto
                    && let Some(k) = self.kontrola_dronu()
                {
                    if k.zhorsuje() {
                        odstavec(
                            ui,
                            t!(
                                "S tímto nastavením je obraz neklidnější než původní záběr. Zkuste nižší sílu nebo vyšší plynulost.",
                                "With these settings, the image is shakier than the original footage. Try lower strength or higher smoothness."
                            ),
                        );
                    } else if k.po < k.pred {
                        odstavec(ui, neklid_obrazu(k));
                    }
                    if let Some(&prvni) = k.mista.first() {
                        let n = k.mista.len();
                        odstavec(
                            ui,
                            if n == 1 {
                                t!(
                                    "Obraz ještě cukne na 1 místě.",
                                    "The image still jerks in 1 spot."
                                )
                                .into()
                            } else {
                                tf!(
                                    "Obraz ještě cukne na {n} místech.",
                                    "The image still jerks in {n} spots."
                                )
                            },
                        );
                        if Tl::nove(t!("Ukázat další místo", "Show next spot"))
                            .sirka(w)
                            .ukaz(ui)
                            .clicked()
                        {
                            dalsi_misto = Some(
                                k.mista
                                    .iter()
                                    .copied()
                                    .find(|&i| i > self.pohled.snimek)
                                    .unwrap_or(prvni),
                            );
                        }
                    }
                }
                if s.sila - plan.sila > 1. {
                    let sila = plan.sila.round() as u32;
                    odstavec(
                        ui,
                        tf!(
                            "Povolené přiblížení stačí jen na {sila} % síly. Zvyšte ho, nebo sílu snižte.",
                            "The zoom limit allows only {sila}% strength. Raise the limit or lower the strength."
                        ),
                    );
                    if s.rezim == RezimStabilizace::Zamknout {
                        odstavec(
                            ui,
                            t!(
                                "Kamera se během záběru hodně posouvá. Zkuste volbu Kamera jede.",
                                "The camera moves a lot in this footage. Try Moving."
                            ),
                        );
                    }
                }
            }
            let odhady = m
                .pozy
                .iter()
                .zip(&p.snimky)
                .filter(|(p, s)| p.odhad && !s.vynechan)
                .count();
            if odhady > 0 {
                let snimky = pocet(odhady, ["snímek", "snímky", "snímků"], ["frame", "frames"]);
                let sloveso = match odhady {
                    1 => "nešel",
                    2..=4 => "nešly",
                    _ => "nešlo",
                };
                odstavec(
                    ui,
                    tf!(
                        "{snimky} {sloveso} změřit. Pohyb se dopočítal ze sousedů.",
                        "{snimky} could not be measured. Motion was estimated from neighboring frames."
                    ),
                );
            }
            if (s.zkresleni - m.zkresleni).abs() > 1. {
                odstavec(
                    ui,
                    t!(
                        "Po změně zkreslení změřte pohyb znovu.",
                        "Measure motion again after changing distortion."
                    ),
                );
            }
        }

        let tl = if zmereno {
            Tl::nove(t!("Změřit znovu", "Measure again"))
        } else {
            Tl::hlavni(t!("Vyrovnat roztřesený záběr", "Stabilize shaky footage"))
        };
        let spustit = tl
            .sirka(w)
            .povoleno(self.lze_zmerit_pohyb())
            .ukaz(ui)
            .clicked();
        if puvodni.is_some_and(|p| *p != s) {
            self.uprav(|p| p.stabilizace = Some(s));
        }
        if let Some(i) = dalsi_misto {
            self.jdi(i);
        }
        if spustit {
            self.zmer_pohyb();
        }
    }
}
