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

        nadpis(ui, jadro::t!("Projekt", "Project"));
        let o = pole(
            ui,
            "Název projektu",
            &mut nazev,
            jadro::t!("Název projektu", "Project name"),
            1,
        );
        if jadro::anglicky() {
            ui.ctx().accesskit_node_builder(o.id, |uzel| {
                uzel.set_label("Project name");
            });
        }
        if o.changed() {
            self.uprav(|p| p.nazev = nazev);
        }
        ui.add_space(16.);
        if !self.ma_serie() {
            ui.horizontal(|ui| {
                popisek(
                    ui,
                    jadro::t!("Fotili jste série HDR?", "Did you shoot HDR brackets?"),
                    zaklad(),
                    TEXT,
                );
                if Tl::nove(jadro::t!("Složit série…", "Merge brackets…"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.nastav_krok(crate::aplikace::Krok::Hdr);
                }
            });
            ui.add_space(16.);
        }
        nadpis(ui, jadro::t!("Fotografie", "Photos"));
        udaj(ui, jadro::t!("Snímků", "Frames"), &cislo(n as f64, 0));
        if fotek != n {
            udaj(
                ui,
                jadro::t!("Fotografií", "Photos"),
                &cislo(fotek as f64, 0),
            );
        }
        if vynechanych > 0 {
            udaj(
                ui,
                jadro::t!("Vynechaných", "Skipped"),
                &cislo(vynechanych as f64, 0),
            );
        }
        let slozka = prvni.cesta.parent().unwrap_or(&prvni.cesta).to_path_buf();
        udaj(
            ui,
            jadro::t!("Složka", "Folder"),
            &crate::soubory::nazev_souboru(&slozka),
        )
        .on_hover_text(slozka.display().to_string());
        let m = &prvni.meta;
        if !m.fotoaparat.is_empty() {
            udaj(ui, jadro::t!("Fotoaparát", "Camera"), &m.fotoaparat);
        }
        if !m.objektiv.is_empty() {
            udaj(ui, jadro::t!("Objektiv", "Lens"), &m.objektiv);
        }
        if m.sirka > 0 {
            udaj(
                ui,
                jadro::t!("Rozlišení", "Resolution"),
                &format!("{} × {}", m.sirka, m.vyska),
            );
        }
        if let (Some(a), Some(b)) = (m.cas, posledni.meta.cas) {
            let (den, cas) = datum(a);
            udaj(ui, jadro::t!("Začátek", "Start"), &format!("{den} {cas}"));
            udaj(
                ui,
                jadro::t!("Trvání", "Duration"),
                &trvani((b - a).max(0.)),
            );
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
            nadpis(ui, jadro::t!("Vyvolání RAW", "RAW processing"));
            udaj(
                ui,
                jadro::t!("Teplota", "Temperature"),
                &format!("{}\u{a0}K", cislo(r.teplota as f64, 0)),
            );
            udaj(
                ui,
                jadro::t!("Odstín", "Tint"),
                &se_znamenkem(r.odstin as f64, 0),
            );
            udaj(ui, jadro::t!("Dekodér", "Decoder"), &r.dekoder);
            ui.add_space(4.);
            odstavec(
                ui,
                jadro::t!(
                    "Vyvážení bílé je pro celou sekvenci stejné, aby barvy neblikaly. Upravíte ho v kroku Úpravy.",
                    "White balance stays fixed across the sequence to prevent color flicker. You can adjust it in Edit."
                ),
            );
        }
        if !vadnych.is_empty() {
            ui.add_space(16.);
            let s = pocet(
                vadnych.len(),
                ["snímek nejde", "snímky nejdou", "snímků nejde"],
                ["frame can’t be", "frames can’t be"],
            );
            zprava(
                ui,
                Ikona::Varovani,
                VAROVANI,
                &jadro::tf!("{s} načíst.", "{s} loaded."),
            );
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if Tl::nove(jadro::t!("Ukázat první", "Show first"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.jdi(vadnych[0]);
                }
                if Tl::nove(jadro::t!("Vynechat všechny", "Skip all"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.uprav(|p| vadnych.iter().for_each(|&i| p.snimky[i].vynechan = true));
                }
            });
        }
        delitko(ui);
        let w = ui.available_width();
        if Tl::nove(jadro::t!(
            "Najít přesunuté fotografie…",
            "Find moved photos…"
        ))
        .ikona(Ikona::Slozka)
        .sirka(w)
        .ukaz(ui)
        .clicked()
        {
            if self.projekt().is_some_and(|p| p.chybejici().is_empty()) {
                self.hlaska(jadro::t!(
                    "Všechny fotografie jsou na svém místě.",
                    "All photos are in place."
                ));
            } else {
                self.dialog = Some(Dialog::Chybejici);
            }
        }
        ui.add_space(8.);
        if Tl::nove(jadro::t!("Otevřít jinou složku…", "Open another folder…"))
            .ikona(Ikona::Plus)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            self.vyber_fotografie();
        }
        ui.add_space(8.);
        if Tl::nove(jadro::t!("Zavřít projekt", "Close project"))
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            self.prejdi(crate::aplikace::Dalsi::Zavrit);
        }
    }
}
