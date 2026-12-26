//! Náhled fotografie: textura ze stroje, zvětšení a posun, měřené oblasti a ořez.
use crate::aplikace::{Aplikace, Krok};
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureId, Ui, Vec2, pos2, vec2,
};
use jadro::Oblast;
use stroj::{Rezim, StavSnimku};

const LISTA_NAHLEDU: f32 = 40.;

/// Snímek pro návrat z ořezu a zvolený poměr stran.
#[derive(Clone, Debug, PartialEq)]
pub struct Orez {
    pub snimek: usize,
    pub pomer: Pomer,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pomer {
    Volny,
    Puvodni,
    P(u32, u32),
}
impl Pomer {
    pub const VSE: Pomery = Pomery;
    /// Šířka ku výšce v podílech celého obrazu o rozměrech `cely`.
    pub fn podil(self, cely: Vec2) -> Option<f32> {
        match self {
            Self::Volny => None,
            Self::Puvodni => Some(1.),
            Self::P(a, b) => Some(a as f32 / b as f32 * cely.y / cely.x),
        }
    }
}

pub struct Pomery;

impl Pomery {
    pub fn chunks(self, n: usize) -> std::slice::Chunks<'static, (Pomer, &'static str)> {
        let pomery: &'static [(Pomer, &str)] = jadro::t!(
            &[
                (Pomer::Volny, "Volný"),
                (Pomer::Puvodni, "Původní"),
                (Pomer::P(16, 9), "16 : 9"),
                (Pomer::P(4, 3), "4 : 3"),
                (Pomer::P(1, 1), "1 : 1"),
                (Pomer::P(9, 16), "9 : 16"),
                (Pomer::P(21, 9), "21 : 9"),
            ],
            &[
                (Pomer::Volny, "Free"),
                (Pomer::Puvodni, "Original"),
                (Pomer::P(16, 9), "16 : 9"),
                (Pomer::P(4, 3), "4 : 3"),
                (Pomer::P(1, 1), "1 : 1"),
                (Pomer::P(9, 16), "9 : 16"),
                (Pomer::P(21, 9), "21 : 9"),
            ],
        );
        pomery.chunks(n)
    }
}

#[derive(Default)]
pub struct Nahled {
    id: Option<TextureId>,
    textura: Option<wgpu::Texture>,
    klic: Option<(usize, Rezim, u32, u64, u64)>,
    /// Snímek a režim, který textura skutečně ukazuje.
    ukazuje: Option<(usize, Rezim)>,
    docasny: bool,
    nova_oblast: Option<Pos2>,
    pub(crate) skvrna: Option<usize>,
    /// Poloha obrázku na obrazovce, pro testy.
    pub obraz: Option<Rect>,
    /// Textury před a po, snímek, revize a zda jde o menší obraz z přehrávání.
    dvojice: Option<([TextureId; 2], usize, u64, bool)>,
}
impl Nahled {
    pub(crate) fn uvolni_porovnani(&mut self, rs: Option<&eframe::egui_wgpu::RenderState>) {
        if let Some((ids, ..)) = self.dvojice.take()
            && let Some(rs) = rs
        {
            let mut r = rs.renderer.write();
            for id in ids {
                r.free_texture(&id);
            }
        }
    }

    pub fn zapomen(&mut self) {
        self.skvrna = None;
        self.klic = None;
        self.ukazuje = None;
        self.textura = None;
    }
}

/// Oblast se stejnými úhlopříčnými rohy v rozumném pořadí a uvnitř obrazu.
fn srovnej([a, b, c, d]: Oblast) -> Oblast {
    let f = |x: f32| x.clamp(0., 1.);
    [f(a.min(c)), f(b.min(d)), f(a.max(c)), f(b.max(d))]
}

/// Tažení obdélníku za úchyt. `ux`, `uy` jsou −1 levý/horní, 0 žádný, 1 pravý/dolní okraj.
/// `pomer` je šířka ku výšce v podílech obrazu.
pub fn tahni(o: Oblast, ux: i8, uy: i8, bod: Pos2, pomer: Option<f32>) -> Oblast {
    const MIN: f32 = 0.05;
    let [mut l, mut t, mut r, mut b] = o;
    let (x, y) = (bod.x.clamp(0., 1.), bod.y.clamp(0., 1.));
    match ux {
        -1 => l = x.min(r - MIN),
        1 => r = x.max(l + MIN),
        _ => {}
    }
    match uy {
        -1 => t = y.min(b - MIN),
        1 => b = y.max(t + MIN),
        _ => {}
    }
    let Some(k) = pomer else { return [l, t, r, b] };
    // Protilehlý roh zůstává, druhý rozměr se dopočítá a obojí se vejde do obrazu.
    let (cx, cy) = ((o[0] + o[2]) / 2., (o[1] + o[3]) / 2.);
    let misto = |u: i8, od: f32, do_: f32, c: f32| match u {
        -1 => do_,
        1 => 1. - od,
        _ => 2. * c.min(1. - c),
    };
    let (max_w, max_h) = (misto(ux, l, r, cx), misto(uy, t, b, cy));
    let mut w = if ux == 0 {
        (b - t) * k
    } else if uy == 0 {
        r - l
    } else {
        (r - l).max((b - t) * k)
    };
    w = w.min(max_w).min(max_h * k).max(MIN.max(MIN * k));
    let h = w / k;
    let rozsah = |u: i8, od: f32, do_: f32, c: f32, d: f32| match u {
        -1 => (do_ - d, do_),
        1 => (od, od + d),
        _ => (c - d / 2., c + d / 2.),
    };
    let (l, r) = rozsah(ux, l, r, cx, w);
    let (t, b) = rozsah(uy, t, b, cy, h);
    [l, t, r, b]
}
/// Největší obdélník s daným poměrem kolem středu současného ořezu.
pub fn s_pomerem(o: Oblast, k: f32) -> Oblast {
    let (w, h) = (o[2] - o[0], o[3] - o[1]);
    let (w, h) = if w / h > k { (h * k, h) } else { (w, w / k) };
    let (cx, cy) = ((o[0] + o[2]) / 2., (o[1] + o[3]) / 2.);
    [cx - w / 2., cy - h / 2., cx + w / 2., cy + h / 2.]
}
fn posun([l, t, r, b]: Oblast, d: Vec2) -> Oblast {
    let (x, y) = (d.x.clamp(-l, 1. - r), d.y.clamp(-t, 1. - b));
    [l + x, t + y, r + x, b + y]
}
/// Čtvrtotáčka. Ořez i měřené oblasti zůstanou na stejném místě fotografie.
pub fn otoc(p: &mut jadro::Projekt, vpravo: bool) {
    let f = |[l, t, r, b]: Oblast| {
        if vpravo {
            [1. - b, l, 1. - t, r]
        } else {
            [t, 1. - r, b, 1. - l]
        }
    };
    p.geometrie.ctvrtky = (p.geometrie.ctvrtky + if vpravo { 1 } else { 3 }) % 4;
    p.geometrie.orez = f(p.geometrie.orez);
    for o in &mut p.deflicker.oblasti {
        *o = f(*o);
    }
}

fn ztmav_okraje(q: &Painter, obraz: Rect, r: Rect) {
    let tma = Color32::from_black_alpha(150);
    for c in [
        Rect::from_min_max(obraz.min, pos2(obraz.right(), r.top())),
        Rect::from_min_max(pos2(obraz.left(), r.bottom()), obraz.max),
        Rect::from_min_max(pos2(obraz.left(), r.top()), r.left_bottom()),
        Rect::from_min_max(r.right_top(), pos2(obraz.right(), r.bottom())),
    ] {
        q.rect_filled(c, 0., tma);
    }
}

/// Stejně jako stroj::export::geometrie řežeme po otočení. Náhled
/// už obsahuje projektový ořez, ale nemá otočení přidané při exportu.
fn vyrez_exportu(obraz: Rect, velikost: Vec2, e: &jadro::NastaveniExportu) -> Option<Rect> {
    let (w, h) = e.cil.pevne_rozmery()?;
    let otoceni = e.otoceni % 4;
    let v = if otoceni % 2 == 1 {
        velikost.yx()
    } else {
        velikost
    };
    let pomer = w as f32 / h as f32;
    let (osa, podil) = if v.x > v.y * pomer {
        (0, v.y * pomer / v.x)
    } else {
        (1, v.x / (v.y * pomer))
    };
    if !(0. ..1.).contains(&podil) {
        return None;
    }
    let posun = if e.posun.is_finite() {
        e.posun.clamp(0., 1.)
    } else {
        0.5
    };
    let mut o = [0., 0., 1., 1.];
    o[osa] = (1. - podil) * posun;
    o[osa + 2] = o[osa] + podil;
    for _ in 0..otoceni {
        let [l, t, r, b] = o;
        o = [t, 1. - r, b, 1. - l];
    }
    Some(Rect::from_min_max(
        obraz.lerp_inside(vec2(o[0], o[1])),
        obraz.lerp_inside(vec2(o[2], o[3])),
    ))
}

const UCHYTY: [(i8, i8); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, -1),
    (1, 1),
    (-1, 1),
];
/// Obdélník s úchyty nad obrázkem. Vrací novou podobu a zda se na něj kleplo.
fn upravitelny(
    ui: &mut Ui,
    id: Id,
    obraz: Rect,
    o: Oblast,
    pomer: Option<f32>,
    uchyty: bool,
) -> (Option<Oblast>, bool) {
    let na_obraz = |x: f32, y: f32| obraz.min + vec2(x, y) * obraz.size();
    let r = Rect::from_min_max(na_obraz(o[0], o[1]), na_obraz(o[2], o[3]));
    let mut nova = None;
    let telo = ui.interact(r, id, Sense::click_and_drag());
    let mut kleplo = telo.clicked() || telo.drag_started();
    if telo.dragged() {
        nova = Some(posun(o, telo.drag_delta() / obraz.size()));
    }
    telo.on_hover_and_drag_cursor(CursorIcon::Move);
    if uchyty {
        for (k, (ux, uy)) in UCHYTY.into_iter().enumerate() {
            let c = pos2(
                [r.left(), r.center().x, r.right()][(ux + 1) as usize],
                [r.top(), r.center().y, r.bottom()][(uy + 1) as usize],
            );
            let v = vec2(
                if ux == 0 {
                    (r.width() - 20.).max(8.)
                } else {
                    16.
                },
                if uy == 0 {
                    (r.height() - 20.).max(8.)
                } else {
                    16.
                },
            );
            let h = ui.interact(Rect::from_center_size(c, v), id.with(k), Sense::drag());
            if h.dragged()
                && let Some(b) = h.interact_pointer_pos()
            {
                let b = (b - obraz.min) / obraz.size();
                nova = Some(tahni(o, ux, uy, b.to_pos2(), pomer));
                kleplo = true;
            }
            h.on_hover_and_drag_cursor(match (ux, uy) {
                (0, _) => CursorIcon::ResizeVertical,
                (_, 0) => CursorIcon::ResizeHorizontal,
                (a, b) if a == b => CursorIcon::ResizeNwSe,
                _ => CursorIcon::ResizeNeSw,
            });
        }
    }
    (nova, kleplo)
}
fn kresli_uchyty(p: &Painter, r: Rect) {
    for c in [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ] {
        p.rect(
            Rect::from_center_size(c, Vec2::splat(9.)),
            2.,
            Color32::WHITE,
            Stroke::new(1., Color32::from_black_alpha(140)),
            StrokeKind::Outside,
        );
    }
}

impl Aplikace {
    /// Rozměry zobrazeného výsledku ve skutečných bodech fotografie.
    pub fn rozmery(&self, bez_orezu: bool) -> Option<Vec2> {
        let p = self.projekt()?;
        let m = &p.snimky.get(self.pohled.snimek)?.hlavni().meta;
        if m.sirka == 0 || m.vyska == 0 {
            let t = self.nahled.textura.as_ref()?;
            return Some(vec2(t.width() as f32, t.height() as f32));
        }
        let mut v = vec2(m.sirka as f32, m.vyska as f32);
        if p.geometrie.ctvrtky % 2 == 1 {
            v = v.yx();
        }
        if !bez_orezu {
            let [l, t, r, b] = p.geometrie.orez;
            v = vec2(v.x * (r - l), v.y * (b - t));
        }
        Some(v)
    }

    fn textura(&mut self, rezim: Rezim, max: u32) {
        let i = self.pohled.snimek;
        let (probuzeni, revize) = self.klic_obrazu();
        // Dočasný náhled se ptá znovu po každém probuzení, hotový jen po změně.
        let klic = (
            i,
            rezim,
            max,
            revize,
            if self.nahled.docasny { probuzeni } else { 0 },
        );
        if self.nahled.klic == Some(klic) {
            return;
        }
        let Some(rs) = &self.rs else { return };
        match self.stroj.nahled(i, rezim, max) {
            Some(n) => {
                let pohled = n.textura.create_view(&Default::default());
                let mut r = rs.renderer.write();
                // Stejné číslo textury se jen přesměruje, stará se uvolní po dokreslení.
                match self.nahled.id {
                    Some(id) => r.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &pohled,
                        wgpu::FilterMode::Linear,
                        id,
                    ),
                    None => {
                        self.nahled.id = Some(r.register_native_texture(
                            &rs.device,
                            &pohled,
                            wgpu::FilterMode::Linear,
                        ))
                    }
                }
                drop(r);
                self.nahled.textura = Some(n.textura);
                self.nahled.ukazuje = Some((i, rezim));
                self.nahled.docasny = n.docasny;
                self.nahled.klic =
                    Some((i, rezim, max, revize, if n.docasny { probuzeni } else { 0 }));
            }
            None => {
                self.nahled.docasny = true;
                self.nahled.klic = None;
            }
        }
        if self.nahled.docasny {
            self.obnov_prubeh(0.1);
        }
    }

    pub(crate) fn hraj_porovnani(&mut self, od: f64, fps: f64, n: usize) {
        let i = self.pohled.snimek;
        let cas = self.cas();
        let hotovo = self
            .nahled
            .dvojice
            .is_some_and(|(_, j, revize, _)| j == i && revize == self.klic_obrazu().1)
            || matches!(self.stroj.stav(i), StavSnimku::Vadny(_));
        if hotovo && cas - od >= 1. / fps {
            if let Some(j) = (1..=n)
                .map(|d| (i + d) % n)
                .find(|&j| self.projekt().is_some_and(|p| !p.snimky[j].vynechan))
            {
                self.pohled.snimek = j;
                // Bez zpoždění drží přesný rytmus, jinak pokračuje od teď.
                let dalsi = od + 1. / fps;
                let od = if cas - dalsi > 1. / fps { cas } else { dalsi };
                self.pohled.hraje = Some((od, j));
                self.osa.ukaz(&mut self.pohled, n);
            } else {
                self.pohled.hraje = None;
            }
        }
        self.ctx.request_repaint_after_secs((1. / fps) as f32 / 2.);
    }

    fn obraz_porovnani(&mut self, ui: &mut Ui, plocha: Rect, obraz: Rect, max: u32) {
        let i = self.pohled.snimek;
        let revize = self.klic_obrazu().1;
        let hraje = self.pohled.hraje.is_some();
        if !self
            .nahled
            .dvojice
            .is_some_and(|(_, j, r, maly)| (j, r) == (i, revize) && (hraje || !maly))
            && let Some(rs) = &self.rs
        {
            let pred = self
                .stroj
                .nahled_pro_porovnani(i, Rezim::PredOrez, max, hraje);
            let po = self.stroj.nahled_pro_porovnani(i, Rezim::Po, max, hraje);
            if let (Some(pred), Some(po)) = (pred, po) {
                let mut renderer = rs.renderer.write();
                let mut n = 0;
                let ids = [pred, po].map(|nahled| {
                    let pohled = nahled.textura.create_view(&Default::default());
                    let filtr = wgpu::FilterMode::Linear;
                    let id = if let Some((ids, ..)) = self.nahled.dvojice {
                        let id = ids[n];
                        renderer
                            .update_egui_texture_from_wgpu_texture(&rs.device, &pohled, filtr, id);
                        id
                    } else {
                        renderer.register_native_texture(&rs.device, &pohled, filtr)
                    };
                    n += 1;
                    id
                });
                self.nahled.dvojice = Some((ids, i, revize, hraje));
            } else {
                self.obnov_prubeh(0.1);
            }
        }

        let videt = obraz.intersect(plocha);
        if !videt.is_positive() {
            return;
        }
        let Some(porovnani) = &mut self.pohled.porovnani else {
            return;
        };
        let x = |poloha| egui::lerp(videt.x_range(), poloha);
        let hit = Rect::from_min_max(
            pos2(x(porovnani.poloha()) - 12., videt.top()),
            pos2(x(porovnani.poloha()) + 12., videt.bottom()),
        );
        let tah = ui
            .interact(hit, ui.scope_id().with("cara_porovnani"), Sense::drag())
            .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
        if tah.dragged()
            && let Some(mys) = tah.interact_pointer_pos()
        {
            porovnani.posun_carou((mys.x - videt.left()) / videt.width());
        }
        let x = x(porovnani.poloha());
        let p = ui.painter().with_clip_rect(videt);
        if let Some((ids, j, r, _)) = self.nahled.dvojice
            && r == revize
            && (i == j || self.pohled.hraje.is_some())
        {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            for (id, (l, r)) in ids.into_iter().zip([(videt.left(), x), (x, videt.right())]) {
                if r > l {
                    p.with_clip_rect(Rect::from_min_max(
                        pos2(l, videt.top()),
                        pos2(r, videt.bottom()),
                    ))
                    .image(id, obraz, uv, Color32::WHITE);
                }
            }
        } else {
            p.rect_filled(videt, 0., PLATNO);
            ui.put(
                Rect::from_center_size(videt.center(), Vec2::splat(24.)),
                egui::Spinner::new().size(24.).color(TEXT2),
            );
        }
        let cara = x.clamp(
            videt.left() + 0.5,
            (videt.right() - 0.5).max(videt.left() + 0.5),
        );
        p.vline(cara, videt.y_range(), Stroke::new(2., Color32::WHITE));
        let stred = pos2(x, videt.center().y);
        let uchyt = ui.painter().with_clip_rect(plocha);
        uchyt.circle_filled(stred, 11., Color32::WHITE);
        for dx in [-2., 2.] {
            uchyt.vline(
                x + dx,
                stred.y - 4. ..=stred.y + 4.,
                Stroke::new(1.5, PLATNO),
            );
        }
        for (okraj, zarovnani, popis) in [
            (
                videt.left() + 8.,
                Align2::LEFT_TOP,
                jadro::t!("Před", "Before"),
            ),
            (
                videt.right() - 8.,
                Align2::RIGHT_TOP,
                jadro::t!("Po", "After"),
            ),
        ] {
            let bod = pos2(okraj, videt.top() + 8.);
            let galley = p.layout_no_wrap(popis.to_owned(), tucne(13.), Color32::WHITE);
            let r = zarovnani.anchor_size(bod, galley.size());
            p.rect_filled(r.expand2(vec2(5., 3.)), 4., Color32::from_black_alpha(180));
            p.galley(r.min, galley, Color32::WHITE);
        }
    }

    pub fn nahled_ui(&mut self, ui: &mut Ui) {
        let cele = ui.max_rect();
        let lista = Rect::from_min_size(cele.min, vec2(cele.width(), LISTA_NAHLEDU));
        ui.painter().rect_filled(lista, 0., PANEL);
        ui.painter().hline(
            lista.x_range(),
            lista.bottom() - 0.5,
            Stroke::new(1., LINKA),
        );
        let plocha = Rect::from_min_max(pos2(cele.left(), lista.bottom()), cele.max);
        self.lista_nahledu(ui, lista);
        let porovnani = self.pohled.porovnani.is_some();
        if !porovnani {
            self.over_nastroj();
        }

        let orezava = self.pohled.orez.is_some();
        let rezim = if orezava {
            Rezim::BezOrezu
        } else if self.pohled.pred {
            Rezim::Pred
        } else {
            Rezim::Po
        };
        let ppp = ui.ctx().pixels_per_point();
        let Some(v) = self.rozmery(orezava) else {
            self.textura(if porovnani { Rezim::Po } else { rezim }, 2048);
            if let StavSnimku::Vadny(duvod) = self.stroj.stav(self.pohled.snimek) {
                self.vadny(ui, plocha, &duvod);
            }
            self.stitek_vytvoreneho(ui, plocha, plocha.left() + 12.);
            return;
        };
        let vejde = ((plocha.width() - 32.) / v.x)
            .min((plocha.height() - 32.) / v.y)
            .max(1e-4);
        let bodu = if self.pohled.meritko == 0. || orezava {
            vejde
        } else {
            self.pohled.meritko / ppp
        };

        // Kolečko a gesta.
        let o = ui.interact(
            plocha,
            ui.scope_id().with("platno"),
            Sense::click_and_drag(),
        );
        let mut velikost = v * bodu;
        let stred = |a: &Self, vel: Vec2| {
            let s = |c: f32, v: f32, p: f32| {
                if v <= p {
                    0.5
                } else {
                    c.clamp(p / v / 2., 1. - p / v / 2.)
                }
            };
            vec2(
                s(a.pohled.stred.x, vel.x, plocha.width()),
                s(a.pohled.stred.y, vel.y, plocha.height()),
            )
        };
        self.pohled.stred = stred(self, velikost);
        let obraz_od = |a: &Self, vel: Vec2| {
            let r = Rect::from_min_size(plocha.center() - a.pohled.stred * vel, vel);
            let k = |x: f32| (x * ppp).round() / ppp;
            Rect::from_min_size(pos2(k(r.min.x), k(r.min.y)), vel)
        };
        let mut obraz = obraz_od(self, velikost);
        if !orezava && let Some(mys) = o.hover_pos() {
            let (zoom, kolo) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
            let prepnout = o.double_clicked() && self.pohled.krok != Krok::Deflicker;
            if zoom != 1. || prepnout {
                let pod = (mys - obraz.min) / velikost;
                let novy = if prepnout {
                    if self.pohled.meritko == 0. { 1. } else { 0. }
                } else {
                    let m = bodu * ppp * zoom;
                    if m <= vejde * ppp { 0. } else { m.min(4.) }
                };
                self.pohled.meritko = novy;
                velikost = v * if novy == 0. { vejde } else { novy / ppp };
                self.pohled.stred = pod - (mys - plocha.center()) / velikost;
                self.pohled.stred = stred(self, velikost);
                obraz = obraz_od(self, velikost);
            } else if kolo != Vec2::ZERO && self.pohled.meritko != 0. {
                self.pohled.stred -= kolo / velikost;
                self.pohled.stred = stred(self, velikost);
                obraz = obraz_od(self, velikost);
            }
        }
        let blikani = self.pohled.krok == Krok::Deflicker && !self.pohled.asistent && !orezava;
        let nebe = blikani && self.projekt().is_some_and(|p| p.deflicker.nebe);
        let kresli_oblast = blikani && !nebe;
        let tah_nastroje = !porovnani && self.obsluz_nastroj(ui, &o, obraz);
        if o.dragged() && !tah_nastroje && !kresli_oblast && self.pohled.meritko != 0. {
            self.pohled.stred -= o.drag_delta() / velikost;
            self.pohled.stred = stred(self, velikost);
            obraz = obraz_od(self, velikost);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        self.nahled.obraz = Some(obraz);

        // Potřebné rozlišení po skocích, aby změna velikosti okna nepočítala stále znovu.
        let delsi = velikost.max_elem() * ppp;
        let skutecny = v.max_elem().ceil() as u32;
        let max = if self.pohled.hraje.is_some() || self.uloha(stroj::Uloha::Export).is_some() {
            1024
        } else if self.pohled.meritko == 0. || orezava {
            ((delsi / 256.).ceil() as u32 * 256).clamp(512, 2048)
        } else {
            ((delsi / 1024.).ceil() as u32 * 1024).max(2048)
        };
        if porovnani {
            if let StavSnimku::Vadny(duvod) = self.stroj.stav(self.pohled.snimek) {
                self.vadny(ui, plocha, &duvod);
            } else {
                self.obraz_porovnani(ui, plocha, obraz, 1024);
            }
            return;
        }
        self.textura(rezim, max.min(skutecny.max(64)).min(8192));

        // Obrázek.
        let p = ui.painter().with_clip_rect(plocha);
        let stav = self.stroj.stav(self.pohled.snimek);
        let ma = self.nahled.ukazuje.is_some_and(|(i, r)| {
            (i == self.pohled.snimek && (r == Rezim::BezOrezu) == orezava)
                || self.pohled.hraje.is_some()
        });
        if let StavSnimku::Vadny(duvod) = &stav {
            let duvod = duvod.clone();
            self.vadny(ui, plocha, &duvod);
            self.stitek_vytvoreneho(ui, plocha, plocha.left() + 12.);
            return;
        }
        if ma && let Some(id) = self.nahled.id {
            p.image(
                id,
                obraz,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            if self.pohled.prepaly
                && let (Some(t), Some(rs)) = (&self.nahled.textura, &self.rs)
            {
                let videt = obraz.intersect(plocha);
                if videt.is_positive() {
                    p.add(crate::prepaly::tvar(t, rs.target_format, obraz, videt));
                }
            }
        } else {
            p.rect_filled(obraz.intersect(plocha), 0., Color32::from_rgb(30, 30, 30));
            let r = Rect::from_center_size(plocha.center(), Vec2::splat(24.));
            if self.setri_cpu() {
                p.circle_stroke(r.center(), 10., egui::Stroke::new(2., TEXT2));
            } else {
                ui.put(r, egui::Spinner::new().size(24.).color(TEXT2));
            }
        }

        if orezava {
            self.orez_ui(ui, plocha, obraz, v);
        } else if self.pohled.krok == Krok::Export
            && let Some(projekt) = self.projekt()
            && let Some(r) = vyrez_exportu(obraz, v, &projekt.export)
        {
            let q = p.with_clip_rect(plocha);
            ztmav_okraje(&q, obraz, r);
            q.rect_stroke(r, 0., Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
        } else if blikani {
            self.oblasti_ui(ui, &o, plocha, obraz);
        } else {
            self.kresli_nastroj(&p.with_clip_rect(plocha.intersect(obraz)), obraz);
        }

        // Popisky v rohu, aby bylo vždy jasné, co je vidět.
        let mut popisky: Vec<(String, Color32)> = vec![];
        if self.pohled.pred {
            popisky.push((jadro::t!("Před úpravami", "Before edits").into(), TEXT));
        }
        if self.asist.ukaz_navrh {
            popisky.push((
                jadro::t!("Návrh asistenta", "Assistant suggestion").into(),
                MODRA_SVETLA,
            ));
        }
        let vynechan = self
            .projekt()
            .and_then(|p| p.snimky.get(self.pohled.snimek))
            .is_some_and(|s| s.vynechan);
        if vynechan {
            popisky.push((
                jadro::t!("Vynechaný snímek", "Skipped frame").into(),
                VAROVANI,
            ));
        }
        let mut x = plocha.left() + 12.;
        for (s, b) in popisky {
            let w = sirka(ui, &s, male()) + 20.;
            let r = Rect::from_min_size(pos2(x, plocha.top() + 12.), vec2(w, 24.));
            p.rect_filled(r, 12., Color32::from_rgba_unmultiplied(24, 24, 22, 225));
            text(&p, r.center(), Align2::CENTER_CENTER, &s, male(), b);
            x = r.right() + 6.;
        }
        self.stitek_vytvoreneho(ui, plocha, x);
    }

    fn stitek_vytvoreneho(&mut self, ui: &mut Ui, plocha: Rect, x: f32) {
        use crate::nabidka::AkceVytvoreneho;
        let i = self.pohled.snimek;
        let Some(s) = self.projekt().and_then(|p| p.snimky.get(i)) else {
            return;
        };
        let (akce, tlacitko) = match s.dopocet {
            Some(jadro::Dopocet::Nahrada) => (
                AkceVytvoreneho::Vratit,
                jadro::t!("Vrátit původní", "Restore original"),
            ),
            Some(jadro::Dopocet::Vlozeny) => {
                (AkceVytvoreneho::Odebrat, jadro::t!("Odebrat", "Remove"))
            }
            None => return,
        };
        let popis = if self
            .stroj
            .metoda_dopoctu(i)
            .is_some_and(|(m, _)| m == stroj::Metoda::Nejblizsi)
        {
            jadro::t!(
                "Vytvořený snímek: kopie sousedního, pohyb nešel spolehlivě určit",
                "Created frame: copied from a neighbour because motion couldn’t be determined reliably"
            )
        } else {
            jadro::t!("Vytvořený snímek", "Created frame")
        };
        let tl = sirka(ui, tlacitko, zaklad()).ceil() + 24.;
        let w = (sirka(ui, popis, male()) + tl + 20.).min(plocha.width() - 24.);
        let x = x.min(plocha.right() - w - 12.);
        let r = Rect::from_min_size(pos2(x, plocha.top() + 12.), vec2(w, 24.));
        ui.painter()
            .rect_filled(r, 12., Color32::from_rgba_unmultiplied(24, 24, 22, 225));
        let popisek = Rect::from_min_max(
            pos2(r.left() + 10., r.top()),
            pos2(r.right() - tl, r.bottom()),
        );
        ui.put(
            popisek,
            egui::Label::new(egui::RichText::new(popis).font(male()).color(TEXT)).truncate(),
        )
        .on_hover_text(popis);
        let tl_r = Rect::from_min_max(pos2(r.right() - tl, r.top()), r.max);
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(tl_r));
        if Tl::nove(tlacitko)
            .druh(Druh::Tiche)
            .sirka(tl)
            .vyska(24.)
            .ukaz(&mut u)
            .clicked()
        {
            self.proved_vytvoreny(akce, i);
        }
    }

    fn lista_nahledu(&mut self, ui: &mut Ui, r: Rect) {
        let mut vpravo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(10., 0.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let u = &mut vpravo;
        u.spacing_mut().item_spacing.x = 4.;
        let mut celek = self.pohled.meritko == 0.;
        let procent = jadro::tf!(
            "{}\u{a0}%",
            "{}%",
            cislo(
                if celek {
                    100.
                } else {
                    self.pohled.meritko as f64 * 100.
                },
                0
            )
        );
        if crate::panely::prepinac_s_popisem(
            u,
            "Zvětšení",
            jadro::t!("Zvětšení", "Zoom"),
            &mut celek,
            &[(true, jadro::t!("Celek", "Fit")), (false, &procent)],
            136.,
        ) {
            self.pohled.meritko = if celek { 0. } else { 1. };
        }
        u.add_space(6.);
        if IkonaTl::nova(
            Ikona::Prepaly,
            jadro::t!(
                "Vyznačit přepaly a slité stíny",
                "Show clipped highlights and shadows"
            ),
        )
        .aktivni(self.pohled.prepaly)
        .ukaz(u)
        .clicked()
        {
            self.pohled.prepaly = !self.pohled.prepaly;
        }
        if IkonaTl::nova(
            Ikona::Porovnat,
            jadro::t!(
                "Ukázat snímek před úpravami (\\ nebo B)",
                "Show frame before edits (\\ or B)"
            ),
        )
        .aktivni(self.pohled.pred)
        .ukaz(u)
        .clicked()
        {
            self.pohled.pred = !self.pohled.pred;
        }
        if IkonaTl::nova(
            Ikona::DelenePorovnani,
            jadro::t!("Porovnání před a po", "Before and after"),
        )
        .aktivni(self.pohled.porovnani.is_some())
        .ukaz(u)
        .clicked()
        {
            if self.pohled.porovnani.is_some() {
                self.zavri_porovnani();
            } else {
                self.otevri_porovnani();
            }
        }
        if IkonaTl::nova(
            Ikona::Orez,
            jadro::t!("Ořez a narovnání", "Crop and straighten"),
        )
        .aktivni(self.pohled.orez.is_some())
        .ukaz(u)
        .clicked()
        {
            self.prepni_orez();
        }
        let konec = u.min_rect().left() - 16.;
        let Some(s) = self
            .projekt()
            .and_then(|p| p.snimky.get(self.pohled.snimek))
        else {
            return;
        };
        if s.dopocet.is_some() {
            return;
        }
        let f = s.hlavni();
        let nazev = crate::soubory::nazev_souboru(&f.cesta);
        let mut udaje = vec![];
        if let Some(t) = f.meta.zaverka {
            udaje.push(zaverka(t));
        }
        if let Some(n) = f.meta.clona.filter(|n| *n > 0.) {
            udaje.push(format!("f/{}", cislo(n, 1)));
        }
        if let Some(i) = f.meta.iso {
            udaje.push(format!("ISO\u{a0}{}", cislo(i, 0)));
        }
        if s.je_hdr() {
            udaje.push(jadro::tf!(
                "HDR z {} expozic",
                "HDR from {} exposures",
                s.fotky.len()
            ));
        }
        let p = ui.painter();
        let y = r.center().y;
        let t = text_do(
            p,
            pos2(r.left() + OKRAJ, y),
            Align2::LEFT_CENTER,
            &nazev,
            tucne(13.),
            TEXT,
            konec - r.left() - OKRAJ,
        );
        let x = t.right() + 12.;
        if konec - x > 60. {
            text_do(
                p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                &udaje.join("  ·  "),
                male(),
                TEXT2,
                konec - x,
            );
        }
    }

    pub fn prepni_orez(&mut self) {
        self.nastav_krok(Krok::Orez);
    }
    fn orez_ui(&mut self, ui: &mut Ui, plocha: Rect, obraz: Rect, cely: Vec2) {
        let (Some(n), Some(p)) = (&self.pohled.orez, self.projekt()) else {
            return;
        };
        let o = p.geometrie.orez;
        let pomer = n.pomer.podil(cely);
        let (nova, _) = upravitelny(ui, ui.scope_id().with("orez"), obraz, o, pomer, true);
        let f = |x: f32, y: f32| obraz.min + vec2(x, y) * obraz.size();
        let r = Rect::from_min_max(f(o[0], o[1]), f(o[2], o[3]));
        let q = ui.painter().with_clip_rect(plocha);
        ztmav_okraje(&q, obraz, r);
        let jemna = Stroke::new(1., Color32::from_white_alpha(70));
        for k in 1..3 {
            let t = k as f32 / 3.;
            q.vline(egui::lerp(r.x_range(), t), r.y_range(), jemna);
            q.hline(r.x_range(), egui::lerp(r.y_range(), t), jemna);
        }
        q.rect_stroke(r, 0., Stroke::new(1.5, Color32::WHITE), StrokeKind::Middle);
        kresli_uchyty(&q, r);
        let v = cely * vec2(o[2] - o[0], o[3] - o[1]);
        let s = format!(
            "{} × {}",
            cislo(v.x.round() as f64, 0),
            cislo(v.y.round() as f64, 0)
        );
        let w = sirka(ui, &s, male()) + 16.;
        let st = Rect::from_center_size(
            pos2(r.center().x, (r.bottom() - 20.).min(plocha.bottom() - 20.)),
            vec2(w, 22.),
        );
        q.rect_filled(st, 11., Color32::from_rgba_unmultiplied(24, 24, 22, 215));
        text(&q, st.center(), Align2::CENTER_CENTER, &s, male(), TEXT);
        if let Some(o) = nova {
            self.uprav(|p| p.geometrie.orez = srovnej(o));
        }
    }

    pub(crate) fn id_oblasti(&self) -> Option<egui::Id> {
        self.otevreny
            .as_ref()
            .map(|o| egui::Id::unique(("zdroj_jasu", &o.rozpracovana)))
    }

    pub(crate) fn vybrana_oblast(&self) -> bool {
        self.projekt().is_some_and(|p| {
            !p.deflicker.oblasti.is_empty()
                || self
                    .id_oblasti()
                    .is_some_and(|id| self.ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)))
        })
    }

    fn oblasti_ui(&mut self, ui: &mut Ui, platno: &egui::Response, plocha: Rect, obraz: Rect) {
        let Some(p) = self.projekt() else { return };
        let oblasti = p.deflicker.oblasti.clone();
        let q = ui.painter().with_clip_rect(plocha);
        if p.deflicker.nebe {
            if let Some(stroj::StavNebe::Nalezena(maska)) = self.stroj.stav_nebe() {
                let id = egui::Id::unique("prekryti_nebe");
                let cache = ui.data(|data| {
                    data.get_temp::<(std::sync::Arc<stroj::MaskaNebe>, egui::TextureHandle)>(id)
                });
                let textura = match cache {
                    Some((predchozi, textura)) if std::sync::Arc::ptr_eq(&predchozi, &maska) => {
                        textura
                    }
                    _ => {
                        let pixels = maska
                            .vahy
                            .iter()
                            .map(|vaha| {
                                Color32::from_rgba_unmultiplied(
                                    35,
                                    136,
                                    255,
                                    (120. * vaha.clamp(0., 1.)) as u8,
                                )
                            })
                            .collect();
                        let obraz = egui::ColorImage::new(
                            [maska.sirka as usize, maska.vyska as usize],
                            pixels,
                        );
                        let textura = ui.ctx().load_texture(
                            "maska nebe",
                            obraz,
                            egui::TextureOptions::LINEAR,
                        );
                        ui.data_mut(|data| data.insert_temp(id, (maska, textura.clone())));
                        textura
                    }
                };
                q.image(
                    textura.id(),
                    obraz,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            self.nahled.nova_oblast = None;
            return;
        }
        let na_podil = |b: Pos2| {
            ((b - obraz.min) / obraz.size())
                .to_pos2()
                .clamp(Pos2::ZERO, pos2(1., 1.))
        };
        let na_obraz = |x: f32, y: f32| obraz.min + vec2(x, y) * obraz.size();

        // Tažení mimo stávající oblasti založí novou.
        if platno.drag_started()
            && oblasti.len() < 8
            && let Some(b) = ui.input(|i| i.pointer.press_origin())
            && obraz.contains(b)
        {
            self.nahled.nova_oblast = Some(na_podil(b));
        }
        if let Some(a) = self.nahled.nova_oblast {
            if let Some(b) = platno
                .interact_pointer_pos()
                .or(ui.input(|i| i.pointer.latest_pos()))
            {
                let b = na_podil(b);
                let o = srovnej([a.x, a.y, b.x, b.y]);
                let r = Rect::from_min_max(na_obraz(o[0], o[1]), na_obraz(o[2], o[3]));
                q.rect_filled(r, 0., MODRA.gamma_multiply(0.18));
                q.rect_stroke(r, 0., Stroke::new(1.5, MODRA_SVETLA), StrokeKind::Middle);
                if !ui.input(|i| i.pointer.any_down()) {
                    self.nahled.nova_oblast = None;
                    if o[2] - o[0] >= 0.02 && o[3] - o[1] >= 0.02 {
                        self.uprav(|p| p.deflicker.oblasti.push(o));
                        self.pohled.oblast = Some(oblasti.len());
                    }
                }
            }
            return;
        }
        if platno.clicked() {
            self.pohled.oblast = None;
        }
        if platno.hovered()
            && obraz.contains(ui.input(|i| i.pointer.latest_pos()).unwrap_or_default())
        {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        let mut zmena = None;
        for (k, &o) in oblasti.iter().enumerate() {
            let vybrana = self.pohled.oblast == Some(k);
            let (nova, kleplo) =
                upravitelny(ui, ui.scope_id().with(("oblast", k)), obraz, o, None, true);
            if let Some(n) = nova {
                zmena = Some((k, n));
            }
            if kleplo {
                self.pohled.oblast = Some(k);
            }
            let r = Rect::from_min_max(na_obraz(o[0], o[1]), na_obraz(o[2], o[3]));
            // Tmavý lem pod světlou čárou je vidět na obloze i ve stínu.
            q.rect_stroke(
                r,
                0.,
                Stroke::new(3.5, Color32::from_black_alpha(110)),
                StrokeKind::Middle,
            );
            q.rect_stroke(
                r,
                0.,
                Stroke::new(
                    1.5,
                    if vybrana {
                        MODRA_SVETLA
                    } else {
                        Color32::WHITE
                    },
                ),
                StrokeKind::Middle,
            );
            let s = Rect::from_min_size(r.min + vec2(6., 6.), Vec2::splat(20.));
            q.rect_filled(
                s,
                5.,
                if vybrana {
                    MODRA
                } else {
                    Color32::from_rgba_unmultiplied(24, 24, 22, 215)
                },
            );
            text(
                &q,
                s.center(),
                Align2::CENTER_CENTER,
                &(k + 1).to_string(),
                male(),
                Color32::WHITE,
            );
            if vybrana {
                kresli_uchyty(&q, r);
                let z =
                    Rect::from_center_size(pos2(r.right() - 17., r.top() + 17.), Vec2::splat(24.));
                if r.width() > 70. && r.height() > 40. {
                    q.rect_filled(z, 6., Color32::from_rgba_unmultiplied(24, 24, 22, 215));
                    let mut c =
                        ui.new_child(egui::UiBuilder::new().id_salt(("smaz", k)).max_rect(z));
                    if IkonaTl::nova(
                        Ikona::Kos,
                        jadro::t!("Smazat oblast (Delete)", "Delete area (Delete)"),
                    )
                    .velikost(24.)
                    .ukaz(&mut c)
                    .clicked()
                    {
                        self.smaz_vybrane();
                        return;
                    }
                }
            }
        }
        if let Some((k, o)) = zmena {
            self.uprav(|p| p.deflicker.oblasti[k] = srovnej(o));
        }
    }

    /// Vadný nebo chybějící snímek: důvod a nabídka vynechání.
    fn vadny(&mut self, ui: &mut Ui, plocha: Rect, duvod: &str) {
        let i = self.pohled.snimek;
        let Some(s) = self.projekt().and_then(|p| p.snimky.get(i)) else {
            return;
        };
        let puvodni = s.dopocet.is_none();
        let (vynechan, chybi) = (
            s.vynechan,
            s.dopocet.is_none() && s.fotky.iter().any(|f| !f.cesta.exists()),
        );
        let r = Rect::from_center_size(
            plocha.center(),
            vec2((plocha.width() - 48.).min(420.), 258.),
        );
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        let (c, _) = u.allocate_exact_size(Vec2::splat(28.), Sense::hover());
        ikony::kresli(u.painter(), c.center(), Ikona::Varovani, VAROVANI);
        u.label(
            egui::RichText::new(if chybi {
                jadro::t!("Fotografie chybí", "Photo missing")
            } else {
                jadro::t!("Fotografii nejde načíst", "Couldn’t load photo")
            })
            .font(tucne(16.)),
        );
        odstavec(&mut u, duvod);
        u.add_space(4.);
        if puvodni && !vynechan {
            let lze = self
                .projekt()
                .is_some_and(|p| crate::nabidka::lze_vytvorit_nahrady(p, &[i]));
            if Tl::hlavni(jadro::t!(
                "Vytvořit ze sousedních",
                "Create from neighbours"
            ))
            .povoleno(lze)
            .ukaz(&mut u)
            .on_disabled_hover_text(crate::nabidka::bez_zdroje())
            .clicked()
            {
                self.vytvor_nahrady(&[i]);
                return;
            }
        }
        let popis = if vynechan {
            jadro::t!("Vrátit snímek do videa", "Restore frame to video")
        } else {
            jadro::t!("Vynechat snímek", "Skip frame")
        };
        if Tl::nove(popis).ukaz(&mut u).clicked() {
            self.uprav(|p| p.snimky[i].vynechan = !vynechan);
        }
        if u.push_id("zkus_znovu", |ui| {
            Tl::nove(jadro::t!("Zkusit znovu", "Try again")).ukaz(ui)
        })
        .inner
        .clicked()
        {
            self.stroj.zkus_znovu();
        }
        if chybi
            && Tl::nove(jadro::t!(
                "Najít přesunuté fotografie…",
                "Find moved photos…"
            ))
            .ukaz(&mut u)
            .clicked()
        {
            self.dialog = Some(crate::dialogy::Dialog::Chybejici);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blizko(a: Oblast, b: Oblast) {
        assert!(
            a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4),
            "{a:?} != {b:?}"
        );
    }
    #[test]
    fn tazeni_drzi_pomer_a_meze() {
        let cely = [0., 0., 1., 1.];
        blizko(tahni(cely, 1, 1, pos2(0.5, 0.4), None), [0., 0., 0.5, 0.4]);
        // Otočit obdélník naruby nejde.
        blizko(tahni(cely, 1, 0, pos2(-1., 0.), None), [0., 0., 0.05, 1.]);
        for (ux, uy) in UCHYTY {
            for b in [pos2(0.1, 0.9), pos2(0.6, 0.3), pos2(-3., 4.)] {
                for k in [0.4, 1., 1.8] {
                    let [l, t, r, d] = tahni([0.2, 0.2, 0.8, 0.8], ux, uy, b, Some(k));
                    assert!(((r - l) / (d - t) - k).abs() < 1e-3, "{ux} {uy} {b} {k}");
                    assert!(
                        l >= -1e-5 && t >= -1e-5 && r <= 1.00001 && d <= 1.00001,
                        "{ux} {uy} {b} {k}: {l} {t} {r} {d}"
                    );
                }
            }
        }
        blizko(s_pomerem(cely, 2.), [0., 0.25, 1., 0.75]);
    }
    #[test]
    fn ctyri_otoceni_nic_nezmeni() {
        let mut p = jadro::Projekt::novy("a", vec![]);
        p.geometrie.orez = [0.1, 0.2, 0.7, 0.9];
        p.deflicker.oblasti = vec![[0., 0., 0.5, 0.3]];
        let q = p.clone();
        otoc(&mut p, true);
        blizko(p.geometrie.orez, [0.1, 0.1, 0.8, 0.7]);
        otoc(&mut p, false);
        blizko(p.geometrie.orez, q.geometrie.orez);
        for _ in 0..4 {
            otoc(&mut p, true);
        }
        blizko(p.deflicker.oblasti[0], q.deflicker.oblasti[0]);
        assert_eq!(p.geometrie.ctvrtky, 0);
    }
}

#[test]
fn vyrez_respektuje_otoceni_a_posun_exportu() {
    use jadro::{CilExportu, NastaveniExportu};
    let mut e = NastaveniExportu {
        cil: CilExportu::Ctverec,
        posun: 0.25,
        ..Default::default()
    };
    let obraz = Rect::from_min_size(pos2(10., 20.), vec2(80., 40.));
    for (otoceni, x, y) in [(0, 20., 30.), (1, 20., 50.), (2, 40., 50.), (3, 40., 30.)] {
        e.otoceni = otoceni;
        let r = vyrez_exportu(obraz, vec2(8., 4.), &e).unwrap();
        assert_eq!(r, Rect::from_min_size(pos2(x, 20.), Vec2::splat(40.)));
        let na_vysku = Rect::from_min_size(obraz.min, obraz.size().yx());
        let r = vyrez_exportu(na_vysku, vec2(4., 8.), &e).unwrap();
        assert_eq!(r, Rect::from_min_size(pos2(10., y), Vec2::splat(40.)));
    }
    e.cil = CilExportu::Reels;
    assert!(vyrez_exportu(obraz, vec2(16., 9.), &e).is_none());
    e.otoceni = 0;
    assert!(vyrez_exportu(obraz, vec2(16., 9.), &e).is_some());
    e.cil = CilExportu::Vlastni;
    assert!(vyrez_exportu(obraz, vec2(16., 9.), &e).is_none());
}
