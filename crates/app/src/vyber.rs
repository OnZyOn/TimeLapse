//! Dialogy souborů bez čekání. Synchronní panel uvnitř smyčky událostí aplikaci shodí,
//! když do něj uživatel přetáhne soubory, proto se výsledek vyzvedne až v dalším snímku.
use crate::aplikace::{Aplikace, Dalsi};
use crate::dialogy::Dialog;
use crate::soubory::je_projekt;
use eframe::egui;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

/// Na co se právě ptáme.
#[derive(Clone, Debug, PartialEq)]
pub enum Vyber {
    Fotografie,
    Projekt,
    Ulozit(Dalsi),
    ChybejiciFotky,
    SlozkaExportu,
    Snimek(usize),
}

type Budouci = Pin<Box<dyn Future<Output = Option<rfd::FileHandle>>>>;

pub(crate) struct Cekajici {
    vyber: Vyber,
    /// Pořadí projektu při otevření dialogu. Jinému projektu výsledek nepatří.
    projekt: u64,
    dialog: Option<rfd::AsyncFileDialog>,
    budouci: Option<Budouci>,
}

struct Probud(egui::Context);
impl Wake for Probud {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

impl Aplikace {
    /// Dialog, na jehož výsledek se čeká.
    pub fn ceka_na_vyber(&self) -> Option<&Vyber> {
        self.vyber.as_ref().map(|c| &c.vyber)
    }

    /// Požádá o dialog. Dokud je jeden otevřený, další se ignoruje.
    pub(crate) fn zadej_vyber(&mut self, vyber: Vyber, dialog: rfd::AsyncFileDialog) {
        if self.vyber.is_none() {
            self.vyber = Some(Cekajici {
                vyber,
                projekt: self.poradi_projektu,
                dialog: Some(dialog),
                budouci: None,
            });
            self.ctx.request_repaint();
        }
    }

    /// Otevře požadovaný dialog nad oknem aplikace.
    pub(crate) fn spust_vyber(&mut self, okno: &eframe::Frame) {
        if self.bez_dialogu {
            return;
        }
        let Some(c) = &mut self.vyber else { return };
        let Some(d) = c.dialog.take() else { return };
        let d = d.set_parent(okno);
        c.budouci = Some(match c.vyber {
            Vyber::Fotografie | Vyber::ChybejiciFotky | Vyber::SlozkaExportu => {
                Box::pin(d.pick_folder())
            }
            Vyber::Ulozit(_) | Vyber::Snimek(_) => Box::pin(d.save_file()),
            #[cfg(windows)]
            Vyber::Projekt => Box::pin(d.pick_folder()),
            #[cfg(unix)]
            Vyber::Projekt => Box::pin(d.pick_file_or_folder()),
        });
        // První dotaz na výsledek teprve zaregistruje probuzení.
        self.ctx.request_repaint();
    }

    pub(crate) fn over_vyber(&mut self) {
        let Some(b) = self.vyber.as_mut().and_then(|c| c.budouci.as_mut()) else {
            return;
        };
        let waker = Waker::from(Arc::new(Probud(self.ctx.clone())));
        if let Poll::Ready(v) = b.as_mut().poll(&mut Context::from_waker(&waker)) {
            self.dokonci_vyber(v.map(|f| f.path().to_path_buf()));
        }
    }

    /// Pokračuje v akci, která se ptala. `None` znamená zrušený dialog.
    pub fn dokonci_vyber(&mut self, cesta: Option<PathBuf>) {
        let Some(c) = self.vyber.take() else { return };
        self.ctx.request_repaint();
        let Some(cesta) = cesta else { return };
        if c.projekt != self.poradi_projektu {
            return;
        }
        match c.vyber {
            Vyber::Fotografie => self.prijmi(vec![cesta]),
            Vyber::Projekt if je_projekt(&cesta) => self.prejdi(Dalsi::Otevrit(cesta)),
            Vyber::Projekt => self.chyba(jadro::t!(
                "Vybraná složka není projekt TimeLapse.",
                "The selected folder isn’t a TimeLapse project."
            )),
            Vyber::Ulozit(dalsi) => {
                self.uloz_na_cestu(&cesta, dalsi);
            }
            Vyber::ChybejiciFotky => {
                self.presmeruj(&cesta);
                if matches!(self.dialog, Some(Dialog::Chybejici))
                    && self.projekt().is_some_and(|p| p.chybejici().is_empty())
                {
                    self.dialog = None;
                }
            }
            Vyber::SlozkaExportu => {
                self.nastaveni.slozka_exportu = Some(cesta);
                self.nastaveni.uloz(&self.prostredi);
            }
            Vyber::Snimek(i) => self.uloz_snimek_do(i, cesta),
        }
    }

    /// Během dialogu okno nereaguje na klávesy ani na přetažené soubory.
    pub(crate) fn zahod_vstup_pri_vyberu(&self, ctx: &egui::Context) {
        if self.vyber.is_some() {
            ctx.input_mut(|i| {
                use egui::Event::*;
                i.events
                    .retain(|e| !matches!(e, Key { .. } | Text(_) | Copy | Cut | Paste(_)));
                i.raw.dropped_files.clear();
                i.raw.hovered_files.clear();
            });
        }
    }

    /// Neviditelná vrstva nad vším, aby klikání během dialogu nic neměnilo.
    pub(crate) fn blokuj_pri_vyberu(&self) {
        if self.vyber.is_some() {
            let o = egui::Modal::new(egui::Id::unique("cekani_na_vyber"))
                .backdrop_color(egui::Color32::TRANSPARENT)
                .frame(egui::Frame::NONE)
                .show(&self.ctx, |_| {});
            self.ctx.move_to_top(o.response.layer_id);
        }
    }
}
