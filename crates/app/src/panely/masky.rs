//! Místní masky a retuš skvrn: panel a úchyty v náhledu.
use super::upravy::sekce_s_id;
use crate::{
    aplikace::{Aplikace, Krok, Pohled},
    ikony::Ikona,
    prvky::*,
};
use eframe::egui::{self, Color32, CursorIcon, Painter, Pos2, Rect, Stroke, Ui, Vec2, vec2};
use jadro::{
    Geometrie, MASEK, Maska, Mistni, Projekt, RozsahJasu, SKVRN, Skvrna, Tvar, Upravy, t, tf,
};

/// Co se právě kreslí nebo tahá v náhledu.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
pub enum Nastroj {
    #[default]
    Zadny,
    Maska(u32),
    Skvrny,
}

impl Nastroj {
    fn overeny(self, pohled: &Pohled, navrh: bool, projekt: Option<&Projekt>) -> Self {
        if pohled.krok != Krok::Upravy
            || pohled.pred
            || pohled.orez.is_some()
            || pohled.asistent
            || navrh
        {
            return Self::Zadny;
        }
        if let Self::Maska(id) = self
            && !projekt.is_some_and(|p| p.upravy(pohled.snimek).masky.iter().any(|m| m.id == id))
        {
            return Self::Zadny;
        }
        self
    }
}

fn nova_maska(p: &Projekt, u: &Upravy, elipsa: bool) -> Maska {
    use std::hash::{BuildHasher, RandomState};
    let mut id = RandomState::new().hash_one(()) as u32;
    while p
        .klice
        .values()
        .chain([u])
        .any(|k| k.masky.iter().any(|m| m.id == id))
    {
        id = id.wrapping_add(1);
    }
    Maska {
        id,
        tvar: if elipsa {
            Tvar::Elipsa {
                stred: [0.5; 2],
                polomery: [0.24, 0.16],
                uhel: 0.,
            }
        } else {
            Tvar::Prechod {
                stred: [0.5, 0.4],
                uhel: -90.,
                sirka: 0.25,
            }
        },
        mekkost: 50.,
        sila: 100.,
        obratit: false,
        jas: None,
        upravy: Mistni {
            expozice: -0.7,
            ..Default::default()
        },
    }
}

fn nastaveni(ui: &mut Ui, m: &mut Maska) {
    let posun = |ui: &mut Ui, k, n, v: &mut f32, r| posuvnik_id(ui, k, n, v, r, None);
    posun(
        ui,
        "sila",
        t!("Síla", "Strength"),
        &mut m.sila,
        Rozsah {
            vychozi: 100.,
            ..Rozsah::KLADNY
        },
    );
    if matches!(m.tvar, Tvar::Elipsa { .. }) {
        posun(
            ui,
            "mekkost",
            t!("Měkkost", "Feather"),
            &mut m.mekkost,
            Rozsah {
                vychozi: 50.,
                ..Rozsah::KLADNY
            },
        );
    }
    zaskrtnuti(ui, &mut m.obratit, t!("Obrátit", "Invert"));
    let mut omezeny = m.jas.is_some();
    zaskrtnuti(
        ui,
        &mut omezeny,
        t!("Jen v rozsahu jasu", "Limit to brightness range"),
    );
    if omezeny {
        let j = m.jas.get_or_insert(RozsahJasu {
            od: 0.,
            do_: 1.,
            mekkost: 0.1,
        });
        let r = Rozsah {
            do_: 1.,
            krok: 0.01,
            desetin: 2,
            ..Rozsah::KLADNY
        };
        if posun(ui, "od", t!("Od", "From"), &mut j.od, r) {
            j.od = j.od.min(j.do_);
        }
        if posun(
            ui,
            "do",
            t!("Do", "To"),
            &mut j.do_,
            Rozsah { vychozi: 1., ..r },
        ) {
            j.do_ = j.do_.max(j.od);
        }
        posun(
            ui,
            "jas_mekkost",
            t!("Měkkost hranic", "Range softness"),
            &mut j.mekkost,
            Rozsah {
                od: 0.02,
                vychozi: 0.1,
                ..r
            },
        );
    } else {
        m.jas = None;
    }
    let v = &mut m.upravy;
    posun(
        ui,
        "ev",
        t!("Expozice", "Exposure"),
        &mut v.expozice,
        Rozsah {
            od: -5.,
            do_: 5.,
            krok: 0.05,
            desetin: 2,
            ..Rozsah::STO
        },
    );
    for (k, n, x) in [
        ("kontrast", t!("Kontrast", "Contrast"), &mut v.kontrast),
        ("svetla", t!("Světla", "Highlights"), &mut v.svetla),
        ("stiny", t!("Stíny", "Shadows"), &mut v.stiny),
        ("teplota", t!("Teplota", "Temperature"), &mut v.teplota),
        ("odstin", t!("Odstín", "Tint"), &mut v.odstin),
        ("sytost", t!("Sytost", "Saturation"), &mut v.sytost),
        ("zretelnost", t!("Zřetelnost", "Clarity"), &mut v.zretelnost),
    ] {
        posun(ui, k, n, x, Rozsah::STO);
    }
}

impl Aplikace {
    fn zapni(&mut self, n: Nastroj) {
        self.pohled.orez = None;
        self.pohled.pred = false;
        self.pohled.nastroj = n;
    }

    pub(super) fn sekce_masek(&mut self, ui: &mut Ui, u: &mut Upravy) {
        if sekce_s_id(
            ui,
            "Masky",
            t!("Masky", "Masks"),
            false,
            !u.masky.is_empty(),
            |ui| {
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                    for (i, n) in [
                        (Ikona::Prechod, t!("Přechod", "Gradient")),
                        (Ikona::Elipsa, t!("Elipsa", "Ellipse")),
                    ] {
                        if Tl::nove(n)
                            .ikona(i)
                            .sirka(w)
                            .povoleno(u.masky.len() < MASEK)
                            .ukaz(ui)
                            .clicked()
                        {
                            let m = nova_maska(self.projekt().unwrap(), u, i == Ikona::Elipsa);
                            self.zapni(Nastroj::Maska(m.id));
                            u.masky.push(m);
                        }
                    }
                });
                ui.add_space(6.);
                let mut smaz = None;
                for (i, m) in u.masky.iter().enumerate() {
                    let cislo = i + 1;
                    let nazev = match m.tvar {
                        Tvar::Prechod { .. } => tf!("Přechod {cislo}", "Gradient {cislo}"),
                        Tvar::Elipsa { .. } => tf!("Elipsa {cislo}", "Ellipse {cislo}"),
                    };
                    let n = Nastroj::Maska(m.id);
                    ui.horizontal(|ui| {
                        let druh = if self.pohled.nastroj == n {
                            Druh::Hlavni
                        } else {
                            Druh::Tiche
                        };
                        if Tl::nove(&nazev)
                            .druh(druh)
                            .sirka(ui.available_width() - 38.)
                            .ukaz(ui)
                            .clicked()
                        {
                            self.zapni(n);
                        }
                        if IkonaTl::nova(Ikona::Kos, &tf!("Smazat: {nazev}", "Delete {nazev}"))
                            .ukaz(ui)
                            .clicked()
                        {
                            smaz = Some(i);
                        }
                    });
                }
                if let Some(i) = smaz {
                    let odstranena = u.masky.remove(i);
                    if self.pohled.nastroj == Nastroj::Maska(odstranena.id) {
                        self.pohled.nastroj = Nastroj::Zadny;
                    }
                }
                let Nastroj::Maska(id) = self.pohled.nastroj else {
                    return;
                };
                let Some(m) = u.masky.iter_mut().find(|m| m.id == id) else {
                    return;
                };
                ui.add_space(6.);
                ui.push_id(("maska", id), |ui| nastaveni(ui, m));
                let p = self.projekt().unwrap();
                if p.klice.len() > 1 {
                    odstavec(
                        ui,
                        t!(
                            "Mezi vzorovými fotkami se maska plynule pohybuje. Kde chybí, postupně zmizí.",
                            "The mask moves smoothly between reference photos and fades out where missing."
                        ),
                    );
                    ui.add_space(6.);
                    let chybi = |k: &Upravy| !k.masky.iter().any(|a| a.id == id);
                    let plno = p.klice.values().any(|k| chybi(k) && k.masky.len() >= MASEK);
                    if Tl::nove(t!("Přidat do všech vzorových", "Add to all references"))
                        .sirka(ui.available_width())
                        .povoleno(!plno && p.klice.values().any(chybi))
                        .ukaz(ui)
                        .clicked()
                    {
                        self.uprav(|p| {
                            for k in p.klice.values_mut().filter(|k| chybi(k)) {
                                k.masky.push(*m);
                            }
                        });
                    }
                    if plno {
                        odstavec(
                            ui,
                            t!(
                                "U některé vzorové fotky už není místo pro další masku.",
                                "A reference photo has no room for another mask."
                            ),
                        );
                    }
                }
            },
        ) {
            u.masky.clear();
            if matches!(self.pohled.nastroj, Nastroj::Maska(_)) {
                self.pohled.nastroj = Nastroj::Zadny;
            }
        }
    }

    pub(super) fn sekce_skvrn(&mut self, ui: &mut Ui) {
        let pocet = self.projekt().map_or(0, |p| p.skvrny.len());
        let ma = pocet > 0;
        let mut smaz = false;
        let reset = sekce_s_id(
            ui,
            "Skvrny",
            t!("Skvrny na snímači", "Sensor dust"),
            false,
            ma,
            |ui| {
                odstavec(
                    ui,
                    t!(
                        "Kliknutím do fotografie odstraníte skvrnu na stejném místě ve všech snímcích. Zdroj můžete přetáhnout.",
                        "Click the photo to remove a spot at the same location in every frame. Drag the source to adjust it."
                    ),
                );
                ui.add_space(6.);
                let w = ui.available_width();
                let aktivni = self.pohled.nastroj == Nastroj::Skvrny;
                if Tl::nove(if aktivni {
                    t!("Hotovo", "Done")
                } else {
                    t!("Odstranit skvrny", "Remove spots")
                })
                .ikona(Ikona::Skvrna)
                .sirka(w)
                .ukaz(ui)
                .clicked()
                {
                    self.zapni(if aktivni {
                        Nastroj::Zadny
                    } else {
                        Nastroj::Skvrny
                    });
                }
                if aktivni
                    && let Some(i) = self.nahled.skvrna
                    && let Some(s) = self.projekt().and_then(|p| p.skvrny.get(i))
                {
                    let mut r = s.polomer * 100.;
                    if posuvnik_id(
                        ui,
                        "polomer_skvrny",
                        t!("Poloměr", "Radius"),
                        &mut r,
                        Rozsah {
                            od: 0.1,
                            do_: 5.,
                            vychozi: 0.8,
                            krok: 0.05,
                            desetin: 2,
                            jednotka: t!("\u{a0}%", "%"),
                            ..Rozsah::KLADNY
                        },
                        None,
                    ) {
                        self.uprav(|p| p.skvrny[i].polomer = r / 100.);
                    }
                }
                if aktivni && pocet >= SKVRN {
                    odstavec(
                        ui,
                        t!(
                            "Další skvrnu přidáte až po smazání některé ze stávajících.",
                            "Delete a spot to make room for another."
                        ),
                    );
                }
                ui.add_space(6.);
                smaz = Tl::nove(t!("Smazat všechny", "Delete all"))
                    .sirka(w)
                    .povoleno(ma)
                    .ukaz(ui)
                    .clicked();
            },
        );
        if smaz || reset {
            self.uprav(|p| p.skvrny.clear());
            self.nahled.skvrna = None;
        }
    }

    pub(crate) fn over_nastroj(&mut self) {
        self.pohled.nastroj =
            self.pohled
                .nastroj
                .overeny(&self.pohled, self.asist.ukaz_navrh, self.projekt());
    }

    pub(crate) fn smaz_v_nastroji(&mut self) -> bool {
        self.over_nastroj();
        match self.pohled.nastroj {
            Nastroj::Zadny => false,
            Nastroj::Skvrny => {
                let Some(i) = self
                    .nahled
                    .skvrna
                    .take()
                    .filter(|&i| self.projekt().is_some_and(|p| i < p.skvrny.len()))
                else {
                    return false;
                };
                self.uprav(|p| {
                    p.skvrny.remove(i);
                });
                true
            }
            Nastroj::Maska(id) => {
                self.pohled.nastroj = Nastroj::Zadny;
                let Some(mut u) = self.projekt().map(|p| p.upravy(self.pohled.snimek)) else {
                    return false;
                };
                let Some(i) = u.masky.iter().position(|m| m.id == id) else {
                    return false;
                };
                u.masky.remove(i);
                self.zapis_upravy(u);
                true
            }
        }
    }
}

use jadro::{na_zdroj, ze_zdroje};

struct Platno<'a> {
    g: &'a Geometrie,
    rozmer: Vec2,
    obraz: Rect,
    zobrazeni: Option<jadro::Zobrazeni>,
}
impl Platno<'_> {
    fn pomer(&self) -> Vec2 {
        self.rozmer / self.rozmer.max_elem()
    }
    fn zdroj(&self, b: Pos2) -> Vec2 {
        let rozmer = self.rozmer.into();
        let bod = na_zdroj(
            self.g,
            rozmer,
            ((b - self.obraz.min) / self.obraz.size()).into(),
        );
        self.zobrazeni
            .map_or(bod, |z| z.na_podil(rozmer, bod))
            .into()
    }
    fn bod(&self, b: Vec2) -> Pos2 {
        let rozmer = self.rozmer.into();
        let bod = self
            .zobrazeni
            .map_or(b.into(), |z| z.z_podilu(rozmer, b.into()));
        self.obraz.min + Vec2::from(ze_zdroje(self.g, rozmer, bod)) * self.obraz.size()
    }
    fn meritko(&self, b: Vec2) -> f32 {
        if self.zobrazeni.is_some() {
            let krok = Vec2::X * (0.001 / self.pomer().x);
            self.bod(b - krok).distance(self.bod(b + krok)) / 0.002
        } else {
            self.bod(Vec2::ZERO).distance(self.bod(Vec2::X)) / self.pomer().x
        }
    }
}

const POLOMER: f32 = 0.008;
fn nova_skvrna(pl: &Platno, mys: Pos2) -> Skvrna {
    // Zdroj má zůstat viditelný i po otočení a ořezu.
    let r = POLOMER * pl.meritko(pl.zdroj(mys));
    let osa = if pl.obraz.width() >= pl.obraz.height() {
        Vec2::X
    } else {
        Vec2::Y
    };
    let smer = if (pl.obraz.center() - mys).dot(osa) >= 0. {
        1.
    } else {
        -1.
    };
    let okraj = Vec2::splat(r).min(pl.obraz.size() / 2.);
    let zdroj = (mys + osa * (smer * 4. * r)).clamp(pl.obraz.min + okraj, pl.obraz.max - okraj);
    let bod = |b| pl.zdroj(b).clamp(Vec2::ZERO, Vec2::ONE).into();
    Skvrna {
        cil: bod(mys),
        zdroj: bod(zdroj),
        polomer: POLOMER,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Uchyt {
    Stred,
    Sirka,
    Polomer(usize),
    Otoceni,
    Skvrna(usize, bool),
}
#[derive(Clone, Copy)]
struct Bod {
    typ: Uchyt,
    poloha: Pos2,
    dosah: f32,
}
fn zasah(body: &[Bod], mys: Pos2) -> Option<Bod> {
    body.iter()
        .copied()
        .filter(|b| b.poloha.distance(mys) <= b.dosah)
        .min_by(|a, b| {
            a.poloha
                .distance_sq(mys)
                .total_cmp(&b.poloha.distance_sq(mys))
        })
}

fn osy(uhel: f32) -> [Vec2; 2] {
    let x = Vec2::angled(uhel.to_radians());
    [x, vec2(-x.y, x.x)]
}
fn posun_tvar(tvar: &mut Tvar, typ: Uchyt, bod: Vec2, pomer: Vec2) {
    let (Tvar::Prechod { stred, uhel, .. } | Tvar::Elipsa { stred, uhel, .. }) = tvar;
    if typ == Uchyt::Stred {
        *stred = bod.clamp(Vec2::ZERO, Vec2::ONE).into();
        return;
    }
    let d = (bod - Vec2::from(*stred)) * pomer;
    if d.length() < 0.001 {
        return;
    }
    let osy = osy(*uhel);
    match (typ, tvar) {
        (Uchyt::Sirka, Tvar::Prechod { uhel, sirka, .. }) => {
            *uhel = d.angle().to_degrees();
            *sirka = (2. * d.length()).clamp(0.01, 2.);
        }
        (Uchyt::Polomer(i), Tvar::Elipsa { polomery, .. }) => {
            polomery[i] = d.dot(osy[i]).clamp(0.005, 1.)
        }
        (Uchyt::Otoceni, Tvar::Elipsa { uhel, .. }) => *uhel = d.angle().to_degrees(),
        _ => {}
    }
}

fn cara(p: &Painter, body: Vec<Pos2>, sirka: f32) {
    p.add(egui::Shape::line(
        body.clone(),
        Stroke::new(sirka + 2., Color32::from_black_alpha(150)),
    ));
    p.add(egui::Shape::line(body, Stroke::new(sirka, Color32::WHITE)));
}

fn uchyty(platno: &Platno, tvar: Tvar, p: Option<&Painter>) -> Vec<Bod> {
    let (Tvar::Prechod { stred, uhel, .. } | Tvar::Elipsa { stred, uhel, .. }) = tvar;
    let [x, y] = osy(uhel);
    let bod = |d: Vec2| platno.bod(Vec2::from(stred) + d / platno.pomer());
    let mut body = vec![];
    let mut pridej = |typ, d| {
        let poloha = bod(d);
        body.push(Bod {
            typ,
            poloha,
            dosah: 12.,
        });
    };
    pridej(Uchyt::Stred, Vec2::ZERO);
    match tvar {
        Tvar::Prechod { sirka, .. } => {
            let kraj = x * sirka / 2.;
            pridej(Uchyt::Sirka, kraj);
            if let Some(p) = p {
                for i in [-1., 0., 1.] {
                    cara(
                        p,
                        vec![bod(kraj * i - y * 2.), bod(kraj * i + y * 2.)],
                        if i == 0. { 1.8 } else { 0.8 },
                    );
                }
            }
        }
        Tvar::Elipsa {
            polomery: [a, b], ..
        } => {
            let otoceni = x * (a + 28. / platno.meritko(Vec2::ZERO));
            pridej(Uchyt::Polomer(0), x * a);
            pridej(Uchyt::Polomer(1), y * b);
            pridej(Uchyt::Otoceni, otoceni);
            if let Some(p) = p {
                cara(
                    p,
                    (0..=96)
                        .map(|i| {
                            let (s, c) = (std::f32::consts::TAU * i as f32 / 96.).sin_cos();
                            bod(x * a * c + y * b * s)
                        })
                        .collect(),
                    1.,
                );
                cara(p, vec![bod(x * a), bod(otoceni)], 1.);
            }
        }
    }
    if let Some(p) = p {
        for b in &body {
            p.circle(
                b.poloha,
                4.5,
                if b.typ == Uchyt::Stred {
                    Color32::WHITE
                } else {
                    crate::vzhled::MODRA
                },
                Stroke::new(1.5, Color32::BLACK),
            );
        }
    }
    body
}

impl Aplikace {
    fn platno(&self, obraz: Rect) -> Option<Platno<'_>> {
        let p = self.projekt()?;
        let m = &p.snimky.get(self.pohled.snimek)?.hlavni().meta;
        let g = &p.geometrie;
        let mut rozmer = vec2(m.sirka as f32, m.vyska as f32);
        if rozmer.min_elem() == 0. {
            let [l, t, r, b] = g.orez;
            rozmer = obraz.size() / vec2(r - l, b - t);
            if g.ctvrtky % 2 == 1 {
                rozmer = rozmer.yx();
            }
        }
        let zobrazeni = if self.pohled.nastroj == Nastroj::Skvrny {
            self.plan_dronu()
                .and_then(|p| p.zobrazeni.get(self.pohled.snimek))
                .copied()
        } else {
            None
        };
        Some(Platno {
            g,
            rozmer,
            obraz,
            zobrazeni,
        })
    }

    fn body_nastroje(&self, pl: &Platno, p: Option<&Painter>) -> Vec<Bod> {
        let projekt = self.projekt().unwrap();
        match self.pohled.nastroj {
            Nastroj::Zadny => vec![],
            Nastroj::Maska(id) => projekt
                .upravy(self.pohled.snimek)
                .masky
                .iter()
                .find(|m| m.id == id)
                .map_or_else(Vec::new, |m| uchyty(pl, m.tvar, p)),
            Nastroj::Skvrny => {
                let mut body = vec![];
                for (i, s) in projekt.skvrny.iter().enumerate() {
                    let vybrana = self.nahled.skvrna == Some(i);
                    let cil = pl.bod(s.cil.into());
                    let zdroj = pl.bod(s.zdroj.into());
                    if vybrana && let Some(p) = p {
                        cara(p, vec![cil, zdroj], 1.);
                    }
                    for (je_zdroj, poloha) in [(false, cil), (true, zdroj)] {
                        if je_zdroj && !vybrana {
                            continue;
                        }
                        let podil = if je_zdroj { s.zdroj } else { s.cil };
                        let r = s.polomer * pl.meritko(podil.into());
                        body.push(Bod {
                            typ: Uchyt::Skvrna(i, je_zdroj),
                            poloha,
                            dosah: (r + 4.).max(10.),
                        });
                        if let Some(p) = p {
                            let barva = if je_zdroj {
                                crate::vzhled::MODRA_SVETLA
                            } else {
                                Color32::WHITE
                            };
                            p.circle_stroke(
                                poloha,
                                r,
                                Stroke::new(3., Color32::from_black_alpha(160)),
                            );
                            p.circle_stroke(poloha, r, Stroke::new(1.3, barva));
                            if vybrana {
                                p.circle_filled(poloha, 2., barva);
                            }
                        }
                    }
                }
                body
            }
        }
    }

    pub(crate) fn kresli_nastroj(&self, p: &Painter, obraz: Rect) {
        if self.pohled.nastroj != Nastroj::Zadny
            && let Some(pl) = self.platno(obraz)
        {
            self.body_nastroje(&pl, Some(p));
        }
    }

    pub(crate) fn obsluz_nastroj(&mut self, ui: &Ui, o: &egui::Response, obraz: Rect) -> bool {
        if self.pohled.nastroj == Nastroj::Zadny {
            return false;
        }
        let Some(pl) = self.platno(obraz) else {
            return false;
        };
        let pomer = pl.pomer();
        let body = self.body_nastroje(&pl, None);
        let id =
            o.id.with(("tah_nastroje", self.pohled.snimek, self.pohled.nastroj));
        let videt = obraz.intersect(o.rect);
        if let Some(mys) = o.hover_pos().filter(|b| videt.contains(*b)) {
            let zasah = zasah(&body, mys);
            if let Some(b) = zasah {
                ui.ctx().set_cursor_icon(match b.typ {
                    Uchyt::Stred | Uchyt::Skvrna(..) => CursorIcon::Grab,
                    _ => CursorIcon::Crosshair,
                });
            } else if self.pohled.nastroj == Nastroj::Skvrny {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if o.clicked() && !o.double_clicked() && self.pohled.nastroj == Nastroj::Skvrny {
                if let Some(Bod {
                    typ: Uchyt::Skvrna(i, _),
                    ..
                }) = zasah
                {
                    self.nahled.skvrna = Some(i);
                } else if let Some(i) = self
                    .projekt()
                    .map(|p| p.skvrny.len())
                    .filter(|i| *i < SKVRN)
                {
                    let s = nova_skvrna(&pl, mys);
                    self.uprav(|p| p.skvrny.push(s));
                    self.nahled.skvrna = Some(i);
                }
                return false;
            }
        }
        if o.drag_started() {
            let tah = ui
                .input(|i| i.pointer.press_origin())
                .filter(|b| videt.contains(*b))
                .and_then(|od| zasah(&body, od).map(|b| (b.typ, b.poloha - od)));
            ui.data_mut(|d| d.insert_temp(id, tah));
        }
        if !o.dragged() && !o.drag_stopped() {
            return false;
        }
        let Some((typ, odsazeni)) = ui
            .data(|d| d.get_temp::<Option<(Uchyt, Vec2)>>(id))
            .flatten()
        else {
            return false;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let Some(mys) = o.interact_pointer_pos() else {
            return true;
        };
        let bod = pl.zdroj(mys + odsazeni);
        match (self.pohled.nastroj, typ) {
            (Nastroj::Skvrny, Uchyt::Skvrna(i, zdroj)) => {
                self.nahled.skvrna = Some(i);
                self.uprav(|p| {
                    if let Some(s) = p.skvrny.get_mut(i) {
                        let cil = if zdroj { &mut s.zdroj } else { &mut s.cil };
                        *cil = bod.clamp(Vec2::ZERO, Vec2::ONE).into();
                    }
                });
            }
            (Nastroj::Maska(id), _) => {
                let mut u = self.projekt().unwrap().upravy(self.pohled.snimek);
                if let Some(m) = u.masky.iter_mut().find(|m| m.id == id) {
                    posun_tvar(&mut m.tvar, typ, bod, pomer);
                    self.zapis_upravy(u);
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    #[test]
    fn vzorove_nastroje_zrusi_asistent_navrh_i_zanik_masky() {
        let mut p = Projekt::novy("test", vec![]);
        let m = nova_maska(&p, &Upravy::default(), false);
        p.klice.entry(0).or_default().masky.push(m);
        let mut pohled = Pohled::default();
        for n in [Nastroj::Maska(m.id), Nastroj::Skvrny] {
            pohled.asistent = false;
            assert_eq!(n.overeny(&pohled, false, Some(&p)), n);
            assert_eq!(n.overeny(&pohled, true, Some(&p)), Nastroj::Zadny);
            pohled.asistent = true;
            assert_eq!(n.overeny(&pohled, false, Some(&p)), Nastroj::Zadny);
        }
        pohled.asistent = false;
        p.klice.clear();
        assert_eq!(
            Nastroj::Maska(m.id).overeny(&pohled, false, Some(&p)),
            Nastroj::Zadny
        );
    }

    fn blizko(a: Vec2, b: Vec2) {
        assert!((a - b).length() < 1e-5, "{a:?} != {b:?}");
    }

    #[test]
    fn prevod_pres_orez_otoceni_a_zvetseni() {
        let mut g = Geometrie {
            ctvrtky: 1,
            ..Default::default()
        };
        let rozmer = [6000., 4000.];
        blizko(na_zdroj(&g, rozmer, [0.25, 0.6]).into(), vec2(0.6, 0.75));
        g.orez = [0.1, 0.3, 0.9, 0.8];
        g.narovnani = -17.;
        for c in 0..4 {
            g.ctvrtky = c;
            let pl = Platno {
                zobrazeni: None,
                g: &g,
                rozmer: rozmer.into(),
                obraz: Rect::from_min_size(egui::pos2(-344., -70.), vec2(1120., 930.)),
            };
            for b in [Vec2::ZERO, vec2(0.41, 0.53), Vec2::ONE] {
                blizko(pl.zdroj(pl.bod(b)), b);
            }
        }
    }
    #[test]
    fn zdroj_skvrny_je_uvnitr_i_v_rohu() {
        for pomer in [vec2(1., 0.6), vec2(0.4, 1.)] {
            for cil in [Vec2::ZERO, Vec2::ONE, Vec2::X, Vec2::Y] {
                let pl = Platno {
                    zobrazeni: None,
                    g: &Geometrie::default(),
                    rozmer: pomer * 1000.,
                    obraz: Rect::from_min_size(Pos2::ZERO, pomer * 1000.),
                };
                let s = nova_skvrna(&pl, pl.bod(cil));
                let b = Vec2::from(s.zdroj);
                assert!(((b - cil) * pomer).length() > s.polomer * 2.);
                assert!((b.min(Vec2::ONE - b) * pomer).min_elem() >= s.polomer - 1e-6);
            }
        }
    }
    #[test]
    fn uchyty_a_tazeni_v_meritku_delsi_strany() {
        let pl = Platno {
            zobrazeni: None,
            g: &Geometrie::default(),
            rozmer: vec2(600., 300.),
            obraz: Rect::from_min_size(Pos2::ZERO, vec2(600., 300.)),
        };
        let mut t = Tvar::Prechod {
            stred: [0.5; 2],
            uhel: -90.,
            sirka: 0.2,
        };
        let body = uchyty(&pl, t, None);
        assert!(zasah(&body, Pos2::ZERO).is_none());
        assert_eq!(
            zasah(&body, egui::pos2(308., 90.)).unwrap().typ,
            Uchyt::Sirka
        );
        assert_eq!(
            zasah(&body, egui::pos2(300., 149.)).unwrap().typ,
            Uchyt::Stred
        );
        posun_tvar(&mut t, Uchyt::Sirka, vec2(0.5, 0.75), pl.pomer());
        assert_eq!(
            t,
            Tvar::Prechod {
                stred: [0.5; 2],
                uhel: 90.,
                sirka: 0.25
            }
        );
        let mut t = Tvar::Elipsa {
            stred: [0.5; 2],
            polomery: [0.1, 0.2],
            uhel: 0.,
        };
        posun_tvar(&mut t, Uchyt::Otoceni, vec2(0.5, 0.8), pl.pomer());
        posun_tvar(&mut t, Uchyt::Polomer(0), vec2(0.5, 0.9), pl.pomer());
        posun_tvar(&mut t, Uchyt::Polomer(1), vec2(0.2, 0.5), pl.pomer());
        posun_tvar(&mut t, Uchyt::Stred, vec2(-1., 0.3), pl.pomer());
        let Tvar::Elipsa {
            stred,
            polomery,
            uhel,
        } = t
        else {
            unreachable!()
        };
        assert_eq!(stred, [0., 0.3]);
        assert_eq!(uhel, 90.);
        blizko(polomery.into(), vec2(0.2, 0.3));
    }
}
