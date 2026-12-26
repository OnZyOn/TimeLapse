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
        let fotek: usize = p.snimky.iter().map(|s| s.pocet_fotek()).sum();
        let skutecne = || p.snimky.iter().filter(|s| s.pocet_fotek() > 0);
        let skutecnych = skutecne().count();
        let (Some(prvni), Some(posledni)) = (skutecne().next(), skutecne().next_back()) else {
            return;
        };
        let (prvni, posledni) = (prvni.hlavni().clone(), posledni.hlavni().clone());
        let vynechanych = p.snimky.iter().filter(|s| s.vynechan).count();
        let raw = p.raw.clone();
        let mut nazev = p.nazev.clone();
        let vadnych: Vec<usize> = (0..n)
            .filter(|&i| {
                p.snimky[i].dopocet.is_none()
                    && !p.snimky[i].vynechan
                    && matches!(self.stroj.stav(i), StavSnimku::Vadny(_))
            })
            .collect();

        // Co čeká na rozhodnutí, je nahoře, údaje až pod tím.
        self.zprava_poskozene(ui);
        if !vadnych.is_empty() {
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
            let lze = self
                .projekt()
                .is_some_and(|p| crate::nabidka::lze_vytvorit_nahrady(p, &vadnych));
            if Tl::hlavni(jadro::t!(
                "Vytvořit nové ze sousedních",
                "Create new ones from neighbours"
            ))
            .povoleno(lze)
            .ukaz(ui)
            .on_disabled_hover_text(crate::nabidka::bez_zdroje())
            .clicked()
            {
                self.vytvor_nahrady(&vadnych);
            }
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if Tl::nove(jadro::t!("Vynechat", "Skip")).ukaz(ui).clicked() {
                    self.uprav(|p| vadnych.iter().for_each(|&i| p.snimky[i].vynechan = true));
                }
                if Tl::nove(jadro::t!("Ukázat první", "Show first"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.jdi(vadnych[0]);
                }
            });
            ui.add_space(16.);
        }
        self.mezery_ui(ui);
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
        if fotek != n || skutecnych != n {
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
    /// Nabídka k fotkám, které při měření vypadaly poškozené.
    pub(super) fn zprava_poskozene(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let cile = p.podezrele();
        if cile.is_empty() {
            return;
        }
        let lze = crate::nabidka::lze_vytvorit_nahrady(p, &cile);
        let s = pocet(
            cile.len(),
            ["snímek vypadá", "snímky vypadají", "snímků vypadá"],
            ["frame looks", "frames look"],
        );
        zprava(
            ui,
            Ikona::Varovani,
            VAROVANI,
            &jadro::tf!("{s} poškozeně", "{s} damaged"),
        );
        ui.add_space(8.);
        odstavec(
            ui,
            jadro::t!(
                "Obraz se náhle liší od sousedních fotek, třeba po obnově z karty.",
                "The picture suddenly differs from the neighboring photos, for example after recovery from a card."
            ),
        );
        ui.add_space(8.);
        if Tl::hlavni(jadro::t!(
            "Vytvořit nové ze sousedních",
            "Create new ones from neighbours"
        ))
        .povoleno(lze)
        .ukaz(ui)
        .on_disabled_hover_text(crate::nabidka::bez_zdroje())
        .clicked()
        {
            // Platné blikání se přeměří, pohyb si o to řekne sám jako po každé náhradě.
            let blikani = self.deflicker_plati() == Some(true);
            self.uprav(|p| {
                p.nahrad_podezrele();
            });
            if blikani && self.deflickeruj() {
                self.obnov_blikani = true;
            }
        }
        ui.add_space(8.);
        ui.horizontal(|ui| {
            if Tl::nove(jadro::t!("Ukázat první", "Show first"))
                .ukaz(ui)
                .clicked()
            {
                self.jdi(cile[0]);
            }
            if Tl::nove(jadro::t!("Ponechat", "Keep")).ukaz(ui).clicked() {
                self.uprav(jadro::Projekt::ponech_podezrele);
            }
        });
        ui.add_space(16.);
    }

    fn mezery_ui(&mut self, ui: &mut Ui) {
        let Some(o) = &mut self.otevreny else { return };
        if o.bok.ignoruje_mezery {
            return;
        }
        if o.mezery.0 != o.revize {
            o.mezery = (
                o.revize,
                o.p.mezery().into_iter().map(|m| (m.za, m.pocet)).collect(),
            );
        }
        let mezery = &o.mezery.1;
        if mezery.is_empty() {
            return;
        }

        let n = mezery.iter().map(|&(_, n)| n).sum::<usize>();
        let snimky = pocet(n, ["snímek", "snímky", "snímků"], ["frame", "frames"]);
        let nadpis_mezer = if n == 1 {
            jadro::tf!("Nejspíš chybí {snimky}", "{snimky} is probably missing")
        } else {
            jadro::tf!("Nejspíš chybí {snimky}", "{snimky} are probably missing")
        };
        nadpis(ui, &nadpis_mezer);
        let mut skok = None;
        for &(za, pocet) in mezery.iter().take(3) {
            let (n, a, b) = (pocet, za + 1, za + 2);
            if Tl::nove(&jadro::tf!("{n} mezi {a} a {b}", "{n} between {a} and {b}"))
                .druh(Druh::Tiche)
                .ukaz(ui)
                .clicked()
            {
                skok = Some(za);
            }
        }
        if mezery.len() > 3 {
            let n = mezery.len() - 3;
            odstavec(
                ui,
                &jadro::tf!(
                    "a {}",
                    "and {}",
                    pocet(n, ["další", "další", "dalších"], ["more", "more"])
                ),
            );
        }
        let mut doplnit = false;
        let mut ignorovat = false;
        ui.horizontal(|ui| {
            doplnit = Tl::hlavni(jadro::t!("Doplnit", "Fill in"))
                .ukaz(ui)
                .clicked();
            ignorovat = Tl::nove(jadro::t!("Nechat být", "Ignore"))
                .ukaz(ui)
                .clicked();
        });
        ui.add_space(16.);
        if doplnit {
            let cile = mezery.clone();
            self.vloz_chybejici(&cile);
        }
        if ignorovat {
            self.ignoruj_mezery();
        }
        if let Some(i) = skok {
            self.jdi(i);
        }
    }
}
