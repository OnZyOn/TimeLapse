//! Opakovaně použitelné ovládací prvky. Všechny kreslí text a ikony na společný svislý střed.
use crate::ikony::{self, Ikona};
use crate::vzhled::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Painter, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

/// Zápis skutečné polohy textů a ikon pro testy zarovnání. Bez zapnutí nic nedělá.
#[derive(Clone, Default)]
pub struct Zaznam(pub Vec<(&'static str, String, Rect)>);
pub fn id_zaznamu() -> Id {
    Id::unique("zaznam-zarovnani")
}
fn zapis(ctx: &egui::Context, druh: &'static str, nazev: &str, r: Rect) {
    ctx.data_mut(|d| {
        if let Some(mut z) = d.get_temp::<Zaznam>(id_zaznamu()) {
            z.0.push((druh, nazev.into(), r));
            d.insert_temp(id_zaznamu(), z);
        }
    });
}

/// Jednořádkový text ukotvený k bodu, zaokrouhlený na body obrazovky.
pub fn text(p: &Painter, bod: Pos2, kotva: Align2, s: &str, f: FontId, barva: Color32) -> Rect {
    let g = p.layout_no_wrap(s.to_owned(), f, barva);
    let r = kotva.anchor_size(bod, g.size());
    let k = p.pixels_per_point();
    let min = pos2((r.min.x * k).round() / k, (r.min.y * k).round() / k);
    let r = Rect::from_min_size(min, g.size());
    p.galley(min, g, barva);
    r
}
/// Jednořádkový text zkrácený třemi tečkami na šířku `sirka`.
pub fn text_do(
    p: &Painter,
    bod: Pos2,
    kotva: Align2,
    s: &str,
    f: FontId,
    barva: Color32,
    sirka: f32,
) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), f, barva);
    job.wrap = egui::text::TextWrapping::truncate_at_width(sirka.max(8.));
    let g = p.layout_job(job);
    let r = kotva.anchor_size(bod, g.size());
    let k = p.pixels_per_point();
    let min = pos2((r.min.x * k).round() / k, (r.min.y * k).round() / k);
    p.galley(min, g.clone(), barva);
    Rect::from_min_size(min, g.size())
}
pub fn sirka(ui: &Ui, s: &str, f: FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_owned(), f, TEXT).size().x
}
/// Řádkový popisek výšky `RADEK`.
pub fn popisek(ui: &mut Ui, s: &str, f: FontId, barva: Color32) -> Response {
    let w = sirka(ui, s, f.clone()).ceil().min(ui.available_width());
    let (r, o) = ui.allocate_exact_size(vec2(w, RADEK), Sense::hover());
    text_do(
        ui.painter(),
        r.left_center(),
        Align2::LEFT_CENTER,
        s,
        f,
        barva,
        w + 1.,
    );
    o.widget_info(|| WidgetInfo::labeled(Role::Label, true, s));
    o
}
/// Odstavec druhotného textu.
pub fn odstavec(ui: &mut Ui, s: impl Into<String>) -> Response {
    ui.add(
        egui::Label::new(
            egui::RichText::new(s.into())
                .font(male())
                .color(TEXT2)
                .line_height(Some(17.)),
        )
        .wrap(),
    )
}

fn vypln(o: &Response, zaklad: Color32, nad: Color32, stisk: Color32) -> Color32 {
    if o.is_pointer_button_down_on() {
        stisk
    } else if o.hovered() || o.has_focus() {
        nad
    } else {
        zaklad
    }
}
fn ramecek_vyberu(ui: &Ui, o: &Response, r: Rect, z: u8) {
    if o.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.),
            CornerRadius::same(z + 2),
            Stroke::new(1.5, MODRA_SVETLA),
            StrokeKind::Middle,
        );
    }
}

/// Tlačítko jen s ikonou.
pub struct IkonaTl<'a> {
    pub ikona: Ikona,
    pub popis: &'a str,
    pub aktivni: bool,
    pub povoleno: bool,
    pub velikost: f32,
    pub barva: Color32,
}
impl<'a> IkonaTl<'a> {
    pub fn nova(ikona: Ikona, popis: &'a str) -> Self {
        Self {
            ikona,
            popis,
            aktivni: false,
            povoleno: true,
            velikost: RADEK,
            barva: TEXT,
        }
    }
    pub fn aktivni(mut self, a: bool) -> Self {
        self.aktivni = a;
        self
    }
    pub fn povoleno(mut self, a: bool) -> Self {
        self.povoleno = a;
        self
    }
    pub fn velikost(mut self, v: f32) -> Self {
        self.velikost = v;
        self
    }
    pub fn barva(mut self, b: Color32) -> Self {
        self.barva = b;
        self
    }
    pub fn ukaz(self, ui: &mut Ui) -> Response {
        ui.add_enabled_ui(self.povoleno, |ui| {
            let (r, o) = ui.allocate_exact_size(Vec2::splat(self.velikost), Sense::click());
            let pod = if self.aktivni {
                vypln(&o, PRVEK, PRVEK_NAD, PRVEK_VYBRANY)
            } else {
                vypln(&o, Color32::TRANSPARENT, PRVEK, PRVEK_NAD)
            };
            ui.painter().rect_filled(r, CornerRadius::same(RADIUS), pod);
            let b = if self.aktivni {
                MODRA_SVETLA
            } else {
                self.barva
            };
            let c = ikony::stred(r);
            ikony::kresli(ui.painter(), c, self.ikona, b);
            zapis(
                ui.ctx(),
                "ikona",
                self.popis,
                Rect::from_center_size(c, Vec2::splat(20.)),
            );
            ramecek_vyberu(ui, &o, r, RADIUS);
            let (popis, povoleno, vybrano) = (self.popis, self.povoleno, self.aktivni);
            o.widget_info(|| WidgetInfo::selected(Role::Button, povoleno, vybrano, popis));
            o.on_hover_text(self.popis)
                .on_disabled_hover_text(self.popis)
        })
        .inner
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Hlavni,
    Bezne,
    Tiche,
    Nebezpecne,
}
pub struct Tl<'a> {
    pub text: &'a str,
    pub ikona: Option<Ikona>,
    pub druh: Druh,
    pub sirka: Option<f32>,
    pub vyska: f32,
    pub povoleno: bool,
}
impl<'a> Tl<'a> {
    pub fn nove(text: &'a str) -> Self {
        Self {
            text,
            ikona: None,
            druh: Druh::Bezne,
            sirka: None,
            vyska: RADEK,
            povoleno: true,
        }
    }
    pub fn hlavni(text: &'a str) -> Self {
        Self {
            druh: Druh::Hlavni,
            ..Self::nove(text)
        }
    }
    pub fn druh(mut self, d: Druh) -> Self {
        self.druh = d;
        self
    }
    pub fn ikona(mut self, i: Ikona) -> Self {
        self.ikona = Some(i);
        self
    }
    pub fn sirka(mut self, s: f32) -> Self {
        self.sirka = Some(s);
        self
    }
    pub fn vyska(mut self, v: f32) -> Self {
        self.vyska = v;
        self
    }
    pub fn povoleno(mut self, p: bool) -> Self {
        self.povoleno = p;
        self
    }
    pub fn ukaz(self, ui: &mut Ui) -> Response {
        let font = if self.druh == Druh::Hlavni {
            tucne(13.)
        } else {
            zaklad()
        };
        let wt = sirka(ui, self.text, font.clone());
        let wi = if self.ikona.is_some() { 26. } else { 0. };
        let w = self.sirka.unwrap_or((wt + wi + 24.).ceil());
        ui.add_enabled_ui(self.povoleno, |ui| {
            let (r, o) = ui.allocate_exact_size(vec2(w, self.vyska), Sense::click());
            let (z, n, s, b) = match self.druh {
                Druh::Hlavni => (
                    MODRA,
                    MODRA_NAD,
                    Color32::from_rgb(40, 112, 212),
                    Color32::WHITE,
                ),
                Druh::Bezne => (PRVEK, PRVEK_NAD, PRVEK_VYBRANY, TEXT),
                Druh::Tiche => (Color32::TRANSPARENT, PRVEK, PRVEK_NAD, TEXT),
                Druh::Nebezpecne => (PRVEK, PRVEK_NAD, PRVEK_VYBRANY, CHYBA),
            };
            // Vypnuté hlavní tlačítko nesmí soupeřit o pozornost.
            let z = if !self.povoleno && self.druh == Druh::Hlavni {
                PRVEK_VYBRANY
            } else {
                z
            };
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(RADIUS), vypln(&o, z, n, s));
            let vejde = (w - wi - 12.).max(8.);
            let obsah = wt.min(vejde) + wi;
            let x = r.center().x - obsah / 2.;
            if let Some(i) = self.ikona {
                let c = ikony::stred(Rect::from_center_size(
                    pos2(x + 10., r.center().y),
                    Vec2::splat(20.),
                ));
                ikony::kresli(p, c, i, b);
                zapis(
                    ui.ctx(),
                    "ikona",
                    self.text,
                    Rect::from_center_size(c, Vec2::splat(20.)),
                );
            }
            let t = text_do(
                p,
                pos2(x + wi, r.center().y),
                Align2::LEFT_CENTER,
                self.text,
                font,
                b,
                vejde + 1.,
            );
            zapis(ui.ctx(), "text", self.text, t);
            ramecek_vyberu(ui, &o, r, RADIUS);
            o.widget_info(|| WidgetInfo::labeled(Role::Button, self.povoleno, self.text));
            o
        })
        .inner
    }
}

/// Přepínač s několika stejně širokými volbami. Vrací true při změně.
pub fn prepinac<T: PartialEq + Copy>(
    ui: &mut Ui,
    nazev: &str,
    hodnota: &mut T,
    volby: &[(T, &str)],
    w: f32,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(w, RADEK), Sense::hover());
    let id = ui.make_persistent_id(("prepinac", nazev));
    ui.painter()
        .rect_filled(r, CornerRadius::same(RADIUS), POLE);
    let krok = (w - 4.) / volby.len() as f32;
    let mut zmena = false;
    for (k, (v, s)) in volby.iter().enumerate() {
        let c = Rect::from_min_size(
            pos2(r.left() + 2. + k as f32 * krok, r.top() + 2.),
            vec2(krok, RADEK - 4.),
        );
        let o = ui.interact(c, id.with(k), Sense::click());
        let vybrano = v == hodnota;
        let pod = if vybrano {
            PRVEK_VYBRANY
        } else {
            vypln(&o, Color32::TRANSPARENT, PRVEK, PRVEK_NAD)
        };
        let p = ui.painter();
        p.rect_filled(c, CornerRadius::same(5), pod);
        let barva = if !ui.is_enabled() {
            TEXT3
        } else if vybrano || o.hovered() {
            TEXT
        } else {
            TEXT2
        };
        text_do(
            p,
            c.center(),
            Align2::CENTER_CENTER,
            s,
            zaklad(),
            barva,
            krok - 4.,
        );
        ramecek_vyberu(ui, &o, c, 5);
        let povoleno = ui.is_enabled();
        o.widget_info(|| {
            WidgetInfo::selected(Role::Button, povoleno, vybrano, format!("{nazev}: {s}"))
        });
        if o.clicked() && !vybrano {
            *hodnota = *v;
            zmena = true;
        }
    }
    zmena
}

/// Vypínač přes celou šířku: popisek vlevo, stav vpravo.
pub fn vypinac(ui: &mut Ui, nazev: &str, zapnuto: &mut bool) -> Response {
    let (r, mut o) = ui.allocate_exact_size(vec2(ui.available_width(), RADEK), Sense::click());
    let p = ui.painter();
    let t = text_do(
        p,
        r.left_center(),
        Align2::LEFT_CENTER,
        nazev,
        zaklad(),
        TEXT,
        r.width() - 48.,
    );
    zapis(ui.ctx(), "popisek", nazev, t);
    let k = Rect::from_center_size(pos2(r.right() - 17., r.center().y), vec2(34., 20.));
    if o.clicked() {
        *zapnuto = !*zapnuto;
        o.mark_changed();
    }
    let a = ui.ctx().animate_bool_with_time(o.id, *zapnuto, 0.12);
    let vyp = if o.hovered() {
        PRVEK_VYBRANY
    } else {
        PRVEK_NAD
    };
    p.rect_filled(k, 10., vyp.lerp_to_gamma(MODRA, a));
    p.circle_filled(
        pos2(k.left() + 10. + 14. * a, k.center().y),
        7.5,
        Color32::from_rgb(245, 245, 242),
    );
    ramecek_vyberu(ui, &o, k, 10);
    let (z, e) = (*zapnuto, ui.is_enabled());
    o.widget_info(|| WidgetInfo::selected(Role::Switch, e, z, nazev));
    o.on_hover_cursor(CursorIcon::PointingHand)
}

/// Zaškrtávací pole s textem, který se může zalomit.
pub fn zaskrtnuti(ui: &mut Ui, zapnuto: &mut bool, popis: &str) -> Response {
    let sir = ui.available_width() - 28.;
    let mut job = egui::text::LayoutJob::simple(popis.to_owned(), zaklad(), TEXT, sir);
    job.sections[0].format.line_height = Some(18.);
    let g = ui.painter().layout_job(job);
    let h = (g.size().y + 6.).max(RADEK);
    let (r, mut o) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if o.clicked() {
        *zapnuto = !*zapnuto;
        o.mark_changed();
    }
    let p = ui.painter();
    let radku = (g.size().y / 18.).round().max(1.);
    let y0 = r.center().y - 9. * (radku - 1.);
    let k = Rect::from_center_size(pos2(r.left() + 9., y0), Vec2::splat(18.));
    let pod = if *zapnuto { MODRA } else { POLE };
    p.rect_filled(k, 5., pod);
    if *zapnuto {
        ikony::kresli(p, k.center(), Ikona::Hotovo, Color32::WHITE);
    } else {
        p.rect_stroke(k, 5., Stroke::new(1., PRVEK_VYBRANY), StrokeKind::Inside);
    }
    p.galley(
        pos2(r.left() + 28., r.center().y - g.size().y / 2.),
        g,
        TEXT,
    );
    ramecek_vyberu(ui, &o, k, 5);
    let (z, e) = (*zapnuto, ui.is_enabled());
    o.widget_info(|| WidgetInfo::selected(Role::CheckBox, e, z, popis));
    o
}

#[derive(Clone, Copy)]
pub struct Rozsah {
    pub od: f32,
    pub do_: f32,
    pub vychozi: f32,
    pub krok: f32,
    pub desetin: usize,
    pub znamenko: bool,
    pub jednotka: &'static str,
    pub logaritmicky: bool,
    /// Vyplnění drážky začíná u výchozí hodnoty, ne vlevo.
    pub od_vychozi: bool,
}
impl Rozsah {
    /// −100 až 100 se středem v nule.
    pub const STO: Self = Self {
        od: -100.,
        do_: 100.,
        vychozi: 0.,
        krok: 1.,
        desetin: 0,
        znamenko: true,
        jednotka: "",
        logaritmicky: false,
        od_vychozi: false,
    };
    pub const KLADNY: Self = Self {
        od: 0.,
        znamenko: false,
        ..Self::STO
    };
    pub fn zapis(&self, v: f32) -> String {
        let s = if self.znamenko {
            se_znamenkem(v as f64, self.desetin)
        } else {
            cislo(v as f64, self.desetin)
        };
        format!("{s}{}", self.jednotka)
    }
    fn podil(&self, v: f32) -> f32 {
        let t = if self.logaritmicky {
            (v / self.od).ln() / (self.do_ / self.od).ln()
        } else {
            (v - self.od) / (self.do_ - self.od)
        };
        t.clamp(0., 1.)
    }
    fn hodnota(&self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        let v = if self.logaritmicky {
            self.od * (self.do_ / self.od).powf(t)
        } else {
            self.od + t * (self.do_ - self.od)
        };
        self.zaokrouhli(v)
    }
    fn zaokrouhli(&self, v: f32) -> f32 {
        ((v / self.krok).round() * self.krok).clamp(self.od, self.do_)
    }
}

/// Šířky sloupců řádku s posuvníkem. Díky nim lícují popisky i hodnoty ve všech panelech.
pub const SLOUPEC_POPISKU: f32 = 96.;
pub const SLOUPEC_HODNOTY: f32 = 60.;

/// Řádek popisek, posuvník, hodnota. Dvojklik na popisek nebo posuvník vrátí výchozí hodnotu,
/// klepnutí na hodnotu ji dovolí napsat. Vrací true při změně.
pub fn posuvnik(ui: &mut Ui, nazev: &str, v: &mut f32, m: Rozsah) -> bool {
    posuvnik_id(ui, nazev, nazev, v, m, None)
}
pub fn posuvnik_id(
    ui: &mut Ui,
    klic: &str,
    nazev: &str,
    v: &mut f32,
    m: Rozsah,
    vzorek: Option<Color32>,
) -> bool {
    let puvodni = *v;
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, RADEK), Sense::hover());
    let id = ui.make_persistent_id(("posuvnik", klic));
    let povoleno = ui.is_enabled();
    let popis = Rect::from_min_size(r.min, vec2(SLOUPEC_POPISKU, RADEK));
    let drazka = Rect::from_min_max(
        pos2(popis.right() + 6., r.top()),
        pos2(r.right() - SLOUPEC_HODNOTY - 8., r.bottom()),
    );
    let pole = Rect::from_min_max(
        pos2(r.right() - SLOUPEC_HODNOTY, r.top() + 2.),
        pos2(r.right() + 6., r.bottom() - 2.),
    );

    // Tažení.
    let o = ui.interact(drazka.expand2(vec2(6., 0.)), id, Sense::click_and_drag());
    let x_hodnoty = |v: f32| drazka.left() + m.podil(v) * drazka.width();
    let uchop = id.with("uchop");
    let posun_uchopu = |x: f32, v: f32| {
        let d = x_hodnoty(v) - x;
        if d.abs() <= 9. { d } else { 0. }
    };
    let mut dvojklik = o.double_clicked();
    if o.is_pointer_button_down_on()
        && let Some(bod) = o.interact_pointer_pos()
    {
        let posun = ui.data(|d| d.get_temp::<f32>(uchop)).unwrap_or_else(|| {
            let d = posun_uchopu(bod.x, *v);
            ui.data_mut(|q| q.insert_temp(uchop, d));
            d
        });
        let pohyb = ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed());
        if pohyb {
            *v = m.hodnota((bod.x + posun - drazka.left()) / drazka.width());
        }
    } else {
        // Když stisk i puštění přijdou v jednom snímku, egui tažení nezahájí.
        let kratky_tah = ui.input(|i| {
            let mut stisk = None;
            let mut dvojice = None;
            for udalost in &i.events {
                if let egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } = *udalost
                {
                    if pressed {
                        stisk = Some(pos);
                    } else if let Some(od) = stisk.take() {
                        dvojice = Some((od, pos));
                    }
                }
            }
            dvojice
        });
        if povoleno && let Some((od, do_)) = kratky_tah {
            let ctx = ui.ctx();
            let vrstva = ui.layer_id();
            let prevod = ctx.layer_transform_from_global(vrstva).unwrap_or_default();
            let odkud = prevod * od;
            let kam = prevod * do_;
            let mez_kliknuti = ctx.options(|q| q.input_options.max_click_dist);
            let tuknuti = o.clicked() && od.distance(do_) <= mez_kliknuti;
            // Ťuknutí přiřadilo egui i s tolerancí kolem okraje. U tahu určuje
            // vlastníka místo stisku, puštění může být i mimo drážku.
            let patri = tuknuti
                || o.interact_rect.contains(odkud)
                    && ctx.layer_id_at(od) == Some(vrstva)
                    && ui.memory(|q| q.allows_interaction(vrstva));
            dvojklik &= tuknuti;
            if patri {
                if tuknuti {
                    // Krátké ťuknutí na jezdec hodnotu nemění.
                    if (x_hodnoty(*v) - kam.x).abs() > 9. {
                        *v = m.hodnota((kam.x - drazka.left()) / drazka.width());
                    }
                } else if odkud != kam {
                    let posun = posun_uchopu(odkud.x, *v);
                    *v = m.hodnota((kam.x + posun - drazka.left()) / drazka.width());
                }
            }
        }
        ui.data_mut(|d| d.remove::<f32>(uchop));
    }
    if o.has_focus() {
        ui.memory_mut(|q| {
            q.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let k = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32
        });
        if k != 0. {
            *v = m.zaokrouhli(*v + k * m.krok);
        }
    }
    let op = ui.interact(popis, id.with("popis"), Sense::click());
    if dvojklik || op.double_clicked() {
        *v = m.vychozi;
    }

    // Hodnota.
    let id_pole = id.with("pole");
    let psani = ui.data(|d| d.get_temp::<String>(id_pole));
    if let Some(mut s) = psani {
        let novy = !ui.memory(|q| q.has_focus(id_pole))
            && !ui.data(|d| d.get_temp(id_pole.with("start")).unwrap_or(false));
        let mut te = ui.new_child(egui::UiBuilder::new().max_rect(pole));
        let mut vystup = egui::TextEdit::singleline(&mut s)
            .id(id_pole)
            .font(zaklad())
            .align(Align2::RIGHT_CENTER)
            .margin(egui::Margin::symmetric(5, 0))
            .min_size(pole.size())
            .desired_width(pole.width() - 10.)
            .frame(
                egui::Frame::new()
                    .fill(POLE)
                    .corner_radius(5)
                    .stroke(Stroke::new(1., MODRA))
                    .inner_margin(egui::Margin::symmetric(5, 4)),
            )
            .show(&mut te);
        vystup.response.response.widget_info(|| {
            WidgetInfo::labeled(
                Role::TextInput,
                true,
                jadro::tf!("{nazev}, hodnota", "{nazev}, value"),
            )
        });
        if novy {
            vystup.response.response.request_focus();
            let konec = s.chars().count();
            vystup
                .state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(konec),
                )));
            vystup.state.store(ui.ctx(), id_pole);
            ui.data_mut(|d| d.insert_temp(id_pole.with("start"), true));
        }
        if vystup.response.response.lost_focus() {
            if !ui.input(|i| i.key_pressed(Key::Escape))
                && let Some(n) = precti_cislo(&s)
            {
                *v = (n as f32).clamp(m.od, m.do_);
            }
            ui.data_mut(|d| {
                d.remove::<String>(id_pole);
                d.remove::<bool>(id_pole.with("start"));
            });
        } else {
            ui.data_mut(|d| d.insert_temp(id_pole, s));
        }
    } else {
        let oh = ui.interact(pole, id.with("hodnota"), Sense::click());
        if oh.hovered() && povoleno {
            ui.painter().rect_filled(pole, 5., PRVEK);
        }
        let zmeneno = (*v - m.vychozi).abs() > m.krok * 0.5;
        let barva = if !povoleno || !zmeneno { TEXT2 } else { TEXT };
        let t = text(
            ui.painter(),
            pos2(pole.right() - 6., r.center().y),
            Align2::RIGHT_CENTER,
            &m.zapis(*v),
            zaklad(),
            barva,
        );
        zapis(ui.ctx(), "hodnota", nazev, t);
        oh.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                povoleno,
                jadro::tf!("{nazev}: napsat hodnotu", "{nazev}: enter a value"),
            )
        });
        if oh.clicked() {
            let s = cislo(*v as f64, m.desetin);
            ui.data_mut(|d| d.insert_temp(id_pole, s));
            ui.ctx().request_repaint();
        }
        oh.on_hover_cursor(CursorIcon::Text);
    }

    // Kresba.
    let p = ui.painter();
    let mut x = popis.left();
    if let Some(b) = vzorek {
        p.circle_filled(pos2(x + 5., r.center().y), 5., b);
        x += 18.;
    }
    let t = text_do(
        p,
        pos2(x, r.center().y),
        Align2::LEFT_CENTER,
        nazev,
        zaklad(),
        if povoleno { TEXT } else { TEXT3 },
        popis.right() - x,
    );
    zapis(ui.ctx(), "popisek", nazev, t);
    let y = ikony::stred(r).y;
    let cara = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 1.5), pos2(b, y + 1.5));
    p.rect_filled(cara(drazka.left(), drazka.right()), 1.5, PRVEK_NAD);
    let (x0, x1) = (
        if m.od < 0. || m.od_vychozi {
            x_hodnoty(m.vychozi)
        } else {
            drazka.left()
        },
        x_hodnoty(*v),
    );
    if povoleno {
        p.rect_filled(cara(x0.min(x1), x0.max(x1)), 1.5, MODRA);
    }
    if m.od < m.vychozi && m.vychozi < m.do_ {
        let xv = (x_hodnoty(m.vychozi) * 2.).round() / 2.;
        p.vline(xv, y - 4.0..=y + 4.0, Stroke::new(1., PRVEK_VYBRANY));
    }
    let nad = o.hovered() || o.dragged();
    let barva = if povoleno {
        Color32::from_rgb(236, 236, 231)
    } else {
        TEXT3
    };
    p.circle_filled(pos2(x1, y), 6., PANEL);
    p.circle_filled(pos2(x1, y), if nad { 6.5 } else { 5.5 }, barva);
    if o.has_focus() {
        p.circle_stroke(pos2(x1, y), 8.5, Stroke::new(1.5, MODRA_SVETLA));
    }
    let hodnota = *v as f64;
    o.widget_info(|| WidgetInfo::slider(povoleno, hodnota, nazev));
    o.on_hover_cursor(CursorIcon::ResizeHorizontal);
    *v != puvodni
}

/// Rozbalovací část panelu. Vrací true po klepnutí na vynulování.
pub fn sekce(
    ui: &mut Ui,
    nazev: &str,
    otevrena: bool,
    upraveno: bool,
    obsah: impl FnOnce(&mut Ui),
) -> bool {
    let id = ui.make_persistent_id(("sekce", nazev));
    let mut ot = ui.data_mut(|d| *d.get_temp_mut_or(id, otevrena));
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    ui.painter().hline(
        r.left() - OKRAJ..=r.right() + OKRAJ,
        r.top(),
        Stroke::new(1., LINKA),
    );
    let mut vynulovat = false;
    if upraveno {
        let k = Rect::from_center_size(pos2(r.right() - 8., r.center().y), Vec2::splat(RADEK));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(k));
        vynulovat = IkonaTl::nova(
            Ikona::Vynulovat,
            &jadro::tf!("Vynulovat: {nazev}", "Reset: {nazev}"),
        )
        .barva(TEXT2)
        .ukaz(&mut c)
        .clicked();
    }
    if o.clicked() {
        ot = !ot;
        ui.data_mut(|d| d.insert_temp(id, ot));
    }
    let p = ui.painter();
    let c = ikony::stred(Rect::from_center_size(
        pos2(r.left() + 5., r.center().y),
        Vec2::splat(20.),
    ));
    ikony::kresli(
        p,
        c,
        if ot { Ikona::Dolu } else { Ikona::Vpravo },
        if o.hovered() { TEXT } else { TEXT2 },
    );
    let t = text(
        p,
        pos2(r.left() + 18., r.center().y),
        Align2::LEFT_CENTER,
        nazev,
        tucne(13.),
        TEXT,
    );
    if upraveno {
        p.circle_filled(pos2(t.right() + 9., r.center().y + 0.5), 2.5, MODRA_SVETLA);
    }
    ramecek_vyberu(ui, &o, r, 4);
    o.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, ot, nazev));
    if ot {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            obsah(ui);
        });
        ui.add_space(12.);
    }
    vynulovat
}
/// Nadpis bez rozbalování.
pub fn nadpis(ui: &mut Ui, s: &str) {
    popisek(ui, s, tucne(13.), TEXT);
}
pub fn delitko(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.), Sense::hover());
    ui.painter().hline(
        r.left() - OKRAJ..=r.right() + OKRAJ,
        r.top() + 8.5,
        Stroke::new(1., LINKA),
    );
}

/// Rozbalovací nabídka. Vrací index nové volby. `None` v dostupnosti znamená povoleno,
/// text vysvětluje, proč volba nejde použít.
pub fn vyber(
    ui: &mut Ui,
    nazev: &str,
    aktualni: &str,
    volby: &[(String, Option<String>)],
    w: f32,
) -> Option<usize> {
    let (r, o) = ui.allocate_exact_size(vec2(w, RADEK), Sense::click());
    let p = ui.painter();
    p.rect_filled(
        r,
        CornerRadius::same(RADIUS),
        vypln(&o, PRVEK, PRVEK_NAD, PRVEK_VYBRANY),
    );
    let t = text_do(
        p,
        pos2(r.left() + 10., r.center().y),
        Align2::LEFT_CENTER,
        aktualni,
        zaklad(),
        if ui.is_enabled() { TEXT } else { TEXT3 },
        w - 36.,
    );
    zapis(ui.ctx(), "text", aktualni, t);
    let c = ikony::stred(Rect::from_center_size(
        pos2(r.right() - 14., r.center().y),
        Vec2::splat(20.),
    ));
    ikony::kresli(p, c, Ikona::Dolu, TEXT2);
    ramecek_vyberu(ui, &o, r, RADIUS);
    let e = ui.is_enabled();
    o.widget_info(|| WidgetInfo::labeled(Role::ComboBox, e, format!("{nazev}: {aktualni}")));
    let mut vysledek = None;
    egui::Popup::menu(&o).width(w.max(120.)).gap(4.).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        egui::ScrollArea::vertical()
            .max_height(320.)
            .show(ui, |ui| {
                for (k, (s, proc_ne)) in volby.iter().enumerate() {
                    ui.add_enabled_ui(proc_ne.is_none(), |ui| {
                        let f = zaklad();
                        let sir = (sirka(ui, s, f.clone()) + 40.).max(ui.available_width());
                        let (r, o) = ui.allocate_exact_size(vec2(sir, RADEK), Sense::click());
                        let p = ui.painter();
                        if o.hovered() || o.has_focus() {
                            p.rect_filled(r, 5., PRVEK_NAD);
                        }
                        if s == aktualni {
                            let c = ikony::stred(Rect::from_center_size(
                                pos2(r.left() + 13., r.center().y),
                                Vec2::splat(20.),
                            ));
                            ikony::kresli(p, c, Ikona::Hotovo, MODRA_SVETLA);
                        }
                        text(
                            p,
                            pos2(r.left() + 28., r.center().y),
                            Align2::LEFT_CENTER,
                            s,
                            f,
                            TEXT,
                        );
                        o.widget_info(|| WidgetInfo::labeled(Role::MenuItem, proc_ne.is_none(), s));
                        let o = match proc_ne {
                            Some(d) => o.on_disabled_hover_text(d),
                            None => o,
                        };
                        if o.clicked() {
                            vysledek = Some(k);
                            ui.close();
                        }
                    });
                }
            });
    });
    vysledek
}
/// Řádek popisek a rozbalovací nabídka ve sloupcích posuvníků.
pub fn radek_vyber(
    ui: &mut Ui,
    nazev: &str,
    aktualni: &str,
    volby: &[(String, Option<String>)],
) -> Option<usize> {
    radek(ui, nazev, |ui, w| vyber(ui, nazev, aktualni, volby, w))
}
/// Řádek s popiskem ve stejném sloupci jako u posuvníků. Obsah dostane zbylou šířku.
pub fn radek<R>(ui: &mut Ui, nazev: &str, obsah: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, RADEK + 4.), Sense::hover());
    let t = text_do(
        ui.painter(),
        r.left_center(),
        Align2::LEFT_CENTER,
        nazev,
        zaklad(),
        if ui.is_enabled() { TEXT } else { TEXT3 },
        SLOUPEC_POPISKU,
    );
    zapis(ui.ctx(), "popisek", nazev, t);
    let c = Rect::from_min_max(pos2(r.left() + SLOUPEC_POPISKU, r.top() + 2.), r.max);
    let mut u = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(nazev)
            .max_rect(c)
            .layout(egui::Layout::left_to_right(Align::Min)),
    );
    let s = c.width();
    obsah(&mut u, s)
}
/// Řádek údajů: popisek vlevo, hodnota vpravo.
pub fn udaj(ui: &mut Ui, nazev: &str, hodnota: &str) -> Response {
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
    let p = ui.painter();
    let t = text(
        p,
        r.left_center(),
        Align2::LEFT_CENTER,
        nazev,
        zaklad(),
        TEXT2,
    );
    zapis(ui.ctx(), "popisek", nazev, t);
    let h = text_do(
        p,
        r.right_center(),
        Align2::RIGHT_CENTER,
        hodnota,
        zaklad(),
        TEXT,
        r.width() - t.width() - 12.,
    );
    zapis(ui.ctx(), "udaj", nazev, h);
    o.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{nazev}: {hodnota}")));
    o
}

pub fn odznak(ui: &mut Ui, s: &str, barva: Color32) -> Response {
    let w = sirka(ui, s, male()) + 16.;
    let (r, o) = ui.allocate_exact_size(vec2(w.ceil(), 20.), Sense::hover());
    ui.painter().rect_filled(r, 10., barva.gamma_multiply(0.18));
    text(
        ui.painter(),
        r.center(),
        Align2::CENTER_CENTER,
        s,
        male(),
        barva,
    );
    o.widget_info(|| WidgetInfo::labeled(Role::Label, true, s));
    o
}
pub fn pruh(ui: &mut Ui, podil: f32) {
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
    ui.painter().rect_filled(r, 3., PRVEK_NAD);
    let w = (r.width() * podil.clamp(0., 1.)).max(6.);
    ui.painter()
        .rect_filled(Rect::from_min_size(r.min, vec2(w, 6.)), 3., MODRA);
    o.widget_info(|| {
        WidgetInfo::labeled(
            Role::ProgressIndicator,
            true,
            jadro::tf!("Hotovo {}\u{a0}%", "{}% complete", (podil * 100.).round()),
        )
    });
}

/// Zpráva v rámečku s ikonou zarovnanou na první řádek.
pub fn zprava(ui: &mut Ui, ikona: Ikona, barva: Color32, s: &str) {
    egui::Frame::new()
        .fill(barva.gamma_multiply(0.11))
        .corner_radius(RADIUS)
        .inner_margin(egui::Margin::symmetric(10, 9))
        .show(ui, |ui| {
            let w = ui.available_width();
            let mut job = egui::text::LayoutJob::simple(s.to_owned(), zaklad(), TEXT, w - 28.);
            job.sections[0].format.line_height = Some(18.);
            let g = ui.painter().layout_job(job);
            let (r, o) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
            ikony::kresli(
                ui.painter(),
                pos2(r.left() + 10., r.top() + 9.),
                ikona,
                barva,
            );
            ui.painter().galley(pos2(r.left() + 28., r.top()), g, TEXT);
            o.widget_info(|| WidgetInfo::labeled(Role::Label, true, s));
        });
}

/// Textové pole v jednotném rámečku.
pub fn pole(ui: &mut Ui, nazev: &str, s: &mut String, napoveda: &str, radku: usize) -> Response {
    let id = ui.make_persistent_id(("pole", nazev));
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

/// Kolečko čekání.
pub fn cekani(ui: &mut Ui) {
    ui.add(egui::Spinner::new().size(16.).color(TEXT2));
}
