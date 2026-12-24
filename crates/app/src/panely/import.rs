//! Krok Import: co je v projektu a zda nic nechybí.
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::ikony::Ikona;
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::Ui;
use stroj::StavSnimku;

impl Aplikace {
    pub(super) fn panel_import(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let n = p.snimky.len();
        let fotek: usize = p.snimky.iter().map(|s| s.fotky.len()).sum();
        let (prvni, posledni) = (
            p.snimky[0].hlavni().clone(),
            p.snimky[n - 1].hlavni().clone(),
        );
        let vynechanych = p.snimky.iter().filter(|s| s.vynechan).count();
        let raw = p.raw.clone();
        let mut nazev = p.nazev.clone();
        let vadnych: Vec<usize> = (0..n)
            .filter(|&i| {
                !p.snimky[i].vynechan && matches!(self.stroj.stav(i), StavSnimku::Vadny(_))
            })
            .collect();

        nadpis(ui, "Projekt");
        if pole(ui, "Název projektu", &mut nazev, "Název projektu", 1).changed() {
            self.uprav(|p| p.nazev = nazev);
        }
        ui.add_space(16.);
        nadpis(ui, "Fotografie");
        udaj(ui, "Snímků", &cislo(n as f64, 0));
        if fotek != n {
            udaj(ui, "Fotografií", &cislo(fotek as f64, 0));
        }
        if vynechanych > 0 {
            udaj(ui, "Vynechaných", &cislo(vynechanych as f64, 0));
        }
        let slozka = prvni.cesta.parent().unwrap_or(&prvni.cesta).to_path_buf();
        udaj(ui, "Složka", &crate::soubory::nazev_souboru(&slozka))
            .on_hover_text(slozka.display().to_string());
        let m = &prvni.meta;
        if !m.fotoaparat.is_empty() {
            udaj(ui, "Fotoaparát", &m.fotoaparat);
        }
        if !m.objektiv.is_empty() {
            udaj(ui, "Objektiv", &m.objektiv);
        }
        if m.sirka > 0 {
            udaj(ui, "Rozlišení", &format!("{} × {}", m.sirka, m.vyska));
        }
        if let (Some(a), Some(b)) = (m.cas, posledni.meta.cas) {
            let (den, cas) = datum(a);
            udaj(ui, "Začátek", &format!("{den} {cas}"));
            udaj(ui, "Trvání", &trvani((b - a).max(0.)));
            if n > 1 {
                udaj(
                    ui,
                    "Interval",
                    &format!("{}\u{a0}s", cislo((b - a).max(0.) / (n - 1) as f64, 1)),
                );
            }
        }
        if let Some(r) = raw {
            ui.add_space(16.);
            nadpis(ui, "Vyvolání RAW");
            udaj(
                ui,
                "Teplota",
                &format!("{}\u{a0}K", cislo(r.teplota as f64, 0)),
            );
            udaj(ui, "Odstín", &se_znamenkem(r.odstin as f64, 0));
            udaj(ui, "Dekodér", &r.dekoder);
            ui.add_space(4.);
            odstavec(
                ui,
                "Vyvážení bílé je pro celou sekvenci stejné, aby barvy neblikaly. Upravíte ho v kroku Úpravy.",
            );
        }
        if !vadnych.is_empty() {
            ui.add_space(16.);
            let s = pocet(
                vadnych.len(),
                "snímek nejde",
                "snímky nejdou",
                "snímků nejde",
            );
            zprava(ui, Ikona::Varovani, VAROVANI, &format!("{s} načíst."));
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if Tl::nove("Ukázat první").ukaz(ui).clicked() {
                    self.jdi(vadnych[0]);
                }
                if Tl::nove("Vynechat všechny").ukaz(ui).clicked() {
                    self.uprav(|p| vadnych.iter().for_each(|&i| p.snimky[i].vynechan = true));
                }
            });
        }
        delitko(ui);
        let w = ui.available_width();
        if Tl::nove("Najít přesunuté fotografie…")
            .ikona(Ikona::Slozka)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            if self.projekt().is_some_and(|p| p.chybejici().is_empty()) {
                self.hlaska("Všechny fotografie jsou na svém místě.");
            } else {
                self.dialog = Some(Dialog::Chybejici);
            }
        }
        ui.add_space(8.);
        if Tl::nove("Otevřít jinou složku…")
            .ikona(Ikona::Plus)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            self.vyber_fotografie();
        }
        ui.add_space(8.);
        if Tl::nove("Zavřít projekt").sirka(w).ukaz(ui).clicked() {
            self.prejdi(crate::aplikace::Dalsi::Zavrit);
        }
    }
}
