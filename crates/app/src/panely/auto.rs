//! FullAuto. Přechody jsou nezávislé na okně, síti i pracovních vláknech.
use crate::aplikace::{Aplikace, Krok};
use crate::ikony::{Ikona, kresli};
use crate::prvky::{Tl, nadpis, pruh, text, text_do, zprava};
use crate::vzhled::{
    HOTOVO, LINKA, MODRA_SVETLA, PRVEK, RADIUS, TEXT, TEXT2, TEXT3, VAROVANI, zaklad,
};
use eframe::egui::{self, Ui};
use jadro::{ProfilZaberu, Projekt, Stabilizace, t};
use std::sync::Arc;
use stroj::Uloha;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faze {
    Nacteni,
    Orez,
    Zachytne,
    Upravy,
    Rozpocet,
    Blikani,
    Pohyb,
    Porovnani,
}
use Faze::*;
const POSTUP: [Faze; 8] = [
    Nacteni, Orez, Zachytne, Upravy, Rozpocet, Blikani, Pohyb, Porovnani,
];
impl Faze {
    pub fn krok(self) -> Option<Krok> {
        Some(match self {
            Nacteni => Krok::Import,
            Orez => Krok::Orez,
            Zachytne => Krok::Zachytne,
            Upravy => Krok::Upravy,
            Rozpocet => Krok::Rozpocet,
            Blikani => Krok::Deflicker,
            Pohyb => Krok::Vyrovnani,
            Porovnani => return None,
        })
    }
    fn nazev(self) -> &'static str {
        match self {
            Nacteni => t!("Fotky a jas", "Photos and brightness"),
            Orez => t!("Ořez", "Crop"),
            Zachytne => t!("Záchytné fotky", "Keyframes"),
            Upravy => t!("Úpravy pomocí AI", "AI edits"),
            Rozpocet => t!("Rozpočítání AI", "AI interpolation"),
            Blikani => t!("Odstranění blikání", "Flicker removal"),
            Pohyb => t!("Vyrovnání", "Stabilization"),
            Porovnani => t!("Porovnání", "Comparison"),
        }
    }
}

#[derive(Default)]
pub struct FullAuto {
    aktualni: Option<Faze>,
    preskoceno: [bool; 8],
    /// Ve které fázi už se poškozené fotky nahradily. Druhé kolo nebude.
    nahrazeno: [bool; 8],
    spusteno: bool,
    pub(crate) zapisuje: bool,
    pauza: Option<String>,
    chyba: Option<String>,
    vysvetleni: String,
    chyba_nahledu: bool,
    opakovan_rozpocet: bool,
    skript_rozpoctu: bool,
    bez_mereni: bool,
    pred_merenim: Option<Arc<stroj::Krivky>>,
    sluzba: Option<asistent::Sluzba>,
}
impl FullAuto {
    pub fn novy() -> Self {
        Self {
            aktualni: Some(Nacteni),
            ..Default::default()
        }
    }
    #[cfg(test)]
    pub(crate) fn test_ceka_na_pohyb() -> Self {
        Self {
            aktualni: Some(Pohyb),
            spusteno: true,
            ..Default::default()
        }
    }
    #[cfg(test)]
    pub(crate) fn test_znovu_ceka_na_pohyb(&mut self) {
        (self.aktualni, self.spusteno) = (Some(Pohyb), true);
    }
    pub(crate) fn doplni_vysvetleni(&mut self, veta: &str) {
        if !self.vysvetleni.is_empty() {
            self.vysvetleni.push_str("\n\n");
        }
        self.vysvetleni.push_str(veta);
    }
    pub fn faze(&self) -> Option<Faze> {
        self.aktualni
    }
    pub fn bezi(&self) -> bool {
        self.aktualni.is_some() && self.pauza.is_none() && self.chyba.is_none()
    }
    pub fn preskoceno(&self, f: Faze) -> bool {
        self.preskoceno[f as usize]
    }
    pub fn dokonci(&mut self, klicu: usize) {
        if !self.bezi() {
            return;
        }
        self.spusteno = false;
        self.aktualni = POSTUP.get(self.aktualni.unwrap() as usize + 1).copied();
        if self.aktualni == Some(Rozpocet) && klicu <= 1 {
            self.bez_kroku(klicu);
        }
    }
    pub fn preskoc_stejne_upravy(&mut self, p: &Projekt) -> bool {
        if self.aktualni == Some(Rozpocet) && super::rozpocet::stejne_upravy(p) {
            self.bez_kroku(p.klice.len());
            return true;
        }
        false
    }
    pub fn opakuj_rozpocet(&mut self) -> bool {
        if self.aktualni != Some(Rozpocet) || !self.bezi() {
            return false;
        }
        if self.opakovan_rozpocet {
            self.skript_rozpoctu = true;
            false
        } else {
            self.opakovan_rozpocet = true;
            self.spusteno = false;
            true
        }
    }
    pub fn skript_rozpoctu(&self) -> bool {
        self.skript_rozpoctu
    }
    pub fn selhani(&mut self, text: String) {
        if self.bezi() {
            self.chyba = Some(text);
        }
    }
    pub fn pokracuj(&mut self) {
        self.chyba = None;
        self.chyba_nahledu = false;
        self.pauza = None;
        self.spusteno = false;
    }
    pub fn bez_kroku(&mut self, klicu: usize) {
        if let Some(f) = self.aktualni {
            self.preskoceno[f as usize] = true;
            self.bez_mereni |= self.chyba_nahledu || f == Nacteni;
            self.pokracuj();
            self.dokonci(klicu);
        }
    }
    pub fn zastav(&mut self, rucne: bool) {
        if self.bezi() {
            self.pauza = Some(
                if rucne {
                    t!(
                        "Po ruční změně se FullAuto zastavilo. Hotové úpravy zůstaly.",
                        "FullAuto stopped after a manual change. Completed edits were kept."
                    )
                } else {
                    t!("FullAuto je zastavené.", "FullAuto is paused.")
                }
                .into(),
            );
        }
    }
    pub fn zavri(&mut self) {
        *self = Default::default();
    }
    pub(crate) fn ceka(&self, f: Faze) -> bool {
        self.bezi() && self.spusteno && self.aktualni == Some(f)
    }
    pub(super) fn upravuje_ai(&self) -> bool {
        self.ceka(Upravy)
    }
}

/// Pětibodový klouzavý průměr s pevnými krajními body zachová celkový posun jasu.
pub fn pocet_zachytnych(ev: &[f32]) -> usize {
    let n = ev.len();
    if n < 2 {
        return n;
    }
    let mut pred = ev[0] as f64;
    let mut celkem = 0.;
    for i in 1..n {
        let r = 2.min(i).min(n - 1 - i);
        let jas = ev[i - r..=i + r].iter().map(|&x| x as f64).sum::<f64>() / (2 * r + 1) as f64;
        celkem += (jas - pred).abs();
        pred = jas;
    }
    (1 + (celkem / 0.7).ceil().min(9.) as usize).clamp(if n > 60 { 2 } else { 1 }, n.min(10))
}

/// Cílová křivka je k dispozici až po poslední dávce měření.
pub fn zmereno(k: &stroj::Krivky, n: usize) -> bool {
    n > 0
        && k.puvodni.len() == n
        && k.cil.len() == n
        && k.puvodni.iter().chain(&k.cil).all(|x| x.is_finite())
}

pub fn profil(p: &Projekt, s: &mut Stabilizace, klidny: bool, chveje_se: bool) {
    let dron = p
        .snimky
        .iter()
        .filter(|z| z.fotky.iter().any(|f| crate::dialogy::je_dron(&f.meta)))
        .count()
        > p.snimky.len() / 2;
    if !dron && klidny {
        s.zapnuto = false;
        return;
    }
    s.zapnuto = true;
    if !dron {
        s.zkresleni = 0.;
    }
    s.nastav_profil(if dron {
        ProfilZaberu::Dron
    } else if s.rezim == jadro::RezimStabilizace::Plynule {
        ProfilZaberu::Kolejnice
    } else if chveje_se {
        ProfilZaberu::StativVitr
    } else {
        ProfilZaberu::Stativ
    });
}

impl Aplikace {
    pub(crate) fn zastav_auto(&mut self, rucne: bool) {
        if !self.panel.auto.bezi() || self.panel.auto.zapisuje {
            return;
        }
        if self.panel.auto.ceka(Pohyb) {
            self.zrus_mereni_pohybu();
        }
        if self.panel.auto.ceka(Blikani) {
            self.stroj.zrus(Uloha::Deflicker);
            self.otisk_behu = None;
        }
        if self.panel.auto.ceka(Upravy) || self.panel.auto.ceka(Rozpocet) {
            self.zrus_dotaz();
            self.zahod_navrh();
        }
        self.panel.auto.zastav(rucne);
    }
    /// FullAuto poškozené fotky rovnou nahradí a měření zopakuje.
    pub(crate) fn nahrad_v_auto(&mut self, f: Faze, podezrele: &[usize]) -> bool {
        if !self.panel.auto.ceka(f) || self.panel.auto.nahrazeno[f as usize] {
            return false;
        }
        let Some(p) = self.projekt() else {
            return false;
        };
        let mut q = p.clone();
        q.nastav_podezrele(podezrele);
        let cile = q.podezrele();
        if !crate::nabidka::lze_vytvorit_nahrady(&q, &cile) {
            return false;
        }
        let mel_korekce = !p.korekce.is_empty();
        self.uzavri_tah();
        self.panel.auto.zapisuje = true;
        self.uprav(|p| {
            p.nastav_podezrele(podezrele);
            p.nahrad_podezrele();
        });
        self.uzavri_tah();
        self.panel.auto.zapisuje = false;
        self.synchronizuj();
        self.panel.auto.nahrazeno[f as usize] = true;
        self.panel.auto.spusteno = false;
        // Náhrada zrušila i už hotové odstranění blikání.
        if f == Pohyb && mel_korekce {
            self.panel.auto.aktualni = Some(Blikani);
        }
        let n = cile.len();
        let zprava = if n == 1 {
            t!(
                "Poškozenou fotku (1) jsem nahradil dopočtenou ze sousedních.",
                "I replaced 1 damaged photo with one computed from its neighbors."
            )
            .into()
        } else {
            jadro::tf!(
                "Poškozené fotky ({n}) jsem nahradil dopočtenými ze sousedních.",
                "I replaced {n} damaged photos with ones computed from their neighbors."
            )
        };
        self.panel.auto.doplni_vysvetleni(&zprava);
        self.hlaska(zprava);
        self.ctx.request_repaint();
        true
    }
    fn klicu_auto(&self) -> usize {
        self.projekt().map_or(0, |p| p.klice.len())
    }
    pub(crate) fn zapis_auto(&mut self, f: Faze, zapis: impl FnOnce(&mut Self)) {
        if !self.panel.auto.ceka(f) {
            zapis(self);
            return;
        }
        self.uzavri_tah();
        let pred = self.stroj.krivky();
        self.panel.auto.zapisuje = true;
        zapis(self);
        // Stejný návrh nespouští nové měření. Předchozí křivka v tom případě platí.
        let nove_mereni = matches!(f, Zachytne | Upravy)
            && self
                .otevreny
                .as_ref()
                .is_some_and(|o| o.tah.as_ref().is_some_and(|(p, _)| p.klice != o.p.klice));
        self.uzavri_tah();
        self.panel.auto.zapisuje = false;
        self.synchronizuj();
        self.panel.auto.pred_merenim = nove_mereni.then_some(pred);
        self.panel.auto.dokonci(self.klicu_auto());
        self.ctx.request_repaint();
    }
    pub(crate) fn chyba_auto(&mut self, u: Uloha, text: &str) {
        if ((u == Uloha::Nahledy && !self.panel.auto.spusteno && !self.panel.auto.bez_mereni)
            || (u == Uloha::Deflicker && self.panel.auto.ceka(Blikani))
            || (u == Uloha::Stabilizace && self.panel.auto.ceka(Pohyb)))
            && self.panel.auto.bezi()
        {
            self.panel.auto.chyba_nahledu = u == Uloha::Nahledy;
            self.panel.auto.selhani(text.into());
        }
    }
    pub(crate) fn automat(&mut self) {
        if !self.panel.auto.bezi()
            || self.dialog.is_some()
            || self.smi_zavrit
            || self.ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        let Some(f) = self.panel.auto.faze() else {
            return;
        };
        self.ctx.request_repaint_after_secs(0.15);
        if self.panel.auto.spusteno {
            if f == Upravy && !self.asist.bezi() {
                if let Some(n) = &self.asist.navrh {
                    self.panel.auto.vysvetleni.clone_from(&n.vysvetleni);
                    self.zapis_auto(Upravy, Self::pouzij_navrh);
                } else {
                    self.panel.auto.selhani(
                        self.asist.chyba.clone().unwrap_or_else(|| {
                            t!("AI neodpověděla.", "AI did not respond.").into()
                        }),
                    );
                }
            } else if f == Rozpocet && !self.asist.bezi() {
                if !self.panel.auto.opakuj_rozpocet() {
                    self.zapis_auto(Rozpocet, Self::pouzij_skript_rozpoctu);
                }
            } else if (f == Pohyb && self.meri_pohyb.is_none())
                || (f == Blikani && self.otisk_behu.is_none())
            {
                self.panel
                    .auto
                    .selhani(t!("Výpočet byl přerušen.", "Processing was interrupted.").into());
            }
            return;
        }
        if let Some(k) = f.krok()
            && self.pohled.krok != k
        {
            self.nastav_krok(k);
            return;
        }
        if f == Rozpocet
            && let Some(o) = &self.otevreny
            && self.panel.auto.preskoc_stejne_upravy(&o.p)
        {
            return;
        }
        self.synchronizuj();
        self.krivky = self.stroj.krivky();
        let k = &self.krivky;
        if self.uloha(Uloha::Nahledy).is_some()
            // Export spuštěný ručně má přednost, další krok na něj počká.
            || self.uloha(Uloha::Export).is_some()
            || self.uloha(Uloha::Deflicker).is_some()
            || self.uloha(Uloha::Stabilizace).is_some()
            || self.asist.bezi()
        {
            return;
        }
        if !self.panel.auto.bez_mereni
            && (self
                .panel
                .auto
                .pred_merenim
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(p, k))
                || !zmereno(k, self.n()))
        {
            return;
        }
        self.panel.auto.pred_merenim = None;
        if matches!(f, Upravy | Rozpocet) && self.panel.auto.sluzba != Some(self.nastaveni.sluzba) {
            self.panel.auto.selhani(
                t!(
                    "Vraťte se ke službě vybrané při importu.",
                    "Switch back to the service selected at import."
                )
                .into(),
            );
            return;
        }
        self.panel.auto.spusteno = true;
        match f {
            Nacteni => {
                // Poškozené nahradit dřív, než se rozmístí záchytné fotky.
                self.zapis_nahledy();
                let podezrele = self.projekt().map_or(vec![], |p| p.podezrele());
                if !self.nahrad_v_auto(Nacteni, &podezrele) {
                    self.panel.auto.dokonci(self.klicu_auto());
                }
            }
            Orez => self.panel.auto.dokonci(self.klicu_auto()),
            Zachytne => {
                let n = if zmereno(&self.krivky, self.n()) {
                    pocet_zachytnych(&self.krivky.puvodni)
                } else {
                    1 + usize::from(self.n() > 60)
                };
                if n == self.klicu_auto() {
                    self.panel.auto.dokonci(n)
                } else {
                    self.zapis_auto(f, |a| a.uprav(|p| p.rozmisti_zachytne(n)));
                }
            }
            Upravy => {
                self.zahod_navrh();
                let zadani = t!(
                    "Uprav všechny záchytné fotky jako zkušený fotograf krajiny. Rozdíl proti originálu má být na první pohled vidět, ale přirozený. Prohlédni každou fotku: tmavé popředí zesvětli posuvníkem Stíny (obvykle +20 až +50), jasnou oblohu stáhni posuvníkem Světla (obvykle −20 až −60), mdlý obraz oživ Zřetelností a Živostí (obvykle +10 až +25), opar odstraň. Podexponovanou fotku zesvětli Expozicí nejvýš o dvě třetiny clony, náladu soumraku ale zachovej. Kontrast ani živost nesnižuj. Všechny fotky mají mít stejný styl.",
                    "Edit all keyframes like an experienced landscape photographer. The difference from the original should be visible at a glance yet natural. Look at each photo: lift a dark foreground with Shadows (usually +20 to +50), hold back a bright sky with Highlights (usually −20 to −60), enliven a flat image with Clarity and Vibrance (usually +10 to +25), and remove haze. Brighten an underexposed photo with Exposure by at most two thirds of a stop, but keep a twilight mood. Do not lower contrast or vibrance. Keep the same style across all photos."
                );
                let klice = self.projekt().unwrap().klice.keys().copied().collect();
                self.zeptej_se(klice, Some(zadani));
            }
            Rozpocet => {
                if self.klicu_auto() < 2 {
                    self.panel.auto.bez_kroku(self.klicu_auto())
                } else if !zmereno(&self.krivky, self.n()) {
                    self.panel.auto.selhani(
                        t!("Chybí měření jasu.", "Brightness measurements are missing.").into(),
                    )
                } else {
                    self.spust_rozpocet()
                }
            }
            Blikani => {
                if self.n() < 2 {
                    self.panel.auto.bez_kroku(self.klicu_auto());
                } else {
                    self.deflickeruj();
                }
            }
            Pohyb => {
                if self.n() < 2 {
                    self.panel.auto.bez_kroku(self.klicu_auto());
                } else {
                    self.zmer_pohyb_profilu();
                }
            }
            Porovnani => {
                self.panel.auto.dokonci(self.klicu_auto());
                self.otevri_porovnani();
            }
        }
        self.ctx.request_repaint();
    }
    pub(crate) fn spust_auto(&mut self) {
        self.panel.auto = FullAuto::novy();
        self.panel.auto.sluzba = Some(self.nastaveni.sluzba);
        self.nastav_krok(Krok::Import);
    }
    pub(super) fn karta_auto(&mut self, ui: &mut Ui) {
        let Some(f) = self.panel.auto.faze() else {
            if self.pohled.krok == Krok::Upravy && !self.panel.auto.vysvetleni.is_empty() {
                ui.collapsing(t!("FullAuto hotovo", "FullAuto finished"), |ui| {
                    nadpis(ui, t!("Co AI udělala", "What AI did"));
                    ui.label(&self.panel.auto.vysvetleni);
                });
                ui.add_space(10.);
            }
            return;
        };
        egui::Frame::new()
            .fill(PRVEK.gamma_multiply(0.45))
            .corner_radius(RADIUS)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.;
                ui.horizontal(|ui| {
                    nadpis(ui, "FullAuto");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(jadro::tf!(
                                "krok {} z {}",
                                "step {} of {}",
                                f as usize + 1,
                                POSTUP.len()
                            ))
                            .color(TEXT2),
                        );
                    });
                });
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for krok in POSTUP {
                        self.panel.auto.radek(ui, krok, f);
                    }
                });
                if self.panel.auto.bezi() {
                    let podil = self
                        .stroj
                        .prubeh()
                        .iter()
                        .find(|p| {
                            matches!(
                                p.uloha,
                                Uloha::Nahledy | Uloha::Deflicker | Uloha::Stabilizace
                            )
                        })
                        .map_or(0., |p| p.podil());
                    pruh(ui, (f as usize as f32 + podil) / POSTUP.len() as f32);
                    if Tl::nove(t!("Zastavit", "Stop"))
                        .ikona(Ikona::Pauza)
                        .sirka(ui.available_width())
                        .ukaz(ui)
                        .clicked()
                    {
                        self.zastav_auto(false);
                    }
                } else if let Some(e) = &self.panel.auto.chyba {
                    zprava(ui, Ikona::Varovani, VAROVANI, e);
                    if Tl::nove(t!("Zkusit znovu", "Try again")).ukaz(ui).clicked() {
                        if self.panel.auto.chyba_nahledu
                            && let Some(p) = self.projekt()
                        {
                            self.stroj.zavri();
                            self.stroj.nastav(p);
                        }
                        self.panel.auto.pokracuj();
                    }
                    if Tl::nove(t!(
                        "Pokračovat bez tohoto kroku",
                        "Continue without this step"
                    ))
                    .ukaz(ui)
                    .clicked()
                    {
                        self.panel.auto.bez_kroku(self.klicu_auto());
                    }
                } else if let Some(p) = &self.panel.auto.pauza {
                    ui.label(p);
                    if Tl::nove(t!("Pokračovat ve FullAuto", "Resume FullAuto"))
                        .ukaz(ui)
                        .clicked()
                    {
                        self.panel.auto.pokracuj();
                    }
                }
                if self.panel.auto.skript_rozpoctu() {
                    zprava(
                        ui,
                        Ikona::Info,
                        TEXT2,
                        t!(
                            "AI rozpočítání se nepodařilo, použil se skript.",
                            "AI interpolation failed, so the script was used."
                        ),
                    );
                }
                if !self.panel.auto.vysvetleni.is_empty() {
                    ui.separator();
                    nadpis(ui, t!("Co AI udělala", "What AI did"));
                    ui.label(&self.panel.auto.vysvetleni);
                }
            });
        ui.add_space(10.);
    }
}

impl FullAuto {
    fn radek(&self, ui: &mut Ui, krok: Faze, f: Faze) {
        let (r, odpoved) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.), egui::Sense::hover());
        let p = ui.painter();
        let stred = egui::pos2(r.left() + 11., r.center().y);
        let stav = if self.preskoceno(krok) {
            kresli(p, stred, Ikona::Minus, TEXT3);
            t!("Přeskočeno", "Skipped")
        } else if (krok as usize) < f as usize {
            kresli(p, stred, Ikona::Hotovo, HOTOVO);
            match krok {
                Orez => t!("Celý snímek", "Full frame"),
                Rozpocet if self.skript_rozpoctu() => t!("Skript", "Script"),
                _ => t!("Hotovo", "Done"),
            }
        } else if krok != f {
            p.circle_filled(stred, 2., TEXT3);
            t!("Čeká", "Waiting")
        } else if self.chyba.is_some() {
            kresli(p, stred, Ikona::Varovani, VAROVANI);
            t!("Chyba", "Error")
        } else if self.pauza.is_some() {
            kresli(p, stred, Ikona::Pauza, TEXT3);
            t!("Zastaveno", "Paused")
        } else {
            p.rect_filled(r, RADIUS, LINKA);
            ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_center_size(stred, egui::vec2(16., 16.))),
            )
            .add(egui::Spinner::new().size(16.).color(MODRA_SVETLA));
            t!("Běží", "Running")
        };
        let p = ui.painter();
        let stav_rect = text(
            p,
            r.right_center() - egui::vec2(5., 0.),
            egui::Align2::RIGHT_CENTER,
            stav,
            zaklad(),
            TEXT2,
        );
        let vlevo = r.left_center() + egui::vec2(25., 0.);
        text_do(
            p,
            vlevo,
            egui::Align2::LEFT_CENTER,
            krok.nazev(),
            zaklad(),
            TEXT,
            stav_rect.left() - vlevo.x - 8.,
        );
        odpoved.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Label,
                true,
                format!("{} · {stav}", krok.nazev()),
            )
        });
    }
}
