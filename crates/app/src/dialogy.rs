//! Dialogy nad hlavním oknem.
use crate::aplikace::{Akt, Aplikace, Dalsi, VERZE};
use crate::ikony::{self, Ikona};
use crate::panely::export::otevri;
use crate::prace::Prace;
use crate::prvky::*;
use crate::soubory::*;
use crate::vzhled::*;
use asistent::Sluzba;
use eframe::egui::{self, Align2, CornerRadius, Rect, Sense, Ui, Vec2, pos2, vec2};
use jadro::*;
use stroj::{Import, Uloha};

pub fn je_dron(meta: &jadro::Metadata) -> bool {
    let texty = [
        meta.fotoaparat.to_ascii_lowercase(),
        meta.objektiv.to_ascii_lowercase(),
    ];
    if texty.iter().any(|text| {
        ["osmo", "pocket", "action", "ronin"]
            .iter()
            .any(|znak| text.contains(znak))
    }) {
        return false;
    }
    texty.iter().any(|text| {
        ["dji", "mavic", "autel", "xt7", "anafi", "skydio", "hg02"]
            .iter()
            .any(|znak| text.contains(znak))
            || text == "hasselblad l2"
            || text
                .as_bytes()
                .windows(4)
                .any(|s| s[0] == b'l' && s[1].is_ascii_digit() && s[2..] == *b"d-")
            || text
                .as_bytes()
                .windows(3)
                .any(|s| s.starts_with(b"fc") && s[2].is_ascii_digit())
    })
}

fn prevlada_dron(i: &Import) -> bool {
    i.fotky.iter().filter(|f| je_dron(&f.meta)).count() > i.fotky.len() / 2
}

#[derive(Default)]
pub struct VolbyAuto {
    zapnuto: bool,
    ucty: bool,
}

pub enum Dialog {
    Import {
        import: Box<Import>,
        delka: usize,
        jen_stred: bool,
        dron: bool,
        ukaz_hdr: bool,
        auto: VolbyAuto,
    },
    Nastaveni,
    Ucty,
    Aktualizace,
    OAplikaci,
    Zkratky,
    Neulozeno(Dalsi),
    ChybaUlozeni(String, Option<std::path::PathBuf>, Dalsi),
    Nahradit(std::path::PathBuf, Dalsi),
    Prerusit(Dalsi),
    Obnova(Vec<Nedavny>),
    Chybejici,
    SpustitDeflicker,
    Preskupit(usize),
}
impl Dialog {
    pub fn novy_import(i: Import) -> Self {
        let delka = i.serie.as_ref().map_or(1, |s| s.delka);
        let dron = prevlada_dron(&i);
        Self::Import {
            auto: Default::default(),
            ukaz_hdr: i.serie.is_some(),
            import: Box::new(i),
            delka,
            jen_stred: false,
            dron,
        }
    }
    /// Zda jde dialog zavřít klávesou Esc nebo klepnutím vedle.
    fn zavira(&self) -> bool {
        !matches!(self, Self::Import { .. } | Self::Obnova(_))
    }
}

#[derive(PartialEq)]
enum Co {
    Zustat,
    Zavrit,
}

fn titulek(ui: &mut Ui, s: &str, popis: Option<&str>) {
    popisek(ui, s, tucne(18.), TEXT);
    if let Some(p) = popis {
        ui.add_space(4.);
        ui.add(
            egui::Label::new(
                egui::RichText::new(p)
                    .font(zaklad())
                    .color(TEXT2)
                    .line_height(Some(19.)),
            )
            .wrap(),
        );
    }
    ui.add_space(16.);
}
/// Spodní řada tlačítek zarovnaná vpravo, hlavní akce úplně vpravo.
fn tlacitka(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.add_space(20.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let mut u = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("tlacitka")
            .max_rect(r)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    u.spacing_mut().item_spacing.x = 8.;
    f(&mut u);
}
fn tl<'a>(s: &'a str) -> Tl<'a> {
    Tl::nove(s).vyska(34.)
}

impl Aplikace {
    pub fn dialogy(&mut self) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let w = match &d {
            Dialog::Import { .. } | Dialog::Nastaveni | Dialog::Zkratky | Dialog::Aktualizace => {
                520.
            }
            Dialog::ChybaUlozeni(..) => 580.,
            Dialog::OAplikaci => 380.,
            _ => 440.,
        };
        let zavira = d.zavira();
        let ctx = self.ctx.clone();
        let o = egui::Modal::new(egui::Id::unique("dialog"))
            .backdrop_color(egui::Color32::from_black_alpha(140))
            .frame(
                egui::Frame::new()
                    .fill(ctx.global_style().visuals.window_fill)
                    .stroke(ctx.global_style().visuals.window_stroke)
                    .corner_radius(CornerRadius::same(14))
                    .shadow(ctx.global_style().visuals.window_shadow)
                    .inner_margin(24),
            )
            .show(&ctx, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 0.;
                if matches!(d, Dialog::Import { .. }) {
                    let vyska = (ctx.content_rect().height() - 72.).max(200.);
                    egui::ScrollArea::vertical()
                        .max_height(vyska)
                        // Bez toho by okno zůstalo nízké a tlačítka by se schovala.
                        .min_scrolled_height(vyska)
                        .show(ui, |ui| self.obsah_dialogu(ui, &mut d))
                        .inner
                } else {
                    self.obsah_dialogu(ui, &mut d)
                }
            });
        let zavrit = o.inner == Co::Zavrit || (zavira && o.should_close());
        // Akce uvnitř mohla otevřít jiný dialog, ten má přednost.
        if !zavrit && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    fn obsah_dialogu(&mut self, ui: &mut Ui, d: &mut Dialog) -> Co {
        match d {
            Dialog::Import {
                import,
                delka,
                jen_stred,
                dron,
                ukaz_hdr,
                auto,
            } => {
                if auto.ucty {
                    if self.dialog_uctu(ui) == Co::Zavrit
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        auto.ucty = false;
                    }
                    Co::Zustat
                } else {
                    self.dialog_importu(ui, import, delka, jen_stred, dron, ukaz_hdr, auto)
                }
            }
            Dialog::Nastaveni => self.dialog_nastaveni(ui),
            Dialog::Ucty => self.dialog_uctu(ui),
            Dialog::Aktualizace => self.dialog_aktualizace(ui),
            Dialog::OAplikaci => self.dialog_o_aplikaci(ui),
            Dialog::Zkratky => dialog_zkratek(ui),
            Dialog::Nahradit(cesta, dalsi) => {
                titulek(
                    ui,
                    t!("Nahradit existující projekt?", "Replace existing project?"),
                    Some(&tf!(
                        "Projekt „{}“ už existuje. Nahrazením přijdete o jeho dosavadní úpravy.",
                        "The project “{}” already exists. Replacing it discards its existing edits.",
                        cesta.display()
                    )),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if tl(t!("Nahradit", "Replace"))
                        .druh(Druh::Nebezpecne)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.uloz_na_cestu(cesta, dalsi.clone());
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::ChybaUlozeni(chyba, cesta, dalsi) => {
                titulek(
                    ui,
                    t!("Projekt se nepodařilo uložit", "Couldn’t save project"),
                    Some(chyba),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Zkusit znovu", "Try again"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        if let Some(c) = cesta {
                            self.uloz_na_cestu(c, dalsi.clone());
                        } else if *dalsi == Dalsi::Nic {
                            self.uloz(false);
                        } else {
                            self.proved(dalsi.clone());
                        }
                        co = Co::Zavrit;
                    }
                    if tl(t!("Uložit jinam…", "Save As…")).ukaz(ui).clicked()
                        && self.uloz_jinam(dalsi.clone())
                    {
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zahodit změny", "Discard changes"))
                        .druh(Druh::Nebezpecne)
                        .ukaz(ui)
                        .clicked()
                    {
                        let puvodni = self.otevreny.as_ref().and_then(|o| o.cesta.clone());
                        self.zahod_rozpracovany();
                        if *dalsi == Dalsi::Nic
                            && let Some(c) = puvodni
                        {
                            self.otevri_slozku_projektu(&c);
                        } else {
                            self.proved(dalsi.clone());
                        }
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::Neulozeno(dalsi) => {
                let dalsi = dalsi.clone();
                titulek(
                    ui,
                    t!("Uložit projekt?", "Save project?"),
                    Some(t!(
                        "Projekt zatím nemá své místo. Když ho neuložíte, úpravy zmizí. Fotografie zůstanou beze změny.",
                        "If you don’t save this project, your edits will be lost. Your photos will stay unchanged."
                    )),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Uložit…", "Save…"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                        && self.uloz_jinam(dalsi.clone())
                    {
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                        self.smi_zavrit = false;
                        return;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if tl(t!("Neukládat", "Don’t save"))
                            .druh(Druh::Nebezpecne)
                            .ukaz(ui)
                            .clicked()
                        {
                            self.zahod_rozpracovany();
                            self.proved(dalsi.clone());
                            co = Co::Zavrit;
                        }
                    });
                });
                co
            }
            Dialog::Prerusit(dalsi) => {
                let dalsi = dalsi.clone();
                if self.uloha(Uloha::Export).is_none() {
                    self.prejdi(dalsi);
                    return Co::Zavrit;
                }
                titulek(
                    ui,
                    t!("Export ještě běží", "Export in progress"),
                    Some(t!(
                        "Když teď skončíte, export se zruší a neúplný soubor se smaže.",
                        "Quitting now cancels the export and deletes the incomplete file."
                    )),
                );
                if let Some(q) = self.uloha(Uloha::Export) {
                    pruh(ui, q.podil());
                }
                self.obnov_prubeh(0.2);
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Nechat doběhnout", "Let export finish"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zrušit export a skončit", "Cancel export and quit"))
                        .druh(Druh::Nebezpecne)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.stroj.zrus(Uloha::Export);
                        co = Co::Zavrit;
                        if self.neulozeny() {
                            self.dialog = Some(Dialog::Neulozeno(dalsi.clone()));
                        } else {
                            self.proved(dalsi.clone());
                        }
                    }
                });
                co
            }
            Dialog::Obnova(v) => {
                titulek(
                    ui,
                    t!(
                        "Pokračovat v rozpracované práci?",
                        "Resume your unsaved work?"
                    ),
                    Some(t!(
                        "Aplikace minule skončila dřív, než jste projekt uložili. Poslední stav je zachovaný.",
                        "The app closed before you saved your project. You can pick up where you left off."
                    )),
                );
                let mut otevrit = None;
                egui::ScrollArea::vertical()
                    .max_height(220.)
                    .show(ui, |ui| {
                        for (k, n) in v.iter().enumerate() {
                            let (r, o) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 44.),
                                Sense::click(),
                            );
                            let p = ui.painter();
                            p.rect_filled(
                                r.shrink2(vec2(0., 2.)),
                                CornerRadius::same(8),
                                if o.hovered() { PRVEK_NAD } else { PRVEK },
                            );
                            let y = r.center().y;
                            ikony::kresli(p, pos2(r.left() + 20., y), Ikona::Projekt, MODRA_SVETLA);
                            let t = text(
                                p,
                                pos2(r.right() - 12., y),
                                Align2::RIGHT_CENTER,
                                &format!(
                                    "{} · {}",
                                    pocet(
                                        n.snimku,
                                        ["snímek", "snímky", "snímků"],
                                        ["frame", "frames"]
                                    ),
                                    pred(n.cas)
                                ),
                                male(),
                                TEXT2,
                            );
                            text_do(
                                p,
                                pos2(r.left() + 40., y),
                                Align2::LEFT_CENTER,
                                &n.nazev,
                                zaklad(),
                                TEXT,
                                t.left() - r.left() - 50.,
                            );
                            o.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Button,
                                    true,
                                    tf!("Obnovit {}", "Recover {}", n.nazev),
                                )
                            });
                            if o.clicked() {
                                otevrit = Some(k);
                            }
                        }
                    });
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Pokračovat", "Continue"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        otevrit = Some(0);
                    }
                    if tl(t!("Později", "Later")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if tl(t!("Zahodit vše", "Discard all"))
                            .druh(Druh::Nebezpecne)
                            .ukaz(ui)
                            .clicked()
                        {
                            crate::aplikace::smaz_opustene(&self.prostredi, v);
                            co = Co::Zavrit;
                        }
                    });
                });
                if let Some(k) = otevrit {
                    self.obnov(&v[k].cesta);
                    return Co::Zavrit;
                }
                co
            }
            Dialog::Chybejici => {
                let Some(p) = self.projekt() else {
                    return Co::Zavrit;
                };
                let chybi = p.chybejici();
                if chybi.is_empty() {
                    self.stroj.zkus_znovu();
                    return Co::Zavrit;
                }
                let s = tf!(
                    "{} na původním místě {}. Připojte disk, nebo ukažte složku, kam jste je přesunuli.",
                    "{} {} missing from the original location. Reconnect the drive or choose the folder you moved them to.",
                    pocet(
                        chybi.len(),
                        ["fotografie", "fotografie", "fotografií"],
                        ["photo", "photos"]
                    ),
                    t!(
                        if (2..5).contains(&chybi.len()) {
                            "nejsou"
                        } else {
                            "není"
                        },
                        if chybi.len() == 1 { "is" } else { "are" }
                    )
                );
                let kde = chybi[0].parent().unwrap_or(chybi[0]).display().to_string();
                titulek(ui, t!("Fotografie chybí", "Missing photos"), Some(&s));
                udaj(
                    ui,
                    t!("Naposledy ve složce", "Last known folder"),
                    &nazev_souboru(std::path::Path::new(&kde)),
                )
                .on_hover_text(kde);
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Vybrat složku…", "Choose folder…"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                        && let Some(d) = rfd::FileDialog::new()
                            .set_title(t!("Kde jsou fotografie", "Locate photos"))
                            .pick_folder()
                    {
                        self.presmeruj(&d);
                        if self.projekt().is_some_and(|p| p.chybejici().is_empty()) {
                            co = Co::Zavrit;
                        }
                    }
                    if tl(t!("Pokračovat bez nich", "Continue without photos"))
                        .ukaz(ui)
                        .clicked()
                    {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::Preskupit(delka) => {
                titulek(
                    ui,
                    t!(
                        "Změna seskupení odebere vytvořené snímky.",
                        "Changing the grouping removes created frames."
                    ),
                    None,
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if tl(t!("Změnit seskupení", "Change grouping"))
                        .druh(Druh::Nebezpecne)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.preskup_potvrzene(*delka);
                        co = Co::Zavrit;
                    }
                    if tl(t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::SpustitDeflicker => {
                titulek(
                    ui,
                    t!(
                        "Odstranit blikání podle návrhu?",
                        "Remove flicker as suggested?"
                    ),
                    Some(t!(
                        "Úpravy se změnily, proto se má blikání změřit a odstranit znovu.",
                        "Your edits changed. Measure and remove flicker again."
                    )),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni(t!("Odstranit blikání", "Remove flicker"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.nastav_krok(crate::aplikace::Krok::Deflicker);
                        self.deflickeruj();
                        co = Co::Zavrit;
                    }
                    if tl(t!("Později", "Later")).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
        }
    }

    pub fn presmeruj(&mut self, slozka: &std::path::Path) {
        let mut nalezeno = 0;
        self.uprav(|p| nalezeno = p.presmeruj(slozka));
        if nalezeno == 0 {
            self.chyba(t!(
                "V této složce chybějící fotografie nejsou.",
                "This folder doesn’t contain the missing photos."
            ));
        } else {
            self.nahled.zapomen();
            self.hlaska(tf!(
                "Nalezeno: {}.",
                "Found {}.",
                pocet(
                    nalezeno,
                    ["fotografie", "fotografie", "fotografií"],
                    ["photo", "photos"]
                )
            ));
        }
    }

    pub fn potvrd_import(&mut self, i: Import, delka: usize, jen_stred: bool) {
        let dron = prevlada_dron(&i);
        self.potvrd_import_s_dronem(i, delka, jen_stred, dron, false);
    }

    fn potvrd_import_s_dronem(
        &mut self,
        i: Import,
        delka: usize,
        jen_stred: bool,
        dron: bool,
        auto: bool,
    ) {
        let (mut p, zbytek) = i.projekt(delka);
        for s in &mut p.snimky {
            s.jen_reference = jen_stred && delka > 1;
        }
        if p.snimky.is_empty() {
            self.chyba(t!(
                "Fotografií je méně než expozic v jedné sérii.",
                "There aren’t enough photos for one HDR bracket."
            ));
            return;
        }
        self.prejdi(Dalsi::DokoncitImport(Box::new(p), zbytek, dron, auto));
    }

    #[allow(clippy::too_many_arguments)]
    fn dialog_importu(
        &mut self,
        ui: &mut Ui,
        i: &mut Import,
        delka: &mut usize,
        jen_stred: &mut bool,
        dron: &mut bool,
        ukaz_hdr: &mut bool,
        auto: &mut VolbyAuto,
    ) -> Co {
        let n = i.fotky.len();
        titulek(
            ui,
            &i.nazev,
            Some(&tf!(
                "{} připraveno k importu",
                "{} ready to import",
                pocet(
                    n,
                    ["fotografie", "fotografie", "fotografií"],
                    ["photo", "photos"]
                )
            )),
        );
        let raw = i.fotky.iter().filter(|f| je_raw(&f.cesta)).count();
        let druh = match raw {
            0 => t!("JPG a další", "JPG and other formats").into(),
            r if r == n => "RAW".to_owned(),
            r => tf!("RAW {r}, ostatní {}", "RAW {r}, other {}", n - r),
        };
        udaj(ui, t!("Druh souborů", "File type"), &druh);
        let m = &i.fotky[0].meta;
        udaj(
            ui,
            t!("Fotoaparát", "Camera"),
            if m.fotoaparat.is_empty() {
                t!("neznámý", "Unknown")
            } else {
                &m.fotoaparat
            },
        );
        if m.sirka > 0 {
            udaj(
                ui,
                t!("Rozlišení", "Resolution"),
                &format!("{} × {}", m.sirka, m.vyska),
            );
        }
        if let (Some(a), Some(b)) = (m.cas, i.fotky[n - 1].meta.cas) {
            udaj(
                ui,
                t!("Pořízeno", "Captured"),
                &tf!(
                    "{}, {} až {}",
                    "{}, {} to {}",
                    datum(a).0,
                    datum(a).1,
                    datum(b).1
                ),
            );
        }
        ui.add_space(16.);
        if !*ukaz_hdr {
            *ukaz_hdr = Tl::nove(t!("Fotili jste série HDR?", "Did you shoot HDR brackets?"))
                .ukaz(ui)
                .clicked();
        } else {
            ui.horizontal(|ui| {
                popisek(ui, t!("Série HDR", "HDR brackets"), tucne(13.), TEXT);
                if let Some(s) = &i.serie {
                    ui.add_space(4.);
                    odznak(
                        ui,
                        &tf!(
                            "Rozpoznáno: {}",
                            "Detected {}",
                            pocet(
                                s.delka,
                                ["expozice", "expozice", "expozic"],
                                ["exposure", "exposures"]
                            )
                        ),
                        HOTOVO,
                    );
                }
            });
            ui.add_space(4.);
            crate::panely::volba_delky(ui, delka);
            if *delka > 1 {
                ui.add_space(8.);
                crate::panely::volba_stredu(ui, jen_stred);
            }
            ui.add_space(8.);
        }
        let (snimku, zbyde) = jadro::pocty_importu(n, *delka, i.serie.as_ref());
        let s = match (&i.serie, *delka) {
            (Some(s), 1) => tf!(
                "Fotografie vypadají jako série po {} expozicích. Bez sloučení by video blikalo.",
                "These photos appear to be brackets of {} exposures. The video may flicker if you leave them separate.",
                s.delka
            ),
            (_, 1) => t!(
                "Každá fotografie bude jeden snímek videa. Opakující se série expozic se nenašla.",
                "Each photo becomes one video frame. No repeating exposure brackets were detected."
            )
            .into(),
            (_, d) if *jen_stred => tf!(
                "Z každé série {} se použije jen prostřední, jako byste fotili jednou. Volbu můžete kdykoli změnit v kroku HDR.",
                "Use only the middle exposure from each bracket ({}). You can change this in the HDR step.",
                pocet(
                    d,
                    ["expozice", "expozic", "expozic"],
                    ["exposure", "exposures"]
                )
            ),
            (_, d) => tf!(
                "Vždy {} se sloučí do jednoho snímku.",
                "Merge each group of {} into one frame.",
                pocet(
                    d,
                    ["expozice", "expozice", "expozic"],
                    ["exposure", "exposures"]
                )
            ),
        };
        odstavec(ui, s);
        ui.add_space(12.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(RADIUS), PRVEK.gamma_multiply(0.7));
        text(
            p,
            r.left_center() + vec2(14., 0.),
            Align2::LEFT_CENTER,
            t!("Vznikne", "Result"),
            zaklad(),
            TEXT2,
        );
        let fps = NastaveniExportu::default().fps;
        text(
            p,
            r.right_center() - vec2(14., 0.),
            Align2::RIGHT_CENTER,
            &tf!(
                "{} · {} při {fps} sn./s",
                "{} · {} at {fps} fps",
                pocet(snimku, ["snímek", "snímky", "snímků"], ["frame", "frames"]),
                trvani(snimku as f64 / fps as f64)
            ),
            tucne(13.),
            TEXT,
        );

        let mut varovani = i.upozorneni.clone();
        if zbyde > 0 {
            varovani.insert(
                0,
                tf!(
                    "Poslední série není úplná. {} se nepoužije.",
                    "The last bracket is incomplete. Skipping {}.",
                    pocet(
                        zbyde,
                        ["fotografie", "fotografie", "fotografií"],
                        ["photo", "photos"]
                    )
                ),
            );
        }
        if !i.vadne.is_empty() {
            let jmena: Vec<_> = i
                .vadne
                .iter()
                .take(3)
                .map(|v| nazev_souboru(&v.0))
                .collect();
            let dal = if i.vadne.len() > 3 {
                tf!(
                    " a {}",
                    " and {}",
                    pocet(
                        i.vadne.len() - 3,
                        ["další", "další", "dalších"],
                        ["more", "more"]
                    )
                )
            } else {
                String::new()
            };
            varovani.insert(
                0,
                tf!(
                    "{} nejde načíst: {}{dal}.",
                    "Couldn’t load {}: {}{dal}.",
                    pocet(
                        i.vadne.len(),
                        ["soubor", "soubory", "souborů"],
                        ["file", "files"]
                    ),
                    jmena.join(", ")
                ),
            );
        }
        if !varovani.is_empty() {
            ui.add_space(12.);
            egui::ScrollArea::vertical()
                .max_height(140.)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.;
                    for v in &varovani {
                        zprava(ui, Ikona::Varovani, VAROVANI, v);
                    }
                });
        }
        ui.add_space(8.);
        zaskrtnuti(ui, &mut auto.zapnuto, "FullAuto");
        odstavec(
            ui,
            t!(
                "AI udělá všechny úpravy za vás. Na konci porovnáte video před a po a spustíte export.",
                "AI will make all edits for you. At the end, compare the video before and after and start the export."
            ),
        );
        ui.add_space(8.);
        let mut prihlasit = false;
        if auto.zapnuto {
            self.vyber_sluzby_s_nazvem(ui, t!("Místní AI", "Local AI"));
            let sluzba = self.nastaveni.sluzba;
            self.ucet(ui, sluzba);
            prihlasit = !matches!(self.asist.stav(sluzba), Some(asistent::Stav::Prihlasen(_)));
            if sluzba != Sluzba::Lokalni {
                odstavec(
                    ui,
                    t!(
                        "Službě se odešlou zmenšené náhledy záchytných fotek.",
                        "Reduced-size previews of keyframes will be sent to the service."
                    ),
                );
            }
        } else {
            zaskrtnuti(
                ui,
                dron,
                t!("Vyrovnat roztřesený záběr", "Stabilize shaky footage"),
            );
            odstavec(
                ui,
                t!(
                    "Pro dron, kolejnici i stativ ve větru",
                    "For drones, sliders and tripods in the wind"
                ),
            );
        }
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni(if prihlasit {
                if self.nastaveni.sluzba == Sluzba::Lokalni {
                    t!("Nastavit místní AI", "Set up local AI")
                } else {
                    t!("Přihlásit se", "Sign in")
                }
            } else {
                t!("Vytvořit projekt", "Create project")
            })
            .vyska(34.)
            .povoleno(snimku > 0)
            .ukaz(ui)
            .clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) && snimku > 0
            {
                if prihlasit {
                    auto.ucty = true;
                    return;
                }
                self.potvrd_import_s_dronem(i.clone(), *delka, *jen_stred, *dron, auto.zapnuto);
                co = Co::Zavrit;
            }
            if tl(t!("Zrušit", "Cancel")).ukaz(ui).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                co = Co::Zavrit;
            }
        });
        co
    }

    fn dialog_nastaveni(&mut self, ui: &mut Ui) -> Co {
        titulek(ui, t!("Nastavení", "Settings"), None);
        nadpis(ui, t!("Jazyk", "Language"));
        ui.add_space(4.);
        let mut j = self.nastaveni.jazyk;
        let volby = [
            (
                None,
                t!(
                    crate::platforma("Podle macOS", "Podle Windows"),
                    crate::platforma("Same as macOS", "Same as Windows")
                ),
            ),
            (Some(Jazyk::Cestina), "Čeština"),
            (Some(Jazyk::Anglictina), "English"),
        ];
        let w = ui.available_width();
        let zmena = prepinac(ui, "Jazyk", &mut j, &volby, w);
        if anglicky() {
            let id = ui.make_persistent_id(("prepinac", "Jazyk"));
            for (k, (_, volba)) in volby.iter().enumerate() {
                ui.ctx().accesskit_node_builder(id.with(k), |uzel| {
                    uzel.set_label(format!("Language: {volba}"));
                });
            }
        }
        if zmena {
            self.nastaveni.jazyk = j;
            self.nastaveni.uloz(&self.prostredi);
            self.nastaveni.pouzij_jazyk();
            crate::nabidka::vytvor(&self.ctx);
        }
        ui.add_space(20.);
        nadpis(ui, t!("Aktualizace", "Updates"));
        let mut k = self.nastaveni.kontrolovat;
        if vypinac(
            ui,
            t!(
                "Kontrolovat při spuštění a každých 24 hodin",
                "Check at launch and every 24 hours"
            ),
            &mut k,
        )
        .changed()
        {
            self.nastaveni.kontrolovat = k;
            self.nastaveni.uloz(&self.prostredi);
        }
        ui.add_space(4.);
        let stav = match &self.akt {
            Akt::Nic => tf!("Nainstalovaná verze {VERZE}", "Installed version {VERZE}"),
            Akt::Kontrola { .. } => t!("Zjišťuje se nová verze…", "Checking for updates…").into(),
            Akt::Aktualni => tf!(
                "Verze {VERZE} je nejnovější",
                "Version {VERZE} is up to date"
            ),
            Akt::Nova(n) => tf!(
                "K dispozici je verze {}",
                "Version {} is available",
                n.verze
            ),
            Akt::Priprava { prubeh, .. } => prubeh.faze().into(),
            Akt::Pripravena(..) => t!("Aktualizace je připravená", "Update ready").into(),
            Akt::Chyba(e) => e.clone(),
        };
        let nova = matches!(
            self.akt,
            Akt::Nova(_) | Akt::Priprava { .. } | Akt::Pripravena(..)
        );
        radek_akce(
            ui,
            &stav,
            if nova {
                t!("Zobrazit", "Show")
            } else {
                t!("Zkontrolovat aktualizace", "Check for updates")
            },
            !matches!(self.akt, Akt::Kontrola { .. }),
        )
        .then(|| {
            if nova {
                self.dialog = Some(Dialog::Aktualizace);
            } else {
                self.zkontroluj_aktualizace(true);
            }
        });
        ui.add_space(20.);
        nadpis(ui, t!("Mezipaměť náhledů", "Preview cache"));
        if self.panel.mezipamet.is_none() {
            let (s, c) = (self.stroj.clone(), self.ctx.clone());
            self.panel.mezipamet = Some((None, Prace::spust(&c, move |_| s.velikost_mezipameti())));
        }
        let v = self.panel.mezipamet.as_mut().and_then(|(v, p)| {
            if let Some(Some(x)) = p.hotovo() {
                *v = Some(x);
            }
            *v
        });
        let s = v.map_or(
            t!("Počítá se velikost…", "Calculating size…").into(),
            |v| {
                tf!(
                    "Zabírá {}, nejvýš 30\u{a0}GB",
                    "Using {} of 30\u{a0}GB",
                    velikost(v)
                )
            },
        );
        if radek_akce(ui, &s, t!("Vymazat", "Clear"), v.is_some_and(|v| v > 0)) {
            self.stroj.vymaz_mezipamet();
            self.panel.mezipamet = None;
            self.hlaska(t!(
                "Mezipaměť se maže. Náhledy se podle potřeby připraví znovu.",
                "Clearing the cache. Previews will regenerate as needed."
            ));
        }
        odstavec(
            ui,
            t!(
                "Smazání nic neztratí, jen další otevření projektu potrvá déle.",
                "Clearing previews may make projects slower to open next time. Your work is safe."
            ),
        );
        ui.add_space(20.);
        nadpis(ui, t!("Asistent", "Assistant"));
        self.vyber_sluzby(ui);
        if self.nastaveni.sluzba == Sluzba::Lokalni {
            odstavec(
                ui,
                t!(
                    crate::platforma(
                        "Fotky ani zadání neopustí tento Mac.",
                        "Fotky ani zadání neopustí tento počítač."
                    ),
                    crate::platforma(
                        "Photos and requests never leave this Mac.",
                        "Photos and requests never leave this PC."
                    )
                ),
            );
        } else {
            let mut s = self.nastaveni.souhlas;
            if vypinac(
                ui,
                t!(
                    "Posílat zvolené službě zmenšené náhledy",
                    "Send small previews to the selected service"
                ),
                &mut s,
            )
            .changed()
            {
                self.nastaveni.souhlas = s;
                self.nastaveni.uloz(&self.prostredi);
            }
        }
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni(t!("Hotovo", "Done"))
                .vyska(34.)
                .ukaz(ui)
                .clicked()
            {
                co = Co::Zavrit;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if tl(t!("Klávesové zkratky", "Keyboard shortcuts"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.dialog = Some(Dialog::Zkratky);
                }
                if tl(t!("O aplikaci", "About")).ukaz(ui).clicked() {
                    self.dialog = Some(Dialog::OAplikaci);
                }
            });
        });
        if co == Co::Zavrit {
            self.panel.mezipamet = None;
        }
        co
    }

    fn dialog_uctu(&mut self, ui: &mut Ui) -> Co {
        titulek(
            ui,
            t!("Účty", "Accounts"),
            Some(t!(
                crate::platforma(
                    "Claude a ChatGPT používají vaše předplatné, přihlásíte se na jejich oficiální stránce i účtem Google. Aplikace nikdy nevidí heslo ani přístupový klíč. Místní AI běží v tomto Macu bez účtu.",
                    "Claude a ChatGPT používají vaše předplatné, přihlásíte se na jejich oficiální stránce i účtem Google. Aplikace nikdy nevidí heslo ani přístupový klíč. Místní AI běží v tomto počítači bez účtu."
                ),
                crate::platforma(
                    "Claude and ChatGPT use your subscription. You sign in on their official pages, with Google if you like. TimeLapse never sees your password or access key. Local AI runs on this Mac without an account.",
                    "Claude and ChatGPT use your subscription. You sign in on their official pages, with Google if you like. TimeLapse never sees your password or access key. Local AI runs on this PC without an account."
                )
            )),
        );
        for s in [Sluzba::Claude, Sluzba::ChatGpt, Sluzba::Lokalni] {
            egui::Frame::new()
                .fill(PRVEK.gamma_multiply(0.7))
                .corner_radius(RADIUS_KARTY)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    nadpis(ui, s.nazev());
                    ui.push_id(s as u8, |ui| self.ucet(ui, s));
                });
            ui.add_space(8.);
        }
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni(t!("Hotovo", "Done"))
                .vyska(34.)
                .ukaz(ui)
                .clicked()
            {
                co = Co::Zavrit;
            }
        });
        co
    }

    fn dialog_aktualizace(&mut self, ui: &mut Ui) -> Co {
        let nova = match &self.akt {
            Akt::Nova(n) | Akt::Priprava { nova: n, .. } | Akt::Pripravena(n, _) => Some(n.clone()),
            _ => None,
        };
        let mut co = Co::Zustat;
        let Some(n) = nova else {
            let s = match &self.akt {
                Akt::Chyba(e) => e.clone(),
                Akt::Kontrola { .. } => {
                    t!("Zjišťuje se nová verze…", "Checking for updates…").into()
                }
                _ => tf!(
                    "Verze {VERZE} je nejnovější.",
                    "Version {VERZE} is up to date."
                ),
            };
            titulek(ui, t!("Aktualizace", "Updates"), Some(&s));
            tlacitka(ui, |ui| {
                if Tl::hlavni(t!("Zavřít", "Close"))
                    .vyska(34.)
                    .ukaz(ui)
                    .clicked()
                {
                    co = Co::Zavrit;
                }
                #[cfg(windows)]
                if matches!(self.akt, Akt::Chyba(_))
                    && tl(t!("Otevřít stránku vydání", "Open release page"))
                        .ukaz(ui)
                        .clicked()
                {
                    otevri(std::path::Path::new(&format!(
                        "https://github.com/{}/releases/latest",
                        crate::aplikace::REPOZITAR
                    )));
                }
                if tl(t!("Zkusit znovu", "Try again")).ukaz(ui).clicked() {
                    self.zkontroluj_aktualizace(true);
                }
            });
            return co;
        };
        titulek(
            ui,
            &tf!("Nová verze {}", "New version {}", n.verze),
            Some(&tf!(
                "Teď používáte verzi {VERZE}.",
                "You’re using version {VERZE}."
            )),
        );
        egui::Frame::new()
            .fill(POLE)
            .corner_radius(RADIUS)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(220.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let s = if n.poznamky.trim().is_empty() {
                            t!(
                                "Autor k této verzi nepřidal popis.",
                                "No release notes are available."
                            )
                        } else {
                            n.poznamky.trim()
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(s).font(zaklad()).line_height(Some(19.)),
                            )
                            .wrap(),
                        );
                    });
            });
        ui.add_space(12.);
        match &self.akt {
            Akt::Priprava { prubeh, .. } => {
                let (f, p) = (prubeh.faze(), prubeh.podil());
                udaj(ui, f, &jadro::tf!("{}\u{a0}%", "{}%", (p * 100.).round()));
                pruh(ui, p);
            }
            Akt::Pripravena(..) => match self.brani_restartu() {
                Some(s) => zprava(
                    ui,
                    Ikona::Info,
                    MODRA_SVETLA,
                    &tf!(
                        "Aktualizace je připravená. {s} Pak se aplikace sama restartuje.",
                        "The update is ready. {s} The app will then restart automatically."
                    ),
                ),
                None => zprava(
                    ui,
                    Ikona::Hotovo,
                    HOTOVO,
                    t!("Aktualizace je připravená.", "The update is ready."),
                ),
            },
            _ if !n.lze_nainstalovat() => zprava(
                ui,
                Ikona::Info,
                TEXT2,
                t!(
                    "Toto vydání nejde ověřit, proto ho stáhněte ručně ze stránky vydání.",
                    "This release couldn’t be verified. Download it from the release page."
                ),
            ),
            _ => {}
        }
        let (stahuje, pripravena) = (
            matches!(self.akt, Akt::Priprava { .. }),
            matches!(self.akt, Akt::Pripravena(..)),
        );
        tlacitka(ui, |ui| {
            if pripravena {
                if self.neulozeny() {
                    if Tl::hlavni(t!("Uložit projekt…", "Save project…"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.uloz(false);
                    }
                } else if !self.restart
                    && Tl::hlavni(t!("Restartovat", "Restart"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                {
                    self.restart = true;
                }
            } else if !stahuje {
                if n.lze_nainstalovat() {
                    if Tl::hlavni(t!("Nainstalovat a restartovat", "Install and restart"))
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.stahni_aktualizaci();
                    }
                } else if Tl::hlavni(t!("Otevřít stránku vydání", "Open release page"))
                    .vyska(34.)
                    .povoleno(n.stranka.starts_with("https://"))
                    .ukaz(ui)
                    .clicked()
                {
                    otevri(std::path::Path::new(&n.stranka));
                }
            }
            if stahuje {
                if tl(t!("Zrušit stahování", "Cancel download"))
                    .ukaz(ui)
                    .clicked()
                {
                    self.restart = false;
                    self.akt = Akt::Nova(n.clone());
                }
                if tl(t!("Skrýt", "Hide")).ukaz(ui).clicked() {
                    co = Co::Zavrit;
                }
            } else if tl(t!("Později", "Later")).ukaz(ui).clicked() {
                self.restart = false;
                co = Co::Zavrit;
            }
        });
        co
    }

    fn dialog_o_aplikaci(&mut self, ui: &mut Ui) -> Co {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 120.), Sense::hover());
        let p = ui.painter();
        let z = Rect::from_center_size(pos2(r.center().x, r.top() + 32.), Vec2::splat(44.));
        p.rect_filled(z, CornerRadius::same(11), MODRA);
        ikony::kresli(p, z.center(), Ikona::Znak, egui::Color32::WHITE);
        text(
            p,
            pos2(r.center().x, r.top() + 78.),
            Align2::CENTER_CENTER,
            "TimeLapse",
            tucne(18.),
            TEXT,
        );
        text(
            p,
            pos2(r.center().x, r.top() + 102.),
            Align2::CENTER_CENTER,
            &tf!("Verze {VERZE}", "Version {VERZE}"),
            zaklad(),
            TEXT2,
        );
        ui.add_space(16.);
        ui.vertical_centered(|ui| {
            odstavec(ui, t!(crate::platforma("Z fotografií udělá hladký časosběr bez blikání. Vše se počítá v tomto Macu a originály zůstávají beze změny.","Z fotografií udělá hladký časosběr bez blikání. Vše se počítá v tomto počítači a originály zůstávají beze změny."), crate::platforma("Turn photos into a smooth, flicker-free timelapse. Processing happens on this Mac and preserves your originals.","Turn photos into a smooth, flicker-free timelapse. Processing happens on this PC and preserves your originals.")));
            ui.add_space(12.);
            odstavec(ui, t!("Vytvořil OnZy · © 2026", "Created by OnZy · © 2026"));
        });
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni(t!("Zavřít", "Close"))
                .vyska(34.)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                co = Co::Zavrit;
            }
        });
        co
    }
}

/// Stav vlevo a tlačítko vpravo na společném středu.
fn radek_akce(ui: &mut Ui, s: &str, akce: &str, povoleno: bool) -> bool {
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
    let w = (sirka(ui, akce, zaklad()) + 24.).ceil();
    text_do(
        ui.painter(),
        r.left_center(),
        Align2::LEFT_CENTER,
        s,
        zaklad(),
        TEXT2,
        r.width() - w - 12.,
    );
    o.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Status, true, s));
    let c = Rect::from_min_max(
        pos2(r.right() - w, r.center().y - RADEK / 2.),
        pos2(r.right(), r.center().y + RADEK / 2.),
    );
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt(akce).max_rect(c));
    Tl::nove(akce)
        .sirka(w)
        .povoleno(povoleno)
        .ukaz(&mut u)
        .clicked()
}

fn dialog_zkratek(ui: &mut Ui) -> Co {
    titulek(ui, t!("Klávesové zkratky", "Keyboard shortcuts"), None);
    let l = [
        (
            crate::platforma("⌘N", "Ctrl+N"),
            t!("Nový projekt z fotografií", "New project from photos"),
        ),
        (
            crate::platforma("⌘O", "Ctrl+O"),
            t!("Otevřít projekt", "Open project"),
        ),
        (crate::platforma("⌘S", "Ctrl+S"), t!("Uložit", "Save")),
        (
            crate::platforma("⇧⌘S", "Ctrl+Shift+S"),
            t!("Uložit jako", "Save As"),
        ),
        (
            crate::platforma("⌘W", "Ctrl+W"),
            t!("Zavřít projekt", "Close project"),
        ),
        (crate::platforma("⌘Z", "Ctrl+Z"), t!("Zpět", "Undo")),
        (crate::platforma("⇧⌘Z", "Ctrl+Shift+Z"), t!("Vpřed", "Redo")),
        (
            crate::platforma("⌘C", "Ctrl+C"),
            t!("Kopírovat úpravy", "Copy edits"),
        ),
        (
            crate::platforma("⌘V", "Ctrl+V"),
            t!("Vložit úpravy", "Paste edits"),
        ),
        (
            crate::platforma("⌘A", "Ctrl+A"),
            t!("Vybrat vše v tabulce", "Select all in table"),
        ),
        (crate::platforma("⌘E", "Ctrl+E"), "Export"),
        (
            t!(
                crate::platforma("⌘1 až ⌘9", "Ctrl+1 až Ctrl+9"),
                crate::platforma("⌘1 to ⌘9", "Ctrl+1 to Ctrl+9")
            ),
            t!("Přejít na krok", "Go to step"),
        ),
        (
            crate::platforma("⌘,", "Ctrl+,"),
            t!("Nastavení", "Settings"),
        ),
    ];
    let p = [
        ("C", t!("Ořez", "Crop")),
        (
            t!("Mezerník", "Space"),
            t!("Přehrát nebo pozastavit", "Play or pause"),
        ),
        ("← →", t!("O snímek", "Move one frame")),
        (
            crate::platforma("⇧← ⇧→", "Shift+← Shift+→"),
            t!("O 10 snímků", "Move 10 frames"),
        ),
        (
            "↑ ↓",
            t!("Na sousední záchytnou fotku", "Previous or next keyframe"),
        ),
        ("Home End", t!("Na začátek, na konec", "Go to start or end")),
        (
            "K",
            t!(
                "Přidat nebo zrušit záchytnou fotku",
                "Add or delete keyframe"
            ),
        ),
        (
            "Delete",
            t!(
                "Smazat oblast nebo zrušit záchytnou fotku",
                "Delete area or keyframe"
            ),
        ),
        (
            t!("\\ nebo B", "\\ or B"),
            t!("Před úpravami a po nich", "Before and after edits"),
        ),
        ("Z", t!("Celek nebo 100 %", "Fit or 100 %")),
        (
            t!(
                crate::platforma("⌘ + klik", "Ctrl + klik"),
                crate::platforma("⌘-click", "Ctrl-click")
            ),
            t!("Přidat nebo odebrat fotku", "Toggle photo selection"),
        ),
        (
            t!(
                crate::platforma("⇧ + klik", "Shift + klik"),
                crate::platforma("⇧-click", "Shift-click")
            ),
            t!("Vybrat rozsah", "Select range"),
        ),
        ("Esc", t!("Zrušit výběr", "Deselect")),
        ("?", t!("Tento přehled", "Show shortcuts")),
    ];
    let w = (ui.available_width() - 32.) / 2.;
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), l.len().max(p.len()) as f32 * 28.),
        Sense::hover(),
    );
    for (sl, v) in [&l[..], &p[..]].iter().enumerate() {
        for (i, (k, s)) in v.iter().enumerate() {
            let x = r.left() + sl as f32 * (w + 32.);
            let y = r.top() + i as f32 * 28. + 14.;
            text(
                ui.painter(),
                pos2(x, y),
                Align2::LEFT_CENTER,
                s,
                zaklad(),
                TEXT,
            );
            text(
                ui.painter(),
                pos2(x + w, y),
                Align2::RIGHT_CENTER,
                k,
                zaklad(),
                TEXT2,
            );
        }
    }
    let mut co = Co::Zustat;
    tlacitka(ui, |ui| {
        if Tl::hlavni(t!("Zavřít", "Close"))
            .vyska(34.)
            .ukaz(ui)
            .clicked()
        {
            co = Co::Zavrit;
        }
    });
    co
}
