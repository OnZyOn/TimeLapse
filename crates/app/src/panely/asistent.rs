//! Asistent Claude nebo ChatGPT: účet, zadání, návrh a jeho porovnání.
use super::export::{ROZLISENI, nazev_formatu};
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::ikony::Ikona;
use crate::prace::Prace;
use crate::prvky::*;
use crate::vzhled::*;
use asistent::{Dotaz, Navrh, Sluzba, Stav};
use eframe::egui::{self, Ui};
use jadro::*;

use std::time::Instant;

#[derive(PartialEq, Eq)]
struct KontextDotazu {
    projekt: std::path::PathBuf,
    skupiny: Vec<usize>,
    sluzba: Sluzba,
}

struct CekajiciDotaz {
    od: Instant,
    kontext: KontextDotazu,
    prace: Prace<Result<Navrh, String>>,
}

#[derive(Default)]
pub struct Asist {
    pub zadani: String,
    pub claude: Option<Stav>,
    pub chatgpt: Option<Stav>,
    kontrola: Option<Prace<[Stav; 2]>>,
    prihlaseni: Option<(Sluzba, Prace<Result<(), String>>)>,
    dotaz: Option<CekajiciDotaz>,
    pub navrh: Option<Navrh>,
    pub ukaz_navrh: bool,
    pub chyba: Option<String>,
}
impl Asist {
    pub fn bezi(&self) -> bool {
        self.dotaz.is_some()
    }
    pub fn zastav(&self) {
        if let Some(d) = &self.dotaz {
            d.prace.zastav();
        }
        if let Some((_, p)) = &self.prihlaseni {
            p.zastav();
        }
    }
    pub fn stav(&self, s: Sluzba) -> Option<&Stav> {
        match s {
            Sluzba::Claude => self.claude.as_ref(),
            Sluzba::ChatGpt => self.chatgpt.as_ref(),
        }
    }
    pub fn overuje(&self) -> bool {
        self.kontrola.is_some()
    }
    pub fn prihlasuje(&self) -> Option<Sluzba> {
        self.prihlaseni.as_ref().map(|p| p.0)
    }
}

/// Souhlas vybrané služby zůstává v nastavení, kde ho mění i dialog.
fn cesta_souhlasu(data: &std::path::Path, sluzba: Sluzba) -> std::path::PathBuf {
    data.join(match sluzba {
        Sluzba::Claude => "souhlas-claude",
        Sluzba::ChatGpt => "souhlas-chatgpt",
    })
}

fn vymen_souhlas(
    data: &std::path::Path,
    puvodni: Sluzba,
    souhlas: bool,
    nova: Sluzba,
) -> std::io::Result<bool> {
    let nacteny = std::fs::read(cesta_souhlasu(data, nova)).is_ok_and(|d| d == b"1");
    std::fs::create_dir_all(data)?;
    std::fs::write(
        cesta_souhlasu(data, puvodni),
        if souhlas { b"1" } else { b"0" },
    )?;
    Ok(nacteny)
}

#[test]
fn souhlas_patri_vybrane_sluzbe() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (Sluzba::Claude, Sluzba::ChatGpt);
    assert!(!vymen_souhlas(d.path(), a, true, b).unwrap());
    assert!(vymen_souhlas(d.path(), b, true, a).unwrap());
    assert!(vymen_souhlas(d.path(), a, false, b).unwrap());
    assert!(!vymen_souhlas(d.path(), b, true, a).unwrap());
}

const NAPADY: [&str; 4] = [
    "Teplý západ slunce bez blikání",
    "Víc detailů ve stínech, přirozené barvy",
    "Studená noční obloha, jasné hvězdy",
    "Připrav vše pro 4K video na web",
];

impl Aplikace {
    pub fn obnov_ucty(&mut self) {
        if self.prostredi.offline || self.asist.kontrola.is_some() {
            return;
        }
        let ctx = self.ctx.clone();
        self.asist.kontrola = Some(Prace::spust(&ctx, |_| {
            [
                asistent::stav(Sluzba::Claude),
                asistent::stav(Sluzba::ChatGpt),
            ]
        }));
    }
    pub fn prihlas(&mut self, s: Sluzba) {
        let ctx = self.ctx.clone();
        self.asist.prihlaseni = Some((
            s,
            Prace::spust(&ctx, move |stop| {
                asistent::prihlas(s, stop).map_err(|e| e.to_string())
            }),
        ));
    }
    pub fn zrus_prihlaseni(&mut self) {
        self.asist.prihlaseni = None;
    }
    fn kontext_dotazu(&self) -> Option<KontextDotazu> {
        let o = self.otevreny.as_ref()?;
        Some(KontextDotazu {
            projekt: o.rozpracovana.clone(),
            skupiny: o.p.snimky.iter().map(|s| s.fotky.len()).collect(),
            sluzba: self.nastaveni.sluzba,
        })
    }

    pub(crate) fn zrus_dotaz(&mut self) {
        if self.asist.dotaz.take().is_some() {
            self.hlaska("Dotaz byl zrušen kvůli změně projektu nebo služby.");
        }
    }

    pub(crate) fn zrus_navrh_po_preskupeni(&mut self) {
        if self.asist.navrh.is_some() {
            self.zahod_navrh();
            self.hlaska("Návrh byl zahozen kvůli změně skupin HDR.");
        }
    }

    pub fn asistent_logika(&mut self) {
        if let Some(v) = self.asist.kontrola.as_ref().and_then(Prace::hotovo) {
            self.asist.kontrola = None;
            if let Some([a, b]) = v {
                self.asist.claude = Some(a);
                self.asist.chatgpt = Some(b);
            }
        }
        if let Some(v) = self.asist.prihlaseni.as_ref().and_then(|p| p.1.hotovo()) {
            let s = self.asist.prihlaseni.take().map(|p| p.0);
            match (s, v) {
                (Some(s), Some(Ok(()))) => {
                    self.hlaska(format!("Služba {} je přihlášená.", s.nazev()))
                }
                (_, Some(Err(e))) => self.chyba(e),
                _ => {}
            }
            self.obnov_ucty();
        }
        if let Some(d) = &self.asist.dotaz
            && self.kontext_dotazu().as_ref() != Some(&d.kontext)
        {
            self.zrus_dotaz();
        }
        if let Some(v) = self.asist.dotaz.as_ref().and_then(|d| d.prace.hotovo()) {
            self.asist.dotaz = None;
            match v {
                Some(Ok(n)) => self.prijmi_navrh(n),
                Some(Err(e)) => self.asist.chyba = Some(e),
                None => {
                    self.asist.chyba =
                        Some("Asistent skončil bez odpovědi. Zkuste to znovu.".into())
                }
            }
        }
    }
    /// Zobrazí návrh. Do projektu se nic nezapíše, dokud ho uživatel nepřijme.
    pub fn prijmi_navrh(&mut self, n: Navrh) {
        match n.over(self.n()) {
            Ok(n) => {
                self.asist.navrh = Some(n);
                self.asist.ukaz_navrh = true;
                self.asist.chyba = None;
                self.pohled.pred = false;
            }
            Err(e) => self.asist.chyba = Some(e.to_string()),
        }
    }
    pub fn pouzij_navrh(&mut self) {
        let Some(n) = self.asist.navrh.take() else {
            return;
        };
        self.uprav(|p| n.pouzij(p));
        self.hlaska("Návrh je použitý. Jedním krokem Zpět ho vrátíte.");
        if self
            .projekt()
            .is_some_and(|p| p.deflicker.zapnuto && p.snimky.len() > 1)
            && self.deflicker_plati() != Some(true)
        {
            self.dialog = Some(Dialog::SpustitDeflicker);
        }
    }
    pub fn zahod_navrh(&mut self) {
        self.asist.navrh = None;
        self.asist.ukaz_navrh = false;
    }
    fn zeptej_se(&mut self) {
        let Some(kontext) = self.kontext_dotazu() else {
            return;
        };
        self.asist.chyba = None;
        self.asist.ukaz_navrh = false;
        self.synchronizuj();
        let (stroj, sluzba, zadani, souhlas, ctx) = (
            self.stroj.clone(),
            self.nastaveni.sluzba,
            self.asist.zadani.trim().to_owned(),
            self.nastaveni.souhlas,
            self.ctx.clone(),
        );
        let model = match sluzba {
            Sluzba::Claude => self.nastaveni.model_claude.clone(),
            Sluzba::ChatGpt => self.nastaveni.model_chatgpt.clone(),
        };
        self.asist.dotaz = Some(CekajiciDotaz {
            od: Instant::now(),
            kontext,
            prace: Prace::spust(&ctx, move |stop| {
                let (prehled, nahledy) = stroj.podklady(souhlas).map_err(|e| e.to_string())?;
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("Dotaz byl zrušen.".into());
                }
                asistent::zeptej(
                    sluzba,
                    model.as_deref(),
                    &Dotaz {
                        zadani,
                        prehled,
                        nahledy,
                    },
                    stop,
                )
                .map_err(|e| e.to_string())
            }),
        });
    }

    /// Stav účtu s jedinou akcí, která teď dává smysl.
    pub fn ucet(&mut self, ui: &mut Ui, s: Sluzba) {
        let prihlasuje = self.asist.prihlasuje() == Some(s);
        let (popis, barva) = match self.asist.stav(s) {
            _ if prihlasuje => ("Dokončete přihlášení v prohlížeči.".to_owned(), TEXT2),
            None if self.prostredi.offline => ("Bez přístupu k síti".into(), TEXT2),
            None => ("Zjišťuje se stav účtu…".into(), TEXT2),
            Some(Stav::Chybi) => (
                format!(
                    "Nástroj {} není nainstalovaný",
                    if s == Sluzba::Claude {
                        "claude"
                    } else {
                        "codex"
                    }
                ),
                VAROVANI,
            ),
            Some(Stav::Neprihlasen) => ("Nepřihlášeno".into(), VAROVANI),
            Some(Stav::Prihlasen(_)) => ("Přihlášeno".into(), HOTOVO),
        };
        let muze = matches!(self.asist.stav(s), Some(Stav::Neprihlasen)) && !prihlasuje;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let (r, _) = ui.allocate_exact_size(egui::vec2(8., RADEK), egui::Sense::hover());
            ui.painter()
                .circle_filled(r.center() + egui::vec2(0., 0.5), 4., barva);
            popisek(ui, &popis, zaklad(), TEXT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_height(RADEK);
                if prihlasuje {
                    if Tl::nove("Zrušit").ukaz(ui).clicked() {
                        self.zrus_prihlaseni();
                    }
                } else if muze {
                    if Tl::nove("Přihlásit").ukaz(ui).clicked() {
                        self.prihlas(s);
                    }
                } else if self.asist.overuje() {
                    cekani(ui);
                } else {
                    // Kresba ikony lícuje s pravým okrajem, tlačítko kolem ní o kousek přesahuje.
                    let r = ui.max_rect();
                    let c = egui::Rect::from_center_size(
                        egui::pos2(r.right() - 8., r.center().y),
                        egui::Vec2::splat(RADEK),
                    );
                    let mut u = ui.new_child(egui::UiBuilder::new().id_salt("obnovit").max_rect(c));
                    if IkonaTl::nova(Ikona::Obnovit, "Znovu ověřit účet")
                        .barva(TEXT2)
                        .ukaz(&mut u)
                        .clicked()
                    {
                        self.obnov_ucty();
                    }
                }
            });
        });
        if self.asist.stav(s) == Some(&Stav::Chybi) {
            odstavec(
                ui,
                format!(
                    "Nainstalujte oficiální nástroj {} a ověření zopakujte. Bez asistenta funguje všechno ostatní.",
                    if s == Sluzba::Claude {
                        "Claude Code"
                    } else {
                        "Codex"
                    }
                ),
            );
        }
    }

    pub(super) fn panel_asistent(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let mut sluzba = self.nastaveni.sluzba;
        if prepinac(
            ui,
            "Služba",
            &mut sluzba,
            &[(Sluzba::Claude, "Claude"), (Sluzba::ChatGpt, "ChatGPT")],
            w,
        ) {
            match vymen_souhlas(
                &self.prostredi.data,
                self.nastaveni.sluzba,
                self.nastaveni.souhlas,
                sluzba,
            ) {
                Ok(souhlas) => {
                    self.zrus_dotaz();
                    self.zahod_navrh();
                    self.asist.chyba = None;
                    self.nastaveni.sluzba = sluzba;
                    self.nastaveni.souhlas = souhlas;
                    self.nastaveni.uloz(&self.prostredi);
                }
                Err(e) => {
                    sluzba = self.nastaveni.sluzba;
                    self.chyba(format!("Souhlas se nepodařilo uložit: {e}"));
                }
            }
        }
        ui.add_space(6.);
        self.ucet(ui, sluzba);
        if let Some(n) = self.asist.navrh.clone() {
            delitko(ui);
            self.karta_navrhu(ui, &n);
            return;
        }
        let modely = asistent::modely(sluzba);
        let model = match sluzba {
            Sluzba::Claude => &mut self.nastaveni.model_claude,
            Sluzba::ChatGpt => &mut self.nastaveni.model_chatgpt,
        };
        let jmeno = |s: &str| {
            let mut z = s.chars();
            z.next()
                .map_or(String::new(), |c| c.to_uppercase().chain(z).collect())
        };
        let ted = modely
            .iter()
            .find(|m| m.id == *model)
            .or(modely.first())
            .map_or(String::new(), |m| jmeno(&m.nazev));
        let volby: Vec<_> = modely.iter().map(|m| (jmeno(&m.nazev), None)).collect();
        if let Some(k) = radek_vyber(ui, "Model", &ted, &volby) {
            *model = modely[k].id.clone();
            self.nastaveni.uloz(&self.prostredi);
        }
        delitko(ui);

        nadpis(ui, "Co má asistent připravit");
        let mut zadani = std::mem::take(&mut self.asist.zadani);
        pole(
            ui,
            "Zadání pro asistenta",
            &mut zadani,
            "Popište výsledek vlastními slovy, třeba teplý západ bez blikání, 4K.",
            4,
        );
        ui.add_space(8.);
        if zadani.trim().is_empty() {
            for s in NAPADY {
                if napad(ui, s) {
                    zadani = s.into();
                }
            }
            ui.add_space(4.);
        }
        self.asist.zadani = zadani;
        let mut souhlas = self.nastaveni.souhlas;
        if zaskrtnuti(
            ui,
            &mut souhlas,
            &format!(
                "Poslat službě {} několik zmenšených náhledů bez metadat",
                sluzba.nazev()
            ),
        )
        .changed()
        {
            self.nastaveni.souhlas = souhlas;
            self.nastaveni.uloz(&self.prostredi);
        }
        ui.add_space(4.);
        odstavec(
            ui,
            if souhlas {
                "Originály se neodesílají. Návrh nejdřív uvidíte a sami rozhodnete, zda ho použít."
            } else {
                "Bez náhledů dostane asistent jen čísla: počty snímků, křivku jasu a současná nastavení."
            },
        );
        ui.add_space(12.);

        if let Some(d) = &self.asist.dotaz {
            let t = d.od.elapsed().as_secs_f64();
            ui.horizontal(|ui| {
                cekani(ui);
                popisek(ui, "Asistent připravuje návrh…", zaklad(), TEXT);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    popisek(ui, &trvani(t.floor()).replace(",0", ""), zaklad(), TEXT2)
                });
            });
            ui.add_space(8.);
            if Tl::nove("Zrušit").sirka(w).vyska(36.).ukaz(ui).clicked() {
                self.asist.dotaz = None;
            }
            self.ctx.request_repaint_after_secs(0.5);
        } else {
            let muze = matches!(self.asist.stav(sluzba), Some(Stav::Prihlasen(_)));
            let ma = !self.asist.zadani.trim().is_empty();
            let o = Tl::hlavni("Připravit návrh")
                .ikona(Ikona::Asistent)
                .vyska(36.)
                .sirka(w)
                .povoleno(muze && ma)
                .ukaz(ui);
            let o = o.on_disabled_hover_text(if muze {
                "Nejdřív napište zadání."
            } else {
                "Nejdřív se přihlaste ke službě."
            });
            if o.clicked() {
                self.zeptej_se();
            }
        }
        if let Some(e) = &self.asist.chyba {
            ui.add_space(12.);
            zprava(ui, Ikona::Varovani, CHYBA, e);
        }
    }

    fn karta_navrhu(&mut self, ui: &mut Ui, n: &Navrh) {
        let w = ui.available_width();
        nadpis(ui, "Návrh asistenta");
        ui.add(
            egui::Label::new(
                egui::RichText::new(&n.vysvetleni)
                    .font(zaklad())
                    .line_height(Some(19.)),
            )
            .wrap(),
        );
        ui.add_space(12.);
        prepinac(
            ui,
            "Porovnat",
            &mut self.asist.ukaz_navrh,
            &[(false, "Moje úpravy"), (true, "Návrh")],
            w,
        );
        ui.add_space(12.);
        let Some(p) = self.projekt() else { return };
        let zmeny = popis_zmen(p, n);
        if zmeny.is_empty() {
            zprava(
                ui,
                Ikona::Info,
                TEXT2,
                "Asistent nenavrhuje žádnou změnu nastavení.",
            );
        }
        for (s, v) in &zmeny {
            nadpis(ui, s);
            for (a, b) in v {
                udaj(ui, a, b);
            }
            ui.add_space(8.);
        }
        let mut skupina = None;
        if let Some(d) = n.hdr_delka {
            let soucasna = p.snimky.first().map_or(1, |s| s.fotky.len());
            if d as usize != soucasna {
                let fotek: usize = p.snimky.iter().map(|s| s.fotky.len()).sum();
                nadpis(ui, "HDR");
                odstavec(
                    ui,
                    if d == 1 {
                        "Asistent doporučuje fotografie neslučovat.".into()
                    } else {
                        format!(
                            "Asistent doporučuje sloučit vždy {} do jednoho snímku. Klíče se přepočítají na nový počet snímků.",
                            pocet(d as usize, "expozici", "expozice", "expozic")
                        )
                    },
                );
                ui.add_space(6.);
                if Tl::nove(if d == 1 {
                    "Zrušit série HDR"
                } else {
                    "Seskupit fotografie"
                })
                .sirka(w)
                .povoleno(fotek >= d as usize)
                .ukaz(ui)
                .clicked()
                {
                    skupina = Some(d as usize);
                }
                ui.add_space(8.);
            }
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let w = (w - 8.) / 2.;
            if Tl::nove("Zahodit").vyska(36.).sirka(w).ukaz(ui).clicked() {
                self.zahod_navrh();
            }
            if Tl::hlavni("Přijmout")
                .ikona(Ikona::Hotovo)
                .vyska(36.)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                self.pouzij_navrh();
            }
        });
        if let Some(d) = skupina {
            let stare = self.n();
            let mut navrh = self.asist.navrh.take();
            if self.preskup(d)
                && let Some(q) = &mut navrh
            {
                prepocitej_navrh_hdr(q, stare, self.n());
                self.asist.ukaz_navrh = true;
            }
            self.asist.navrh = navrh;
        }
    }
}

fn prepocitej_navrh_hdr(navrh: &mut Navrh, stare: usize, nove: usize) {
    navrh.hdr_delka = None;
    if stare == 0 || nove == 0 || stare == nove {
        return;
    }
    let snimek =
        |i: usize| ((i as u128 * nove as u128 / stare as u128).min((nove - 1) as u128)) as usize;
    if let Some(klice) = &mut navrh.klice {
        *klice = std::mem::take(klice)
            .into_iter()
            .map(|(i, u)| (snimek(i), u))
            .collect();
    }
    if let Some(d) = &mut navrh.deflicker {
        for usek in &mut d.chranene {
            *usek = usek.map(snimek);
        }
        for body in [&mut d.strihy, &mut d.rucni_skoky] {
            body.iter_mut().for_each(|i| *i = snimek(*i));
            body.dedup();
        }
        d.dlouhodoba = std::mem::take(&mut d.dlouhodoba)
            .into_iter()
            .map(|(i, ev)| (snimek(i), ev))
            .collect();
    }
}

#[cfg(test)]
#[test]
fn prepocet_navrhu_hdr() {
    let mut navrh = Navrh {
        hdr_delka: Some(3),
        klice: Some([(0, Upravy::default()), (150, Upravy::default())].into()),
        deflicker: Some(jadro::NastaveniDeflickeru {
            chranene: vec![[30, 299]],
            strihy: vec![60, 61],
            rucni_skoky: vec![90],
            dlouhodoba: [(0, -1.), (150, 2.)].into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    prepocitej_navrh_hdr(&mut navrh, 300, 100);
    assert_eq!(navrh.hdr_delka, None);
    assert_eq!(
        navrh
            .klice
            .as_ref()
            .unwrap()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [0, 50]
    );
    let d = navrh.deflicker.as_ref().unwrap();
    assert_eq!(d.chranene, [[10, 99]]);
    assert_eq!(d.strihy, [20]);
    assert_eq!(d.rucni_skoky, [30]);
    assert_eq!(d.dlouhodoba, [(0, -1.), (50, 2.)].into());

    prepocitej_navrh_hdr(&mut navrh, 100, 300);
    assert_eq!(
        navrh.klice.unwrap().keys().copied().collect::<Vec<_>>(),
        [0, 150]
    );
}

fn napad(ui: &mut Ui, s: &str) -> bool {
    let (r, o) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.), egui::Sense::click());
    let p = ui.painter();
    if o.hovered() || o.has_focus() {
        p.rect_filled(r.expand2(egui::vec2(8., 0.)), RADIUS as f32, PRVEK);
    }
    crate::ikony::kresli(
        p,
        crate::ikony::stred(egui::Rect::from_center_size(
            egui::pos2(r.left() + 9., r.center().y),
            egui::Vec2::splat(20.),
        )),
        Ikona::Asistent,
        TEXT2,
    );
    text_do(
        p,
        egui::pos2(r.left() + 28., r.center().y),
        egui::Align2::LEFT_CENTER,
        s,
        zaklad(),
        TEXT,
        r.width() - 28.,
    );
    o.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, s));
    o.clicked()
}

type Zmeny = Vec<(String, Vec<(String, String)>)>;
/// Přehled rozdílů mezi projektem a návrhem, česky a jen to, co se opravdu změní.
pub fn popis_zmen(p: &Projekt, n: &Navrh) -> Zmeny {
    let mut o: Zmeny = vec![];
    let mut q = p.clone();
    n.pouzij(&mut q);
    let sipka = |a: String, b: String| format!("{a} → {b}");
    if q.klice != p.klice {
        let mut v = vec![];
        if q.klice.len() != p.klice.len() || q.klice.len() > 1 {
            let k: Vec<String> = q
                .klice
                .keys()
                .take(6)
                .map(|i| (i + 1).to_string())
                .collect();
            let dal = if q.klice.len() > 6 { "…" } else { "" };
            v.push(("Klíče na snímcích".into(), format!("{}{dal}", k.join(", "))));
        }
        let prvni = q.klice.keys().next().copied().unwrap_or(0);
        let posledni = q.klice.keys().next_back().copied().unwrap_or(0);
        let (a, b, z) = (p.upravy(prvni), q.upravy(prvni), q.upravy(posledni));
        let mut radek = |nazev: &str, f: &dyn Fn(&Upravy) -> f32, m: &dyn Fn(f32) -> String| {
            let (a, b, z) = (f(&a), f(&b), f(&z));
            if m(b) != m(z) {
                v.push((nazev.into(), format!("{} až {}", m(b), m(z))));
            } else if m(a) != m(b) {
                v.push((nazev.into(), sipka(m(a), m(b))));
            }
        };
        let cele = |v: f32| se_znamenkem(v as f64, 0);
        radek("Expozice", &|u| u.expozice, &|v| {
            format!("{}\u{a0}EV", se_znamenkem(v as f64, 2))
        });
        for (s, f) in [
            ("Kontrast", (|u| u.kontrast) as fn(&Upravy) -> f32),
            ("Světla", |u| u.svetla),
            ("Stíny", |u| u.stiny),
            ("Bílá", |u| u.bila),
            ("Černá", |u| u.cerna),
        ] {
            radek(s, &f, &cele);
        }
        radek("Teplota", &|u| u.teplota, &|v| {
            format!("{}\u{a0}K", cislo(v as f64, 0))
        });
        for (s, f) in [
            ("Odstín", (|u| u.odstin) as fn(&Upravy) -> f32),
            ("Živost", |u| u.zivost),
            ("Sytost", |u| u.sytost),
            ("Zřetelnost", |u| u.zretelnost),
            ("Odstranit opar", |u| u.opar),
            ("Doostření", |u| u.doostreni),
            ("Redukce šumu", |u| u.sum),
            ("Vinětace", |u| u.vinetace),
        ] {
            radek(s, &f, &cele);
        }
        if a.krivka != b.krivka || b.krivka != z.krivka {
            v.push(("Tónová křivka".into(), "upravená".into()));
        }
        let hsl = (0..8)
            .filter(|&i| a.hsl[i] != b.hsl[i] || b.hsl[i] != z.hsl[i])
            .map(|i| BARVY[i].to_lowercase())
            .collect::<Vec<_>>();
        if !hsl.is_empty() {
            v.push(("Jednotlivé barvy".into(), hsl.join(", ")));
        }
        if v.is_empty() {
            v.push(("Klíče".into(), "úpravy se vynulují".into()));
        }
        o.push(("Úpravy".into(), v));
    }
    if q.geometrie != p.geometrie {
        let g = &q.geometrie;
        let mut v = vec![];
        if g.orez != p.geometrie.orez {
            let f = (g.orez[2] - g.orez[0]) * (g.orez[3] - g.orez[1]) * 100.;
            v.push((
                "Ořez".into(),
                format!("{}\u{a0}% snímku", cislo(f as f64, 0)),
            ));
        }
        if g.narovnani != p.geometrie.narovnani {
            v.push((
                "Narovnání".into(),
                format!("{}\u{a0}°", se_znamenkem(g.narovnani as f64, 1)),
            ));
        }
        if g.ctvrtky != p.geometrie.ctvrtky {
            v.push((
                "Otočení".into(),
                format!("{}\u{a0}°", g.ctvrtky as u32 * 90),
            ));
        }
        o.push(("Geometrie".into(), v));
    }
    let (a, b) = (&p.deflicker, &q.deflicker);
    if a != b {
        let zap = |x: bool| if x { "zapnuto" } else { "vypnuto" }.to_owned();
        let mut v: Vec<(String, String)> = vec![];
        let mut r = |s: &str, x: String, y: String| {
            if x != y {
                v.push((s.into(), sipka(x, y)));
            }
        };
        r("Korekce", zap(a.zapnuto), zap(b.zapnuto));
        r(
            "Hladkost",
            format!("{}\u{a0}sn.", cislo(a.perioda as f64, 0)),
            format!("{}\u{a0}sn.", cislo(b.perioda as f64, 0)),
        );
        r(
            "Síla",
            format!("{}\u{a0}%", cislo(a.sila as f64 * 100., 0)),
            format!("{}\u{a0}%", cislo(b.sila as f64 * 100., 0)),
        );
        r(
            "Limit korekce",
            format!("{}\u{a0}EV", cislo(a.limit as f64, 1)),
            format!("{}\u{a0}EV", cislo(b.limit as f64, 1)),
        );
        r("Průchodů", a.pruchody.to_string(), b.pruchody.to_string());
        r("Skoky expozice", zap(a.skoky), zap(b.skoky));
        r("Vyhlazení barev", zap(a.barva), zap(b.barva));
        for (s, zmena, n) in [
            ("Měřené oblasti", a.oblasti != b.oblasti, b.oblasti.len()),
            ("Chráněné úseky", a.chranene != b.chranene, b.chranene.len()),
            ("Střihy", a.strihy != b.strihy, b.strihy.len()),
            (
                "Ruční skoky",
                a.rucni_skoky != b.rucni_skoky,
                b.rucni_skoky.len(),
            ),
            (
                "Body jasu",
                a.dlouhodoba != b.dlouhodoba,
                b.dlouhodoba.len(),
            ),
        ] {
            if zmena {
                v.push((
                    s.into(),
                    if n == 0 {
                        "žádné".into()
                    } else {
                        n.to_string()
                    },
                ));
            }
        }
        o.push(("Deflicker".into(), v));
    }
    let (a, b) = (&p.export, &q.export);
    if a != b {
        let roz = |r: Rozliseni| {
            ROZLISENI
                .iter()
                .find(|x| x.0 == r)
                .map_or("", |x| x.1)
                .to_owned()
        };
        let mut v = vec![];
        for (s, x, y) in [
            (
                "Formát",
                nazev_formatu(a.format).to_owned(),
                nazev_formatu(b.format).to_owned(),
            ),
            ("Rozlišení", roz(a.rozliseni), roz(b.rozliseni)),
            (
                "Rychlost",
                format!("{} sn./s", a.fps),
                format!("{} sn./s", b.fps),
            ),
            (
                "Kvalita",
                format!("{}\u{a0}%", a.kvalita),
                format!("{}\u{a0}%", b.kvalita),
            ),
            (
                "Rozmazání",
                format!("{}\u{a0}sn.", a.rozmazani),
                format!("{}\u{a0}sn.", b.rozmazani),
            ),
        ] {
            if x != y {
                v.push((s.into(), sipka(x, y)));
            }
        }
        o.push(("Export".into(), v));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn popis_ukaze_jen_rozdily() {
        let p = Projekt::novy("a", vec![]);
        let mut n = Navrh {
            vysvetleni: "x".into(),
            ..Default::default()
        };
        assert!(popis_zmen(&p, &n).is_empty());
        let u = |e: f32| Upravy {
            expozice: e,
            ..Default::default()
        };
        n.klice = Some(BTreeMap::from([(0, u(0.5)), (9, u(-1.))]));
        n.export = Some(NastaveniExportu {
            fps: 30,
            ..Default::default()
        });
        let z = popis_zmen(&p, &n);
        assert_eq!(z.len(), 2);
        assert_eq!(
            z[0].1[1],
            ("Expozice".into(), "+0,50\u{a0}EV až −1,00\u{a0}EV".into())
        );
        assert_eq!(z[1].1, [("Rychlost".into(), "25 sn./s → 30 sn./s".into())]);
    }
}
