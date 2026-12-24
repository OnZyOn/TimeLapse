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

pub enum Dialog {
    Import {
        import: Box<Import>,
        delka: usize,
        jen_stred: bool,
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
    Pruvodce {
        pocet: usize,
    },
    SpustitDeflicker,
}
impl Dialog {
    pub fn novy_import(i: Import) -> Self {
        let delka = i.serie.as_ref().map_or(1, |s| s.delka);
        Self::Import {
            import: Box::new(i),
            delka,
            jen_stred: false,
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
                self.obsah_dialogu(ui, &mut d)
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
            } => self.dialog_importu(ui, import, delka, jen_stred),
            Dialog::Nastaveni => self.dialog_nastaveni(ui),
            Dialog::Ucty => self.dialog_uctu(ui),
            Dialog::Aktualizace => self.dialog_aktualizace(ui),
            Dialog::OAplikaci => self.dialog_o_aplikaci(ui),
            Dialog::Zkratky => dialog_zkratek(ui),
            Dialog::Nahradit(cesta, dalsi) => {
                titulek(
                    ui,
                    "Nahradit existující projekt?",
                    Some(&format!(
                        "Projekt „{}“ už existuje. Nahrazením přijdete o jeho dosavadní úpravy.",
                        cesta.display()
                    )),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if tl("Nahradit").druh(Druh::Nebezpecne).ukaz(ui).clicked() {
                        self.uloz_na_cestu(cesta, dalsi.clone());
                        co = Co::Zavrit;
                    }
                    if tl("Zrušit").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::ChybaUlozeni(chyba, cesta, dalsi) => {
                titulek(ui, "Projekt se nepodařilo uložit", Some(chyba));
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Zkusit znovu").vyska(34.).ukaz(ui).clicked() {
                        if let Some(c) = cesta {
                            self.uloz_na_cestu(c, dalsi.clone());
                        } else if *dalsi == Dalsi::Nic {
                            self.uloz(false);
                        } else {
                            self.proved(dalsi.clone());
                        }
                        co = Co::Zavrit;
                    }
                    if tl("Uložit jinam…").ukaz(ui).clicked() && self.uloz_jinam(dalsi.clone()) {
                        co = Co::Zavrit;
                    }
                    if tl("Zrušit").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                    if tl("Zahodit změny")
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
                    "Uložit projekt?",
                    Some(
                        "Projekt zatím nemá své místo. Když ho neuložíte, úpravy zmizí. Fotografie zůstanou beze změny.",
                    ),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Uložit…").vyska(34.).ukaz(ui).clicked()
                        && self.uloz_jinam(dalsi.clone())
                    {
                        co = Co::Zavrit;
                    }
                    if tl("Zrušit").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                        self.smi_zavrit = false;
                        return;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if tl("Neukládat").druh(Druh::Nebezpecne).ukaz(ui).clicked() {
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
                    "Export ještě běží",
                    Some("Když teď skončíte, export se zruší a neúplný soubor se smaže."),
                );
                if let Some(q) = self.uloha(Uloha::Export) {
                    pruh(ui, q.podil());
                }
                self.ctx.request_repaint_after_secs(0.2);
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Nechat doběhnout").vyska(34.).ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                    if tl("Zrušit export a skončit")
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
                    "Pokračovat v rozpracované práci?",
                    Some(
                        "Aplikace minule skončila dřív, než jste projekt uložili. Poslední stav je zachovaný.",
                    ),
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
                                    pocet(n.snimku, "snímek", "snímky", "snímků"),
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
                                    format!("Obnovit {}", n.nazev),
                                )
                            });
                            if o.clicked() {
                                otevrit = Some(k);
                            }
                        }
                    });
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Pokračovat").vyska(34.).ukaz(ui).clicked() {
                        otevrit = Some(0);
                    }
                    if tl("Později").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if tl("Zahodit vše").druh(Druh::Nebezpecne).ukaz(ui).clicked() {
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
                    return Co::Zavrit;
                }
                let s = format!(
                    "{} na původním místě {}. Připojte disk, nebo ukažte složku, kam jste je přesunuli.",
                    pocet(chybi.len(), "fotografie", "fotografie", "fotografií"),
                    if (2..5).contains(&chybi.len()) {
                        "nejsou"
                    } else {
                        "není"
                    }
                );
                let kde = chybi[0].parent().unwrap_or(chybi[0]).display().to_string();
                titulek(ui, "Fotografie chybí", Some(&s));
                udaj(
                    ui,
                    "Naposledy ve složce",
                    &nazev_souboru(std::path::Path::new(&kde)),
                )
                .on_hover_text(kde);
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Vybrat složku…").vyska(34.).ukaz(ui).clicked()
                        && let Some(d) = rfd::FileDialog::new()
                            .set_title("Kde jsou fotografie")
                            .pick_folder()
                    {
                        self.presmeruj(&d);
                        if self.projekt().is_some_and(|p| p.chybejici().is_empty()) {
                            co = Co::Zavrit;
                        }
                    }
                    if tl("Pokračovat bez nich").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::Pruvodce { pocet: k } => {
                let n = self.n();
                titulek(
                    ui,
                    "Navrhnout klíče",
                    Some(
                        "Podle průběhu jasu se rozmístí klíče, včetně prvního a posledního snímku. Současné klíče i vzhled zůstanou, na nových místech ho pak upravíte.",
                    ),
                );
                let mut v = *k as f32;
                posuvnik(
                    ui,
                    "Počet klíčů",
                    &mut v,
                    Rozsah {
                        od: 2.,
                        do_: 12f32.min(n.max(3) as f32),
                        vychozi: 5.,
                        znamenko: false,
                        ..Rozsah::STO
                    },
                );
                *k = v as usize;
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Vytvořit klíče")
                        .vyska(34.)
                        .povoleno(n > 1)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.navrhni_klice(*k);
                        co = Co::Zavrit;
                    }
                    if tl("Zrušit").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
            Dialog::SpustitDeflicker => {
                titulek(
                    ui,
                    "Odstranit blikání podle návrhu?",
                    Some("Úpravy se změnily, proto se má blikání změřit a odstranit znovu."),
                );
                let mut co = Co::Zustat;
                tlacitka(ui, |ui| {
                    if Tl::hlavni("Odstranit blikání")
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.nastav_krok(crate::aplikace::Krok::Deflicker);
                        self.deflickeruj();
                        co = Co::Zavrit;
                    }
                    if tl("Později").ukaz(ui).clicked() {
                        co = Co::Zavrit;
                    }
                });
                co
            }
        }
    }

    pub fn navrhni_klice(&mut self, pocet_: usize) {
        self.synchronizuj();
        let nove = self.stroj.navrhni_klice(pocet_);
        let n = self.n();
        self.uprav(|p| {
            let u: Vec<_> = nove
                .iter()
                .filter(|i| **i < n)
                .map(|&i| (i, p.upravy(i)))
                .collect();
            // Jediný dosavadní klíč platil pro celou sekvenci, nové klíče ho plně nahrazují.
            if p.klice.len() == 1 {
                p.klice.clear();
            }
            for (i, u) in u {
                p.klice.entry(i).or_insert(u);
            }
        });
        let k = self.projekt().map_or(0, |p| p.klice.len());
        self.hlaska(format!(
            "Sekvence má {}.",
            pocet(k, "klíč", "klíče", "klíčů")
        ));
    }
    pub fn presmeruj(&mut self, slozka: &std::path::Path) {
        let mut nalezeno = 0;
        self.uprav(|p| nalezeno = p.presmeruj(slozka));
        if nalezeno == 0 {
            self.chyba("V této složce chybějící fotografie nejsou.");
        } else {
            self.nahled.zapomen();
            self.hlaska(format!(
                "Nalezeno: {}.",
                pocet(nalezeno, "fotografie", "fotografie", "fotografií")
            ));
        }
    }

    pub fn potvrd_import(&mut self, i: Import, delka: usize, jen_stred: bool) {
        let (mut p, zbytek) = i.projekt(delka);
        for s in &mut p.snimky {
            s.jen_reference = jen_stred && delka > 1;
        }
        if p.snimky.is_empty() {
            self.chyba("Fotografií je méně než expozic v jedné sérii.");
            return;
        }
        self.prejdi(Dalsi::DokoncitImport(Box::new(p), zbytek));
    }

    fn dialog_importu(
        &mut self,
        ui: &mut Ui,
        i: &mut Import,
        delka: &mut usize,
        jen_stred: &mut bool,
    ) -> Co {
        let n = i.fotky.len();
        titulek(
            ui,
            &i.nazev,
            Some(&format!(
                "{} připraveno k importu",
                pocet(n, "fotografie", "fotografie", "fotografií")
            )),
        );
        let raw = i.fotky.iter().filter(|f| je_raw(&f.cesta)).count();
        let druh = match raw {
            0 => "JPG a další".into(),
            r if r == n => "RAW".to_owned(),
            r => format!("RAW {r}, ostatní {}", n - r),
        };
        udaj(ui, "Druh souborů", &druh);
        let m = &i.fotky[0].meta;
        udaj(
            ui,
            "Fotoaparát",
            if m.fotoaparat.is_empty() {
                "neznámý"
            } else {
                &m.fotoaparat
            },
        );
        if m.sirka > 0 {
            udaj(ui, "Rozlišení", &format!("{} × {}", m.sirka, m.vyska));
        }
        if let (Some(a), Some(b)) = (m.cas, i.fotky[n - 1].meta.cas) {
            udaj(
                ui,
                "Pořízeno",
                &format!("{}, {} až {}", datum(a).0, datum(a).1, datum(b).1),
            );
        }
        ui.add_space(16.);
        ui.horizontal(|ui| {
            popisek(ui, "Série HDR", tucne(13.), TEXT);
            if let Some(s) = &i.serie {
                ui.add_space(4.);
                odznak(
                    ui,
                    &format!(
                        "Rozpoznáno: {}",
                        pocet(s.delka, "expozice", "expozice", "expozic")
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
        let snimku = n / *delka;
        let zbyde = n % *delka;
        let s = match (&i.serie, *delka) {
            (Some(s), 1) => format!(
                "Fotografie vypadají jako série po {} expozicích. Bez sloučení by video blikalo.",
                s.delka
            ),
            (_, 1) => {
                "Každá fotografie bude jeden snímek videa. Opakující se série expozic se nenašla."
                    .into()
            }
            (_, d) if *jen_stred => format!(
                "Z každé série {} se použije jen prostřední, jako byste fotili jednou. Volbu můžete kdykoli změnit v kroku HDR.",
                pocet(d, "expozice", "expozic", "expozic")
            ),
            (_, d) => format!(
                "Vždy {} se sloučí do jednoho snímku.",
                pocet(d, "expozice", "expozice", "expozic")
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
            "Vznikne",
            zaklad(),
            TEXT2,
        );
        let fps = NastaveniExportu::default().fps;
        text(
            p,
            r.right_center() - vec2(14., 0.),
            Align2::RIGHT_CENTER,
            &format!(
                "{} · {} při {fps} sn./s",
                pocet(snimku, "snímek", "snímky", "snímků"),
                trvani(snimku as f64 / fps as f64)
            ),
            tucne(13.),
            TEXT,
        );

        let mut varovani = i.upozorneni.clone();
        if zbyde > 0 {
            varovani.insert(
                0,
                format!(
                    "Poslední série není úplná. {} se nepoužije.",
                    pocet(zbyde, "fotografie", "fotografie", "fotografií")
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
                format!(" a dalších {}", i.vadne.len() - 3)
            } else {
                String::new()
            };
            varovani.insert(
                0,
                format!(
                    "{} nejde načíst: {}{dal}.",
                    pocet(i.vadne.len(), "soubor", "soubory", "souborů"),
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
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni("Vytvořit projekt")
                .vyska(34.)
                .povoleno(snimku > 0)
                .ukaz(ui)
                .clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) && snimku > 0
            {
                self.potvrd_import(i.clone(), *delka, *jen_stred);
                co = Co::Zavrit;
            }
            if tl("Zrušit").ukaz(ui).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                co = Co::Zavrit;
            }
        });
        co
    }

    fn dialog_nastaveni(&mut self, ui: &mut Ui) -> Co {
        titulek(ui, "Nastavení", None);
        nadpis(ui, "Aktualizace");
        let mut k = self.nastaveni.kontrolovat;
        if vypinac(ui, "Kontrolovat při spuštění a každých 24 hodin", &mut k).changed() {
            self.nastaveni.kontrolovat = k;
            self.nastaveni.uloz(&self.prostredi);
        }
        ui.add_space(4.);
        let stav = match &self.akt {
            Akt::Nic => format!("Nainstalovaná verze {VERZE}"),
            Akt::Kontrola { .. } => "Zjišťuje se nová verze…".into(),
            Akt::Aktualni => format!("Verze {VERZE} je nejnovější"),
            Akt::Nova(n) => format!("K dispozici je verze {}", n.verze),
            Akt::Priprava { prubeh, .. } => prubeh.faze().into(),
            Akt::Pripravena(..) => "Aktualizace je připravená".into(),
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
                "Zobrazit"
            } else {
                "Zkontrolovat aktualizace"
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
        nadpis(ui, "Mezipaměť náhledů");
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
        let s = v.map_or("Počítá se velikost…".into(), |v| {
            format!("Zabírá {}, nejvýš 30\u{a0}GB", velikost(v))
        });
        if radek_akce(ui, &s, "Vymazat", v.is_some_and(|v| v > 0)) {
            self.stroj.vymaz_mezipamet();
            self.panel.mezipamet = None;
            self.hlaska("Mezipaměť se maže. Náhledy se podle potřeby připraví znovu.");
        }
        odstavec(
            ui,
            "Smazání nic neztratí, jen další otevření projektu potrvá déle.",
        );
        ui.add_space(20.);
        nadpis(ui, "Asistent");
        let mut s = self.nastaveni.souhlas;
        if vypinac(ui, "Posílat zvolené službě zmenšené náhledy", &mut s).changed() {
            self.nastaveni.souhlas = s;
            self.nastaveni.uloz(&self.prostredi);
        }
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni("Hotovo").vyska(34.).ukaz(ui).clicked() {
                co = Co::Zavrit;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if tl("Klávesové zkratky").ukaz(ui).clicked() {
                    self.dialog = Some(Dialog::Zkratky);
                }
                if tl("O aplikaci").ukaz(ui).clicked() {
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
            "Účty",
            Some(
                "Asistent používá vaše předplatné přes oficiální nástroje v tomto Macu. Aplikace nikdy nevidí heslo ani přístupový klíč.",
            ),
        );
        for s in [Sluzba::Claude, Sluzba::ChatGpt] {
            egui::Frame::new()
                .fill(PRVEK.gamma_multiply(0.7))
                .corner_radius(RADIUS_KARTY)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    nadpis(ui, s.nazev());
                    ui.push_id(s.nazev(), |ui| self.ucet(ui, s));
                });
            ui.add_space(8.);
        }
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni("Hotovo").vyska(34.).ukaz(ui).clicked() {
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
                Akt::Kontrola { .. } => "Zjišťuje se nová verze…".into(),
                _ => format!("Verze {VERZE} je nejnovější."),
            };
            titulek(ui, "Aktualizace", Some(&s));
            tlacitka(ui, |ui| {
                if Tl::hlavni("Zavřít").vyska(34.).ukaz(ui).clicked() {
                    co = Co::Zavrit;
                }
                if tl("Zkusit znovu").ukaz(ui).clicked() {
                    self.zkontroluj_aktualizace(true);
                }
            });
            return co;
        };
        titulek(
            ui,
            &format!("Nová verze {}", n.verze),
            Some(&format!("Teď používáte verzi {VERZE}.")),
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
                            "Autor k této verzi nepřidal popis."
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
                udaj(ui, f, &format!("{}\u{a0}%", (p * 100.).round()));
                pruh(ui, p);
            }
            Akt::Pripravena(..) => match self.brani_restartu() {
                Some(s) => zprava(
                    ui,
                    Ikona::Info,
                    MODRA_SVETLA,
                    &format!("Aktualizace je připravená. {s} Pak se aplikace sama restartuje."),
                ),
                None => zprava(ui, Ikona::Hotovo, HOTOVO, "Aktualizace je připravená."),
            },
            _ if !n.lze_nainstalovat() => zprava(
                ui,
                Ikona::Info,
                TEXT2,
                "Toto vydání nejde ověřit, proto ho stáhněte ručně ze stránky vydání.",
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
                    if Tl::hlavni("Uložit projekt…").vyska(34.).ukaz(ui).clicked() {
                        self.uloz(false);
                    }
                } else if !self.restart && Tl::hlavni("Restartovat").vyska(34.).ukaz(ui).clicked() {
                    self.restart = true;
                }
            } else if !stahuje {
                if n.lze_nainstalovat() {
                    if Tl::hlavni("Nainstalovat a restartovat")
                        .vyska(34.)
                        .ukaz(ui)
                        .clicked()
                    {
                        self.stahni_aktualizaci();
                    }
                } else if Tl::hlavni("Otevřít stránku vydání")
                    .vyska(34.)
                    .povoleno(n.stranka.starts_with("https://"))
                    .ukaz(ui)
                    .clicked()
                {
                    otevri(std::path::Path::new(&n.stranka));
                }
            }
            if stahuje {
                if tl("Zrušit stahování").ukaz(ui).clicked() {
                    self.restart = false;
                    self.akt = Akt::Nova(n.clone());
                }
                if tl("Skrýt").ukaz(ui).clicked() {
                    co = Co::Zavrit;
                }
            } else if tl("Později").ukaz(ui).clicked() {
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
            &format!("Verze {VERZE}"),
            zaklad(),
            TEXT2,
        );
        ui.add_space(16.);
        ui.vertical_centered(|ui| {
            odstavec(ui, "Z fotografií udělá hladký časosběr bez blikání. Vše se počítá v tomto Macu a originály zůstávají beze změny.");
            ui.add_space(12.);
            odstavec(ui, "Vytvořil OnZy · © 2026");
        });
        let mut co = Co::Zustat;
        tlacitka(ui, |ui| {
            if Tl::hlavni("Zavřít").vyska(34.).sirka(w).ukaz(ui).clicked() {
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
    titulek(ui, "Klávesové zkratky", None);
    const L: [(&str, &str); 12] = [
        ("⌘N", "Nový projekt z fotografií"),
        ("⌘O", "Otevřít projekt"),
        ("⌘S", "Uložit"),
        ("⇧⌘S", "Uložit jako"),
        ("⌘W", "Zavřít projekt"),
        ("⌘Z", "Zpět"),
        ("⇧⌘Z", "Vpřed"),
        ("⌘C", "Kopírovat úpravy"),
        ("⌘V", "Vložit úpravy"),
        ("⌘E", "Export"),
        ("⌘1 až ⌘5", "Přejít na krok"),
        ("⌘,", "Nastavení"),
    ];
    const P: [(&str, &str); 11] = [
        ("Mezerník", "Přehrát nebo pozastavit"),
        ("← →", "O snímek"),
        ("⇧← ⇧→", "O 10 snímků"),
        ("↑ ↓", "Na sousední klíč"),
        ("Home End", "Na začátek, na konec"),
        ("K", "Přidat nebo smazat klíč"),
        ("Delete", "Smazat oblast nebo klíč"),
        ("\\ nebo B", "Před úpravami a po nich"),
        ("Z", "Celek nebo 100 %"),
        ("Esc", "Zrušit výběr"),
        ("?", "Tento přehled"),
    ];
    let w = (ui.available_width() - 32.) / 2.;
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), L.len() as f32 * 28.),
        Sense::hover(),
    );
    for (sl, v) in [&L[..], &P[..]].iter().enumerate() {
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
        if Tl::hlavni("Zavřít").vyska(34.).ukaz(ui).clicked() {
            co = Co::Zavrit;
        }
    });
    co
}
