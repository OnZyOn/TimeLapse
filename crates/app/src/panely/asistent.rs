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

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};
use std::time::Instant;

struct PraceLokalni {
    prace: Prace<Vysledek<()>>,
    postup: Option<Arc<AtomicU32>>,
}

struct KontextDotazu {
    projekt: std::path::PathBuf,
    skupiny: Vec<Vec<std::path::PathBuf>>,
    oznacene: Vec<usize>,
    sluzba: Sluzba,
}

#[derive(PartialEq)]
struct RozsahAsistenta {
    projekt: PathBuf,
    vyber: Vec<usize>,
    oznaceny: bool,
}

struct CekajiciDotaz {
    od: Instant,
    kontext: KontextDotazu,
    upravy: BTreeMap<usize, Upravy>,
    prace: Prace<Result<Navrh, String>>,
}

#[derive(Default)]
pub struct Asist {
    pub zadani: String,
    pub claude: Option<Stav>,
    pub chatgpt: Option<Stav>,
    pub lokalni: Option<Stav>,
    kontrola: Option<Prace<[Stav; 3]>>,
    prihlaseni: Option<(Sluzba, Prace<Result<(), String>>)>,
    dotaz: Option<CekajiciDotaz>,
    lokalni_prace: Option<PraceLokalni>,
    cela_sekvence: bool,
    rozsah: Option<RozsahAsistenta>,
    upravy_pred_dotazem: BTreeMap<usize, Upravy>,
    pub navrh: Option<Navrh>,
    pub ukaz_navrh: bool,
    pub chyba: Option<String>,
}
impl Asist {
    fn obnov_rozsah(&mut self, rozsah: Option<RozsahAsistenta>) {
        if self.rozsah != rozsah {
            self.rozsah = rozsah;
            self.cela_sekvence = false;
        }
    }

    pub fn bezi(&self) -> bool {
        self.dotaz.is_some()
    }
    pub fn zastav(&self) {
        if let Some(p) = &self.lokalni_prace {
            p.prace.zastav();
        }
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

/// Nejvýše 50 snímků. Z většího výběru vezme rovnoměrný vzorek a všechny označené klíče.
fn vzorek_oznacenych(oznacene: &[usize], klice: &[usize], sluzba: Sluzba) -> Vec<usize> {
    let n = oznacene.len();
    if n <= 50 {
        return oznacene.to_vec();
    }
    let m = if sluzba == Sluzba::Lokalni { 12 } else { 24 };
    let mut v: std::collections::BTreeSet<_> =
        (0..m).map(|i| oznacene[i * (n - 1) / (m - 1)]).collect();
    for k in klice.iter().filter(|k| oznacene.contains(k)) {
        if v.len() == 50 {
            break;
        }
        v.insert(*k);
    }
    v.into_iter().collect()
}

fn zmenene_cile(p: &Projekt, n: &Navrh, pred: &BTreeMap<usize, Upravy>) -> bool {
    n.klice.as_ref().is_some_and(|klice| {
        pred.iter()
            .any(|(&i, u)| (klice.contains_key(&i) || !n.jen_klice) && p.upravy(i) != *u)
    })
}

fn napady(oznacene: bool) -> [&'static str; 4] {
    if oznacene {
        return [
            jadro::t!(
                "Sjednotit barvy a jas označených fotek",
                "Match colors and brightness across selected photos"
            ),
            jadro::t!("Teplé večerní světlo", "Warm evening light"),
            jadro::t!(
                "Vytáhnout stíny bez přepalů",
                "Lift shadows without clipping highlights"
            ),
            jadro::t!("Filmový vzhled", "Film look"),
        ];
    }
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
                asistent::stav(Sluzba::Lokalni),
            ]
        }));
    }
    pub fn prihlas(&mut self, s: Sluzba) {
        if self.prostredi.offline || self.asist.prihlaseni.is_some() || s == Sluzba::Lokalni {
            return;
        }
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
    fn kontext_dotazu(&self, oznacene: Vec<usize>) -> Option<KontextDotazu> {
        let o = self.otevreny.as_ref()?;
        Some(KontextDotazu {
            projekt: o.rozpracovana.clone(),
            skupiny: o
                .p
                .snimky
                .iter()
                .map(|s| s.fotky.iter().map(|f| f.cesta.clone()).collect())
                .collect(),
            oznacene,
            sluzba: self.nastaveni.sluzba,
        })
    }

    fn plati_kontext(&self, k: &KontextDotazu) -> bool {
        self.otevreny.as_ref().is_some_and(|o| {
            let snimky = &o.p.snimky;
            k.projekt == o.rozpracovana
                && k.sluzba == self.nastaveni.sluzba
                && snimky.len() == k.skupiny.len()
                && k.oznacene.iter().all(|&i| i < snimky.len())
                && snimky
                    .iter()
                    .zip(&k.skupiny)
                    .all(|(s, skupina)| s.fotky.iter().map(|f| &f.cesta).eq(skupina))
        })
    }

    pub(crate) fn zrus_dotaz(&mut self) {
        self.asist.cela_sekvence = false;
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
        let rozsah = self.otevreny.as_ref().map(|o| RozsahAsistenta {
            projekt: o.rozpracovana.clone(),
            vyber: self.vzorove_pro_ai(),
            oznaceny: !self.oznacene().is_empty(),
        });
        self.asist.obnov_rozsah(rozsah);
        if let Some(v) = self.asist.kontrola.as_ref().and_then(Prace::hotovo) {
            self.asist.kontrola = None;
            if let Some([a, b, l]) = v {
                self.asist.claude = Some(a);
                self.asist.chatgpt = Some(b);
                self.asist.lokalni = Some(l);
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
        if let Some(v) = self
            .asist
            .lokalni_prace
            .as_ref()
            .and_then(|p| p.prace.hotovo())
        {
            self.asist.lokalni_prace = None;
            if let Some(Err(e)) = v
                && !matches!(e, Chyba::Zruseno)
            {
                self.chyba(e.to_string());
            }
            self.asist.kontrola = None;
            self.obnov_ucty();
        }
        if let Some(d) = &self.asist.dotaz
            && !self.plati_kontext(&d.kontext)
        {
            self.zrus_dotaz();
        }
        if let Some(v) = self.asist.dotaz.as_ref().and_then(|d| d.prace.hotovo()) {
            let d = self.asist.dotaz.take().unwrap();
            match v {
                Some(Ok(n)) => {
                    self.prijmi_navrh(n);
                    self.asist.upravy_pred_dotazem = d.upravy;
                }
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
        self.asist.upravy_pred_dotazem.clear();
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
        self.asist.upravy_pred_dotazem.clear();
        self.uprav(|p| n.pouzij(p));
        self.hlaska(jadro::t!(
            "Návrh je použitý. Jedním krokem Zpět ho vrátíte.",
            "Suggestion applied. A single Undo reverts it."
        ));
        if self
            .projekt()
            .is_some_and(|p| (n.jen_klice || p.deflicker.zapnuto) && p.snimky.len() > 1)
            && self.deflicker_plati() != Some(true)
        {
            self.dialog = Some(Dialog::SpustitDeflicker);
        }
    }
    pub fn zahod_navrh(&mut self) {
        self.asist.upravy_pred_dotazem.clear();
        self.asist.navrh = None;
        self.asist.ukaz_navrh = false;
    }
    fn zeptej_se(&mut self, oznacene: Vec<usize>) {
        if self.prostredi.offline {
            return;
        }
        let Some(kontext) = self.kontext_dotazu(oznacene.clone()) else {
            return;
        };
        let Some(p) = self.projekt() else { return };
        let upravy = if oznacene.is_empty() {
            (0..p.snimky.len()).map(|i| (i, p.upravy(i))).collect()
        } else {
            oznacene.iter().map(|&i| (i, p.upravy(i))).collect()
        };
        let klice: Vec<_> = p.klice.keys().copied().collect();
        let oznacene = vzorek_oznacenych(&oznacene, &klice, self.nastaveni.sluzba);
        self.asist.chyba = None;
        self.asist.ukaz_navrh = false;
        self.synchronizuj();
        let (stroj, sluzba, zadani, souhlas, ctx) = (
            self.stroj.clone(),
            self.nastaveni.sluzba,
            self.asist.zadani.trim().to_owned(),
            self.nastaveni.sluzba == Sluzba::Lokalni || self.nastaveni.souhlas,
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
            upravy,
            prace: Prace::spust(&ctx, move |stop| {
                let (prehled, nahledy) = stroj
                    .podklady(souhlas, &oznacene)
                    .map_err(|e| e.to_string())?;
                if stop.load(Relaxed) {
                    return Err(jadro::t!("Dotaz byl zrušen.", "Request canceled.").into());
                }
                asistent::zeptej(
                    sluzba,
                    model.as_deref(),
                    &Dotaz {
                        zadani,
                        prehled,
                        nahledy,
                        oznacene,
                    },
                    stop,
                )
                .map_err(|e| e.to_string())
            }),
        });
    }

    fn spust_lokalni_praci(&mut self, stahnout: bool) {
        if self.prostredi.offline || self.asist.lokalni_prace.is_some() {
            return;
        }
        let postup = stahnout.then(|| Arc::new(AtomicU32::new(0)));
        let ukazatel = postup.clone();
        let ctx = self.ctx.clone();
        let prace = Prace::spust(&self.ctx, move |stop| {
            if let Some(ukazatel) = ukazatel {
                asistent::stahni_model(asistent::DOPORUCENY, stop, &|podil| {
                    ukazatel.store(podil.clamp(0., 1.).to_bits(), Relaxed);
                    ctx.request_repaint();
                })
            } else {
                asistent::spust_lokalni(stop)
            }
        });
        self.asist.lokalni_prace = Some(PraceLokalni { prace, postup });
    }

    pub fn ucet(&mut self, ui: &mut Ui, s: Sluzba) {
        use jadro::{t, tf};
        if self.prostredi.offline {
            odstavec(ui, t!("Bez přístupu k síti", "Offline"));
            return;
        }
        let tl =
            |ui: &mut Ui, id, text| ui.push_id(id, |ui| Tl::nove(text).ukaz(ui).clicked()).inner;
        let otevri = |ui: &Ui, url: String| ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        if self.asist.prihlasuje() == Some(s) {
            odstavec(
                ui,
                t!(
                    "Dokončete přihlášení v prohlížeči.",
                    "Finish signing in in your browser."
                ),
            );
            ui.horizontal_wrapped(|ui| {
                if let Some(url) = asistent::odkaz_prihlaseni()
                    && tl(ui, "znovu", t!("Otevřít znovu", "Open again"))
                {
                    otevri(ui, url);
                }
                if tl(ui, "zrusit", t!("Zrušit", "Cancel")) {
                    self.zrus_prihlaseni();
                }
            });
            self.ctx.request_repaint_after_secs(0.5);
            return;
        }
        if s == Sluzba::Lokalni
            && let Some(p) = &self.asist.lokalni_prace
        {
            if let Some(postup) = &p.postup {
                let podil = f32::from_bits(postup.load(Relaxed));
                let procenta = podil * 100.;
                odstavec(ui, tf!("{procenta:.0} %", "{procenta:.0}%"));
                pruh(ui, podil);
            } else {
                odstavec(ui, t!("Spouští se Ollama…", "Starting Ollama…"));
            }
            if tl(ui, "zrusit", t!("Zrušit", "Cancel")) {
                p.prace.zastav();
            }
            return;
        }
        match self.asist.stav(s) {
            Some(Stav::Prihlasen(_)) => {
                zprava(
                    ui,
                    Ikona::Hotovo,
                    HOTOVO,
                    if s == Sluzba::Lokalni {
                        t!(
                            crate::platforma(
                                "Připraveno, běží v tomto Macu",
                                "Připraveno, běží v tomto počítači"
                            ),
                            crate::platforma("Ready, runs on this Mac", "Ready, runs on this PC")
                        )
                    } else {
                        t!("Přihlášeno", "Signed in")
                    },
                );
            }
            Some(Stav::Neprihlasen) => {
                if ui
                    .push_id("prihlasit", |ui| {
                        Tl::hlavni(t!("Přihlásit", "Sign in"))
                            .povoleno(self.asist.prihlasuje().is_none())
                            .ukaz(ui)
                            .clicked()
                    })
                    .inner
                {
                    self.prihlas(s);
                }
                odstavec(
                    ui,
                    tf!(
                        "Otevře se oficiální stránka {}. Zvolte tam Pokračovat přes Google nebo jiný způsob, který používáte.",
                        "The official {} page will open. Choose Continue with Google or your usual sign-in method.",
                        s.nazev()
                    ),
                );
            }
            Some(Stav::Chybi) => {
                odstavec(
                    ui,
                    match s {
                        Sluzba::Lokalni => t!("Nainstalujte Ollamu.", "Install Ollama."),
                        Sluzba::Claude => t!("Nainstalujte Claude Code.", "Install Claude Code."),
                        Sluzba::ChatGpt => t!("Nainstalujte Codex.", "Install Codex."),
                    },
                );
                let (url, prikaz) = asistent::navod(s);
                ui.horizontal_wrapped(|ui| {
                    if tl(ui, "navod", t!("Otevřít návod", "Installation guide")) {
                        otevri(ui, url.into());
                    }
                    if s != Sluzba::Lokalni
                        && tl(ui, "prikaz", t!("Kopírovat příkaz", "Copy command"))
                    {
                        ui.ctx().copy_text(prikaz.into());
                    }
                });
                if tl(ui, "overit", t!("Znovu ověřit", "Check again")) {
                    self.obnov_ucty();
                }
            }
            Some(Stav::Nebezi) => {
                odstavec(ui, t!("Ollama neběží.", "Ollama isn’t running."));
                if tl(ui, "spustit", t!("Spustit", "Start")) {
                    self.spust_lokalni_praci(false);
                }
            }
            Some(Stav::BezModelu) => {
                odstavec(
                    ui,
                    t!(
                        "Velikost modelu je asi 9,5 GB.",
                        "The model is about 9.5 GB."
                    ),
                );
                if tl(ui, "stahnout", t!("Stáhnout model", "Download model")) {
                    self.spust_lokalni_praci(true);
                }
            }
            None => {
                odstavec(ui, t!("Zjišťuje se stav účtu…", "Checking account…"));
                self.obnov_ucty();
            }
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
            &[Sluzba::Claude, Sluzba::ChatGpt, Sluzba::Lokalni].map(|s| (s, s.nazev())),
            w,
        ) {
            match crate::soubory::vymen_souhlas(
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
        ui.add_space(10.);
        self.ucet(ui, sluzba);
        if let Some(n) = self.asist.navrh.clone() {
            delitko(ui);
            self.karta_navrhu(ui, &n);
            return;
        }
        let modely = if self.prostredi.offline && sluzba != Sluzba::Claude {
            vec![]
        } else {
            asistent::modely(sluzba)
        };
        let model = match sluzba {
            Sluzba::Claude => &mut self.nastaveni.model_claude,
            Sluzba::ChatGpt => &mut self.nastaveni.model_chatgpt,
            Sluzba::Lokalni => &mut self.nastaveni.model_lokalni,
        };
        ui.add_space(4.);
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
        let vidi = sluzba != Sluzba::Lokalni
            || self.prostredi.offline
            || asistent::lokalni_vidi(model.as_deref()) != Some(false);
        if !volby.is_empty()
            && let Some(k) = radek_vyber(ui, "Model", &ted, &volby)
        {
            *model = modely[k].id.clone();
            self.nastaveni.uloz(&self.prostredi);
        }
        delitko(ui);

        nadpis(
            ui,
            jadro::t!("Co má asistent připravit", "What should the assistant do?"),
        );
        let vyber = self.vzorove_pro_ai();
        let volba_rozsahu = !vyber.is_empty();
        if volba_rozsahu {
            let oznacene = if self.oznacene().is_empty() {
                jadro::t!("Tato fotka", "This photo").to_owned()
            } else {
                jadro::tf!("Označené ({})", "Selected ({})", vyber.len())
            };
            let bezi = self.asist.bezi();
            ui.add_enabled_ui(!bezi, |ui| {
                prepinac_s_id(
                    ui,
                    "cela_sekvence",
                    jadro::t!("Rozsah úprav", "Edit scope"),
                    &mut self.asist.cela_sekvence,
                    &[
                        (false, &oznacene),
                        (true, jadro::t!("Celá sekvence", "Entire sequence")),
                    ],
                    w,
                );
            });
        }
        let oznacene = if let Some(d) = &self.asist.dotaz {
            d.kontext.oznacene.clone()
        } else if self.asist.cela_sekvence {
            vec![]
        } else {
            vyber
        };
        let celkem = oznacene.len();
        let klice: Vec<_> = self
            .projekt()
            .map_or(vec![], |p| p.klice.keys().copied().collect());
        let upravi = vzorek_oznacenych(&oznacene, &klice, sluzba).len();
        if upravi < celkem {
            odstavec(
                ui,
                jadro::tf!(
                    "AI upraví {upravi} z {celkem} označených fotek, zbytek se dopočítá.",
                    "AI will edit {upravi} of {celkem} selected photos; the rest will be calculated."
                ),
            );
        } else if celkem == 1 && self.oznacene().is_empty() {
            odstavec(
                ui,
                jadro::t!(
                    "AI upraví tuto vzorovou fotku, zbytek se dopočítá.",
                    "AI will edit this reference photo; the rest will be calculated."
                ),
            );
        } else if celkem > 0 {
            odstavec(
                ui,
                jadro::tf!(
                    "AI upraví {}, zbytek se dopočítá.",
                    "AI will edit {}; the rest will be calculated.",
                    pocet(
                        celkem,
                        ["označenou fotku", "označené fotky", "označených fotek"],
                        ["selected photo", "selected photos"]
                    )
                ),
            );
        }
        if volba_rozsahu {
            ui.add_space(8.);
        }
        let mut zadani = std::mem::take(&mut self.asist.zadani);
        pole_s_id(
            ui,
            "Zadání pro asistenta",
            jadro::t!("Zadání pro asistenta", "Assistant request"),
            &mut zadani,
            if oznacene.is_empty() {
                jadro::t!(
                    "Popište výsledek vlastními slovy, třeba teplý západ bez blikání, 4K.",
                    "Describe what you want, for example a warm sunset with no flicker in 4K."
                )
            } else {
                jadro::t!(
                    "Popište, jak mají označené fotky vypadat.",
                    "Describe how the selected photos should look."
                )
            },
            4,
        );
        ui.add_space(8.);
        if zadani.trim().is_empty() {
            for s in napady(!oznacene.is_empty()) {
                if napad(ui, s) {
                    zadani = s.into();
                }
            }
            ui.add_space(4.);
        }
        self.asist.zadani = zadani;
        if sluzba == Sluzba::Lokalni {
            odstavec(
                ui,
                jadro::t!(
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
            if !vidi {
                odstavec(
                    ui,
                    jadro::t!(
                        "Tento model neumí číst fotky a dostane jen čísla.",
                        "This model can’t see photos and receives only numbers."
                    ),
                );
            }
        } else {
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
                        crate::platforma(
                            "Originals stay on your Mac. Review the suggestion before deciding whether to apply it.",
                            "Originals stay on your PC. Review the suggestion before deciding whether to apply it."
                        )
                    )
                } else {
                    jadro::t!(
                        "Bez náhledů dostane asistent jen čísla: počty snímků, křivku jasu a současná nastavení.",
                        "With previews off, the assistant receives frame counts, the brightness curve, and current settings."
                    )
                },
            );
        }
        ui.add_space(12.);

        if let Some(d) = &self.asist.dotaz {
            let t = d.od.elapsed().as_secs_f64();
            ui.horizontal(|ui| {
                if !self.setri_cpu() {
                    cekani(ui);
                }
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
            let muze = !self.prostredi.offline
                && matches!(self.asist.stav(sluzba), Some(Stav::Prihlasen(_)));
            let ma = !self.asist.zadani.trim().is_empty();
            let o = Tl::hlavni(jadro::t!("Připravit návrh", "Get suggestion"))
                .ikona(Ikona::Asistent)
                .vyska(36.)
                .sirka(w)
                .povoleno(muze && ma)
                .ukaz(ui);
            let o = o.on_disabled_hover_text(if muze {
                jadro::t!("Nejdřív napište zadání.", "Enter a request first.")
            } else if sluzba == Sluzba::Lokalni {
                jadro::t!("Nejdřív připravte lokální AI.", "Set up Local AI first.")
            } else {
                jadro::t!(
                    "Nejdřív se přihlaste ke službě.",
                    "Sign in to the service first."
                )
            });
            if o.clicked() {
                self.zeptej_se(oznacene);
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
        if zmenene_cile(p, n, &self.asist.upravy_pred_dotazem) {
            zprava(
                ui,
                Ikona::Varovani,
                TEXT2,
                jadro::t!(
                    "Od dotazu jste fotky upravili, návrh změny přepíše.",
                    "You edited these photos after asking. The suggestion will replace those edits."
                ),
            );
        }
        let zmeny = popis_zmen(p, n);
        let vsechny = |k: &BTreeMap<usize, Upravy>| p.klice.keys().all(|i| k.contains_key(i));
        if n.jen_klice && !n.klice.as_ref().is_some_and(vsechny) {
            odstavec(
                ui,
                jadro::t!(
                    "Ostatní vzorové fotky zůstanou beze změny.",
                    "Other reference photos stay as they are."
                ),
            );
        }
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
                let fotek: usize = p.snimky.iter().map(|s| s.pocet_fotek()).sum();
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
                            "Asistent doporučuje sloučit vždy {} do jednoho snímku. Vzorové fotky se přepočítají na nový počet snímků.",
                            "The assistant recommends merging each set of {} into one frame. Reference photos will adjust to the new frame count.",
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
            let byly_vytvorene = self.projekt().is_some_and(Projekt::ma_dopocet);
            let mut navrh = self.asist.navrh.take();
            if self.preskup(d)
                && let Some(q) = &mut navrh
            {
                if byly_vytvorene && stare != self.n() {
                    navrh = None;
                } else {
                    prepocitej_navrh_hdr(q, stare, self.n());
                    self.asist.ukaz_navrh = true;
                }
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

type Radky = Vec<(String, String)>;
type Zmeny = Vec<(String, Radky)>;
/// Přehled rozdílů mezi projektem a návrhem.
pub fn popis_zmen(p: &Projekt, n: &Navrh) -> Zmeny {
    let mut o: Zmeny = vec![];
    let mut q = p.clone();
    n.pouzij(&mut q);
    let sipka = |a: String, b: String| format!("{a} → {b}");
    let pary: Vec<_> = if n.jen_klice {
        n.klice.iter().flatten().map(|(&i, _)| (i, i)).collect()
    } else if q.klice != p.klice {
        vec![(
            q.klice.keys().next().copied().unwrap_or(0),
            q.klice.keys().next_back().copied().unwrap_or(0),
        )]
    } else {
        vec![]
    };
    // Stejné změny více snímků se vypíšou jednou.
    let mut skupiny: Vec<(Vec<usize>, Radky)> = vec![];
    for (prvni, posledni) in pary {
        let mut v = vec![];
        if !n.jen_klice && (q.klice.len() != p.klice.len() || q.klice.len() > 1) {
            let k: Vec<String> = q
                .klice
                .keys()
                .take(6)
                .map(|i| (i + 1).to_string())
                .collect();
            let dal = if q.klice.len() > 6 { "…" } else { "" };
            v.push((
                jadro::t!("Vzorové fotky na snímcích", "Reference photos on frames").into(),
                format!("{}{dal}", k.join(", ")),
            ));
        }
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
        let zmeneno = |rozdil: &dyn Fn(&Upravy, &Upravy) -> bool| {
            if n.jen_klice {
                rozdil(&a, &b)
            } else {
                p.klice
                    .keys()
                    .chain(q.klice.keys())
                    .any(|&i| rozdil(&p.upravy(i), &q.upravy(i)))
            }
        };
        for (nazev, zmena) in [
            (
                jadro::t!("Křivky RGB", "RGB curves"),
                zmeneno(&|a, b| a.krivky_rgb != b.krivky_rgb),
            ),
            (
                jadro::t!("Barevné tónování", "Color grading"),
                zmeneno(&|a, b| a.tonovani != b.tonovani),
            ),
            (
                jadro::t!("Detail", "Detail"),
                zmeneno(&|a, b| a.detail != b.detail),
            ),
        ] {
            if zmena {
                v.push((nazev.into(), jadro::t!("upraveno", "adjusted").into()));
            }
        }
        if zmeneno(&|a, b| a.masky != b.masky) {
            let po = if n.jen_klice {
                vec![b.masky.len()]
            } else {
                q.klice.values().map(|u| u.masky.len()).collect()
            };
            let min = po.iter().min().copied().unwrap_or(0);
            let max = po.iter().max().copied().unwrap_or(0);
            v.push((
                jadro::t!("Počet masek", "Mask count").into(),
                if min == max {
                    sipka(a.masky.len().to_string(), min.to_string())
                } else {
                    format!("{min}–{max}")
                },
            ));
        }
        if n.jen_klice {
            if v.is_empty() && !p.klice.contains_key(&prvni) {
                v.push((
                    jadro::t!("Vzorová fotka", "Reference photo").into(),
                    jadro::t!("přidán", "added").into(),
                ));
            }
            if !v.is_empty() {
                match skupiny.iter_mut().find(|(_, w)| *w == v) {
                    Some((s, _)) => s.push(prvni + 1),
                    None => skupiny.push((vec![prvni + 1], v)),
                }
            }
            continue;
        }
        if v.is_empty() {
            v.push((
                jadro::t!("Vzorové fotky", "Reference photos").into(),
                jadro::t!("úpravy se vynulují", "edits will reset").into(),
            ));
        }
        o.push((jadro::t!("Úpravy", "Edit").into(), v));
    }
    for (s, v) in skupiny {
        let cisla: Vec<_> = s.iter().take(6).map(usize::to_string).collect();
        let dal = if s.len() > 6 { "…" } else { "" };
        let cisla = cisla.join(", ") + dal;
        o.push((
            if s.len() == 1 {
                jadro::tf!("Snímek {cisla}", "Frame {cisla}")
            } else {
                jadro::tf!("Snímky {cisla}", "Frames {cisla}")
            },
            v,
        ));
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
        o.push((jadro::t!("Blikání", "Flicker").into(), v));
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

    #[test]
    fn rozsah_se_vrati_k_vyberu_pri_zmene() {
        let rozsah = |projekt: &str, vyber, oznaceny| {
            Some(RozsahAsistenta {
                projekt: projekt.into(),
                vyber,
                oznaceny,
            })
        };
        let mut asist = Asist::default();
        asist.obnov_rozsah(rozsah("prvni", vec![1, 2, 3], true));
        asist.cela_sekvence = true;
        asist.obnov_rozsah(rozsah("prvni", vec![1, 2, 3], true));
        assert!(asist.cela_sekvence);
        asist.obnov_rozsah(rozsah("prvni", vec![1], true));
        assert!(!asist.cela_sekvence);
        asist.cela_sekvence = true;
        asist.obnov_rozsah(rozsah("prvni", vec![1], false));
        assert!(!asist.cela_sekvence);
        asist.cela_sekvence = true;
        asist.obnov_rozsah(rozsah("druhy", vec![1], false));
        assert!(!asist.cela_sekvence);
    }

    #[test]
    fn velky_vyber_se_rovnomerne_zmensi() {
        let oznacene: Vec<_> = (0..1600).step_by(2).collect();
        for (sluzba, n) in [
            (Sluzba::Lokalni, 12),
            (Sluzba::Claude, 24),
            (Sluzba::ChatGpt, 24),
        ] {
            let vzorek = vzorek_oznacenych(&oznacene, &[], sluzba);
            assert_eq!(vzorek.len(), n);
            assert_eq!(vzorek.first(), oznacene.first());
            assert_eq!(vzorek.last(), oznacene.last());
            assert!(vzorek.windows(2).all(|w| {
                let krok = (oznacene.len() - 1) / (n - 1);
                (krok..=krok + 1).contains(&((w[1] - w[0]) / 2))
            }));
            assert_eq!(
                vzorek_oznacenych(&oznacene[..50], &[], sluzba),
                oznacene[..50]
            );
        }
    }

    #[test]
    fn karta_varuje_pri_zmene_cile_od_dotazu() {
        let mut p = Projekt::novy("Test", vec![]);
        p.klice = BTreeMap::from([(0, Upravy::default()), (1, Upravy::default())]);
        let pred = BTreeMap::from([(0, p.upravy(0)), (1, p.upravy(1))]);
        let n = Navrh {
            jen_klice: true,
            klice: Some(BTreeMap::from([(0, Upravy::default())])),
            ..Default::default()
        };
        assert!(!zmenene_cile(&p, &n, &pred));
        p.klice.get_mut(&1).unwrap().stiny = 15.;
        assert!(!zmenene_cile(&p, &n, &pred));
        p.klice.get_mut(&0).unwrap().stiny = 25.;
        assert!(zmenene_cile(&p, &n, &pred));
    }

    use std::collections::BTreeMap;
    #[test]
    fn popis_oznacenych_porovnava_upravy_na_stejnych_snimcich() {
        let mut p = Projekt::novy("a", vec![]);
        p.klice.insert(0, Upravy::default());
        let mut upravy = Upravy {
            expozice: 1.,
            ..Default::default()
        };
        p.klice.insert(2, upravy.clone());
        upravy.krivky_rgb.0[0][1] = 0.3;
        upravy.tonovani.vyvazeni = 0.2;
        upravy.detail.textura = 10.;
        upravy.masky.push(Maska {
            id: 1,
            tvar: Tvar::Elipsa {
                stred: [0.5; 2],
                polomery: [0.25; 2],
                uhel: 0.,
            },
            mekkost: 50.,
            sila: 100.,
            obratit: false,
            jas: None,
            upravy: Mistni::default(),
        });
        let n = Navrh {
            jen_klice: true,
            klice: Some([(2, upravy)].into()),
            ..Default::default()
        };
        let z = popis_zmen(&p, &n);
        assert_eq!(
            z,
            [(
                jadro::tf!("Snímek {}", "Frame {}", 3),
                vec![
                    (
                        jadro::t!("Křivky RGB", "RGB curves").to_owned(),
                        jadro::t!("upraveno", "adjusted").to_owned()
                    ),
                    (
                        jadro::t!("Barevné tónování", "Color grading").to_owned(),
                        jadro::t!("upraveno", "adjusted").to_owned()
                    ),
                    (
                        jadro::t!("Detail", "Detail").to_owned(),
                        jadro::t!("upraveno", "adjusted").to_owned()
                    ),
                    (
                        jadro::t!("Počet masek", "Mask count").to_owned(),
                        "0 → 1".to_owned()
                    ),
                ]
            )]
        );
    }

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
