//! Krok Export: formát, rozměry, umístění a průběh.
use crate::aplikace::Aplikace;
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::soubory::*;
use crate::vzhled::*;
use eframe::egui::{Align2, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2};
use jadro::*;
use std::path::{Path, PathBuf};
use stroj::Uloha;

#[derive(Default)]
pub struct Stav {
    pub nazev: Option<String>,
    cil: Option<PathBuf>,
    hotovo: Option<PathBuf>,
}
impl Stav {
    pub fn hotovo(&mut self, c: PathBuf) {
        if self.cil.as_deref() == Some(&c) {
            self.hotovo = Some(c);
            self.cil = None;
        }
    }
}

pub const FORMATY: [(Format, &str, &str); 5] = [
    (Format::H264, "H.264", "Přehraje ho každé zařízení i web."),
    (
        Format::Hevc10,
        "HEVC 10 bitů",
        "Menší soubor a jemnější přechody na obloze.",
    ),
    (
        Format::ProRes422Hq,
        "ProRes 422 HQ",
        "Velký soubor pro další střih.",
    ),
    (Format::Jpg, "Sekvence JPG", "Složka s jednotlivými snímky."),
    (
        Format::Tiff16,
        "Sekvence TIFF 16 bitů",
        "Složka snímků v nejvyšší kvalitě.",
    ),
];
pub const ROZLISENI: [(Rozliseni, &str); 4] = [
    (Rozliseni::FullHd, "Full HD"),
    (Rozliseni::K4, "4K"),
    (Rozliseni::K8, "8K"),
    (Rozliseni::Puvodni, "Původní"),
];
pub fn nazev_formatu(f: Format) -> &'static str {
    FORMATY.iter().find(|x| x.0 == f).map_or("", |x| x.1)
}
fn pripona(f: Format) -> Option<&'static str> {
    match f {
        Format::H264 | Format::Hevc10 => Some("mp4"),
        Format::ProRes422Hq => Some("mov"),
        Format::Jpg | Format::Tiff16 => None,
    }
}
pub(crate) const CEKA_NA_EXPORT: &str = "Snímek můžete uložit, až skončí probíhající export.";

fn nazev_exportu(s: &str, format: Format) -> String {
    let s = s.replace(['/', '\\', ':'], "");
    let s = s.trim();
    let zaklad = match (s.rsplit_once('.'), pripona(format)) {
        (Some((jmeno, koncovka)), Some(p)) if koncovka.eq_ignore_ascii_case(p) => jmeno,
        _ => s,
    };
    bezpecny_nazev(zaklad)
}

pub fn ukaz_ve_finderu(p: &Path) {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(p)
        .spawn();
}
pub fn otevri(p: &Path) {
    let _ = std::process::Command::new("/usr/bin/open").arg(p).spawn();
}

/// Odhad velikosti v bajtech podle datového toku kodéru. ProRes podle tabulek Applu.
fn odhad(n: &NastaveniExportu, w: u32, h: u32, snimku: usize) -> u64 {
    let bodu = w as f64 * h as f64;
    let na_snimek = match n.format {
        Format::H264 | Format::Hevc10 => bodu * 0.35 * (n.kvalita as f64 / 85.).powi(2) / 8.,
        Format::ProRes422Hq => bodu * 3.54 / 8.,
        Format::Jpg => bodu * 0.45 * (n.kvalita as f64 / 85.).powi(2),
        Format::Tiff16 => bodu * 6.,
    };
    (na_snimek * snimku as f64) as u64
}

impl Aplikace {
    pub fn slozka_exportu(&self) -> PathBuf {
        self.nastaveni
            .slozka_exportu
            .clone()
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| {
                let d = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
                let f = d.join("Movies");
                if f.is_dir() { f } else { d }
            })
    }
    fn cil_exportu(&self) -> Option<PathBuf> {
        let p = self.projekt()?;
        let nazev = nazev_exportu(
            self.panel.export.nazev.as_deref().unwrap_or(&p.nazev),
            p.export.format,
        );
        Some(volna_cesta(
            &self.slozka_exportu(),
            &nazev,
            pripona(p.export.format),
        ))
    }
    pub fn exportuj(&mut self) {
        let Some(c) = self.cil_exportu() else { return };
        self.asist.ukaz_navrh = false;
        self.synchronizuj();
        self.panel.export.hotovo = None;
        self.panel.export.cil = Some(c.clone());
        self.pohled.hraje = None;
        self.stroj.exportuj(c);
    }
    pub fn uloz_tento_snimek(&mut self) {
        if self.uloha(Uloha::Export).is_some() {
            return;
        }
        let Some(p) = self.projekt() else { return };
        let i = self.pohled.snimek;
        let f = &p.snimky[i].hlavni().cesta;
        if let Some(c) = rfd::FileDialog::new()
            .set_title("Uložit snímek")
            .set_directory(self.slozka_exportu())
            .set_file_name(format!("{} upravený.jpg", nazev_slozky(f)))
            .add_filter("Obrázek JPG nebo TIFF", &["jpg", "tiff"])
            .save_file()
        {
            self.synchronizuj();
            self.stroj.uloz_snimek(i, c);
        }
    }

    pub(super) fn panel_export(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let mut e = p.export.clone();
        let pred = e.clone();
        let snimku = p.snimky.iter().filter(|s| !s.vynechan).count();
        let bezi = self.uloha(Uloha::Export).is_some();

        if self.prubeh_ui(ui, Uloha::Export, "Zrušit export") {
            delitko(ui);
        } else if let Some(c) = self.panel.export.hotovo.clone() {
            zprava(
                ui,
                Ikona::Hotovo,
                HOTOVO,
                &format!("Export je hotový: {}", nazev_souboru(&c)),
            );
            ui.add_space(8.);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.) / 2.;
                if Tl::nove("Ukázat ve Finderu").sirka(w).ukaz(ui).clicked() {
                    ukaz_ve_finderu(&c);
                }
                if Tl::nove("Otevřít").sirka(w).ukaz(ui).clicked() {
                    otevri(&c);
                }
            });
            delitko(ui);
        } else {
            let s = match self.deflicker_plati() {
                None if self
                    .projekt()
                    .is_some_and(|p| p.deflicker.zapnuto && p.snimky.len() > 1) =>
                {
                    Some("Blikání zatím není odstraněné. Spustíte ho v kroku Deflicker.")
                }
                Some(false) => Some(
                    "Úpravy se po odstranění blikání změnily. V kroku Deflicker ho spusťte znovu.",
                ),
                _ => None,
            };
            if let Some(s) = s {
                zprava(ui, Ikona::Varovani, VAROVANI, s);
                ui.add_space(12.);
            }
        }
        ui.add_enabled_ui(!bezi, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            nadpis(ui, "Video");
            let rozmery = |e: &NastaveniExportu| self.stroj.rozmery_exportu(e);
            let zakaz = |e: &NastaveniExportu| {
                let (w, h) = rozmery(e)?;
                (self.umi.umi(&self.ctx, e.format, w, h) == Some(false)).then(|| {
                    format!(
                        "Kodér v tomto Macu neumí {} v rozlišení {w} × {h}.",
                        nazev_formatu(e.format)
                    )
                })
            };
            let volby: Vec<_> = FORMATY
                .iter()
                .map(|(f, s, _)| {
                    (
                        (*s).to_owned(),
                        zakaz(&NastaveniExportu {
                            format: *f,
                            ..e.clone()
                        }),
                    )
                })
                .collect();
            if let Some(k) = radek_vyber(ui, "Formát", nazev_formatu(e.format), &volby) {
                e.format = FORMATY[k].0;
            }
            let volby: Vec<_> = ROZLISENI
                .iter()
                .map(|(r, s)| {
                    let q = NastaveniExportu {
                        rozliseni: *r,
                        ..e.clone()
                    };
                    let s =
                        rozmery(&q).map_or((*s).to_owned(), |(w, h)| format!("{s} ({w} × {h})"));
                    (s, zakaz(&q))
                })
                .collect();
            let k = ROZLISENI
                .iter()
                .position(|x| x.0 == e.rozliseni)
                .unwrap_or(0);
            if let Some(k) = radek_vyber(ui, "Rozlišení", &volby[k].0, &volby) {
                e.rozliseni = ROZLISENI[k].0;
            }
            if let Some(d) = zakaz(&e) {
                ui.add_space(4.);
                zprava(ui, Ikona::Varovani, CHYBA, &d);
                ui.add_space(4.);
            }
            const FPS: [u32; 5] = [24, 25, 30, 50, 60];
            let video = pripona(e.format).is_some();
            let volby: Vec<_> = FPS
                .iter()
                .map(|f| (format!("{f} snímků za sekundu"), None))
                .collect();
            let rychlost = ui.add_enabled_ui(video, |ui| {
                radek_vyber(
                    ui,
                    "Rychlost",
                    &format!("{} snímků za sekundu", e.fps),
                    &volby,
                )
            });
            if let Some(k) = rychlost.inner {
                e.fps = FPS[k];
            }
            ui.add_enabled_ui(
                !matches!(e.format, Format::ProRes422Hq | Format::Tiff16),
                |ui| {
                    let mut q = e.kvalita as f32;
                    if posuvnik(
                        ui,
                        "Kvalita",
                        &mut q,
                        Rozsah {
                            od: 1.,
                            vychozi: 85.,
                            jednotka: "\u{a0}%",
                            ..Rozsah::KLADNY
                        },
                    ) {
                        e.kvalita = q as u8;
                    }
                },
            );
            let mut r = e.rozmazani as f32;
            if posuvnik(
                ui,
                "Rozmazání",
                &mut r,
                Rozsah {
                    od: 1.,
                    do_: 9.,
                    vychozi: 1.,
                    jednotka: "\u{a0}sn.",
                    ..Rozsah::KLADNY
                },
            ) {
                e.rozmazani = r as u8;
            }
            let popis = FORMATY.iter().find(|x| x.0 == e.format).map_or("", |x| x.2);
            odstavec(
                ui,
                if e.rozmazani > 1 {
                    format!("{popis} Každý snímek se prolne s okolními, pohyb bude měkčí.")
                } else {
                    popis.to_owned()
                },
            );

            delitko(ui);
            nadpis(ui, "Výsledek");
            if let Some((w, h)) = self.stroj.rozmery_exportu(&e) {
                udaj(ui, "Rozměry", &format!("{w} × {h}"));
                udaj(ui, "Snímků", &cislo(snimku as f64, 0));
                if video {
                    udaj(ui, "Délka", &trvani(snimku as f64 / e.fps.max(1) as f64));
                }
                udaj(ui, "Velikost asi", &velikost(odhad(&e, w, h, snimku)));
            }

            delitko(ui);
            nadpis(ui, "Umístění");
            let mut nazev = self
                .panel
                .export
                .nazev
                .clone()
                .or_else(|| self.projekt().map(|p| p.nazev.clone()))
                .unwrap_or_default();
            if pole(ui, "Název výsledku", &mut nazev, "Název", 1).changed() {
                self.panel.export.nazev = Some(nazev);
            }
            ui.add_space(8.);
            let slozka = self.slozka_exportu();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), RADEK), Sense::hover());
            let q = ui.painter();
            ikony::kresli(
                q,
                ikony::stred(Rect::from_center_size(
                    pos2(r.left() + 10., r.center().y),
                    vec2(20., 20.),
                )),
                Ikona::Slozka,
                TEXT2,
            );
            text_do(
                q,
                pos2(r.left() + 28., r.center().y),
                Align2::LEFT_CENTER,
                &nazev_souboru(&slozka).replace("Movies", "Filmy"),
                zaklad(),
                TEXT,
                r.width() - 120.,
            );
            let mut u = ui.new_child(
                eframe::egui::UiBuilder::new()
                    .id_salt("zmenit")
                    .max_rect(Rect::from_min_max(pos2(r.right() - 84., r.top()), r.max)),
            );
            if Tl::nove("Změnit…").sirka(84.).ukaz(&mut u).clicked()
                && let Some(d) = rfd::FileDialog::new()
                    .set_title("Kam uložit výsledek")
                    .set_directory(&slozka)
                    .pick_folder()
            {
                self.nastaveni.slozka_exportu = Some(d);
                self.nastaveni.uloz(&self.prostredi);
            }
            if let Some(c) = self.cil_exportu() {
                ui.add_space(4.);
                odstavec(
                    ui,
                    format!(
                        "Vznikne {} „{}“. Existující soubor se nikdy nepřepíše.",
                        if video { "soubor" } else { "složka" },
                        nazev_souboru(&c)
                    ),
                );
            }
        });
        delitko(ui);
        nadpis(ui, "Jediný snímek");
        let w = ui.available_width();
        if Tl::nove("Uložit tento snímek…")
            .povoleno(!bezi)
            .ikona(Ikona::Stahnout)
            .sirka(w)
            .ukaz(ui)
            .on_disabled_hover_text(CEKA_NA_EXPORT)
            .clicked()
        {
            self.uloz_tento_snimek();
        }
        ui.add_space(8.);
        odstavec(
            ui,
            "V plném rozlišení jako JPG nebo TIFF, podle zvolené přípony.",
        );
        if e != pred {
            self.uprav(|p| p.export = e);
        }
    }

    pub(super) fn pata_exportu(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let e = p.export.clone();
        let umi = self
            .stroj
            .rozmery_exportu(&e)
            .is_some_and(|(w, h)| self.umi.umi(&self.ctx, e.format, w, h) != Some(false));
        let bezi = self.uloha(Uloha::Export);
        let popis = match &bezi {
            Some(q) => format!("Exportuje se… {}\u{a0}%", (q.podil() * 100.).floor()),
            None if pripona(e.format).is_some() => "Exportovat video".into(),
            None => "Exportovat snímky".into(),
        };
        let w = ui.available_width();
        let o = Tl::hlavni(&popis)
            .ikona(Ikona::Export)
            .vyska(36.)
            .sirka(w)
            .povoleno(umi && bezi.is_none())
            .ukaz(ui);
        o.widget_info(|| WidgetInfo::labeled(Role::Button, umi, &popis));
        if o.clicked() {
            self.exportuj();
        }
    }
}

#[test]
fn jmeno_bez_dvojite_pripony() {
    assert_eq!(nazev_exportu(r" ../Zá\pad.Mp4 ", Format::H264), "Západ");
    assert_eq!(nazev_exportu("A.mov", Format::ProRes422Hq), "A");
    assert_eq!(nazev_exportu("A.mov", Format::Hevc10), "A.mov");
    assert_eq!(nazev_exportu(".../", Format::Jpg), "Časosběr");
}
