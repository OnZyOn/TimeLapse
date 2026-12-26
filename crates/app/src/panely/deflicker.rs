//! Krok Deflicker: spuštění, výsledek a všechna nastavení odstranění blikání.
use crate::aplikace::Aplikace;
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use stroj::Uloha;

fn citlivost(perioda: f32) -> f32 {
    (100. * (f64::from(perioda) / 5.).ln() / 60_f64.ln()) as f32
}

fn perioda(citlivost: f32) -> f32 {
    (5. * 60_f64.powf(f64::from(citlivost) / 100.)) as f32
}

fn vyzva_oblasti() -> &'static str {
    jadro::t!(
        "Tažením myši v obraze vyznačte místo, podle kterého se jas měří.",
        "Drag in the image to mark the area used to measure brightness."
    )
}

fn stav_nebe(stav: Option<stroj::StavNebe>) -> &'static str {
    match stav {
        Some(stroj::StavNebe::Nalezena(_)) => jadro::t!(
            "Měří se obloha, v náhledu je zvýrazněná.",
            "Brightness is measured in the sky, highlighted in the preview."
        ),
        Some(stroj::StavNebe::Nenalezena) => jadro::t!(
            "Oblohu se nepodařilo najít, měří se celá fotka.",
            "No sky found. Brightness is measured across the whole photo."
        ),
        _ => jadro::t!("Hledá se obloha…", "Looking for the sky…"),
    }
}

/// Řádek seznamu s popisem vlevo a tlačítkem smazání vpravo. Vrací (klepnutí, smazání).
fn polozka_seznamu(
    ui: &mut Ui,
    klic: impl std::hash::Hash + Copy + std::fmt::Debug,
    ikona: Ikona,
    barva: Color32,
    s: &str,
    smazat: Option<&str>,
    vybrana: bool,
) -> (bool, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    let o = ui.interact(r, ui.scope_id().with(klic), Sense::click());
    let p = ui.painter();
    if vybrana || o.hovered() {
        p.rect_filled(
            r,
            RADIUS as f32,
            if vybrana {
                PRVEK
            } else {
                PRVEK.gamma_multiply(0.5)
            },
        );
    }
    ikony::kresli(
        p,
        ikony::stred(Rect::from_center_size(
            pos2(r.left() + 16., r.center().y),
            vec2(20., 20.),
        )),
        ikona,
        barva,
    );
    text_do(
        p,
        pos2(r.left() + 34., r.center().y),
        Align2::LEFT_CENTER,
        s,
        zaklad(),
        TEXT,
        r.width() - 72.,
    );
    o.widget_info(|| WidgetInfo::selected(Role::ListItem, true, vybrana, s));
    let mut smaz = false;
    if let Some(d) = smazat {
        let c = Rect::from_center_size(pos2(r.right() - 16., r.center().y), vec2(RADEK, RADEK));
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("smazat", format!("{klic:?}")))
                .max_rect(c),
        );
        smaz = IkonaTl::nova(Ikona::Krizek, d)
            .barva(TEXT2)
            .ukaz(&mut u)
            .clicked();
    }
    (o.clicked() && !smaz, smaz)
}

impl Aplikace {
    /// Průběh úlohy s možností zrušení.
    pub(super) fn prubeh_ui(&mut self, ui: &mut Ui, u: Uloha, popis_zruseni: &str) -> bool {
        let Some(q) = self.uloha(u) else { return false };
        nadpis(ui, &q.popis);
        ui.add_space(4.);
        pruh(ui, q.podil());
        ui.add_space(8.);
        let zbyva = q.zbyva().map_or(
            jadro::t!("Odhaduje se zbývající čas…", "Estimating time remaining…").into(),
            |d| {
                jadro::tf!(
                    "Zbývá asi {}",
                    "About {} left",
                    trvani(d.as_secs_f64().max(1.).round())
                )
            },
        );
        udaj(
            ui,
            &zbyva,
            &jadro::tf!(
                "{} z {}",
                "{} of {}",
                cislo(q.hotovo as f64, 0),
                cislo(q.celkem as f64, 0)
            ),
        );
        ui.add_space(8.);
        let w = ui.available_width();
        if Tl::nove(popis_zruseni)
            .ikona(Ikona::Krizek)
            .sirka(w)
            .ukaz(ui)
            .clicked()
        {
            if u == Uloha::Stabilizace {
                self.zrus_mereni_pohybu();
            } else {
                if u == Uloha::Deflicker {
                    self.panel.export.zrus_cekani();
                }
                self.stroj.zrus(u);
            }
        }
        true
    }

    fn zdroj_a_citlivost(&mut self, ui: &mut Ui) {
        let Some(o) = &self.otevreny else { return };
        let mut d = o.p.deflicker.clone();
        let pred = d.clone();
        let id = self.id_oblasti().unwrap();
        let mut vybrana = self.vybrana_oblast();
        nadpis(ui, jadro::t!("Zdroj jasu", "Brightness source"));
        let zvoleno = ui
            .horizontal(|ui| {
                let cela = ui
                    .selectable_label(!vybrana && !d.nebe, jadro::t!("Celá fotka", "Whole photo"));
                let oblast = ui.selectable_label(
                    vybrana && !d.nebe,
                    jadro::t!("Vybraná oblast", "Selected area"),
                );
                if cela.clicked() {
                    Some(false)
                } else if oblast.clicked() {
                    Some(true)
                } else {
                    None
                }
            })
            .inner;
        if let Some(oblast) = zvoleno {
            if oblast && !vybrana {
                d.oblasti = ui
                    .data(|data| data.get_temp(id.with("zalohovane")))
                    .unwrap_or_default();
            } else if !oblast && vybrana {
                ui.data_mut(|data| {
                    data.insert_temp(id.with("zalohovane"), std::mem::take(&mut d.oblasti))
                });
                self.pohled.oblast = None;
            }
            vybrana = oblast;
            d.nebe = false;
            ui.data_mut(|data| data.insert_temp(id, vybrana));
        }
        ui.checkbox(&mut d.nebe, jadro::t!("Nebe", "Sky"));
        if d.nebe {
            odstavec(ui, stav_nebe(self.stroj.stav_nebe()));
        } else if vybrana {
            odstavec(ui, vyzva_oblasti());
        }
        if vybrana && !d.nebe {
            self.seznam_oblasti(ui, &mut d.oblasti);
        }
        ui.add_space(8.);
        let mut procenta = citlivost(d.perioda);
        if posuvnik_id(
            ui,
            "citlivost",
            jadro::t!("Citlivost", "Sensitivity"),
            &mut procenta,
            Rozsah {
                vychozi: citlivost(30.),
                jednotka: "\u{a0}%",
                ..Rozsah::KLADNY
            },
            None,
        ) {
            d.perioda = perioda(procenta);
        }
        odstavec(
            ui,
            jadro::t!(
                "Vyšší citlivost víc vyhladí změny světla.",
                "Higher sensitivity smooths out more changes in light."
            ),
        );
        if d != pred {
            self.uprav(|p| p.deflicker = d);
        }
        ui.add_space(12.);
    }

    pub(super) fn panel_deflicker(&mut self, ui: &mut Ui) {
        self.zprava_poskozene(ui);
        self.zdroj_a_citlivost(ui);
        let plati = self.deflicker_plati();
        let w = ui.available_width();
        if !self.prubeh_ui(
            ui,
            Uloha::Deflicker,
            jadro::t!("Zrušit odstranění blikání", "Cancel flicker removal"),
        ) {
            let t = match plati {
                Some(true) => {
                    let videt = self
                        .otevreny
                        .as_ref()
                        .and_then(|o| o.bok.rms_po)
                        .is_some_and(|ev| ev >= 0.01);
                    zprava(
                        ui,
                        Ikona::Hotovo,
                        HOTOVO,
                        if videt {
                            jadro::t!(
                                "Blikání se zmenšilo. Vyznačte v obraze klidnou část, třeba oblohu, a spočítejte ho znovu.",
                                "Flicker was reduced. Mark a steady area in the image, such as the sky, and recalculate."
                            )
                        } else {
                            jadro::t!("Blikání odstraněno", "Flicker removed")
                        },
                    );
                    ui.add_space(8.);

                    Tl::nove(jadro::t!("Spočítat znovu", "Recalculate"))
                }
                Some(false) => {
                    zprava(
                        ui,
                        Ikona::Varovani,
                        VAROVANI,
                        jadro::t!("Úpravy se změnily", "Edits have changed"),
                    );
                    ui.add_space(8.);
                    Tl::hlavni(jadro::t!("Odstranit blikání znovu", "Remove flicker again"))
                }
                None => Tl::hlavni(jadro::t!("Odstranit blikání", "Remove flicker")),
            };
            if t.ikona(Ikona::Skok)
                .vyska(36.)
                .sirka(w)
                .povoleno(self.n() > 1)
                .ukaz(ui)
                .clicked()
            {
                self.deflickeruj();
            }
        }
        if let Some(o) = &self.otevreny
            && plati.is_some()
            && let (Some(a), Some(b)) = (o.bok.rms_pred, o.bok.rms_po)
        {
            ui.add_space(8.);
            vysledek(ui, a, b);
        }
        ui.add_space(12.);
        sekce(ui, jadro::t!("Upřesnit", "Advanced"), false, false, |ui| {
            self.upresnit_blikani(ui, plati)
        });
    }

    fn seznam_oblasti(&mut self, ui: &mut Ui, oblasti: &mut Vec<[f32; 4]>) {
        let mut smazat = None;
        for (k, a) in oblasti.iter().enumerate() {
            let plocha = (a[2] - a[0]) * (a[3] - a[1]) * 100.;
            let s = jadro::tf!(
                "Oblast {} · {}\u{a0}% snímku",
                "Area {} · {}% of frame",
                k + 1,
                cislo(plocha as f64, 0)
            );
            let vybrana = self.pohled.oblast == Some(k);
            let (klep, smaz) = polozka_seznamu(
                ui,
                ("oblast", k),
                Ikona::Oblast,
                if vybrana { MODRA_SVETLA } else { TEXT2 },
                &s,
                Some(jadro::t!("Smazat oblast", "Delete area")),
                vybrana,
            );
            if klep {
                self.pohled.oblast = Some(k);
            }
            if smaz {
                smazat = Some(k);
            }
        }
        if let Some(k) = smazat {
            oblasti.remove(k);
            self.pohled.oblast = None;
        }
    }

    fn upresnit_blikani(&mut self, ui: &mut Ui, plati: Option<bool>) {
        let Some(o) = &self.otevreny else { return };
        let mut d = o.p.deflicker.clone();
        let pred = d.clone();
        let bok = o.bok.clone();
        let (i, n) = (self.pohled.snimek, o.n());
        let krivky = self.krivky.clone();
        if plati.is_some() {
            ui.add_space(12.);
            if bok.rms_po.is_some() {
                ui.add_space(8.);
                udaj(
                    ui,
                    jadro::t!("Provedených průchodů", "Passes completed"),
                    &bok.pruchody.to_string(),
                );
            }
            if !krivky.skoky.is_empty() && d.skoky {
                udaj(
                    ui,
                    jadro::t!("Vyrovnaných skoků expozice", "Exposure jumps corrected"),
                    &krivky.skoky.len().to_string(),
                );
            }
            vypinac(
                ui,
                jadro::t!("Používat korekci", "Apply correction"),
                &mut d.zapnuto,
            );
        }
        let prepaly: Vec<f32> = krivky
            .prepaly
            .iter()
            .copied()
            .filter(|x| x.is_finite())
            .collect();
        let podil = prepaly.iter().sum::<f32>() / prepaly.len().max(1) as f32;
        if podil > 0.2 {
            ui.add_space(8.);
            zprava(
                ui,
                Ikona::Varovani,
                VAROVANI,
                &jadro::tf!(
                    "V měřené části je {} % přepalů, takže měření blikání tam není spolehlivé. Snižte expozici nebo zvolte jinou oblast.",
                    "Clipped highlights cover {}% of the metering area, making flicker measurements unreliable. Lower exposure or choose another area.",
                    cislo(podil as f64 * 100., 0)
                ),
            );
        }
        ui.add_space(12.);

        let zaklad_ = jadro::NastaveniDeflickeru::default();
        let zm = (d.sila, d.limit) != (zaklad_.sila, zaklad_.limit);
        if sekce(ui, jadro::t!("Vyhlazení", "Smoothing"), true, zm, |ui| {
            let mut sila = d.sila * 100.;
            if posuvnik_id(
                ui,
                "Síla",
                jadro::t!("Síla", "Strength"),
                &mut sila,
                Rozsah {
                    vychozi: 100.,
                    jednotka: jadro::t!("\u{a0}%", "%"),
                    ..Rozsah::KLADNY
                },
                None,
            ) {
                d.sila = sila / 100.;
            }
            posuvnik_id(
                ui,
                "Limit korekce",
                jadro::t!("Limit korekce", "Limit"),
                &mut d.limit,
                Rozsah {
                    od: 0.1,
                    do_: 3.,
                    vychozi: 1.,
                    krok: 0.1,
                    desetin: 1,
                    znamenko: false,
                    jednotka: "\u{a0}EV",
                    ..Rozsah::STO
                },
                None,
            );
        }) {
            (d.sila, d.limit) = (zaklad_.sila, zaklad_.limit);
        }

        if sekce(
            ui,
            jadro::t!("Skoky a barvy", "Exposure and color"),
            true,
            !d.skoky || d.barva || !d.dlouhodoba.is_empty(),
            |ui| {
                vypinac(
                    ui,
                    jadro::t!("Vyrovnat skoky expozice", "Even out exposure jumps"),
                    &mut d.skoky,
                )
                .on_hover_text(jadro::t!(
                    "Plynule rozloží změny času, clony a ISO, které jste během focení udělali.",
                    "Smooths changes in shutter speed, aperture, and ISO made during capture."
                ));
                vypinac(
                    ui,
                    jadro::t!("Vyhladit teplotu a odstín", "Smooth temperature and tint"),
                    &mut d.barva,
                );
                ui.add_space(8.);
                nadpis(
                    ui,
                    jadro::t!(
                        "Jas v tomto místě videa",
                        "Brightness at this point in the video"
                    ),
                );
                let mut e = Self::posun_jasu(&d.dlouhodoba, i);
                if ui
                    .add_enabled_ui(d.skoky, |ui| {
                        posuvnik_id(
                            ui,
                            "Jas zde",
                            jadro::t!("Posun jasu", "Brightness"),
                            &mut e,
                            Rozsah {
                                od: -3.,
                                do_: 3.,
                                krok: 0.05,
                                desetin: 2,
                                jednotka: "\u{a0}EV",
                                ..Rozsah::STO
                            },
                            None,
                        )
                    })
                    .inner
                {
                    d.dlouhodoba.insert(i, e);
                }
                odstavec(
                    ui,
                    jadro::t!(
                        "Přidá bod dlouhodobé křivky jasu na současný snímek. Mezi body se jas mění plynule.",
                        "Adds a point to the long-term brightness curve at this frame. Brightness changes smoothly between points."
                    ),
                );
                ui.add_space(6.);
                let mut smazat = None;
                for (&k, e) in &d.dlouhodoba {
                    let s = jadro::tf!(
                        "Snímek {} · {}\u{a0}EV",
                        "Frame {} · {}\u{a0}EV",
                        k + 1,
                        se_znamenkem(*e as f64, 2)
                    );
                    let (klep, smaz) = polozka_seznamu(
                        ui,
                        ("dlouhodoba", k),
                        Ikona::KlicPlny,
                        TEXT2,
                        &s,
                        Some(jadro::t!("Smazat bod jasu", "Delete brightness point")),
                        k == i,
                    );
                    if klep {
                        self.jdi(k);
                    }
                    if smaz {
                        smazat = Some(k);
                    }
                }
                if let Some(k) = smazat {
                    d.dlouhodoba.remove(&k);
                }
            },
        ) {
            d.skoky = true;
            d.barva = false;
            d.dlouhodoba.clear();
        }

        let zm = !d.chranene.is_empty() || !d.strihy.is_empty() || !d.rucni_skoky.is_empty();
        if sekce(
            ui,
            jadro::t!("Úseky a střihy", "Segments and cuts"),
            false,
            zm,
            |ui| {
                odstavec(
                    ui,
                    jadro::t!(
                        "V chráněném úseku se nic nevyhlazuje. Hodí se pro blesky, ohňostroj nebo mrak přes slunce.",
                        "Protected segments keep natural changes such as lightning, fireworks, or clouds crossing the sun."
                    ),
                );
                ui.add_space(8.);
                let w = ui.available_width();
                match self.panel.usek_od {
                    None => {
                        if Tl::nove(jadro::t!(
                            "Chránit od tohoto snímku",
                            "Protect from this frame"
                        ))
                        .ikona(Ikona::Ochrana)
                        .sirka(w)
                        .ukaz(ui)
                        .clicked()
                        {
                            self.panel.usek_od = Some(i);
                        }
                    }
                    Some(od) => {
                        zprava(
                            ui,
                            Ikona::Ochrana,
                            HOTOVO,
                            &jadro::tf!(
                                "Úsek začíná na snímku {}. Přejděte na poslední snímek úseku.",
                                "Segment starts at frame {}. Go to the last frame of the segment.",
                                od + 1
                            ),
                        );
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            let w = (w - 8.) / 2.;
                            if Tl::nove(jadro::t!("Zrušit", "Cancel"))
                                .sirka(w)
                                .ukaz(ui)
                                .clicked()
                            {
                                self.panel.usek_od = None;
                            }
                            if Tl::hlavni(jadro::t!("Ukončit zde", "End here"))
                                .sirka(w)
                                .ukaz(ui)
                                .clicked()
                            {
                                d.chranene.push(meze_useku(od, i, n));
                                slouc(&mut d.chranene);
                                self.panel.usek_od = None;
                            }
                        });
                    }
                }
                ui.add_space(8.);
                let mut strih = d.strihy.contains(&i);
                let mut skok = d.rucni_skoky.contains(&i);
                ui.add_enabled_ui(i > 0, |ui| {
                if vypinac(ui, jadro::t!("Od tohoto snímku nový záběr", "Start new shot here"), &mut strih).changed() {
                    prepni(&mut d.strihy, i);
                }
                if vypinac(ui, jadro::t!("Tady se změnila expozice", "Exposure changed here"), &mut skok)
                    .on_hover_text(
                        jadro::t!("Pro fotografie bez údajů o expozici, kde skok nejde najít automaticky.", "Use for photos without exposure metadata, where jumps can’t be detected automatically."),
                    )
                    .changed()
                {
                    prepni(&mut d.rucni_skoky, i);
                }
            });
                ui.add_space(4.);
                let mut jdi = None;
                let mut smaz_usek = None;
                for (k, [a, b]) in d.chranene.iter().enumerate() {
                    let s = jadro::tf!(
                        "Chráněno {} až {}",
                        "Protected frames {} to {}",
                        a + 1,
                        b + 1
                    );
                    let (klep, smaz) = polozka_seznamu(
                        ui,
                        ("usek", k),
                        Ikona::Ochrana,
                        HOTOVO,
                        &s,
                        Some(jadro::t!("Zrušit ochranu", "Remove protection")),
                        false,
                    );
                    if klep {
                        jdi = Some(*a);
                    }
                    if smaz {
                        smaz_usek = Some(k);
                    }
                }
                if let Some(k) = smaz_usek {
                    d.chranene.remove(k);
                }
                for (seznam, ikona, klic, s, zrus) in [
                    (
                        &mut d.strihy,
                        Ikona::Strih,
                        "Nový záběr od snímku",
                        jadro::t!("Nový záběr od snímku", "New shot at frame"),
                        jadro::t!("Zrušit střih", "Remove cut"),
                    ),
                    (
                        &mut d.rucni_skoky,
                        Ikona::Skok,
                        "Změna expozice na snímku",
                        jadro::t!("Změna expozice na snímku", "Exposure jump at frame"),
                        jadro::t!("Zrušit skok", "Remove exposure jump"),
                    ),
                ] {
                    let mut pryc = None;
                    for &k in seznam.iter() {
                        let (klep, smaz) = polozka_seznamu(
                            ui,
                            (klic, k),
                            ikona,
                            TEXT2,
                            &format!("{s} {}", k + 1),
                            Some(zrus),
                            k == i,
                        );
                        if klep {
                            jdi = Some(k);
                        }
                        if smaz {
                            pryc = Some(k);
                        }
                    }
                    if let Some(k) = pryc {
                        seznam.retain(|x| *x != k);
                    }
                }
                if let Some(k) = jdi {
                    self.jdi(k);
                }
            },
        ) {
            d.chranene.clear();
            d.strihy.clear();
            d.rucni_skoky.clear();
        }

        if !krivky.nejiste.is_empty()
            && let Some(projekt) = self.projekt()
        {
            let mut vynechej = None;
            let zbyva = projekt.snimky.iter().filter(|s| !s.vynechan).count();
            let mut jdi = None;
            sekce(
                ui,
                jadro::t!("Nejisté snímky", "Flagged frames"),
                false,
                false,
                |ui| {
                    odstavec(
                        ui,
                        jadro::t!(
                            "Tady se obraz mezi snímky změnil tak, že měření nemusí být přesné. Zkontrolujte je, případně je vynechte.",
                            "Changes between these frames may affect measurement accuracy. Review them and skip any as needed."
                        ),
                    );
                    ui.add_space(4.);
                    for &k in krivky.nejiste.iter().filter(|k| **k < n).take(100) {
                        ui.horizontal(|ui| {
                            let tl = Tl::nove(jadro::t!("Vynechat", "Skip"))
                                .sirka(82.)
                                .povoleno(zbyva > 1 && !projekt.snimky[k].vynechan);
                            let sirka =
                                (ui.available_width() - 82. - ui.spacing().item_spacing.x).max(0.);
                            ui.allocate_ui_with_layout(
                                vec2(sirka, 32.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    if polozka_seznamu(
                                        ui,
                                        ("nejisty", k),
                                        Ikona::Varovani,
                                        VAROVANI,
                                        &jadro::tf!("Snímek {}", "Frame {}", k + 1),
                                        None,
                                        k == i,
                                    )
                                    .0
                                    {
                                        jdi = Some(k);
                                    }
                                },
                            );
                            if ui
                                .push_id(("vynechat", k), |ui| tl.ukaz(ui).clicked())
                                .inner
                            {
                                vynechej = Some(k);
                            }
                        });
                    }
                    if krivky.nejiste.len() > 100 {
                        odstavec(
                            ui,
                            jadro::tf!("A dalších {}.", "And {} more.", krivky.nejiste.len() - 100),
                        );
                    }
                },
            );
            if let Some(k) = jdi {
                self.jdi(k);
            }
            if let Some(k) = vynechej {
                self.nastav_vynechani(k..k + 1, true);
            }
        }
        if d != pred {
            self.uprav(|p| p.deflicker = d);
        }
    }
}

/// Dvě čísla vedle sebe: blikání před a po.
pub(super) fn vysledek(ui: &mut Ui, pred: f64, po: f64) {
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, RADIUS as f32, PRVEK.gamma_multiply(0.55));
    let x = [r.left() + 14., r.center().x + 14.];
    for (x, s, v, b) in [
        (
            x[0],
            jadro::t!("Blikání před", "Flicker before"),
            pred,
            TEXT2,
        ),
        (x[1], jadro::t!("Blikání po", "Flicker after"), po, HOTOVO),
    ] {
        text(
            p,
            pos2(x, r.top() + 19.),
            Align2::LEFT_CENTER,
            s,
            male(),
            TEXT2,
        );
        let t = text(
            p,
            pos2(x, r.top() + 42.),
            Align2::LEFT_CENTER,
            &cislo(v, 3),
            tucne(18.),
            b,
        );
        text(
            p,
            pos2(t.right() + 5., r.top() + 43.5),
            Align2::LEFT_CENTER,
            "EV",
            male(),
            TEXT2,
        );
    }
    ikony::kresli(
        p,
        pos2(r.center().x - 8., r.top() + 42.),
        Ikona::Vpravo,
        TEXT3,
    );
    o.widget_info(|| {
        WidgetInfo::labeled(
            Role::Label,
            true,
            jadro::tf!(
                "Blikání před {} EV, po {} EV",
                "Flicker before {}\u{a0}EV, after {}\u{a0}EV",
                cislo(pred, 3),
                cislo(po, 3)
            ),
        )
    });
    o.on_hover_text(jadro::t!("Průměrná odchylka jasu od plynulé křivky (RMS). Pod 0,01 EV ji oko nepozná.", "Root mean square (RMS) brightness deviation from the smooth curve. Below 0.01\u{a0}EV, it’s imperceptible."));
}
fn prepni(v: &mut Vec<usize>, i: usize) {
    match v.binary_search(&i) {
        Ok(k) => {
            v.remove(k);
        }
        Err(k) => v.insert(k, i),
    }
}
/// Seřadí úseky a spojí ty, které se překrývají nebo na sebe navazují.
fn slouc(v: &mut Vec<[usize; 2]>) {
    v.sort_unstable();
    let mut o: Vec<[usize; 2]> = vec![];
    for u in v.drain(..) {
        match o.last_mut() {
            Some(p) if u[0] <= p[1] + 1 => p[1] = p[1].max(u[1]),
            _ => o.push(u),
        }
    }
    *v = o;
}
impl Aplikace {
    /// Hodnota dlouhodobé křivky na snímku: přímka mezi body, za krajními body krajní hodnota.
    pub(crate) fn posun_jasu(b: &std::collections::BTreeMap<usize, f32>, i: usize) -> f32 {
        match (b.range(..=i).next_back(), b.range(i..).next()) {
            (Some((a, x)), Some((c, y))) if c > a => x + (y - x) * (i - a) as f32 / (c - a) as f32,
            (Some((_, x)), _) | (_, Some((_, x))) => *x,
            _ => 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texty_stavu_oblohy() {
        let maska = stroj::MaskaNebe {
            sirka: 1,
            vyska: 1,
            vahy: vec![1.],
        };
        let hleda = stav_nebe(Some(stroj::StavNebe::HledaSe));
        let nalezena = stav_nebe(Some(stroj::StavNebe::Nalezena(maska.into())));
        let nenalezena = stav_nebe(Some(stroj::StavNebe::Nenalezena));
        assert_eq!(stav_nebe(None), hleda);
        assert_ne!(hleda, nalezena);
        assert_ne!(nalezena, nenalezena);
        assert_ne!(hleda, nenalezena);
    }

    #[test]
    fn citlivost_tam_a_zpet() {
        assert_eq!((citlivost(5.), citlivost(300.)), (0., 100.));
        assert_eq!((perioda(0.), perioda(100.)), (5., 300.));
        assert_eq!(perioda(citlivost(30.)), 30.);
        for p in 5..=300 {
            let p = p as f32;
            assert!((perioda(citlivost(p)) - p).abs() < 0.0001);
        }
    }

    #[test]
    fn useky_a_body() {
        let mut v = vec![[10, 20], [0, 3], [15, 30], [4, 6]];
        slouc(&mut v);
        assert_eq!(v, [[0, 6], [10, 30]]);
        let mut s = vec![5];
        prepni(&mut s, 2);
        prepni(&mut s, 5);
        assert_eq!(s, [2]);
        let b = [(10, 0.), (20, 1.)].into();
        assert_eq!(
            (
                Aplikace::posun_jasu(&b, 0),
                Aplikace::posun_jasu(&b, 15),
                Aplikace::posun_jasu(&b, 99)
            ),
            (0., 0.5, 1.)
        );
    }
}

fn meze_useku(od: usize, do_: usize, n: usize) -> [usize; 2] {
    let posledni = n.saturating_sub(1);
    [od.min(do_).min(posledni), od.max(do_).min(posledni)]
}

#[test]
fn meze_chraneneho_useku() {
    assert_eq!(meze_useku(89, 15, 30), [15, 29]);
    assert_eq!(meze_useku(12, 4, 30), [4, 12]);
    assert_eq!(meze_useku(80, 89, 30), [29, 29]);
}
