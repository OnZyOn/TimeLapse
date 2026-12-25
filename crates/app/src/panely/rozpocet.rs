use super::asistent::KontextDotazu;
use super::upravy::prepinac_s_id;
use crate::aplikace::Aplikace;
use crate::prace::Prace;
use crate::prvky::{Tl, cekani, odstavec};
use asistent::{DotazRozpoctu, NavrhRozpoctu, Sluzba, Stav};
use eframe::egui::{self, Ui};
use jadro::{Projekt, Upravy, t};

struct Dotaz {
    kontext: KontextDotazu,
    revize: u64,
    prace: Prace<Result<NavrhRozpoctu, String>>,
}

#[derive(Default)]
pub(super) struct Rozpocet {
    ai: bool,
    dotaz: Option<Dotaz>,
    vysvetleni: Option<(u64, String)>,
    pub(super) chyba: Option<String>,
    graf: Graf,
}

impl Rozpocet {
    pub(super) fn bezi(&self) -> bool {
        self.dotaz.is_some()
    }

    pub(super) fn zastav(&self) {
        if let Some(d) = &self.dotaz {
            d.prace.zastav();
        }
    }

    pub(super) fn zrus(&mut self) {
        self.dotaz = None;
    }
}

type Hodnota = fn(&Upravy) -> f32;

#[derive(Default)]
struct Graf {
    revize: u64,
    volby: Vec<usize>,
    vybrana: usize,
    vzorky: Vec<(usize, f32)>,
    body: Vec<(usize, f32)>,
}

fn indexy(n: usize) -> impl Iterator<Item = usize> {
    let pocet = n.min(200);
    (0..pocet).map(move |i| i * n.saturating_sub(1) / pocet.saturating_sub(1).max(1))
}

pub(super) fn stejne_upravy(p: &Projekt) -> bool {
    p.klice
        .values()
        .zip(p.klice.values().skip(1))
        .all(|(a, b)| a == b)
}

fn pouzij_navrh(p: &mut Projekt, navrh: NavrhRozpoctu) {
    p.rozlozeni.clear();
    for (od, r) in navrh.useky {
        if p.klice.range(od..).nth(1).map(|(&i, _)| i) == Some(r.do_)
            && r.body.iter().all(|v| (0. ..=1.).contains(v))
            && r.body.is_sorted()
        {
            p.nastav_rozlozeni(od, r.body);
        }
    }
}

fn odpoved_plati(revize_dotazu: u64, aktualni_revize: Option<u64>, kontext_plati: bool) -> bool {
    kontext_plati && aktualni_revize == Some(revize_dotazu)
}

impl Aplikace {
    pub(super) fn rozpocet_logika(&mut self) {
        if self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(vysledek) = self
            .asist
            .rozpocet
            .dotaz
            .as_ref()
            .and_then(|d| d.prace.hotovo())
        else {
            return;
        };
        let d = self.asist.rozpocet.dotaz.take().unwrap();
        if !odpoved_plati(
            d.revize,
            self.otevreny.as_ref().map(|o| o.revize),
            self.plati_kontext(&d.kontext),
        ) {
            self.asist.rozpocet.chyba = Some(
                t!(
                    "Projekt se mezitím změnil. Spusťte rozpočítání znovu.",
                    "The project changed. Run interpolation again."
                )
                .into(),
            );
            return;
        }
        match vysledek {
            Some(Ok(navrh)) => {
                let vysvetleni = navrh.vysvetleni.clone();
                self.uzavri_tah();
                self.zapis_auto(super::auto::Faze::Rozpocet, |a| {
                    a.uprav(|p| pouzij_navrh(p, navrh))
                });
                self.uzavri_tah();
                self.asist.rozpocet.vysvetleni =
                    self.otevreny.as_ref().map(|o| (o.revize, vysvetleni));
            }
            chyba => {
                let detail = chyba.and_then(Result::err).unwrap_or_default();
                self.asist.rozpocet.chyba = Some(jadro::tf!(
                    "AI rozpočítání se nepodařilo. {detail}",
                    "AI interpolation failed. {detail}"
                ));
            }
        }
    }

    pub(super) fn spust_rozpocet(&mut self) {
        self.asist.rozpocet.ai = true;
        if self.prostredi.offline {
            return;
        }
        let Some(o) = &self.otevreny else { return };
        let klice: Vec<_> = o.p.klice.keys().copied().collect();
        let Some(kontext) = self.kontext_dotazu(klice.clone()) else {
            return;
        };
        let jas = &self.krivky.puvodni;
        let dotaz = DotazRozpoctu {
            useky: klice.windows(2).map(|w| (w[0], w[1])).collect(),
            krivka: indexy(jas.len())
                .filter_map(|i| jas[i].is_finite().then_some((i, jas[i])))
                .collect(),
            zachytne: o
                .p
                .klice
                .iter()
                .map(|(&i, u)| (i, jas[i], u.clone()))
                .collect(),
        };
        let sluzba = self.nastaveni.sluzba;
        let model = match sluzba {
            Sluzba::Claude => self.nastaveni.model_claude.clone(),
            Sluzba::ChatGpt => self.nastaveni.model_chatgpt.clone(),
            Sluzba::Lokalni => self.nastaveni.model_lokalni.clone(),
        };
        self.asist.rozpocet.chyba = None;
        self.asist.rozpocet.vysvetleni = None;
        self.asist.rozpocet.dotaz = Some(Dotaz {
            kontext,
            revize: o.revize,
            prace: Prace::spust(&self.ctx, move |stop| {
                asistent::zeptej_rozpocet(sluzba, model.as_deref(), &dotaz, stop)
                    .map_err(|e| e.to_string())
            }),
        });
    }

    pub(super) fn pouzij_skript_rozpoctu(&mut self) {
        self.asist.rozpocet.ai = false;
        self.asist.rozpocet.zrus();
        self.asist.rozpocet.chyba = None;
        self.asist.rozpocet.vysvetleni = None;
        if self.projekt().is_some_and(|p| !p.rozlozeni.is_empty()) {
            self.uzavri_tah();
            self.uprav(|p| p.rozlozeni.clear());
            self.uzavri_tah();
        }
    }

    pub(super) fn panel_rozpocet(&mut self, ui: &mut Ui) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            self.obsah_rozpoctu(ui);
        });
    }

    fn obsah_rozpoctu(&mut self, ui: &mut Ui) {
        let Some(o) = &self.otevreny else { return };
        if o.p.klice.len() == 1 {
            odstavec(
                ui,
                t!(
                    "Máte jednu záchytnou fotku, její úpravy platí pro celé video.",
                    "You have one keyframe. Its edits apply to the entire video."
                ),
            );
            return;
        }
        let mut ai = self.asist.rozpocet.ai || !o.p.rozlozeni.is_empty();
        if prepinac_s_id(
            ui,
            "Rozpocet",
            t!("Rozpočítání", "Interpolation"),
            &mut ai,
            &[(false, t!("Skript", "Script")), (true, "AI")],
            ui.available_width(),
        ) {
            self.asist.rozpocet.ai = ai;
            if !ai {
                self.pouzij_skript_rozpoctu();
            }
        }
        if ai {
            let stejne = self.projekt().is_some_and(stejne_upravy);
            self.panel_ai_rozpoctu(ui, stejne);
            if stejne {
                return;
            }
        } else {
            odstavec(
                ui,
                t!(
                    "Úpravy se mezi záchytnými fotkami plynule mění podle času.",
                    "Edits change smoothly between keyframes over time."
                ),
            );
        }
        ui.add_space(4.);
        self.graf_rozpoctu(ui);
    }

    fn panel_ai_rozpoctu(&mut self, ui: &mut Ui, stejne: bool) {
        odstavec(
            ui,
            t!(
                "AI podle vývoje světla určí, kdy se mají úpravy měnit rychleji. Samotné hodnoty vždy dopočítá skript, aby video neblikalo.",
                "AI uses changes in light to decide when edits should change faster. A script calculates the actual values to keep the video from flickering."
            ),
        );
        ui.add_space(4.);
        if stejne {
            odstavec(
                ui,
                t!(
                    "Všechny záchytné fotky mají stejné úpravy, není co rozpočítávat.",
                    "All keyframes have the same edits, so there is nothing to interpolate."
                ),
            );
            Tl::hlavni(t!("Rozpočítat pomocí AI", "Interpolate with AI"))
                .sirka(ui.available_width())
                .povoleno(false)
                .ukaz(ui);
            return;
        }
        self.vyber_sluzby(ui);
        let sluzba = self.nastaveni.sluzba;
        self.ucet(ui, sluzba);
        if self.asist.rozpocet.dotaz.is_some() {
            ui.horizontal(|ui| {
                cekani(ui);
                ui.label(t!(
                    "AI rozpočítává úpravy…",
                    "AI is planning the transitions…"
                ));
            });
            if Tl::nove(t!("Zrušit", "Cancel")).ukaz(ui).clicked() {
                self.asist.rozpocet.zrus();
                // Bez pozastavení by FullAuto zrušený dotaz poslal znovu.
                self.zastav_auto(false);
            }
            self.ctx.request_repaint_after_secs(0.5);
            return;
        }
        let jas = &self.krivky.puvodni;
        let zmereno = self.projekt().is_some_and(|p| {
            jas.len() == p.snimky.len()
                && indexy(jas.len()).any(|i| jas[i].is_finite())
                && p.klice
                    .keys()
                    .all(|&i| jas.get(i).is_some_and(|v| v.is_finite()))
        });
        if !zmereno {
            odstavec(
                ui,
                t!(
                    "Nejdřív se měří jas fotek…",
                    "Measuring photo brightness first…"
                ),
            );
        }
        if Tl::hlavni(t!("Rozpočítat pomocí AI", "Interpolate with AI"))
            .sirka(ui.available_width())
            .povoleno(
                zmereno
                    && !self.prostredi.offline
                    && matches!(self.asist.stav(sluzba), Some(Stav::Prihlasen(_))),
            )
            .ukaz(ui)
            .clicked()
        {
            self.spust_rozpocet();
        }
        if let Some((revize, popis)) = &self.asist.rozpocet.vysvetleni
            && self.otevreny.as_ref().is_some_and(|o| o.revize == *revize)
        {
            odstavec(ui, popis);
        }
        if let Some(chyba) = &self.asist.rozpocet.chyba {
            odstavec(ui, chyba);
        }
    }

    fn graf_rozpoctu(&mut self, ui: &mut Ui) {
        let Some(o) = &self.otevreny else { return };
        let hodnoty: [(&str, Hodnota); 16] = [
            (t!("Expozice", "Exposure"), |u| u.expozice),
            (t!("Teplota", "Temperature"), |u| u.teplota),
            (t!("Odstín", "Tint"), |u| u.odstin),
            (t!("Kontrast", "Contrast"), |u| u.kontrast),
            (t!("Světla", "Highlights"), |u| u.svetla),
            (t!("Stíny", "Shadows"), |u| u.stiny),
            (t!("Sytost", "Saturation"), |u| u.sytost),
            (t!("Bílá", "Whites"), |u| u.bila),
            (t!("Černá", "Blacks"), |u| u.cerna),
            (t!("Živost", "Vibrance"), |u| u.zivost),
            (t!("Zřetelnost", "Clarity"), |u| u.zretelnost),
            (t!("Opar", "Haze"), |u| u.opar),
            (t!("Doostření", "Sharpening"), |u| u.doostreni),
            (t!("Šum", "Noise reduction"), |u| u.sum),
            (t!("Vinětace", "Vignette"), |u| u.vinetace),
            (t!("Zrno", "Grain"), |u| u.detail.zrno),
        ];
        let g = &mut self.asist.rozpocet.graf;
        let zmena = g.revize != o.revize;
        if zmena {
            g.revize = o.revize;
            g.volby = hodnoty
                .iter()
                .enumerate()
                .filter_map(|(i, (_, f))| {
                    let prvni = f(o.p.klice.values().next()?);
                    o.p.klice.values().any(|u| f(u) != prvni).then_some(i)
                })
                .collect();
        }
        let Some(&prvni) = g.volby.first() else {
            odstavec(
                ui,
                if stejne_upravy(&o.p) {
                    t!(
                        "Všechny záchytné fotky mají stejné úpravy.",
                        "All keyframes have the same edits."
                    )
                } else {
                    t!(
                        "Žádná z hodnot dostupných v grafu se nemění.",
                        "None of the settings available in the graph change."
                    )
                },
            );
            return;
        };
        if !g.volby.contains(&g.vybrana) {
            g.vybrana = prvni;
        }
        let pred = g.vybrana;
        egui::ComboBox::from_id_salt("HodnotaRozpoctu")
            .selected_text(hodnoty[pred].0)
            .show_ui(ui, |ui| {
                for &i in &g.volby {
                    ui.selectable_value(&mut g.vybrana, i, hodnoty[i].0);
                }
            });
        if zmena || pred != g.vybrana {
            let f = hodnoty[g.vybrana].1;
            g.body = o.p.klice.iter().map(|(&i, u)| (i, f(u))).collect();
            let mut body = g.body.iter().copied().peekable();
            g.vzorky.clear();
            for i in indexy(o.p.snimky.len()) {
                while body.peek().is_some_and(|&(j, _)| j <= i) {
                    g.vzorky.push(body.next().unwrap());
                }
                if g.vzorky.last().is_none_or(|&(j, _)| j != i) {
                    g.vzorky.push((i, f(&o.p.upravy(i))));
                }
            }
        }
        let (rect, malir) =
            ui.allocate_painter(egui::vec2(ui.available_width(), 130.), egui::Sense::hover());
        let plocha = rect.rect.shrink(5.);
        let (min, max) = g
            .vzorky
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), &(_, v)| {
                (min.min(v), max.max(v))
            });
        let x = |i| {
            egui::lerp(
                plocha.x_range(),
                i as f32 / o.p.snimky.len().saturating_sub(1).max(1) as f32,
            )
        };
        let bod = |(i, v)| {
            egui::pos2(
                x(i),
                egui::lerp(plocha.y_range(), (max - v) / (max - min).max(f32::EPSILON)),
            )
        };
        let barva = ui.visuals().selection.stroke.color;
        let xx = x(self.pohled.snimek);
        malir.vline(
            xx,
            plocha.y_range(),
            ui.visuals().widgets.noninteractive.fg_stroke,
        );
        malir.add(egui::Shape::line(
            g.vzorky.iter().copied().map(bod).collect(),
            egui::Stroke::new(1.5, barva),
        ));
        for &b in &g.body {
            malir.circle_filled(bod(b), 3., barva);
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use jadro::Rozlozeni;

    #[test]
    fn ai_zapise_jen_platne_useky() {
        let mut p = Projekt::novy("test", vec![]);
        p.klice = [0, 4, 8, 12]
            .into_iter()
            .map(|i| (i, Upravy::default()))
            .collect();
        p.nastav_rozlozeni(8, [0.2, 0.3, 0.4]);
        let usek = |do_, body| Rozlozeni { do_, body };
        pouzij_navrh(
            &mut p,
            NavrhRozpoctu {
                vysvetleni: String::new(),
                useky: [
                    (0, usek(4, [0.1, 0.3, 0.9])),
                    (2, usek(4, [0.1, 0.3, 0.9])),
                    (4, usek(12, [0.1, 0.3, 0.9])),
                    (8, usek(12, [0.1, 0.9, 0.3])),
                ]
                .into(),
            },
        );
        assert_eq!(p.rozlozeni, [(0, usek(4, [0.1, 0.3, 0.9]))].into());
    }

    #[test]
    fn zastarala_odpoved_neplati() {
        assert!(odpoved_plati(7, Some(7), true));
        assert!(!odpoved_plati(7, Some(8), true));
        assert!(!odpoved_plati(7, Some(7), false));
        assert!(!odpoved_plati(7, None, true));
    }
}
