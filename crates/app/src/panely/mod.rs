//! Pravý panel: podle kroku nahoře, nebo asistent.
pub mod asistent;
mod deflicker;
mod dron;
pub mod export;
mod hdr;
mod import;
mod masky;
mod tonovani;
mod upravy;
mod vzorove;
pub(crate) use hdr::stejne_skupiny;
pub use hdr::{volba_delky, volba_stredu};
pub use masky::Nastroj;

use crate::aplikace::{Aplikace, Krok};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{self, Rect, Stroke, Ui, pos2};
use std::sync::Arc;

type Histogram = Arc<[[u32; 256]; 4]>;

#[derive(Default)]
pub struct Panel {
    pub export: export::Stav,
    pub hdr: Option<usize>,
    pub mezipamet: Option<(Option<u64>, crate::prace::Prace<u64>)>,
    pub usek_od: Option<usize>,
    pub histogram: Option<Histogram>,
    pub histogram_klic: Option<(usize, (u64, u64))>,
}

/// Výška pevné spodní části panelu.
const PATA: f32 = 60.;

impl Aplikace {
    fn chybi_deflicker(&self) -> bool {
        self.projekt()
            .is_some_and(|p| p.deflicker.zapnuto && p.snimky.len() > 1)
            && self.deflicker_plati() != Some(true)
    }

    pub(super) fn dalsi_krok(&mut self, ui: &mut Ui) {
        let (popis, krok) = if self.chybi_deflicker() {
            (
                jadro::t!("Dál: odstranit blikání", "Next: remove flicker"),
                Krok::Deflicker,
            )
        } else {
            (jadro::t!("Dál: export", "Next: export"), Krok::Export)
        };
        if Tl::hlavni(popis)
            .sirka(ui.available_width())
            .vyska(36.)
            .ukaz(ui)
            .clicked()
        {
            self.nastav_krok(krok);
        }
    }

    pub fn pravy_panel(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let mut hlava = ui.new_child(egui::UiBuilder::new().id_salt("zalozky").max_rect(
            Rect::from_min_max(
                pos2(r.left() + OKRAJ, r.top() + 6.),
                pos2(r.right() - OKRAJ, r.top() + 40.),
            ),
        ));
        let mut asistent = self.pohled.asistent;
        let w = hlava.available_width();
        if prepinac(
            &mut hlava,
            "Panel",
            &mut asistent,
            &[
                (false, self.pohled.krok.nazev()),
                (true, jadro::t!("Asistent", "Assistant")),
            ],
            w,
        ) {
            self.pohled.asistent = asistent;
            self.pohled.orez = None;
        }
        ui.painter()
            .hline(r.x_range(), r.top() + 39.5, Stroke::new(1., LINKA));
        let pata = !self.pohled.asistent && matches!(self.pohled.krok, Krok::Export | Krok::Upravy);
        let dve_rady = (self.pohled.krok == Krok::Upravy && self.pohled.orez.is_none())
            || (self.pohled.krok == Krok::Export && self.nabidnout_blikani());
        let konec = r.bottom()
            - if !pata {
                0.
            } else if self.pohled.krok == Krok::Upravy
                && self.pohled.orez.is_none()
                && self.projekt().is_some_and(|p| p.klice.len() >= 2)
            {
                PATA + 92.
            } else if dve_rady {
                PATA + 48.
            } else {
                PATA
            };
        let telo = Rect::from_min_max(pos2(r.left() + 1., r.top() + 40.), pos2(r.right(), konec));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("telo").max_rect(telo));
        let klic = if self.pohled.asistent {
            9
        } else if self.pohled.krok == Krok::Export && self.panel.export.ceka_na_blikani() {
            10 // Průběh se zrušením ukážeme i při posunu nastavení dolů.
        } else {
            self.pohled.krok as u8
        };
        egui::ScrollArea::vertical()
            .id_salt(("panel", klic))
            .auto_shrink(false)
            .show(&mut u, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: OKRAJ as i8 - 1,
                        right: OKRAJ as i8,
                        top: 12,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.set_width(ui.available_width());
                        match (self.pohled.asistent, self.pohled.krok) {
                            (true, _) => self.panel_asistent(ui),
                            (_, Krok::Import) => self.panel_import(ui),
                            (_, Krok::Hdr) => self.panel_hdr(ui),
                            (_, Krok::Upravy) => self.panel_upravy(ui),
                            (_, Krok::Deflicker) => self.panel_deflicker(ui),
                            (_, Krok::Export) => self.panel_export(ui),
                        }
                    });
            });
        if pata {
            let c = Rect::from_min_max(pos2(r.left(), konec), r.max);
            ui.painter()
                .hline(c.x_range(), c.top() + 0.5, Stroke::new(1., LINKA));
            let mut u = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("pata")
                    .max_rect(c.shrink2(egui::vec2(OKRAJ, 12.)))
                    .layout(if self.pohled.krok == Krok::Export {
                        egui::Layout::top_down(egui::Align::Min)
                    } else {
                        egui::Layout::left_to_right(egui::Align::Center)
                    }),
            );
            match self.pohled.krok {
                Krok::Export => self.pata_exportu(&mut u, dve_rady),
                _ => self.pata_uprav(&mut u),
            }
        }
    }
}

pub(crate) fn prepinac_s_popisem<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    klic: &str,
    nazev: &str,
    hodnota: &mut T,
    volby: &[(T, &str)],
    sirka: f32,
) -> bool {
    let zmena = crate::prvky::prepinac(ui, klic, hodnota, volby, sirka);
    if klic != nazev {
        let id = ui.make_persistent_id(("prepinac", klic));
        for (i, (_, popis)) in volby.iter().enumerate() {
            ui.ctx().accesskit_node_builder(id.with(i), |uzel| {
                uzel.set_label(format!("{nazev}: {popis}"));
            });
        }
    }
    zmena
}
