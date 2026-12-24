//! Krok HDR: seskupení expozic a volba referenční fotografie.
use crate::aplikace::Aplikace;
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{self, Align2, Sense, Ui, pos2, vec2};
use jadro::*;

pub const DELKY: [(usize, &str); 9] = [
    (1, "Bez HDR"),
    (2, "2"),
    (3, "3"),
    (4, "4"),
    (5, "5"),
    (6, "6"),
    (7, "7"),
    (8, "8"),
    (9, "9"),
];
/// Přepínač délky série: první volba je široká, čísla mají stejné šířky.
pub fn volba_delky(ui: &mut Ui, delka: &mut usize) -> bool {
    let w = ui.available_width();
    let mut bez = *delka == 1;
    let mut zmena = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        // Jediná volba se chová jako tlačítko, proto se kreslí zvlášť.
        if prepinac(ui, "Série", &mut bez, &[(true, "Bez HDR")], 84.) && bez {
            *delka = 1;
            zmena = true;
        }
        zmena |= prepinac(ui, "Expozic v sérii", delka, &DELKY[1..], w - 92.);
    });
    zmena
}

/// Co se sérií udělat: sloučit ji, nebo z ní vzít jen prostřední expozici.
pub fn volba_stredu(ui: &mut Ui, jen_stred: &mut bool) -> bool {
    let w = ui.available_width();
    prepinac(
        ui,
        "Použití série",
        jen_stred,
        &[(false, "Sloučit do HDR"), (true, "Jen prostřední")],
        w,
    )
}

impl Aplikace {
    /// Rozdělí všechny fotografie znovu. Klíče se přesunou na odpovídající místa.
    pub fn preskup(&mut self, delka: usize) -> bool {
        let Some(o) = &self.otevreny else {
            return false;
        };
        let stare = o.n().max(1);
        let mut fotky: Vec<Fotka> = o.p.snimky.iter().flat_map(|s| s.fotky.clone()).collect();
        fotky.extend(o.bok.zbytek.iter().cloned());
        let jen_stred = o.p.snimky.iter().any(|s| s.jen_reference);
        let (mut snimky, zbytek) = seskup(fotky, delka);
        for s in &mut snimky {
            s.jen_reference = jen_stred && delka > 1;
        }
        if snimky.is_empty() {
            self.chyba("Fotografií je méně než expozic v jedné sérii.");
            return false;
        }
        let nove = snimky.len();
        let zbylo = zbytek.len();
        self.uprav_se_zbytkem(|p, puvodni_zbytek| {
            *puvodni_zbytek = zbytek;
            let f = |i: usize| (i * nove / stare).min(nove - 1);
            p.klice = std::mem::take(&mut p.klice)
                .into_iter()
                .map(|(i, u)| (f(i), u))
                .collect();
            let d = &mut p.deflicker;
            d.chranene.iter_mut().for_each(|c| *c = c.map(f));
            for v in [&mut d.strihy, &mut d.rucni_skoky] {
                v.iter_mut().for_each(|i| *i = f(*i));
                v.dedup();
            }
            d.dlouhodoba = std::mem::take(&mut d.dlouhodoba)
                .into_iter()
                .map(|(i, e)| (f(i), e))
                .collect();
            p.korekce.clear();
            p.snimky = snimky;
        });
        self.pohled.snimek = (self.pohled.snimek * nove / stare).min(nove - 1);
        self.pohled.osa_od = 0.;
        self.pohled.osa_n = nove as f64;
        self.nahled.zapomen();
        self.osa.zapomen(self.rs.as_ref());
        self.panel.hdr = None;
        self.panel.usek_od = None;
        self.zrus_dotaz();
        self.zrus_navrh_po_preskupeni();
        let mut zprava = vzniklo(nove);
        if zbylo > 0 {
            zprava.push(' ');
            zprava.push_str(&neuplna_serie(zbylo));
        }
        self.hlaska(zprava);
        true
    }

    pub(super) fn panel_hdr(&mut self, ui: &mut Ui) {
        let Some(o) = &self.otevreny else { return };
        let i = self.pohled.snimek.min(o.n() - 1);
        let soucasna = o.p.snimky[i].fotky.len();
        let zbytek = o.bok.zbytek.len();
        let celkem: usize = o.p.snimky.iter().map(|s| s.fotky.len()).sum::<usize>() + zbytek;
        let s = o.p.snimky[i].clone();
        let mut delka = self.panel.hdr.unwrap_or(soucasna);

        nadpis(ui, "Expozic v jedné sérii");
        if volba_delky(ui, &mut delka) {
            self.panel.hdr = Some(delka);
        }
        ui.add_space(8.);
        odstavec(
            ui,
            "Několik různě exponovaných fotografií stejného okamžiku se sloučí do jednoho snímku s větším rozsahem jasu.",
        );
        ui.add_space(12.);
        if delka != soucasna {
            udaj(ui, "Výsledných snímků", &cislo((celkem / delka) as f64, 0));
            if !celkem.is_multiple_of(delka) {
                udaj(ui, "Zbude fotografií", &(celkem % delka).to_string());
            }
            ui.add_space(8.);
            let w = ui.available_width();
            let popis = if delka == 1 {
                "Zrušit série HDR"
            } else {
                "Seskupit znovu"
            };
            if Tl::hlavni(popis)
                .vyska(36.)
                .sirka(w)
                .povoleno(celkem >= delka)
                .ukaz(ui)
                .clicked()
            {
                self.preskup(delka);
            }
            return;
        }
        if zbytek > 0 {
            zprava(ui, Ikona::Varovani, VAROVANI, &neuplna_serie(zbytek));
            ui.add_space(12.);
        }
        if soucasna < 2 {
            zprava(
                ui,
                Ikona::Info,
                TEXT2,
                "Sekvence nepoužívá HDR. Každá fotografie je jeden snímek a můžete pokračovat na Úpravy.",
            );
            return;
        }
        let mut jen = s.jen_reference;
        if volba_stredu(ui, &mut jen) {
            self.uprav(|p| {
                for s in &mut p.snimky {
                    s.jen_reference = jen;
                }
            });
        }
        ui.add_space(8.);
        odstavec(
            ui,
            if jen {
                "Z každé série se použije jen modře označená expozice, jako byste fotili jednou. Ostatní zůstanou v projektu."
            } else {
                "Expozice se slučují. Pro porovnání nebo rychlejší práci můžete použít jen prostřední z nich."
            },
        );
        ui.add_space(12.);
        nadpis(ui, &format!("Snímek {}", i + 1));
        for (k, f) in s.fotky.iter().enumerate() {
            let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
            let p = ui.painter();
            let ref_ = k == s.reference;
            if o.hovered() || ref_ {
                p.rect_filled(
                    r,
                    RADIUS as f32,
                    if ref_ {
                        PRVEK
                    } else {
                        PRVEK.gamma_multiply(0.5)
                    },
                );
            }
            let y = r.center().y;
            let c = ikony::stred(r).y;
            if ref_ {
                ikony::kresli(p, pos2(r.left() + 16., c), Ikona::Hotovo, MODRA_SVETLA);
            }
            let ev = f
                .meta
                .ev()
                .zip(s.hlavni().meta.ev())
                .map_or(String::new(), |(a, b)| {
                    if ref_ {
                        "referenční".into()
                    } else {
                        format!("{}\u{a0}EV", se_znamenkem(a - b, 1))
                    }
                });
            let t = text(
                p,
                pos2(r.right() - 10., y),
                Align2::RIGHT_CENTER,
                &ev,
                male(),
                TEXT2,
            );
            let nazev = crate::soubory::nazev_souboru(&f.cesta);
            text_do(
                p,
                pos2(r.left() + 32., y),
                Align2::LEFT_CENTER,
                &nazev,
                zaklad(),
                TEXT,
                t.left() - r.left() - 40.,
            );
            o.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::accesskit::Role::RadioButton,
                    true,
                    ref_,
                    format!("Referenční fotografie {nazev}"),
                )
            });
            if o.on_hover_text("Podle referenční expozice se řídí jas a pohyblivá místa, ve všech snímcích stejně.").clicked() && !ref_ {
                self.uprav(|p| {
                    for s in &mut p.snimky {
                        s.reference = k.min(s.fotky.len() - 1);
                    }
                });
            }
        }
        ui.add_space(8.);
        odstavec(
            ui,
            "Klepnutím zvolíte referenční expozici pro celou sekvenci. Kde se něco pohnulo, použije se právě ona.",
        );
    }
}

pub(crate) fn stejne_skupiny(a: &Projekt, b: &Projekt) -> bool {
    a.snimky.len() == b.snimky.len()
        && a.snimky.iter().zip(&b.snimky).all(|(a, b)| {
            a.fotky
                .iter()
                .map(|f| &f.cesta)
                .eq(b.fotky.iter().map(|f| &f.cesta))
        })
}

fn vzniklo(n: usize) -> String {
    let sloveso = match n {
        1 => "Vznikl",
        2..=4 => "Vznikly",
        _ => "Vzniklo",
    };
    format!("{sloveso} {}.", pocet(n, "snímek", "snímky", "snímků"))
}

fn neuplna_serie(n: usize) -> String {
    let sloveso = if (2..=4).contains(&n) {
        "nepoužijí"
    } else {
        "nepoužije"
    };
    format!(
        "Poslední série není úplná. {} se do výsledku {sloveso}.",
        pocet(n, "fotografie", "fotografie", "fotografií")
    )
}

#[test]
fn shoda_poctu() {
    assert_eq!(vzniklo(1), "Vznikl 1\u{a0}snímek.");
    assert_eq!(vzniklo(2), "Vznikly 2\u{a0}snímky.");
    assert_eq!(vzniklo(5), "Vzniklo 5\u{a0}snímků.");
    assert!(neuplna_serie(1).ends_with("1\u{a0}fotografie se do výsledku nepoužije."));
    assert!(neuplna_serie(2).ends_with("2\u{a0}fotografie se do výsledku nepoužijí."));
    assert!(neuplna_serie(5).ends_with("5\u{a0}fotografií se do výsledku nepoužije."));
}
