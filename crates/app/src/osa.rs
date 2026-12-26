//! Časová osa: přehrávání, křivky jasu, klíče, filmový pás a tabulka. Vše má společnou vodorovnou osu.
use crate::aplikace::{Aplikace, Pohled};
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use jadro::{Projekt, Upravy};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;
use stroj::{Krivky, Maly, StavSnimku};

const RADEK_PREHRAVANI: f32 = 44.;
const ZLAB: f32 = 92.;
const RADEK_KLICU: f32 = 28.;
/// Nejvíc zmenšenin nahraných na čip za jeden snímek obrazovky, aby posun zůstal plynulý.
const NAHRAT_NAJEDNOU: usize = 6;
const PAMET_PASU: usize = 300;

#[derive(Clone, Copy)]
struct TahBoduJasu {
    snimek: usize,
    zaklad: f32,
    stred: f32,
    rozsah: f32,
}

struct Zmensenina {
    textura: egui::TextureHandle,
    maly: Arc<Maly>,
    klic: (u64, u64),
    pouzito: u64,
}
#[derive(Default)]
pub struct Osa {
    pas: HashMap<usize, Zmensenina>,
    tik: u64,
    posledni: Option<usize>,
    /// Tažený klíč: původní a současné místo, klíče před tahem.
    tah: Option<(usize, usize, BTreeMap<usize, Upravy>)>,
    k_radku: Option<usize>,
    kotva: Option<usize>,
    vyber: BTreeSet<usize>,
    /// Vodorovná osa na obrazovce, pro testy.
    pub plocha: Option<Rect>,
    pub radek_klicu: Option<Rect>,
    stisk: egui::Modifiers,
    zobrazeny_graf: bool,
}
impl Osa {
    pub(crate) fn over_klice(&mut self, p: &Projekt) {
        self.vyber.retain(|i| p.klice.contains_key(i));
        self.kotva = self.kotva.filter(|i| p.klice.contains_key(i));
    }
    pub fn vyber(&self) -> &BTreeSet<usize> {
        &self.vyber
    }
    pub fn zrus_vyber(&mut self) {
        self.vyber.clear();
        self.kotva = None;
    }
    pub(crate) fn vyber_vse(&mut self, n: usize, aktualni: usize) {
        self.vyber = (0..n).collect();
        self.kotva = Some(aktualni);
    }
    /// Klávesy držené při stisku tlačítka. Při rychlém kliku se uvolní dřív než myš,
    /// proto se nesmí číst až při dalším snímku nebo při puštění.
    fn klavesy_stisku(&mut self, ui: &Ui) -> egui::Modifiers {
        if let Some(m) = ui.input(|v| {
            v.events.iter().rev().find_map(|e| match e {
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            })
        }) {
            self.stisk = m;
        }
        self.stisk
    }
    fn klepni(&mut self, i: usize, aktualni: usize, m: egui::Modifiers) -> usize {
        if m.shift {
            let k = *self.kotva.get_or_insert(aktualni);
            self.vyber = (i.min(k)..=i.max(k)).collect();
        } else {
            self.kotva = Some(i);
            if !m.command {
                self.vyber.clear();
            } else if !self.vyber.insert(i) {
                self.vyber.remove(&i);
                return self.vyber.last().copied().unwrap_or(i);
            }
        }
        i
    }
    pub fn zapomen(&mut self, _rs: Option<&eframe::egui_wgpu::RenderState>) {
        *self = Self::default();
    }
    pub fn over(&self, p: &mut Pohled, n: usize) {
        let n = n.max(1) as f64;
        p.osa_n = p.osa_n.clamp(1f64.min(n), n);
        p.osa_od = p.osa_od.clamp(0., n - p.osa_n);
    }
    /// Posune osu, aby byl současný snímek vidět.
    pub fn ukaz(&mut self, p: &mut Pohled, n: usize) {
        self.k_radku = Some(p.snimek);
        let i = p.snimek as f64;
        if i < p.osa_od || i + 1. > p.osa_od + p.osa_n {
            p.osa_od = i + 0.5 - p.osa_n / 2.;
        }
        self.over(p, n);
    }
    pub fn v_pameti(&self) -> usize {
        self.pas.len()
    }
}

/// Převod mezi snímkem a bodem na obrazovce.
#[derive(Clone, Copy)]
struct Meritko {
    r: Rect,
    od: f64,
    n: f64,
}
impl Meritko {
    fn ppf(&self) -> f32 {
        self.r.width() / self.n as f32
    }
    fn x(&self, i: f64) -> f32 {
        self.r.left() + ((i - self.od) / self.n) as f32 * self.r.width()
    }
    fn stred(&self, i: usize) -> f32 {
        self.x(i as f64 + 0.5)
    }
    fn snimek(&self, x: f32, n: usize) -> usize {
        let i = self.od + ((x - self.r.left()) / self.r.width()) as f64 * self.n;
        (i.max(0.) as usize).min(n.saturating_sub(1))
    }
    fn rozsah(&self, n: usize) -> std::ops::Range<usize> {
        let a = self.od.floor().max(0.) as usize;
        a..((self.od + self.n).ceil() as usize + 1).min(n)
    }
}

/// Rozestup čar v EV, aby jich bylo dva až pět.
fn krok_ev(rozsah: f32) -> f32 {
    [0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10.]
        .into_iter()
        .find(|k| rozsah / k <= 4.)
        .unwrap_or(20.)
}

/// Lomená čára. Když na jeden bod připadá víc snímků, kreslí se jejich nejmenší a největší hodnota.
fn krivka(v: &[f32], m: &Meritko, n: usize, y: impl Fn(f32) -> f32) -> Vec<Vec<Pos2>> {
    let mut casti = vec![vec![]];
    let mut sloupec: Option<(f32, f32, f32)> = None;
    let vypis = |s: Option<(f32, f32, f32)>, c: &mut Vec<Vec<Pos2>>| {
        if let (Some((x, a, b)), Some(c)) = (s, c.last_mut()) {
            c.push(pos2(x, y(a)));
            if a != b {
                c.push(pos2(x, y(b)));
            }
        }
    };
    let hustota = (1.5 / m.ppf()).max(1.) as usize;
    for i in m.rozsah(n.min(v.len())) {
        let h = v[i];
        if !h.is_finite() {
            vypis(sloupec.take(), &mut casti);
            if casti.last().is_some_and(|c| !c.is_empty()) {
                casti.push(vec![]);
            }
            continue;
        }
        let x = m.stred(i / hustota * hustota + hustota / 2);
        sloupec = match sloupec {
            Some((q, a, b)) if q == x => Some((q, a.min(h), b.max(h))),
            s => {
                vypis(s, &mut casti);
                Some((x, h, h))
            }
        };
    }
    vypis(sloupec, &mut casti);
    casti.retain(|c| !c.is_empty());
    casti
}

fn lze_vynechat(p: &Projekt, rozsah: &Range<usize>) -> bool {
    p.snimky
        .iter()
        .enumerate()
        .any(|(i, s)| !s.vynechan && !rozsah.contains(&i))
}

pub fn lze_nastavit_vynechani(p: &Projekt, rozsah: &Range<usize>, vynechat: bool) -> bool {
    p.snimky.get(rozsah.clone()).is_some_and(|snimky| {
        snimky.iter().any(|s| s.vynechan != vynechat) && (!vynechat || lze_vynechat(p, rozsah))
    })
}

enum AkceSnimku {
    Vytvoreny(crate::nabidka::AkceVytvoreneho, usize, Vec<usize>),
    Rozsah(Range<usize>, bool),
    Vyber(bool),
    Vzor(usize),
    VzoryVyberu,
    VybratVzory,
    Zrusit,
    ZrusitVzor(usize),
}

fn lze_zmenit_vyber(p: &Projekt, vyber: &BTreeSet<usize>, vynechat: bool) -> bool {
    vyber
        .iter()
        .any(|&i| p.snimky.get(i).is_some_and(|s| s.vynechan != vynechat))
        && (!vynechat
            || p.snimky
                .iter()
                .enumerate()
                .any(|(i, s)| !s.vynechan && !vyber.contains(&i)))
}

fn nabidka_snimku(
    ui: &mut Ui,
    p: &Projekt,
    i: usize,
    vyber: &BTreeSet<usize>,
) -> Option<AkceSnimku> {
    ui.set_width(285.);
    let n = p.snimky.len();
    let mut akce = None;
    let mut radek = |popis, rozsah: Range<usize>, vynechat: bool| {
        let lze = lze_nastavit_vynechani(p, &rozsah, vynechat);
        if ui.add_enabled_ui(lze, |ui| polozka(ui, popis)).inner && lze {
            akce = Some(AkceSnimku::Rozsah(rozsah, vynechat));
            ui.close();
        }
    };
    let vynechan = p.snimky[i].vynechan;
    radek(
        if vynechan {
            jadro::t!("Vrátit snímek do videa", "Restore frame to video")
        } else {
            jadro::t!("Vynechat snímek", "Skip frame")
        },
        i..i + 1,
        !vynechan,
    );
    radek(jadro::t!("Začátek zde", "Start here"), 0..i, true);
    radek(jadro::t!("Konec zde", "End here"), i + 1..n, true);
    if p.snimky.iter().any(|s| s.vynechan) {
        radek(
            jadro::t!("Vrátit všechny snímky", "Restore all frames"),
            0..n,
            false,
        );
    }
    if !vyber.is_empty() {
        for (popis, vynechat) in [
            (jadro::t!("Vynechat vybrané", "Skip selected"), true),
            (jadro::t!("Vrátit vybrané", "Restore selected"), false),
        ] {
            let lze = lze_zmenit_vyber(p, vyber, vynechat);
            if ui.add_enabled_ui(lze, |ui| polozka(ui, popis)).inner && lze {
                akce = Some(AkceSnimku::Vyber(vynechat));
                ui.close();
            }
        }
    }
    if !p.klice.contains_key(&i)
        && polozka(ui, jadro::t!("Označit jako záchytnou", "Mark as keyframe"))
    {
        akce = Some(AkceSnimku::Vzor(i));
        ui.close();
    }
    if p.klice.contains_key(&i)
        && polozka(ui, jadro::t!("Zrušit záchytnou fotku", "Remove keyframe"))
    {
        akce = Some(AkceSnimku::ZrusitVzor(i));
        ui.close();
    }
    if vyber.iter().any(|j| !p.klice.contains_key(j))
        && polozka(ui, jadro::t!("Označit jako záchytné", "Mark as keyframes"))
    {
        akce = Some(AkceSnimku::VzoryVyberu);
        ui.close();
    }
    if n > 1 && polozka(ui, jadro::t!("Vybrat záchytné fotky…", "Select keyframes…")) {
        akce = Some(AkceSnimku::VybratVzory);
        ui.close();
    }
    if !vyber.is_empty() && polozka(ui, jadro::t!("Zrušit označení", "Unmark")) {
        akce = Some(AkceSnimku::Zrusit);
        ui.close();
    }
    let cile = if vyber.contains(&i) {
        vyber.iter().copied().collect()
    } else {
        vec![i]
    };
    ui.separator();
    crate::nabidka::nabidka_vytvoreneho(ui, p, i, &cile)
        .map(|a| AkceSnimku::Vytvoreny(a, i, cile))
        .or(akce)
}

const VYBRANY_BOD_JASU: &str = "vybrany_bod_jasu";

impl Aplikace {
    fn proved_akci_snimku(&mut self, akce: AkceSnimku) {
        match akce {
            AkceSnimku::Vytvoreny(a, i, cile) => match a {
                crate::nabidka::AkceVytvoreneho::Poskodit => {
                    self.vytvor_nahrady(&cile);
                }
                _ => self.proved_vytvoreny(a, i),
            },
            AkceSnimku::Rozsah(r, v) => self.nastav_vynechani(r, v),
            AkceSnimku::Vyber(v) => {
                if self
                    .projekt()
                    .is_some_and(|p| lze_zmenit_vyber(p, &self.osa.vyber, v))
                {
                    let vyber = self.oznacene();
                    self.uprav(|p| {
                        for i in vyber {
                            p.snimky[i].vynechan = v;
                        }
                    });
                }
            }
            AkceSnimku::Vzor(i) => self.oznac_vzorove(&[i]),
            AkceSnimku::VzoryVyberu => self.oznac_vzorove(&self.oznacene()),
            AkceSnimku::VybratVzory => self.nastav_krok(crate::aplikace::Krok::Zachytne),
            AkceSnimku::Zrusit => self.osa.zrus_vyber(),
            AkceSnimku::ZrusitVzor(i) => self.uprav(|p| {
                p.odeber_zachytnou(i);
            }),
        }
    }
    pub fn nastav_vynechani(&mut self, rozsah: Range<usize>, vynechat: bool) {
        if let Some(p) = self.projekt()
            && lze_nastavit_vynechani(p, &rozsah, vynechat)
        {
            self.uprav(|p| {
                for s in &mut p.snimky[rozsah] {
                    s.vynechan = vynechat;
                }
            });
        }
    }

    pub(crate) fn pas_zachytnych(&mut self, ui: &mut Ui) {
        self.osa.plocha = None;
        self.osa.radek_klicu = None;
        let klice: Vec<_> = self.projekt().unwrap().klice.keys().copied().collect();
        let m = self.osa.klavesy_stisku(ui);
        let mut nahrano = 0;
        ui.add_space(8.);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(6.);
                for (j, &i) in klice.iter().enumerate() {
                    let (r, o) = ui.allocate_exact_size(vec2(124., 98.), Sense::click());
                    let nazev = format!("{}. {}", j + 1, self.nazev_fotky(i));
                    let aktivni = i == self.pohled.snimek;
                    let vybrana = aktivni || self.osa.vyber.contains(&i);
                    if aktivni && self.osa.posledni != Some(i) {
                        o.scroll_to_me(None);
                        self.osa.posledni = Some(i);
                    }
                    let p = ui.painter();
                    p.rect_filled(r, 5., PRVEK);
                    if let Some((id, v)) = self.zmensenina(i, &mut nahrano) {
                        let c = Rect::from_center_size(
                            r.center_top() + vec2(0., 38.),
                            v * (118. / v.x).min(70. / v.y),
                        );
                        p.image(
                            id,
                            c,
                            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                    text_do(
                        p,
                        r.left_bottom() + vec2(6., -13.),
                        Align2::LEFT_CENTER,
                        &nazev,
                        zaklad(),
                        TEXT,
                        112.,
                    );
                    if vybrana {
                        p.rect_stroke(r, 5., Stroke::new(2., MODRA), egui::StrokeKind::Inside);
                    }
                    o.widget_info(|| WidgetInfo::selected(Role::Button, true, vybrana, &nazev));
                    if o.clicked() {
                        let cil = self.osa.klepni(i, self.pohled.snimek, m);
                        self.osa.vyber.retain(|k| klice.contains(k));
                        self.jdi(cil);
                    }
                    o.on_hover_text(nazev);
                }
            });
        });
    }
    pub fn casova_osa(&mut self, ui: &mut Ui) {
        let mut akce = None;
        let r = ui.max_rect();
        let n = self.n();
        if n == 0 {
            return;
        }
        let horni = Rect::from_min_size(r.min, vec2(r.width(), RADEK_PREHRAVANI));
        let telo = Rect::from_min_max(pos2(r.left(), horni.bottom()), r.max);
        let vyska = telo.height() - 10.;
        // Nové měření nesmí přesunout řádky pod ukazatelem během tahu.
        if !ui.input(|i| i.pointer.primary_down() && !i.pointer.primary_pressed()) {
            let ma_body = |rada: &[f32]| rada.iter().take(n).any(|x| x.is_finite());
            self.osa.zobrazeny_graf = ma_body(&self.krivky.puvodni)
                || (self
                    .projekt()
                    .is_some_and(|p| p.deflicker.zapnuto && !p.korekce.is_empty())
                    && (ma_body(&self.krivky.po) || ma_body(&self.krivky.cil)));
        }
        let blikani = self.pohled.krok == crate::aplikace::Krok::Deflicker;
        let graf = blikani || self.osa.zobrazeny_graf;
        let pas = if blikani {
            44.
        } else if graf {
            (vyska * 0.36).clamp(50., 96.)
        } else {
            vyska - RADEK_KLICU
        };
        let osa = Rect::from_min_max(
            pos2(r.left() + ZLAB, telo.top()),
            pos2(r.right() - OKRAJ, telo.bottom() - 10.),
        );
        self.prehravani(ui, horni, n, osa.width(), pas);
        if self.pohled.tabulka {
            self.tabulka(ui, telo, n);
            return;
        }
        self.osa.plocha = Some(osa);

        // Zvětšení a posun osy.
        let vse = ui.interact(osa, ui.scope_id().with("osa"), Sense::hover());
        if let Some(mys) = vse.hover_pos().or_else(|| {
            ui.input(|i| i.pointer.latest_pos())
                .filter(|p| osa.contains(*p))
        }) && ui.rect_contains_pointer(osa)
        {
            let (zoom, kolo) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
            if zoom != 1. {
                let podil = ((mys.x - osa.left()) / osa.width()) as f64;
                self.zvetsi_osu(1. / zoom as f64, podil, osa.width(), pas);
            } else if kolo != Vec2::ZERO {
                let d = if kolo.x.abs() > kolo.y.abs() {
                    kolo.x
                } else {
                    kolo.y
                };
                self.pohled.osa_od -= (d / osa.width()) as f64 * self.pohled.osa_n;
            }
        }
        self.osa.over(&mut self.pohled, n);
        let m = Meritko {
            r: osa,
            od: self.pohled.osa_od,
            n: self.pohled.osa_n,
        };

        let r_pas = Rect::from_min_max(pos2(osa.left(), osa.bottom() - pas), osa.max);
        let r_klice = Rect::from_min_max(
            pos2(
                osa.left(),
                if graf {
                    r_pas.top() - RADEK_KLICU
                } else {
                    osa.top()
                },
            ),
            pos2(osa.right(), r_pas.top()),
        );
        let r_krivky = Rect::from_min_max(osa.min, pos2(osa.right(), r_klice.top()));

        // Klepnutí a tažení po křivce i po pásu posouvá současný snímek.
        for (k, c) in [r_krivky, r_pas]
            .into_iter()
            .enumerate()
            .skip(usize::from(!graf))
        {
            let o = ui.interact(
                c,
                ui.scope_id().with(("hledani", k)),
                Sense::click_and_drag(),
            );
            let upravuje_krivku = k == 0 && self.krivky_ui(ui, &o, c, &m, n);
            if !upravuje_krivku
                && (o.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down())
                    || o.dragged_by(egui::PointerButton::Primary)
                    || (o.clicked() && ui.input(|v| v.pointer.primary_pressed())))
                && let Some(b) = o.interact_pointer_pos()
            {
                let i = m.snimek(b.x, n);
                let modifikatory = self.osa.klavesy_stisku(ui);
                let stisk = ui.input(|v| v.pointer.primary_pressed());
                let i = if k == 0 {
                    i
                } else if stisk || !(modifikatory.shift || modifikatory.command) {
                    self.osa.klepni(i, self.pohled.snimek, modifikatory)
                } else {
                    self.pohled.snimek
                };
                if i != self.pohled.snimek || self.pohled.hraje.is_some() {
                    self.jdi(i);
                }
            }
            let popis = [
                jadro::t!("Křivka jasu", "Brightness curve"),
                jadro::t!("Filmový pás", "Filmstrip"),
            ][k];
            o.widget_info(|| WidgetInfo::labeled(Role::Slider, true, popis));
            if k != 0 {
                let id = o.id.with("snimek_nabidky");
                if o.secondary_clicked()
                    && let Some(b) = o.interact_pointer_pos()
                {
                    ui.data_mut(|d| d.insert_temp(id, m.snimek(b.x, n)));
                }
                let i = ui.data(|d| d.get_temp::<usize>(id));
                o.context_menu(|ui| {
                    if let Some(i) = i.filter(|&i| i < n)
                        && let Some(p) = self.projekt()
                    {
                        akce = nabidka_snimku(ui, p, i, &self.osa.vyber);
                    }
                });
                if k == 1
                    && let Some(b) = o.hover_pos()
                    && let Some(zdroje) = self
                        .projekt()
                        .and_then(|p| p.zdroje_dopoctu(m.snimek(b.x, n)))
                {
                    let popis = match (zdroje.vlevo, zdroje.vpravo) {
                        (Some(a), Some(b)) => {
                            let (a, b) = (a + 1, b + 1);
                            jadro::tf!(
                                "Vytvořený ze snímků {a} a {b}",
                                "Created from frames {a} and {b}"
                            )
                        }
                        (Some(i), None) | (None, Some(i)) => {
                            let i = i + 1;
                            jadro::tf!("Vytvořený ze snímku {i}", "Created from frame {i}")
                        }
                        (None, None) => String::new(),
                    };
                    o.on_hover_text(popis);
                } else if k == 1
                    && let Some(b) = o.hover_pos()
                    && self
                        .projekt()
                        .is_some_and(|p| p.podezrele().contains(&m.snimek(b.x, n)))
                {
                    o.on_hover_text(jadro::t!("Vypadá poškozeně", "Looks damaged"));
                } else if k == 1
                    && let Some(b) = o.hover_pos()
                    && self
                        .projekt()
                        .is_some_and(|p| p.snimky.get(m.snimek(b.x, n)).is_some_and(|s| s.vynechan))
                {
                    o.on_hover_text(jadro::t!("Nebude v exportu", "Not in the export"));
                }
            }
        }
        self.pas_ui(ui, r_pas, &m, n);
        let malir = ui.painter().with_clip_rect(r_pas);
        for &i in self.osa.vyber.range(m.rozsah(n)) {
            let pruh = Rect::from_center_size(
                pos2(m.stred(i), r_pas.bottom() - 2.),
                vec2(m.ppf().max(4.), 4.),
            );
            malir.rect_filled(pruh, 0., MODRA_SVETLA);
        }
        self.klice_ui(ui, r_klice, &m, n);

        // Ukazatel současného snímku přes všechny řádky.
        let p = ui.painter().with_clip_rect(osa.expand2(vec2(6., 2.)));
        let x = m.stred(self.pohled.snimek);
        let ppp = ui.ctx().pixels_per_point();
        let x = (x * ppp).round() / ppp;
        if m.ppf() >= 10. {
            let o = Rect::from_x_y_ranges(
                m.x(self.pohled.snimek as f64)..=m.x(self.pohled.snimek as f64 + 1.),
                r_pas.y_range(),
            );
            p.rect_stroke(
                o,
                3.,
                Stroke::new(2., MODRA_SVETLA),
                egui::StrokeKind::Inside,
            );
        }
        let konec = if m.ppf() >= 10. {
            r_klice.bottom()
        } else {
            r_pas.bottom()
        };
        p.vline(x, r_krivky.top()..=konec, Stroke::new(1.5, MODRA_SVETLA));
        p.add(Shape::convex_polygon(
            vec![
                pos2(x - 5., r_krivky.top()),
                pos2(x + 5., r_krivky.top()),
                pos2(x, r_krivky.top() + 6.),
            ],
            MODRA_SVETLA,
            Stroke::NONE,
        ));
        if let Some(akce) = akce {
            self.proved_akci_snimku(akce);
        }
    }

    fn zvetsi_osu(&mut self, nasobek: f64, podil: f64, sirka: f32, pas: f32) {
        let n = self.n() as f64;
        // Nejvíc tak, aby každý snímek měl vlastní zmenšeninu.
        let min = (sirka / (pas * 1.6)).max(2.) as f64;
        let pod = self.pohled.osa_od + podil * self.pohled.osa_n;
        self.pohled.osa_n = (self.pohled.osa_n * nasobek).clamp(min.min(n), n);
        self.pohled.osa_od = pod - podil * self.pohled.osa_n;
        let n = self.n();
        self.osa.over(&mut self.pohled, n);
    }

    fn prehravani(&mut self, ui: &mut Ui, r: Rect, n: usize, w: f32, pas: f32) {
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("prehravani")
                .max_rect(Rect::from_min_max(
                    pos2(r.left() + 10., r.top()),
                    pos2(r.right() - 180., r.bottom()),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let ui_ = &mut u;
        ui_.spacing_mut().item_spacing.x = 2.;
        let hraje = self.pohled.hraje.is_some();
        for (i, s) in [
            (
                Ikona::Zacatek,
                jadro::t!("Na začátek (Home)", "Go to start (Home)"),
            ),
            (
                Ikona::Predchozi,
                jadro::t!("Předchozí snímek (←)", "Previous frame (←)"),
            ),
            (
                if hraje { Ikona::Pauza } else { Ikona::Hrat },
                if hraje {
                    jadro::t!("Pozastavit (mezerník)", "Pause (Space)")
                } else {
                    jadro::t!("Přehrát (mezerník)", "Play (Space)")
                },
            ),
            (
                Ikona::Dalsi,
                jadro::t!("Další snímek (→)", "Next frame (→)"),
            ),
            (Ikona::Konec, jadro::t!("Na konec (End)", "Go to end (End)")),
        ] {
            if IkonaTl::nova(i, s).ukaz(ui_).clicked() {
                match i {
                    Ikona::Zacatek => self.jdi(0),
                    Ikona::Predchozi => self.posun(-1),
                    Ikona::Dalsi => self.posun(1),
                    Ikona::Konec => self.jdi(n - 1),
                    _ => self.prehraj(),
                }
            }
        }
        ui_.add_space(8.);
        let cislic = n.to_string().len().max(3);
        let s = format!("{:0cislic$}", self.pohled.snimek + 1);
        popisek(ui_, &s, tucne(14.), TEXT);
        popisek(ui_, &format!("\u{a0}/ {n:0cislic$}"), pismo(14.), TEXT2);
        ui_.add_space(12.);
        let Some(p) = self.projekt() else { return };
        let (fps, export) = (p.export.fps, p.export.clone());
        let platnych = p.snimky.iter().filter(|s| !s.vynechan).count();
        const FPS: [u32; 5] = [24, 25, 30, 50, 60];
        let volby: Vec<_> = FPS
            .iter()
            .map(|f| (jadro::tf!("{f} sn./s", "{f}\u{a0}fps"), None))
            .collect();
        if let Some(k) = vyber(
            ui_,
            jadro::t!("Snímků za sekundu", "Frames per second"),
            &jadro::tf!("{fps} sn./s", "{fps}\u{a0}fps"),
            &volby,
            92.,
        ) {
            if let Some((od, _)) = self.pohled.hraje {
                let _ = od;
                self.pohled.hraje = Some((self.cas(), self.pohled.snimek));
            }
            self.uprav(|p| p.export.fps = FPS[k]);
        }
        ui_.add_space(12.);
        popisek(
            ui_,
            &trvani(platnych as f64 / fps.max(1) as f64),
            zaklad(),
            TEXT2,
        )
        .on_hover_text(jadro::t!("Délka výsledného videa", "Output video duration"));
        if let Some((w, h)) = self.stroj.rozmery_exportu(&export)
            && ui_.available_width() > 110.
        {
            ui_.add_space(12.);
            popisek(ui_, &format!("{w} × {h}"), zaklad(), TEXT2)
                .on_hover_text(jadro::t!("Rozlišení výsledku", "Output resolution"));
        }

        let mut v = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("osa-vpravo")
                .max_rect(r.shrink2(vec2(10., 0.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let v = &mut v;
        v.spacing_mut().item_spacing.x = 2.;
        for (i, s, t) in [
            (
                Ikona::Tabulka,
                jadro::t!("Tabulka snímků", "Frame table"),
                true,
            ),
            (
                Ikona::Film,
                jadro::t!("Křivky a filmový pás", "Curves and filmstrip"),
                false,
            ),
        ] {
            let a = self.pohled.tabulka == t;
            if IkonaTl::nova(i, s).aktivni(a).ukaz(v).clicked() {
                self.pohled.tabulka = t;
                self.osa.k_radku = Some(self.pohled.snimek);
            }
        }
        if !self.pohled.tabulka {
            v.add_space(10.);
            let cela = self.pohled.osa_n >= n as f64;
            let stred = ((self.pohled.snimek as f64 + 0.5 - self.pohled.osa_od)
                / self.pohled.osa_n)
                .clamp(0., 1.);
            if IkonaTl::nova(
                Ikona::Prizpusobit,
                jadro::t!("Celá sekvence", "Fit sequence"),
            )
            .povoleno(!cela)
            .ukaz(v)
            .clicked()
            {
                self.pohled.osa_n = n as f64;
                self.pohled.osa_od = 0.;
            }
            if IkonaTl::nova(
                Ikona::Plus,
                jadro::t!("Zvětšit časovou osu", "Zoom in on timeline"),
            )
            .ukaz(v)
            .clicked()
            {
                self.zvetsi_osu(0.6, stred, w, pas);
            }
            if IkonaTl::nova(
                Ikona::Minus,
                jadro::t!("Zmenšit časovou osu", "Zoom out on timeline"),
            )
            .povoleno(!cela)
            .ukaz(v)
            .clicked()
            {
                self.zvetsi_osu(1. / 0.6, stred, w, pas);
            }
        }
    }

    pub(crate) fn zrus_vyber_bodu_jasu(&self) {
        self.ctx
            .data_mut(|d| d.remove::<usize>(egui::Id::unique(VYBRANY_BOD_JASU)));
    }

    pub(crate) fn smaz_bod_jasu(&mut self) -> bool {
        if self.pohled.krok != crate::aplikace::Krok::Deflicker {
            return false;
        }
        let id = egui::Id::unique(VYBRANY_BOD_JASU);
        let Some(i) = self.ctx.data_mut(|d| d.remove_temp::<usize>(id)) else {
            return false;
        };
        if !self
            .projekt()
            .is_some_and(|p| p.deflicker.dlouhodoba.contains_key(&i))
        {
            return false;
        }
        self.uprav(|p| {
            p.deflicker.dlouhodoba.remove(&i);
        });
        true
    }

    fn krivky_ui(
        &mut self,
        ui: &mut Ui,
        o: &egui::Response,
        r: Rect,
        m: &Meritko,
        n: usize,
    ) -> bool {
        let blikani = self.pohled.krok == crate::aplikace::Krok::Deflicker;
        let aktualni = self.stroj.krivky();
        let k: Arc<Krivky> = if blikani && !aktualni.puvodni.is_empty() {
            aktualni
        } else {
            self.krivky.clone()
        };
        let Some(projekt) = self.projekt() else {
            return false;
        };
        let d = projekt.deflicker.clone();
        let ma_vysledek = !projekt.korekce.is_empty() && d.zapnuto;
        let p = ui.painter().with_clip_rect(r.expand2(vec2(1., 0.)));
        p.rect_filled(r, 0., POLE);

        // Chráněné úseky, střihy a skoky pod křivkami.
        for [a, b] in &d.chranene {
            let c = Rect::from_x_y_ranges(m.x(*a as f64)..=m.x(*b as f64 + 1.), r.y_range());
            p.rect_filled(c, 0., HOTOVO.gamma_multiply(0.10));
            p.hline(
                c.x_range(),
                r.bottom() - 1.,
                Stroke::new(2., HOTOVO.gamma_multiply(0.7)),
            );
        }
        for &s in &d.strihy {
            let x = m.x(s as f64);
            p.vline(x, r.y_range(), Stroke::new(1., TEXT2));
            ikony::kresli(&p, pos2(x + 10., r.bottom() - 11.), Ikona::Strih, TEXT2);
        }
        for &s in k.skoky.iter().chain(&d.rucni_skoky) {
            p.add(Shape::dashed_line(
                &[
                    pos2(m.x(s as f64), r.top()),
                    pos2(m.x(s as f64), r.bottom()),
                ],
                Stroke::new(1., TEXT3),
                2.,
                3.,
            ));
        }

        let mut rady: [(&str, &[f32], Color32); 3] = [
            (
                if blikani {
                    jadro::t!("Jas fotek", "Photo brightness")
                } else {
                    jadro::t!("Původní", "Original")
                },
                &k.puvodni,
                TEXT3,
            ),
            (
                jadro::t!("Po korekci", "Corrected"),
                if ma_vysledek && !blikani { &k.po } else { &[] },
                MODRA_SVETLA,
            ),
            (
                jadro::t!("Cíl", "Target"),
                if blikani || ma_vysledek { &k.cil } else { &[] },
                if blikani { MODRA_SVETLA } else { TEXT },
            ),
        ];
        let (mut dole, mut nahore) = (f32::MAX, f32::MIN);
        for (_, v, _) in &rady {
            for i in m.rozsah(n.min(v.len())) {
                if v[i].is_finite() {
                    dole = dole.min(v[i]);
                    nahore = nahore.max(v[i]);
                }
            }
        }
        let zlab = Rect::from_min_max(pos2(r.left() - ZLAB, r.top()), r.left_bottom());
        if dole > nahore {
            return false;
        }
        let id_tahu = o.id.with("tah_bodu_jasu");
        let mut tah = ui.data(|data| data.get_temp::<TahBoduJasu>(id_tahu));
        let stred = tah.as_ref().map_or((dole + nahore) / 2., |t| t.stred);
        let rozsah = tah
            .as_ref()
            .map_or(((nahore - dole) * 1.12).max(0.3), |t| t.rozsah);
        let (dole, nahore) = (stred - rozsah / 2., stred + rozsah / 2.);
        // Nahoře zůstává místo na legendu, aby ji křivka neprotínala.
        let (yh, yd) = (r.top() + 22., r.bottom() - 8.);
        let y = |v: f32| yd - (v - dole) / (nahore - dole) * (yd - yh);
        let mut upravuje = false;
        if blikani {
            let hodnota = |i| k.cil.get(i).copied().filter(|v: &f32| v.is_finite());
            let pozice = |i| hodnota(i).map(|ev| pos2(m.stred(i), y(ev)));
            let bod = |b: Pos2| {
                d.dlouhodoba
                    .keys()
                    .copied()
                    .filter(|&i| pozice(i).is_some_and(|p| p.distance(b) <= 9.))
                    .min_by(|&a, &c| {
                        pozice(a)
                            .unwrap()
                            .distance_sq(b)
                            .total_cmp(&pozice(c).unwrap().distance_sq(b))
                    })
            };
            let zasah = |b: Pos2| {
                bod(b).or_else(|| {
                    let i = m.snimek(b.x, n);
                    let p = pozice(i)?;
                    let vedle = if b.x >= p.x {
                        i + 1
                    } else {
                        i.saturating_sub(1)
                    };
                    let yy = pozice(vedle).filter(|q| q.x != p.x).map_or(p.y, |q| {
                        egui::lerp(p.y..=q.y, ((b.x - p.x) / (q.x - p.x)).clamp(0., 1.))
                    });
                    ((yy - b.y).abs() <= 8.).then_some(i)
                })
            };
            let id_vyberu = egui::Id::unique(VYBRANY_BOD_JASU);
            if o.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                if let Some(b) = ui.input(|i| i.pointer.press_origin())
                    && let Some(i) = zasah(b)
                    && let Some(ev) = hodnota(i)
                {
                    tah = Some(TahBoduJasu {
                        snimek: i,
                        zaklad: ev - Self::posun_jasu(&d.dlouhodoba, i),
                        stred,
                        rozsah,
                    });
                    ui.data_mut(|data| data.insert_temp(id_tahu, tah.unwrap()));
                    ui.data_mut(|data| data.insert_temp(id_vyberu, i));
                    self.pohled.oblast = None;
                } else {
                    ui.data_mut(|data| data.remove::<usize>(id_vyberu));
                }
            }
            if let Some(b) = o.hover_pos()
                && zasah(b).is_some()
            {
                o.clone()
                    .on_hover_cursor(CursorIcon::ResizeVertical)
                    .on_hover_text(jadro::t!(
                        "Tažením upravíte jas, dvojklikem bod smažete.",
                        "Drag to adjust brightness, double-click to delete a point."
                    ));
            }
            let smazany = o
                .double_clicked()
                .then(|| {
                    o.interact_pointer_pos()
                        .and_then(bod)
                        .or_else(|| ui.data(|data| data.get_temp::<usize>(id_vyberu)))
                })
                .flatten();
            if let Some(i) = smazany {
                self.uprav(|p| {
                    p.deflicker.dlouhodoba.remove(&i);
                });
                ui.data_mut(|data| data.remove::<usize>(id_vyberu));
                ui.data_mut(|data| data.remove::<TahBoduJasu>(id_tahu));
                tah = None;
                self.synchronizuj();
                upravuje = true;
            }
            if let Some(t) = tah {
                upravuje = true;
                if (o.dragged_by(egui::PointerButton::Primary)
                    || o.drag_stopped_by(egui::PointerButton::Primary))
                    && let Some(b) = o
                        .interact_pointer_pos()
                        .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                    let ev = dole + (yd - b.y) / (yd - yh) * rozsah;
                    let posun = (ev - t.zaklad).clamp(-3., 3.);
                    if d.dlouhodoba.get(&t.snimek) != Some(&posun) {
                        self.uprav(|p| {
                            p.deflicker.dlouhodoba.insert(t.snimek, posun);
                        });
                        self.synchronizuj();
                        ui.ctx().request_repaint();
                    }
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    ui.data_mut(|data| data.remove::<TahBoduJasu>(id_tahu));
                }
            }
        }
        let aktualni_cil = upravuje.then(|| self.stroj.krivky());
        if let Some(aktualni) = &aktualni_cil
            && !aktualni.cil.is_empty()
        {
            rady[2].1 = &aktualni.cil;
        }

        let krok = krok_ev(rozsah * if yd - yh < 60. { 1.6 } else { 1. });
        let q = ui.painter();
        let mut c = (dole / krok).ceil() * krok;
        while c <= nahore {
            let yy = y(c).round() + 0.5;
            p.hline(
                r.x_range(),
                yy,
                Stroke::new(1., Color32::from_rgb(34, 34, 32)),
            );
            text(
                q,
                pos2(r.left() - 8., yy),
                Align2::RIGHT_CENTER,
                &cislo(c as f64, if krok < 0.1 { 2 } else { 1 }),
                pismo(11.),
                TEXT3,
            );
            c += krok;
        }
        text(
            q,
            pos2(zlab.left() + OKRAJ, r.top() + 11.),
            Align2::LEFT_CENTER,
            jadro::t!("Jas EV", "EV"),
            pismo(11.),
            TEXT2,
        );

        for (i, (_, v, b)) in rady.iter().enumerate() {
            for c in krivka(v, m, n, y) {
                if c.len() == 1 {
                    p.circle_filled(c[0], 2., *b);
                } else if i == 2 && !blikani {
                    p.extend(Shape::dashed_line(&c, Stroke::new(1.25, *b), 5., 4.));
                } else {
                    let w = if i == 2 && blikani {
                        2.75
                    } else if i == 0 {
                        1.25
                    } else {
                        1.75
                    };
                    p.add(Shape::line(c, Stroke::new(w, *b)));
                }
            }
        }
        if blikani && let Some(projekt) = self.projekt() {
            for (&i, &posun) in &projekt.deflicker.dlouhodoba {
                let ev = tah
                    .filter(|t| t.snimek == i)
                    .map(|t| t.zaklad + posun)
                    .or_else(|| k.cil.get(i).copied())
                    .filter(|ev| ev.is_finite());
                if let Some(ev) = ev
                    && m.rozsah(n).contains(&i)
                {
                    let b = pos2(m.stred(i), y(ev));
                    p.circle_filled(b, 4.5, POLE);
                    p.circle_stroke(b, 4.5, Stroke::new(1.75, MODRA_SVETLA));
                }
            }
        }
        for &i in &k.nejiste {
            if m.rozsah(n).contains(&i) {
                p.circle_filled(pos2(m.stred(i), r.bottom() - 5.), 2.5, VAROVANI);
            }
        }

        // Legenda, nebo hodnoty pod myší na stejném místě.
        let pod = o.hover_pos().map(|b| m.snimek(b.x, n));
        let mut x = r.right() - 10.;
        for (i, (nazev, v, b)) in rady.iter().enumerate().rev() {
            if !v.iter().any(|h| h.is_finite()) {
                continue;
            }
            let s = match pod.and_then(|i| v.get(i)).filter(|h| h.is_finite()) {
                Some(h) => format!("{nazev} {}", cislo(*h as f64, 2)),
                None => (*nazev).to_owned(),
            };
            let t = text(
                &p,
                pos2(x, r.top() + 11.),
                Align2::RIGHT_CENTER,
                &s,
                pismo(11.),
                TEXT2,
            );
            let yy = r.top() + 11.;
            let c = [pos2(t.left() - 20., yy), pos2(t.left() - 6., yy)];
            if i == 2 && !blikani {
                p.extend(Shape::dashed_line(&c, Stroke::new(1.5, *b), 4., 3.));
            } else {
                p.line_segment(c, Stroke::new(2., *b));
            }
            x = t.left() - 34.;
        }
        if let Some(i) = pod {
            let mx = m.stred(i);
            p.vline(
                mx,
                r.y_range(),
                Stroke::new(1., Color32::from_white_alpha(60)),
            );
            for (_, v, b) in &rady {
                if let Some(h) = v.get(i).filter(|h| h.is_finite()) {
                    p.circle_filled(pos2(mx, y(*h)), 3., *b);
                }
            }
            let popis = if k.nejiste.contains(&i) {
                jadro::tf!(
                    "snímek {}, nejisté měření",
                    "Frame {}, uncertain reading",
                    i + 1
                )
            } else {
                jadro::tf!("snímek {}", "Frame {}", i + 1)
            };
            text(
                &p,
                pos2(r.left() + 10., r.top() + 11.),
                Align2::LEFT_CENTER,
                &popis,
                pismo(11.),
                TEXT,
            );
        }
        upravuje
    }

    fn klice_ui(&mut self, ui: &mut Ui, r: Rect, m: &Meritko, n: usize) {
        self.osa.radek_klicu = Some(r);
        // Ovládání klíčů ve žlabu vlevo.
        let zlab = Rect::from_min_max(
            pos2(r.left() - ZLAB + OKRAJ - 3., r.top()),
            pos2(r.left() - 4., r.bottom()),
        );
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("klice")
                .max_rect(zlab)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        u.spacing_mut().item_spacing.x = 0.;
        let i = self.pohled.snimek;
        let je = self.projekt().is_some_and(|p| p.klice.contains_key(&i));
        let (pred, za) = (self.sousedni_klic(false), self.sousedni_klic(true));
        if IkonaTl::nova(
            Ikona::KlicPredchozi,
            jadro::t!("Předchozí záchytná fotka (↑)", "Previous keyframe (↑)"),
        )
        .velikost(24.)
        .povoleno(pred.is_some())
        .ukaz(&mut u)
        .clicked()
            && let Some(k) = pred
        {
            self.jdi(k);
        }
        let (ikona, popis) = if je {
            (
                Ikona::KlicMinus,
                jadro::t!("Zrušit záchytnou fotku (K)", "Remove keyframe (K)"),
            )
        } else {
            (
                Ikona::KlicPlus,
                jadro::t!(
                    "Udělat z této fotky záchytnou (K)",
                    "Make this a keyframe (K)"
                ),
            )
        };
        if IkonaTl::nova(ikona, popis)
            .velikost(24.)
            .ukaz(&mut u)
            .clicked()
        {
            self.prepni_klic();
        }
        if IkonaTl::nova(
            Ikona::KlicDalsi,
            jadro::t!("Další záchytná fotka (↓)", "Next keyframe (↓)"),
        )
        .velikost(24.)
        .povoleno(za.is_some())
        .ukaz(&mut u)
        .clicked()
            && let Some(k) = za
        {
            self.jdi(k);
        }

        let y = r.center().y;
        ui.painter().hline(r.x_range(), y, Stroke::new(1., LINKA));
        let radek = ui.interact(r, ui.scope_id().with("radek-klicu"), Sense::click());
        if radek.double_clicked()
            && let Some(b) = radek.interact_pointer_pos()
        {
            self.jdi(m.snimek(b.x, n));
            if !self
                .projekt()
                .is_some_and(|p| p.klice.contains_key(&self.pohled.snimek))
            {
                self.prepni_klic();
            }
        } else if radek.clicked()
            && let Some(b) = radek.interact_pointer_pos()
        {
            self.jdi(m.snimek(b.x, n));
        }
        let klice: Vec<usize> = self
            .projekt()
            .map(|p| p.klice.keys().copied().collect())
            .unwrap_or_default();
        let mut akce: Option<(usize, u8)> = None;
        for (poradi, k) in klice.into_iter().enumerate() {
            let x = m.stred(k);
            if x < r.left() - 8. || x > r.right() + 8. {
                continue;
            }
            // Během tahu drží prvek původní totožnost, i když se klíč přesouvá.
            let id = ui.scope_id().with((
                "klic",
                match &self.osa.tah {
                    Some((od, ted, _)) if *ted == k => *od,
                    _ => k,
                },
            ));
            let o = ui.interact(
                Rect::from_center_size(pos2(x, y), Vec2::splat(18.)),
                id,
                Sense::click_and_drag(),
            );
            if o.drag_started()
                && let Some(p) = self.projekt()
            {
                self.osa.tah = Some((k, k, p.klice.clone()));
            }
            if o.clicked() {
                self.jdi(k);
            }
            let vybrany = k == i;
            let barva = if vybrany {
                MODRA_SVETLA
            } else if o.hovered() {
                Color32::WHITE
            } else {
                TEXT2
            };
            let v = if o.hovered() || vybrany { 7. } else { 6. };
            let b = [(0., -v), (v, 0.), (0., v), (-v, 0.)]
                .map(|(a, c)| pos2(x + a, y + c))
                .to_vec();
            ui.painter()
                .add(Shape::convex_polygon(b, barva, Stroke::new(2., PANEL)));
            o.widget_info(|| {
                WidgetInfo::selected(
                    Role::Button,
                    true,
                    vybrany,
                    jadro::tf!(
                        "Záchytná fotka {}, snímek {}",
                        "Keyframe {}, frame {}",
                        poradi + 1,
                        k + 1
                    ),
                )
            });
            o.context_menu(|ui| {
                ui.set_width(180.);
                ui.spacing_mut().item_spacing.y = 0.;
                for (s, a) in [
                    (jadro::t!("Kopírovat úpravy", "Copy edits"), 0),
                    (jadro::t!("Vložit úpravy", "Paste edits"), 1),
                    (jadro::t!("Zrušit záchytnou fotku", "Remove keyframe"), 2),
                ] {
                    if polozka(ui, s) {
                        akce = Some((k, a));
                        ui.close();
                    }
                }
            });
            o.on_hover_cursor(CursorIcon::ResizeHorizontal)
                .on_hover_text(jadro::tf!(
                    "Záchytná fotka {} na snímku {}. Tažením ji přesunete.",
                    "Keyframe {} on frame {}. Drag to move it.",
                    poradi + 1,
                    k + 1
                ));
        }
        if let Some((k, a)) = akce {
            self.jdi(k);
            match a {
                0 => self.kopiruj_upravy(),
                1 => self.vloz_upravy(None),
                _ => self.prepni_klic(),
            }
        }
        if let Some((od, ted, pred)) = self.osa.tah.clone() {
            if let Some(b) = ui.input(|i| i.pointer.latest_pos()) {
                let cil = m.snimek(b.x, n);
                // Přes jiný klíč se nepřetahuje, aby se neztratil.
                if cil != ted && (cil == od || !pred.contains_key(&cil)) {
                    self.osa.tah = Some((od, cil, pred.clone()));
                    self.pohled.snimek = cil;
                    self.uprav(|p| {
                        p.presun_zachytnou(ted, cil);
                    });
                }
            }
            if !ui.input(|i| i.pointer.any_down()) {
                self.osa.tah = None;
            }
        }
    }

    fn zmensenina(&mut self, i: usize, nahrano: &mut usize) -> Option<(egui::TextureId, Vec2)> {
        let klic = self.klic_obrazu();
        self.osa.tik += 1;
        let tik = self.osa.tik;
        // Během tahu posuvníku se pás nepřepočítává, má přednost velký náhled.
        let tahne = self.otevreny.as_ref().is_some_and(|o| o.tah.is_some());
        let znovu = self
            .osa
            .pas
            .get(&i)
            .is_none_or(|z| z.klic != klic && !tahne);
        if znovu && *nahrano < NAHRAT_NAJEDNOU {
            if let Some(maly) = self.stroj.maly(i) {
                match self.osa.pas.get_mut(&i) {
                    Some(z) if Arc::ptr_eq(&z.maly, &maly) => z.klic = klic,
                    stara => {
                        *nahrano += 1;
                        let o = egui::ColorImage::from_rgba_unmultiplied(
                            [maly.sirka as usize, maly.vyska as usize],
                            &maly.data,
                        );
                        match stara {
                            Some(z) => {
                                z.textura.set(o, egui::TextureOptions::LINEAR);
                                z.maly = maly;
                                z.klic = klic;
                            }
                            None => {
                                let textura = self.ctx.load_texture(
                                    format!("pas-{i}"),
                                    o,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.osa.pas.insert(
                                    i,
                                    Zmensenina {
                                        textura,
                                        maly,
                                        klic,
                                        pouzito: tik,
                                    },
                                );
                            }
                        }
                    }
                }
            } else if let Some(z) = self.osa.pas.get_mut(&i) {
                z.klic = klic;
            }
        } else if znovu {
            self.obnov_prubeh(0.);
        }
        let z = self.osa.pas.get_mut(&i)?;
        z.pouzito = tik;
        Some((z.textura.id(), z.textura.resolution_vec2()))
    }

    fn pas_ui(&mut self, ui: &mut Ui, r: Rect, m: &Meritko, n: usize) {
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 4., POLE);
        text(
            ui.painter(),
            pos2(r.left() - ZLAB + OKRAJ, r.center().y),
            Align2::LEFT_CENTER,
            jadro::t!("Snímky", "Frames"),
            pismo(11.),
            TEXT2,
        );
        let pomer = self
            .rozmery(false)
            .map_or(1.5, |v| v.x / v.y)
            .clamp(0.5, 2.4);
        let krok = ((r.height() * pomer / m.ppf()).ceil() as usize).max(1);
        let mut nahrano = 0;
        let rozsah = m.rozsah(n);
        let mut k = rozsah.start / krok * krok;
        while k < rozsah.end {
            let c = Rect::from_x_y_ranges(
                m.x(k as f64)..=m.x((k + krok).min(n) as f64) - 1.,
                r.y_range(),
            );
            if c.width() > 0.5 {
                match self.zmensenina(k, &mut nahrano) {
                    Some((t, v)) => {
                        // Výřez ze středu, aby se zmenšenina nedeformovala.
                        let (a, b) = (c.width() / c.height(), v.x / v.y);
                        let uv = if a > b {
                            Rect::from_center_size(pos2(0.5, 0.5), vec2(1., b / a))
                        } else {
                            Rect::from_center_size(pos2(0.5, 0.5), vec2(a / b, 1.))
                        };
                        p.image(t, c, uv, Color32::WHITE);
                    }
                    None => {
                        p.rect_filled(c, 0., PRVEK);
                    }
                }
            }
            k += krok;
        }
        // Vynechané snímky červeně. Sousední se kreslí jako jeden úsek, aby byl vidět
        // i při oddálení.
        if let Some(q) = self.projekt() {
            let zavoj = Color32::from_rgba_unmultiplied(CHYBA.r(), CHYBA.g(), CHYBA.b(), 140);
            let mut i = rozsah.start;
            while i < rozsah.end {
                if !q.snimky[i].vynechan {
                    i += 1;
                    continue;
                }
                let od = i;
                while i < rozsah.end && q.snimky[i].vynechan {
                    i += 1;
                }
                let (a, b) = (m.x(od as f64), m.x(i as f64));
                let c = Rect::from_x_y_ranges(a..=b.max(a + 2.), r.y_range());
                p.rect_filled(c, 0., zavoj);
                p.rect_filled(
                    Rect::from_x_y_ranges(c.x_range(), r.bottom() - 3.0..=r.bottom()),
                    0.,
                    CHYBA,
                );
                if m.ppf() > 24. {
                    for k in od..i {
                        let stred = pos2(m.stred(k), r.center().y);
                        p.circle_filled(stred, 11., POLE);
                        ikony::kresli(&p, stred, Ikona::Preskocit, CHYBA);
                    }
                }
            }
        }
        let podezrele = self.projekt().map_or(vec![], |q| q.podezrele());
        for i in rozsah {
            let podezrely = podezrele.binary_search(&i).is_ok();
            let vytvoreny = self
                .projekt()
                .is_some_and(|q| q.snimky[i].dopocet.is_some() && !q.snimky[i].vynechan);
            let vadny = matches!(self.stroj.stav(i), StavSnimku::Vadny(_));
            if vadny || vytvoreny || podezrely {
                let x = m.stred(i);
                p.rect_filled(
                    Rect::from_x_y_ranges(
                        x - (m.ppf() / 2.).max(1.)..=x + (m.ppf() / 2.).max(1.),
                        r.bottom() - 4.0..=r.bottom(),
                    ),
                    0.,
                    if vadny {
                        CHYBA
                    } else if podezrely {
                        VAROVANI
                    } else {
                        MODRA_SVETLA
                    },
                );
            }
            if podezrely && !vadny && m.ppf() > 24. {
                let stred = pos2(m.stred(i), r.center().y);
                p.circle_filled(stred, 11., POLE);
                ikony::kresli(&p, stred, Ikona::Varovani, VAROVANI);
            }
        }
        if self.osa.pas.len() > PAMET_PASU {
            let mut v: Vec<_> = self.osa.pas.iter().map(|(i, z)| (z.pouzito, *i)).collect();
            v.sort_unstable();
            for (_, i) in &v[..v.len() - PAMET_PASU * 3 / 4] {
                self.osa.pas.remove(i);
            }
        }
    }

    fn tabulka(&mut self, ui: &mut Ui, r: Rect, n: usize) {
        // Název, šířka jako podíl a zda je hodnota číselná a patří vpravo.
        let sloupce: [(&str, f32, bool); 9] = [
            (jadro::t!("Snímek", "Frame"), 0.075, true),
            (jadro::t!("Název", "Name"), 0.21, false),
            (jadro::t!("Čas", "Time"), 0.10, true),
            (jadro::t!("Závěrka", "Shutter"), 0.105, true),
            (jadro::t!("Clona", "F-stop"), 0.08, true),
            ("ISO", 0.08, true),
            ("EV", 0.08, true),
            (jadro::t!("Korekce", "Adj."), 0.09, true),
            (jadro::t!("Stav", "Status"), 0.18, false),
        ];
        let l = r.left() + 8.;
        let w = r.width() - 24.;
        let bunky = |y: egui::Rangef| {
            let mut x = l;
            sloupce.map(|(_, s, _)| {
                let c = Rect::from_x_y_ranges(x..=x + s * w, y);
                x += s * w;
                c.shrink2(vec2(8., 0.))
            })
        };
        let hlava = Rect::from_min_size(r.min, vec2(r.width(), 26.));
        let p = ui.painter().clone();
        let pis = |p: &Painter, c: Rect, vpravo: bool, s: &str, b: Color32| {
            let (bod, k) = if vpravo {
                (c.right_center(), Align2::RIGHT_CENTER)
            } else {
                (c.left_center(), Align2::LEFT_CENTER)
            };
            text_do(p, bod, k, s, male(), b, c.width());
        };
        for ((s, _, v), c) in sloupce.iter().zip(bunky(hlava.y_range())) {
            pis(&p, c, *v, s, TEXT3);
        }
        p.hline(r.x_range(), hlava.bottom() - 0.5, Stroke::new(1., LINKA));
        let telo = Rect::from_min_max(hlava.left_bottom(), r.max - vec2(0., 4.));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("tabulka").max_rect(telo));
        u.spacing_mut().item_spacing.y = 0.;
        const H: f32 = 24.;
        let mut oblast = egui::ScrollArea::vertical().auto_shrink(false);
        if let Some(i) = self.osa.k_radku.take() {
            let id = u.make_persistent_id(egui::IdSalt::new("radky"));
            let od =
                egui::scroll_area::State::load(u.ctx(), id).map_or(0., |s| s.clamped_offset().y);
            let y = i as f32 * H;
            if y < od || y + H > od + telo.height() {
                oblast = oblast.vertical_scroll_offset((y - telo.height() / 2.).max(0.));
            }
        }
        let krivky = self.krivky.clone();
        let mut jdi = None;
        let mut vynechej = None;
        oblast
            .id_salt("radky")
            .show_rows(&mut u, H, n, |ui, radky| {
                let Some(p) = self.projekt() else { return };
                for i in radky {
                    let (c, o) =
                        ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::click());
                    let q = ui.painter();
                    let ted = i == self.pohled.snimek;
                    let vybran = self.osa.vyber.contains(&i);
                    if ted {
                        q.rect_filled(c, 0., Color32::from_rgb(35, 62, 98));
                    } else if vybran {
                        q.rect_filled(c, 0., Color32::from_rgb(30, 48, 73));
                    } else if o.hovered() {
                        q.rect_filled(c, 0., PRVEK.gamma_multiply(0.6));
                    }
                    if vybran {
                        q.rect_filled(
                            Rect::from_min_size(c.min, vec2(4., c.height())),
                            0.,
                            MODRA_SVETLA,
                        );
                    }
                    let s = &p.snimky[i];
                    let f = s.hlavni();
                    let vytvoreny = s.dopocet.is_some();
                    let nazev = if vytvoreny {
                        String::new()
                    } else {
                        crate::soubory::nazev_souboru(&f.cesta)
                    };
                    let cas = f.meta.cas.map_or("–".into(), |t| datum(t).1);
                    let zav = f.meta.zaverka.map_or("–".into(), zaverka);
                    let clona = f
                        .meta
                        .clona
                        .filter(|x| *x > 0.)
                        .map_or("–".into(), |x| format!("f/{}", cislo(x, 1)));
                    let iso = f.meta.iso.map_or("–".into(), |x| cislo(x, 0));
                    let ev = f.meta.ev().map_or("–".into(), |x| cislo(x, 1));
                    let kor = p
                        .korekce
                        .get(i)
                        .map_or("–".into(), |k| se_znamenkem(k.ev() as f64, 2));
                    let mut stav: Vec<String> = vec![];
                    let mut barva = TEXT2;
                    if vytvoreny {
                        stav.push(jadro::t!("vytvořený", "created").into());
                    }
                    match self.stroj.stav(i) {
                        StavSnimku::Vadny(_) => {
                            stav.push(jadro::t!("Vadný", "Unreadable").into());
                            barva = CHYBA;
                        }
                        StavSnimku::Ceka => {
                            stav.push(jadro::t!("Čeká na náhled", "Awaiting preview").into())
                        }
                        StavSnimku::Pripraven => {}
                    }
                    if s.vynechan {
                        stav.push(jadro::t!("Vynechaný", "Skipped").into());
                        barva = VAROVANI;
                    }
                    if p.klice.contains_key(&i) {
                        stav.push(jadro::t!("Záchytná fotka", "Keyframe").into());
                    }
                    if !vytvoreny && s.je_hdr() {
                        stav.push(format!("HDR {}", s.fotky.len()));
                    }
                    if krivky.skoky.contains(&i) {
                        stav.push(jadro::t!("Skok expozice", "Exposure jump").into());
                    }
                    if krivky.nejiste.contains(&i) {
                        stav.push(jadro::t!("Nejisté měření", "Uncertain reading").into());
                        barva = VAROVANI;
                    }
                    let cislo_ = (i + 1).to_string();
                    let stav = if stav.is_empty() {
                        jadro::t!("V pořádku", "OK").into()
                    } else {
                        stav.join(", ")
                    };
                    let hodnoty: [&str; 9] = if vytvoreny {
                        [cislo_.as_str(), "", &cas, "", "", "", "", &kor, &stav]
                    } else {
                        [&cislo_, &nazev, &cas, &zav, &clona, &iso, &ev, &kor, &stav]
                    };
                    for (k, (h, b)) in hodnoty.into_iter().zip(bunky(c.y_range())).enumerate() {
                        pis(
                            q,
                            b,
                            sloupce[k].2,
                            h,
                            if k == 8 {
                                barva
                            } else if k == 1 || ted {
                                TEXT
                            } else {
                                TEXT2
                            },
                        );
                    }
                    o.widget_info(|| {
                        WidgetInfo::selected(
                            Role::Row,
                            true,
                            vybran,
                            jadro::tf!(
                                "Snímek {cislo_}, {nazev}, {stav}",
                                "Frame {cislo_}, {nazev}, {stav}"
                            ),
                        )
                    });
                    if o.clicked() {
                        jdi = Some(i);
                    }
                    o.context_menu(|ui| {
                        vynechej = nabidka_snimku(ui, p, i, &self.osa.vyber);
                    });
                }
            });
        let klavesy = self.osa.klavesy_stisku(ui);
        if let Some(i) = jdi {
            let i = self.osa.klepni(i, self.pohled.snimek, klavesy);
            self.jdi(i);
            self.osa.k_radku = None;
        }
        if let Some(akce) = vynechej {
            self.proved_akci_snimku(akce);
        }
    }
}

/// Řádek místní nabídky.
pub fn polozka(ui: &mut Ui, s: &str) -> bool {
    radek_nabidky(ui, s).clicked()
}

pub(crate) fn radek_nabidky(ui: &mut Ui, s: &str) -> egui::Response {
    let (r, o) = ui.allocate_exact_size(vec2(ui.available_width(), RADEK), Sense::click());
    if o.hovered() {
        ui.painter().rect_filled(r, 5., PRVEK_NAD);
    }
    text(
        ui.painter(),
        pos2(r.left() + 10., r.center().y),
        Align2::LEFT_CENTER,
        s,
        zaklad(),
        if ui.is_enabled() { TEXT } else { TEXT2 },
    );
    o.widget_info(|| WidgetInfo::labeled(Role::MenuItem, ui.is_enabled(), s));
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dlouha_krivka_ma_malo_bodu_a_zachova_spicky() {
        let mut v = vec![0f32; 5000];
        v[2500] = 3.;
        v[100] = f32::NAN;
        let m = Meritko {
            r: Rect::from_min_size(Pos2::ZERO, vec2(700., 100.)),
            od: 0.,
            n: 5000.,
        };
        let c = krivka(&v, &m, 5000, |v| v);
        assert_eq!(c.len(), 2);
        let bodu: usize = c.iter().map(Vec::len).sum();
        assert!(bodu < 1200, "{bodu}");
        assert!(c.iter().flatten().any(|p| p.y == 3.));
        assert_eq!(m.snimek(m.stred(1234), 5000), 1234);
    }
}

#[test]
fn vzorove_vyber_drzi_kotvu_a_prvni_klik_nepridava_aktualni() {
    use egui::Modifiers;
    let mut osa = Osa::default();
    osa.klepni(6, 0, Modifiers::COMMAND);
    assert_eq!(osa.vyber, BTreeSet::from([6]));
    osa.klepni(2, 6, Modifiers::COMMAND);
    assert_eq!(osa.vyber, BTreeSet::from([2, 6]));
    assert_eq!(osa.klepni(6, 2, Modifiers::COMMAND), 2);
    osa.klepni(4, 2, Modifiers::SHIFT);
    assert_eq!(osa.vyber, BTreeSet::from([4, 5, 6]));
    osa.klepni(7, 4, Modifiers::SHIFT);
    assert_eq!(osa.vyber, BTreeSet::from([6, 7]));
    osa.klepni(3, 7, Modifiers::NONE);
    assert!(osa.vyber.is_empty());
}

#[test]
fn vzorove_vynechani_nesouvisleho_vyberu_ponecha_snimek() {
    let snimek = jadro::Snimek {
        fotky: vec![],
        reference: 0,
        vynechan: false,
        jen_reference: false,
        dopocet: None,
        podezrely: None,
    };
    let mut p = Projekt::novy("test", vec![snimek; 3]);
    let vyber = BTreeSet::from([0, 2]);
    assert!(lze_zmenit_vyber(&p, &vyber, true));
    assert!(!lze_zmenit_vyber(&p, &vyber, false));
    p.snimky[1].vynechan = true;
    assert!(!lze_zmenit_vyber(&p, &vyber, true));
    p.snimky[0].vynechan = true;
    assert!(lze_zmenit_vyber(&p, &vyber, false));
}
