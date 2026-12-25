use super::upravy::posuvnik_s_popisem;
use crate::aplikace::{Aplikace, neklid_obrazu};
use crate::prvky::*;
use crate::vzhled::pocet;
use eframe::egui::Ui;
use jadro::{RezimStabilizace, Stabilizace, t, tf};
use stroj::Uloha;

impl Aplikace {
    pub(super) fn obsah_dronu(&mut self, ui: &mut Ui) {
        if self.meri_pohyb.is_some()
            && self.prubeh_ui(ui, Uloha::Stabilizace, t!("Zrušit", "Cancel"))
        {
            return;
        }
        let Some(p) = self.projekt() else { return };
        let Some(puvodni) = p.stabilizace.as_ref().filter(|s| s.zapnuto) else {
            return;
        };
        let vychozi = Stabilizace::default();
        let mut s = puvodni.clone();
        let w = ui.available_width();
        let zmereno = p.pohyb_zmeren();
        if !zmereno {
            if puvodni.mereni.is_some() {
                odstavec(
                    ui,
                    t!(
                        "Snímky se změnily, změřte pohyb znovu.",
                        "Frames changed; measure motion again."
                    ),
                );
            }
            odstavec(
                ui,
                t!(
                    "Pohyb ještě není změřený.",
                    "Motion has not been measured yet."
                ),
            );
        }
        let dron = s.profil_zaberu() == jadro::ProfilZaberu::Dron;
        let mut znovu = false;
        if dron {
            zaskrtnuti(
                ui,
                &mut s.dokresleni,
                t!("Dokreslit okraje pomocí AI", "Fill in edges with AI"),
            );
            let mut narovnat = s.zkresleni_auto || s.zkresleni != 0.;
            if zaskrtnuti(ui, &mut narovnat, t!("Narovnat obraz", "Straighten image")).changed() {
                s.zkresleni_auto = narovnat;
                s.zkresleni = 0.;
                znovu = narovnat;
            }
        }

        let mut dalsi_misto = None;
        let otocky = if dron && zmereno && self.otocky_nepomohly != s.mereni {
            p.rychle_otocky()
        } else {
            Vec::new()
        };
        let mut doplnit = false;
        let (velke, vystrizene) = if dron && zmereno {
            (p.velke_otocky(), p.vystrizene_otocky())
        } else {
            Default::default()
        };
        let mut vynechat = None;
        if let Some(m) = s.mereni.as_ref().filter(|_| zmereno) {
            ui.add_space(8.);
            sekce(ui, t!("Upřesnit", "Advanced"), false, false, |ui| {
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
            });
            if dron {
                let zkresleni = s.zkresleni;
                posuvnik_s_popisem(
                    ui,
                    "ZkresleniDronu",
                    t!("Ruční zkreslení", "Manual distortion"),
                    &mut s.zkresleni,
                    Rozsah::STO,
                    None,
                );
                if s.zkresleni != zkresleni {
                    s.zkresleni_auto = false;
                    znovu = false;
                }
            }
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
                                "Chybějící okraj se doplní ze sousedních snímků, zbytek domaluje vlastní AI v tomto Macu.",
                                "Chybějící okraj se doplní ze sousedních snímků, zbytek domaluje vlastní AI v tomto počítači."
                            ),
                            crate::platforma(
                                "Missing edges come from neighboring frames and the app’s own AI on this Mac paints the rest.",
                                "Missing edges come from neighboring frames and the app’s own AI on this PC paints the rest."
                            )
                        ),
                    );
                    let snimky = pocet(n, ["snímku", "snímcích", "snímcích"], ["frame", "frames"]);
                    let nejvic = (nejvic * 100.).round() as u32;
                    let zoom = (plan.priblizeni * 100.).round() as u32;
                    if zoom > 100 {
                        udaj(ui, t!("Přiblížení", "Zoom"), &format!("{zoom} %"));
                    }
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
                                "Kamera se během záběru hodně posouvá. Zkuste profil Kolejnice.",
                                "The camera moves a lot in this footage. Try the Slider profile."
                            ),
                        );
                    }
                }
            }
            if !velke.is_empty() {
                let mista = pocet(
                    velke.len(),
                    ["místě", "místech", "místech"],
                    ["spot", "spots"],
                );
                let snimky = pocet(
                    velke.iter().map(ExactSizeIterator::len).sum(),
                    ["snímek", "snímky", "snímků"],
                    ["frame", "frames"],
                );
                let (tl, text) = if velke.len() == 1 {
                    (
                        t!("Vystřihnout otočku", "Cut out the turn"),
                        tf!(
                            "Dron se na {mista} prudce otočí jinam. Tato část ({snimky}) by ve videu rušila.",
                            "The drone turns sharply away in {mista}. This part ({snimky}) would disrupt the video."
                        ),
                    )
                } else {
                    (
                        t!("Vystřihnout otočky", "Cut out the turns"),
                        tf!(
                            "Dron se na {mista} prudce otočí jinam. Tyto části ({snimky}) by ve videu rušily.",
                            "The drone turns sharply away in {mista}. These parts ({snimky}) would disrupt the video."
                        ),
                    )
                };
                odstavec(ui, text);
                ui.add_space(6.);
                if Tl::nove(tl).sirka(w).ukaz(ui).clicked() {
                    vynechat = Some((velke.clone(), true));
                }
                ui.add_space(6.);
            }
            if !vystrizene.is_empty() {
                let n: usize = vystrizene.iter().map(ExactSizeIterator::len).sum();
                let snimky = pocet(n, ["snímek", "snímky", "snímků"], ["frame", "frames"]);
                odstavec(
                    ui,
                    tf!(
                        "Z videa jsou vystřižené prudké otočky: {snimky}.",
                        "Sharp turns are cut out of the video: {snimky}."
                    ),
                );
                ui.add_space(6.);
                if Tl::nove(t!("Vrátit do videa", "Restore to video"))
                    .sirka(w)
                    .ukaz(ui)
                    .clicked()
                {
                    vynechat = Some((vystrizene.clone(), false));
                }
                ui.add_space(6.);
            }
            if !otocky.is_empty() {
                let mista = pocet(
                    otocky.len(),
                    ["místě", "místech", "místech"],
                    ["spot", "spots"],
                );
                let snimky = pocet(
                    otocky.iter().map(|o| o.1).sum(),
                    ["snímku", "snímků", "snímků"],
                    ["frame", "frames"],
                );
                odstavec(
                    ui,
                    tf!(
                        "Dron se na {mista} prudce otočí. Vložením {snimky} se otočka zpomalí a obraz tolik neskočí.",
                        "The drone turns sharply in {mista}. Adding {snimky} slows the turn so the image jumps less."
                    ),
                );
                ui.add_space(6.);
                doplnit = Tl::nove(t!("Dopočítat otočky", "Smooth sharp turns"))
                    .sirka(w)
                    .povoleno(self.lze_zmerit_pohyb())
                    .ukaz(ui)
                    .clicked();
                ui.add_space(6.);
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
            if dron && (s.zkresleni - m.zkresleni).abs() > 1. {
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
        if *puvodni != s {
            self.uprav(|p| p.stabilizace = Some(s));
        }
        if let Some(i) = dalsi_misto {
            self.jdi(i);
        }
        if let Some((rozsahy, v)) = vynechat {
            self.uprav(|p| {
                for r in rozsahy {
                    p.snimky[r].iter_mut().for_each(|s| s.vynechan = v);
                }
            });
        }
        if doplnit {
            self.dopocitej_otocky(&otocky);
        } else if spustit || znovu {
            self.zmer_pohyb();
        }
    }
}
