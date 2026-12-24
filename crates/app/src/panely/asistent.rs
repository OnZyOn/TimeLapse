//! Asistent Claude nebo ChatGPT: účet, zadání, návrh a jeho porovnání.
use super::export::{ROZLISENI, nazev_formatu};
use super::upravy::prepinac_s_id;
use crate::aplikace::Aplikace;
use crate::dialogy::Dialog;
use crate::ikony::Ikona;
use crate::prace::Prace;
use crate::prvky::*;
use crate::vzhled::*;
use asistent::{Dotaz, Navrh, Sluzba, Stav};
use eframe::egui::{self, Response, Stroke, Ui, WidgetInfo, accesskit::Role};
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
    pub lokalni: Option<Stav>,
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
            Sluzba::Lokalni => self.lokalni.as_ref(),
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
        Sluzba::Lokalni => "souhlas-lokalni",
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

fn napady() -> [&'static str; 4] {
    [
        jadro::t!(
            "Teplý západ slunce bez blikání",
            "Warm sunset with no flicker"
        ),
        jadro::t!(
            "Víc detailů ve stínech, přirozené barvy",
            "Bring out shadow detail and keep colors natural"
        ),
        jadro::t!(
            "Studená noční obloha, jasné hvězdy",
            "Cool night sky with bright stars"
        ),
        jadro::t!(
            "Připrav vše pro 4K video na web",
            "Set up a 4K video for the web"
        ),
    ]
}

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
            self.hlaska(jadro::t!(
                "Dotaz byl zrušen kvůli změně projektu nebo služby.",
                "Request canceled because the project or service changed."
            ));
        }
    }

    pub(crate) fn zrus_navrh_po_preskupeni(&mut self) {
        if self.asist.navrh.is_some() {
            self.zahod_navrh();
            self.hlaska(jadro::t!(
                "Návrh byl zahozen kvůli změně skupin HDR.",
                "Suggestion discarded because the HDR brackets changed."
            ));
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
                (Some(s), Some(Ok(()))) => self.hlaska(jadro::tf!(
                    "Služba {} je přihlášená.",
                    "Signed in to {}.",
                    s.nazev()
                )),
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
                    self.asist.chyba = Some(
                        jadro::t!(
                            "Asistent skončil bez odpovědi. Zkuste to znovu.",
                            "The assistant didn’t respond. Try again."
                        )
                        .into(),
                    )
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
        self.hlaska(jadro::t!(
            "Návrh je použitý. Jedním krokem Zpět ho vrátíte.",
            "Suggestion applied. A single Undo reverts it."
        ));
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
            Sluzba::Lokalni => self.nastaveni.model_lokalni.clone(),
        };
        self.asist.dotaz = Some(CekajiciDotaz {
            od: Instant::now(),
            kontext,
            prace: Prace::spust(&ctx, move |stop| {
                let (prehled, nahledy) = stroj.podklady(souhlas, &[]).map_err(|e| e.to_string())?;
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err(jadro::t!("Dotaz byl zrušen.", "Request canceled.").into());
                }
                asistent::zeptej(
                    sluzba,
                    model.as_deref(),
                    &Dotaz {
                        zadani,
                        prehled,
                        nahledy,
                        oznacene: vec![],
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
            _ if prihlasuje => (
                jadro::t!(
                    "Dokončete přihlášení v prohlížeči.",
                    "Finish signing in in your browser."
                )
                .to_owned(),
                TEXT2,
            ),
            None if self.prostredi.offline => {
                (jadro::t!("Bez přístupu k síti", "Offline").into(), TEXT2)
            }
            None => (
                jadro::t!("Zjišťuje se stav účtu…", "Checking account…").into(),
                TEXT2,
            ),
            Some(Stav::Chybi) => (
                jadro::tf!(
                    "Nástroj {} není nainstalovaný",
                    "{} isn’t installed",
                    if s == Sluzba::Claude {
                        "claude"
                    } else {
                        "codex"
                    }
                ),
                VAROVANI,
            ),
            Some(Stav::Neprihlasen | Stav::Nebezi | Stav::BezModelu) => {
                (jadro::t!("Nepřihlášeno", "Not signed in").into(), VAROVANI)
            }
            Some(Stav::Prihlasen(_)) => (jadro::t!("Přihlášeno", "Signed in").into(), HOTOVO),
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
                    if Tl::nove(jadro::t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                        self.zrus_prihlaseni();
                    }
                } else if muze {
                    if Tl::nove(jadro::t!("Přihlásit", "Sign in"))
                        .ukaz(ui)
                        .clicked()
                    {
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
                    if IkonaTl::nova(
                        Ikona::Obnovit,
                        jadro::t!("Znovu ověřit účet", "Check account again"),
                    )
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
                jadro::tf!(
                    "Nainstalujte oficiální nástroj {} a ověření zopakujte. Bez asistenta funguje všechno ostatní.",
                    "Install the official {} tool and check again. All other features are still available.",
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
        if prepinac_s_id(
            ui,
            "Služba",
            jadro::t!("Služba", "Service"),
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
                    self.chyba(jadro::tf!(
                        "Souhlas se nepodařilo uložit: {e}",
                        "Couldn’t save consent: {e}"
                    ));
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
            Sluzba::Lokalni => &mut self.nastaveni.model_lokalni,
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

        nadpis(
            ui,
            jadro::t!("Co má asistent připravit", "What should the assistant do?"),
        );
        let mut zadani = std::mem::take(&mut self.asist.zadani);
        pole_s_id(
            ui,
            "Zadání pro asistenta",
            jadro::t!("Zadání pro asistenta", "Assistant request"),
            &mut zadani,
            jadro::t!(
                "Popište výsledek vlastními slovy, třeba teplý západ bez blikání, 4K.",
                "Describe what you want, for example a warm sunset with no flicker in 4K."
            ),
            4,
        );
        ui.add_space(8.);
        if zadani.trim().is_empty() {
            for s in napady() {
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
            &jadro::tf!(
                "Poslat službě {} několik zmenšených náhledů bez metadat",
                "Send a few small previews to {} without metadata",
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
                jadro::t!(
                    "Originály se neodesílají. Návrh nejdřív uvidíte a sami rozhodnete, zda ho použít.",
                    "Originals stay on your Mac. Review the suggestion before deciding whether to apply it."
                )
            } else {
                jadro::t!(
                    "Bez náhledů dostane asistent jen čísla: počty snímků, křivku jasu a současná nastavení.",
                    "With previews off, the assistant receives frame counts, the brightness curve, and current settings."
                )
            },
        );
        ui.add_space(12.);

        if let Some(d) = &self.asist.dotaz {
            let t = d.od.elapsed().as_secs_f64();
            ui.horizontal(|ui| {
                cekani(ui);
                popisek(
                    ui,
                    jadro::t!("Asistent připravuje návrh…", "Preparing a suggestion…"),
                    zaklad(),
                    TEXT,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    popisek(
                        ui,
                        &trvani(t.floor()).replace(jadro::t!(",0", ".0"), ""),
                        zaklad(),
                        TEXT2,
                    )
                });
            });
            ui.add_space(8.);
            if Tl::nove(jadro::t!("Zrušit", "Cancel"))
                .sirka(w)
                .vyska(36.)
                .ukaz(ui)
                .clicked()
            {
                self.asist.dotaz = None;
            }
            self.ctx.request_repaint_after_secs(0.5);
        } else {
            let muze = matches!(self.asist.stav(sluzba), Some(Stav::Prihlasen(_)));
            let ma = !self.asist.zadani.trim().is_empty();
            let o = Tl::hlavni(jadro::t!("Připravit návrh", "Get suggestion"))
                .ikona(Ikona::Asistent)
                .vyska(36.)
                .sirka(w)
                .povoleno(muze && ma)
                .ukaz(ui);
            let o = o.on_disabled_hover_text(if muze {
                jadro::t!("Nejdřív napište zadání.", "Enter a request first.")
            } else {
                jadro::t!(
                    "Nejdřív se přihlaste ke službě.",
                    "Sign in to the service first."
                )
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
        nadpis(ui, jadro::t!("Návrh asistenta", "Assistant suggestion"));
        ui.add(
            egui::Label::new(
                egui::RichText::new(&n.vysvetleni)
                    .font(zaklad())
                    .line_height(Some(19.)),
            )
            .wrap(),
        );
        ui.add_space(12.);
        prepinac_s_id(
            ui,
            "Porovnat",
            jadro::t!("Porovnat", "Compare"),
            &mut self.asist.ukaz_navrh,
            &[
                (false, jadro::t!("Moje úpravy", "My edits")),
                (true, jadro::t!("Návrh", "Suggestion")),
            ],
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
                jadro::t!(
                    "Asistent nenavrhuje žádnou změnu nastavení.",
                    "The assistant suggests keeping the current settings."
                ),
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
                        jadro::t!(
                            "Asistent doporučuje fotografie neslučovat.",
                            "The assistant recommends keeping the photos separate."
                        )
                        .into()
                    } else {
                        jadro::tf!(
                            "Asistent doporučuje sloučit vždy {} do jednoho snímku. Klíče se přepočítají na nový počet snímků.",
                            "The assistant recommends merging each set of {} into one frame. Keyframes will adjust to the new frame count.",
                            pocet(
                                d as usize,
                                ["expozici", "expozice", "expozic"],
                                ["exposure", "exposures"]
                            )
                        )
                    },
                );
                ui.add_space(6.);
                if Tl::nove(if d == 1 {
                    jadro::t!("Zrušit série HDR", "Ungroup HDR brackets")
                } else {
                    jadro::t!("Seskupit fotografie", "Group photos")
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
            if Tl::nove(jadro::t!("Zahodit", "Discard"))
                .vyska(36.)
                .sirka(w)
                .ukaz(ui)
                .clicked()
            {
                self.zahod_navrh();
            }
            if Tl::hlavni(jadro::t!("Přijmout", "Accept"))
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
            v.push((
                jadro::t!("Klíče na snímcích", "Keyframes on frames").into(),
                format!("{}{dal}", k.join(", ")),
            ));
        }
        let prvni = q.klice.keys().next().copied().unwrap_or(0);
        let posledni = q.klice.keys().next_back().copied().unwrap_or(0);
        let (a, b, z) = (p.upravy(prvni), q.upravy(prvni), q.upravy(posledni));
        let mut radek = |nazev: &str, f: &dyn Fn(&Upravy) -> f32, m: &dyn Fn(f32) -> String| {
            let (a, b, z) = (f(&a), f(&b), f(&z));
            if m(b) != m(z) {
                v.push((nazev.into(), jadro::tf!("{} až {}", "{} to {}", m(b), m(z))));
            } else if m(a) != m(b) {
                v.push((nazev.into(), sipka(m(a), m(b))));
            }
        };
        let cele = |v: f32| se_znamenkem(v as f64, 0);
        radek(jadro::t!("Expozice", "Exposure"), &|u| u.expozice, &|v| {
            format!("{}\u{a0}EV", se_znamenkem(v as f64, 2))
        });
        for (s, f) in [
            (
                jadro::t!("Kontrast", "Contrast"),
                (|u| u.kontrast) as fn(&Upravy) -> f32,
            ),
            (jadro::t!("Světla", "Highlights"), |u| u.svetla),
            (jadro::t!("Stíny", "Shadows"), |u| u.stiny),
            (jadro::t!("Bílá", "Whites"), |u| u.bila),
            (jadro::t!("Černá", "Blacks"), |u| u.cerna),
        ] {
            radek(s, &f, &cele);
        }
        radek(jadro::t!("Teplota", "Temperature"), &|u| u.teplota, &|v| {
            format!("{}\u{a0}K", cislo(v as f64, 0))
        });
        for (s, f) in [
            (
                jadro::t!("Odstín", "Tint"),
                (|u| u.odstin) as fn(&Upravy) -> f32,
            ),
            (jadro::t!("Živost", "Vibrance"), |u| u.zivost),
            (jadro::t!("Sytost", "Saturation"), |u| u.sytost),
            (jadro::t!("Zřetelnost", "Clarity"), |u| u.zretelnost),
            (jadro::t!("Odstranit opar", "Dehaze"), |u| u.opar),
            (jadro::t!("Doostření", "Sharpening"), |u| u.doostreni),
            (jadro::t!("Redukce šumu", "Noise reduction"), |u| u.sum),
            (jadro::t!("Vinětace", "Vignette"), |u| u.vinetace),
        ] {
            radek(s, &f, &cele);
        }
        if a.krivka != b.krivka || b.krivka != z.krivka {
            v.push((
                jadro::t!("Tónová křivka", "Tone curve").into(),
                jadro::t!("upravená", "adjusted").into(),
            ));
        }
        let nazvy = nazvy_barev();
        let hsl = (0..8)
            .filter(|&i| a.hsl[i] != b.hsl[i] || b.hsl[i] != z.hsl[i])
            .map(|i| nazvy[i].to_lowercase())
            .collect::<Vec<_>>();
        if !hsl.is_empty() {
            v.push((
                jadro::t!("Jednotlivé barvy", "Color mixer").into(),
                hsl.join(", "),
            ));
        }
        if v.is_empty() {
            v.push((
                jadro::t!("Klíče", "Keyframes").into(),
                jadro::t!("úpravy se vynulují", "edits will reset").into(),
            ));
        }
        o.push((jadro::t!("Úpravy", "Edit").into(), v));
    }
    if q.geometrie != p.geometrie {
        let g = &q.geometrie;
        let mut v = vec![];
        if g.orez != p.geometrie.orez {
            let f = (g.orez[2] - g.orez[0]) * (g.orez[3] - g.orez[1]) * 100.;
            v.push((
                jadro::t!("Ořez", "Crop").into(),
                jadro::tf!("{}\u{a0}% snímku", "{}% of frame", cislo(f as f64, 0)),
            ));
        }
        if g.narovnani != p.geometrie.narovnani {
            v.push((
                jadro::t!("Narovnání", "Straighten").into(),
                format!("{}\u{a0}°", se_znamenkem(g.narovnani as f64, 1)),
            ));
        }
        if g.ctvrtky != p.geometrie.ctvrtky {
            v.push((
                jadro::t!("Otočení", "Rotation").into(),
                format!("{}\u{a0}°", g.ctvrtky as u32 * 90),
            ));
        }
        o.push((jadro::t!("Geometrie", "Geometry").into(), v));
    }
    let (a, b) = (&p.deflicker, &q.deflicker);
    if a != b {
        let zap = |x: bool| {
            if x {
                jadro::t!("zapnuto", "on")
            } else {
                jadro::t!("vypnuto", "off")
            }
            .to_owned()
        };
        let mut v: Vec<(String, String)> = vec![];
        let mut r = |s: &str, x: String, y: String| {
            if x != y {
                v.push((s.into(), sipka(x, y)));
            }
        };
        r(
            jadro::t!("Korekce", "Correction"),
            zap(a.zapnuto),
            zap(b.zapnuto),
        );
        r(
            jadro::t!("Hladkost", "Smoothness"),
            jadro::t!(
                format!("{}\u{a0}sn.", cislo(a.perioda as f64, 0)),
                pocet(a.perioda.round() as usize, ["sn."; 3], ["frame", "frames"])
            ),
            jadro::t!(
                format!("{}\u{a0}sn.", cislo(b.perioda as f64, 0)),
                pocet(b.perioda.round() as usize, ["sn."; 3], ["frame", "frames"])
            ),
        );
        r(
            jadro::t!("Síla", "Strength"),
            jadro::tf!("{}\u{a0}%", "{}%", cislo(a.sila as f64 * 100., 0)),
            jadro::tf!("{}\u{a0}%", "{}%", cislo(b.sila as f64 * 100., 0)),
        );
        r(
            jadro::t!("Limit korekce", "Correction limit"),
            format!("{}\u{a0}EV", cislo(a.limit as f64, 1)),
            format!("{}\u{a0}EV", cislo(b.limit as f64, 1)),
        );
        r(
            jadro::t!("Průchodů", "Passes"),
            a.pruchody.to_string(),
            b.pruchody.to_string(),
        );
        r(
            jadro::t!("Skoky expozice", "Exposure jumps"),
            zap(a.skoky),
            zap(b.skoky),
        );
        r(
            jadro::t!("Vyhlazení barev", "Color smoothing"),
            zap(a.barva),
            zap(b.barva),
        );
        for (s, zmena, n) in [
            (
                jadro::t!("Měřené oblasti", "Metering areas"),
                a.oblasti != b.oblasti,
                b.oblasti.len(),
            ),
            (
                jadro::t!("Chráněné úseky", "Protected segments"),
                a.chranene != b.chranene,
                b.chranene.len(),
            ),
            (
                jadro::t!("Střihy", "Cuts"),
                a.strihy != b.strihy,
                b.strihy.len(),
            ),
            (
                jadro::t!("Ruční skoky", "Manual jumps"),
                a.rucni_skoky != b.rucni_skoky,
                b.rucni_skoky.len(),
            ),
            (
                jadro::t!("Body jasu", "Brightness points"),
                a.dlouhodoba != b.dlouhodoba,
                b.dlouhodoba.len(),
            ),
        ] {
            if zmena {
                v.push((
                    s.into(),
                    if n == 0 {
                        jadro::t!("žádné", "none").into()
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
                .map_or("", |x| match r {
                    Rozliseni::Puvodni => jadro::t!(x.1, "Original"),
                    _ => x.1,
                })
                .to_owned()
        };
        let mut v = vec![];
        for (s, x, y) in [
            (
                jadro::t!("Formát", "Format"),
                nazev_formatu_porovnani(a.format).to_owned(),
                nazev_formatu_porovnani(b.format).to_owned(),
            ),
            (
                jadro::t!("Rozlišení", "Resolution"),
                roz(a.rozliseni),
                roz(b.rozliseni),
            ),
            (
                jadro::t!("Rychlost", "Frame rate"),
                jadro::tf!("{} sn./s", "{}\u{a0}fps", a.fps),
                jadro::tf!("{} sn./s", "{}\u{a0}fps", b.fps),
            ),
            (
                jadro::t!("Kvalita", "Quality"),
                jadro::tf!("{}\u{a0}%", "{}%", a.kvalita),
                jadro::tf!("{}\u{a0}%", "{}%", b.kvalita),
            ),
            (
                jadro::t!("Rozmazání", "Motion blur"),
                jadro::t!(
                    format!("{}\u{a0}sn.", a.rozmazani),
                    pocet(a.rozmazani as usize, ["sn."; 3], ["frame", "frames"])
                ),
                jadro::t!(
                    format!("{}\u{a0}sn.", b.rozmazani),
                    pocet(b.rozmazani as usize, ["sn."; 3], ["frame", "frames"])
                ),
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

fn nazev_formatu_porovnani(f: Format) -> &'static str {
    let nazev = nazev_formatu(f);
    match f {
        Format::Hevc10 => jadro::t!(nazev, "10-bit HEVC"),
        Format::Jpg => jadro::t!(nazev, "JPEG sequence"),
        Format::Tiff16 => jadro::t!(nazev, "16-bit TIFF sequence"),
        _ => nazev,
    }
}

fn pole_s_id(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    s: &mut String,
    napoveda: &str,
    radku: usize,
) -> Response {
    let id = ui.make_persistent_id(("pole", klic));
    let f = ui.memory(|m| m.has_focus(id));
    let e = if radku > 1 {
        egui::TextEdit::multiline(s)
    } else {
        egui::TextEdit::singleline(s)
    };
    let o = e
        .id(id)
        .desired_rows(radku)
        .desired_width(f32::INFINITY)
        .hint_text(egui::RichText::new(napoveda).color(TEXT3))
        .frame(
            egui::Frame::new()
                .fill(POLE)
                .corner_radius(RADIUS)
                .stroke(Stroke::new(1., if f { MODRA } else { LINKA }))
                .inner_margin(egui::Margin::symmetric(10, if radku > 1 { 8 } else { 6 })),
        )
        .show(ui)
        .response
        .response;
    o.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, nazev));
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
