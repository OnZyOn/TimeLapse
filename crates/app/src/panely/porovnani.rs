use crate::aplikace::{Aplikace, Krok};
use crate::prvky::{Tl, nadpis};
use crate::vzhled::OKRAJ;
use eframe::egui::{Rect, Ui, UiBuilder, pos2, vec2};

#[derive(Debug)]
pub struct Porovnani {
    poloha: f32,
}

impl Default for Porovnani {
    fn default() -> Self {
        Self { poloha: 0.5 }
    }
}

impl Porovnani {
    pub fn poloha(&self) -> f32 {
        self.poloha
    }

    pub fn posun_carou(&mut self, poloha: f32) {
        if poloha.is_finite() {
            self.poloha = poloha.clamp(0., 1.);
        }
    }
}

impl Aplikace {
    pub fn otevri_porovnani(&mut self) {
        if self.n() == 0 || self.pohled.porovnani.is_some() {
            return;
        }
        if self.pohled.orez.is_some() {
            self.nastav_krok(Krok::Upravy);
        }
        self.asist.ukaz_navrh = false;
        self.pohled.porovnani = Some(Porovnani::default());
        self.ctx.request_repaint();
    }

    pub fn zavri_porovnani(&mut self) {
        if self.pohled.porovnani.take().is_some() {
            self.pohled.hraje = None;
            self.nahled.uvolni_porovnani(self.rs.as_ref());
            if self.pohled.krok == Krok::Upravy && self.n() > 0 {
                // Úpravy smějí měnit jen záchytné fotky, porovnání ukazuje i ostatní.
                self.jdi(self.pohled.snimek);
            }
            self.ctx.request_repaint();
        }
    }

    pub(crate) fn panel_porovnani(&mut self, ui: &mut Ui) {
        let r = ui.max_rect().shrink2(vec2(OKRAJ, 12.));
        let mut telo = ui.new_child(
            UiBuilder::new()
                .id_salt("porovnani")
                .max_rect(Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 48.))),
        );
        nadpis(
            &mut telo,
            jadro::t!("Porovnání před a po", "Before and after"),
        );
        telo.add_space(12.);
        telo.label(jadro::t!(
            "Tažením čáry porovnejte původní snímek s výsledkem.",
            "Drag the divider to compare the original frame with the result."
        ));
        telo.add_space(12.);
        if let Some(o) = &self.otevreny
            && self.deflicker_plati().is_some()
            && let (Some(a), Some(b)) = (o.bok.rms_pred, o.bok.rms_po)
        {
            super::deflicker::vysledek(&mut telo, a, b);
            telo.add_space(12.);
        }
        if telo
            .button(jadro::t!("Upravit ručně", "Edit manually"))
            .clicked()
        {
            self.nastav_krok(Krok::Upravy);
        }
        let mut pata = ui.new_child(
            UiBuilder::new()
                .id_salt("pata_porovnani")
                .max_rect(Rect::from_min_max(pos2(r.left(), r.bottom() - 36.), r.max)),
        );
        if Tl::hlavni(jadro::t!("Dál: export", "Next: export"))
            .sirka(r.width())
            .vyska(36.)
            .ukaz(&mut pata)
            .clicked()
        {
            self.nastav_krok(Krok::Export);
        }
    }
}
