use crate::pokrocile::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Barvy HSL v pořadí: červená, oranžová, žlutá, zelená, azurová, modrá, fialová, purpurová.
pub const BARVY: [&str; 8] = [
    "Červená",
    "Oranžová",
    "Žlutá",
    "Zelená",
    "Azurová",
    "Modrá",
    "Fialová",
    "Purpurová",
];

pub fn nazvy_barev() -> [&'static str; 8] {
    crate::t!(
        BARVY,
        [
            "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Violet", "Magenta"
        ]
    )
}

/// Parametry fotografie. Není-li uvedeno jinak, rozsah je −100 až 100 a 0 nic nemění.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Upravy {
    /// EV, −5 až 5.
    pub expozice: f32,
    pub kontrast: f32,
    pub svetla: f32,
    pub stiny: f32,
    pub bila: f32,
    pub cerna: f32,
    /// Výstupy křivky pro vstupy 0; 0,25; 0,5; 0,75; 1. Rozsah 0 až 1, neklesající.
    pub krivka: [f32; 5],
    /// Kelviny, 2000 až 12000. Hodnota 6500 nic nemění, vyšší obraz otepluje.
    pub teplota: f32,
    /// Záporný do zelena, kladný do purpurova.
    pub odstin: f32,
    pub zivost: f32,
    pub sytost: f32,
    /// Pro každou z [`BARVY`]: posun odstínu, sytost, jas.
    pub hsl: [[f32; 3]; 8],
    pub zretelnost: f32,
    pub opar: f32,
    /// 0 až 100.
    pub doostreni: f32,
    /// Redukce šumu, 0 až 100.
    pub sum: f32,
    /// Záporná ztmaví okraje.
    pub vinetace: f32,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub krivky_rgb: KrivkyRgb,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub tonovani: Tonovani,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub detail: Detail,
    #[serde(skip_serializing_if = "je_vychozi")]
    pub masky: Vec<Maska>,
}

impl Default for Upravy {
    fn default() -> Self {
        Self {
            expozice: 0.,
            kontrast: 0.,
            svetla: 0.,
            stiny: 0.,
            bila: 0.,
            cerna: 0.,
            krivka: [0., 0.25, 0.5, 0.75, 1.],
            teplota: 6500.,
            odstin: 0.,
            zivost: 0.,
            sytost: 0.,
            hsl: [[0.; 3]; 8],
            zretelnost: 0.,
            opar: 0.,
            doostreni: 0.,
            sum: 0.,
            vinetace: 0.,
            krivky_rgb: Default::default(),
            tonovani: Default::default(),
            detail: Default::default(),
            masky: vec![],
        }
    }
}

fn mez(v: f32, od: f32, do_: f32, vychozi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(od, do_)
    } else {
        vychozi
    }
}

impl Upravy {
    /// Omezí všechny hodnoty na povolené rozsahy. NaN nahradí výchozí hodnotou.
    pub fn omez(&mut self) {
        self.expozice = mez(self.expozice, -5., 5., 0.);
        for v in [
            &mut self.kontrast,
            &mut self.svetla,
            &mut self.stiny,
            &mut self.bila,
            &mut self.cerna,
            &mut self.odstin,
            &mut self.zivost,
            &mut self.sytost,
            &mut self.zretelnost,
            &mut self.opar,
            &mut self.vinetace,
        ] {
            *v = mez(*v, -100., 100., 0.);
        }
        for v in self.hsl.iter_mut().flatten() {
            *v = mez(*v, -100., 100., 0.);
        }
        self.teplota = mez(self.teplota, 2000., 12000., 6500.);
        self.doostreni = mez(self.doostreni, 0., 100., 0.);
        self.sum = mez(self.sum, 0., 100., 0.);
        for krivka in std::iter::once(&mut self.krivka).chain(&mut self.krivky_rgb.0) {
            let mut dno = 0.;
            for (i, v) in krivka.iter_mut().enumerate() {
                *v = mez(*v, 0., 1., i as f32 * 0.25).max(dno);
                dno = *v;
            }
        }

        let d = &mut self.detail;
        d.polomer = mez(d.polomer, 0.5, 3., 1.);
        d.velikost_zrna = mez(d.velikost_zrna, 0., 100., 25.);
        for v in [&mut d.maskovani, &mut d.barevny_sum, &mut d.zrno] {
            *v = mez(*v, 0., 100., 0.);
        }
        for v in [
            &mut d.vinetace_stred,
            &mut d.vinetace_mekkost,
            &mut self.tonovani.prolnuti,
        ] {
            *v = mez(*v, 0., 100., 50.);
        }
        for v in [
            &mut d.textura,
            &mut d.vinetace_kulatost,
            &mut self.tonovani.vyvazeni,
        ] {
            *v = mez(*v, -100., 100., 0.);
        }
        for k in &mut self.tonovani.kola {
            k.odstin = mez(k.odstin, 0., 360., 0.);
            k.sytost = mez(k.sytost, 0., 100., 0.);
            k.jas = mez(k.jas, -100., 100., 0.);
        }
        let mut ids = Vec::new();
        self.masky.retain_mut(|m| {
            if ids.len() == MASEK || ids.contains(&m.id) {
                return false;
            }
            ids.push(m.id);
            match &mut m.tvar {
                Tvar::Prechod { stred, uhel, sirka } => {
                    omez_bod(stred);
                    *uhel = uhlovy_zbytek(*uhel);
                    *sirka = mez(*sirka, 0.001, 3., 0.1);
                }
                Tvar::Elipsa {
                    stred,
                    uhel,
                    polomery,
                } => {
                    omez_bod(stred);
                    *uhel = uhlovy_zbytek(*uhel);
                    *polomery = polomery.map(polomer);
                }
            }
            m.mekkost = mez(m.mekkost, 0., 100., 0.);
            m.sila = mez(m.sila, 0., 100., 0.);
            if let Some(j) = &mut m.jas {
                j.od = mez(j.od, 0., 1., 0.);
                j.do_ = mez(j.do_, j.od, 1., 1.);
                j.mekkost = mez(j.mekkost, 0.02, 1., 0.1);
            }
            let u = &mut m.upravy;
            u.expozice = mez(u.expozice, -5., 5., 0.);
            for v in [
                &mut u.kontrast,
                &mut u.svetla,
                &mut u.stiny,
                &mut u.teplota,
                &mut u.odstin,
                &mut u.sytost,
                &mut u.zretelnost,
            ] {
                *v = mez(*v, -100., 100., 0.);
            }
            true
        });
    }
    pub(crate) fn pokrocile(&self) -> bool {
        !self.masky.is_empty()
            || !je_vychozi(&self.detail)
            || !je_vychozi(&self.tonovani)
            || !je_vychozi(&self.krivky_rgb)
    }
    /// Hodnoty v jednotkách vhodných k prolínání. Teplota je v miredech.
    fn pole(&self) -> [f32; 44] {
        let mut p = [0.; 44];
        p[..15].copy_from_slice(&[
            self.expozice,
            self.kontrast,
            self.svetla,
            self.stiny,
            self.bila,
            self.cerna,
            1e6 / self.teplota,
            self.odstin,
            self.zivost,
            self.sytost,
            self.zretelnost,
            self.opar,
            self.doostreni,
            self.sum,
            self.vinetace,
        ]);
        p[15..20].copy_from_slice(&self.krivka);
        for (c, h) in p[20..].iter_mut().zip(self.hsl.iter().flatten()) {
            *c = *h;
        }
        p
    }

    fn z_pole(p: &[f32; 44]) -> Self {
        let mut u = Self {
            expozice: p[0],
            kontrast: p[1],
            svetla: p[2],
            stiny: p[3],
            bila: p[4],
            cerna: p[5],
            teplota: 1e6 / p[6],
            odstin: p[7],
            zivost: p[8],
            sytost: p[9],
            zretelnost: p[10],
            opar: p[11],
            doostreni: p[12],
            sum: p[13],
            vinetace: p[14],
            ..Default::default()
        };
        u = Self {
            krivka: std::array::from_fn(|i| p[15 + i]),
            hsl: std::array::from_fn(|i| std::array::from_fn(|k| p[20 + i * 3 + k])),
            ..u
        };
        u.omez();
        u
    }
}

/// Hodnoty mezi klíči: monotónní kubika (Fritsch–Carlson), bez překmitu.
/// Před prvním a za posledním klíčem platí krajní hodnota.
pub fn prolni(klice: &BTreeMap<usize, Upravy>, snimek: usize) -> Upravy {
    prolni_v(klice, snimek, &BTreeMap::new())
}

pub(crate) fn prolni_v(
    klice: &BTreeMap<usize, Upravy>,
    snimek: usize,
    rozlozeni: &BTreeMap<usize, crate::Rozlozeni>,
) -> Upravy {
    if let Some(u) = klice.get(&snimek) {
        return u.clone();
    }
    let (Some((&a, ua)), Some((&b, ub))) = (
        klice.range(..snimek).next_back(),
        klice.range(snimek..).next(),
    ) else {
        return klice
            .range(..snimek)
            .next_back()
            .or_else(|| klice.iter().next())
            .map(|(_, u)| u.clone())
            .unwrap_or_default();
    };
    let okno = Okno {
        a,
        b,
        t: podil(a, b, snimek, rozlozeni),
        leva: ua,
        prava: ub,
        pred: klice.range(..a).next_back().map(|(&i, u)| (i, u)),
        za: klice
            .range((std::ops::Bound::Excluded(b), std::ops::Bound::Unbounded))
            .next()
            .map(|(&i, u)| (i, u)),
    };
    let pole = okno.map(Upravy::pole);
    let mut u = Upravy::z_pole(&std::array::from_fn(|i| pole.hodnota(|p| p[i])));
    if ![
        Some(ua),
        Some(ub),
        okno.pred.map(|p| p.1),
        okno.za.map(|p| p.1),
    ]
    .into_iter()
    .flatten()
    .any(Upravy::pokrocile)
    {
        return u;
    }
    macro_rules! detail {
        ($($v:ident),*) => {
            $(u.detail.$v = okno.prolni(|p| p.detail.$v);)*
        }
    }
    detail!(
        textura,
        polomer,
        maskovani,
        barevny_sum,
        zrno,
        velikost_zrna,
        vinetace_stred,
        vinetace_kulatost,
        vinetace_mekkost
    );
    u.krivky_rgb.0 =
        std::array::from_fn(|i| std::array::from_fn(|j| okno.prolni(|p| p.krivky_rgb.0[i][j])));
    u.tonovani.vyvazeni = okno.prolni(|p| p.tonovani.vyvazeni);
    u.tonovani.prolnuti = okno.prolni(|p| p.tonovani.prolnuti);
    for (i, k) in u.tonovani.kola.iter_mut().enumerate() {
        let kola = okno.map(|p| p.tonovani.kola[i]);
        let x = kola.prolni(|k| k.sytost * k.odstin.to_radians().cos());
        let y = kola.prolni(|k| k.sytost * k.odstin.to_radians().sin());
        k.sytost = x.hypot(y);
        k.odstin = y.atan2(x).to_degrees().rem_euclid(360.);
        k.jas = kola.prolni(|k| k.jas);
    }
    u.masky = masky_klice(klice, snimek, rozlozeni);
    u.omez();
    u
}

fn masky_klice(
    klice: &BTreeMap<usize, Upravy>,
    snimek: usize,
    rozlozeni: &BTreeMap<usize, crate::Rozlozeni>,
) -> Vec<Maska> {
    let mut masky = masky_v(klice, snimek, rozlozeni);
    if masky.len() > MASEK
        || masky
            .iter()
            .enumerate()
            .any(|(i, m)| masky[..i].iter().any(|n| n.id == m.id))
    {
        masky.sort_by(|a, b| b.vaha.total_cmp(&a.vaha));
    }
    let mut vysledek: Vec<Maska> = masky
        .iter()
        .map(|m| Maska {
            id: m.id,
            tvar: m.tvar,
            mekkost: m.mekkost,
            sila: m.vaha * 100.,
            obratit: m.obratit > 0.5,
            jas: (m.jas_vaha > 0.5).then_some(m.jas),
            upravy: m.upravy,
        })
        .collect();
    for (i, m) in masky.iter().enumerate() {
        if vysledek.len() >= MASEK {
            break;
        }
        let cast = |v: f32| v > 0. && v < 1.;
        let pocet = (1 + usize::from(cast(m.obratit))) * (1 + usize::from(cast(m.jas_vaha)));
        if pocet == 1 || vysledek.len() + pocet - 1 > MASEK {
            continue;
        }
        // Obě prolnutí se násobí. Původní ID zůstane zaokrouhlené variantě.
        let zaklad = vysledek[i];
        let mut id = zaklad.id;
        for (obratit, o) in [(false, 1. - m.obratit), (true, m.obratit)] {
            for (jas, j) in [(None, 1. - m.jas_vaha), (Some(m.jas), m.jas_vaha)] {
                if o == 0. || j == 0. {
                    continue;
                }
                let sila = zaklad.sila * o * j;
                if obratit == zaklad.obratit && jas.is_some() == zaklad.jas.is_some() {
                    vysledek[i].sila = sila;
                    continue;
                }
                loop {
                    id = id.wrapping_add(1);
                    if !vysledek.iter().any(|n| n.id == id)
                        && !klice.values().any(|u| u.masky.iter().any(|n| n.id == id))
                    {
                        break;
                    }
                }
                vysledek.push(Maska {
                    id,
                    sila,
                    obratit,
                    jas,
                    ..zaklad
                });
            }
        }
    }
    vysledek
}

pub(crate) fn omez_bod(b: &mut [f32; 2]) {
    *b = b.map(|v| mez(v, -1., 2., 0.5));
}
pub(crate) fn polomer_skvrny(v: f32) -> f32 {
    mez(v, 0.001, 0.05, 0.008)
}
fn polomer(v: f32) -> f32 {
    mez(v, 0.005, 2., 0.1)
}
fn uhlovy_zbytek(v: f32) -> f32 {
    if v.is_finite() { v % 360. } else { 0. }
}

fn podil(a: usize, b: usize, snimek: usize, rozlozeni: &BTreeMap<usize, crate::Rozlozeni>) -> f32 {
    let t = (snimek - a) as f32 / (b - a) as f32;
    let Some(r) = rozlozeni.get(&a).filter(|r| r.do_ == b) else {
        return t;
    };
    if r.body == [0.25, 0.5, 0.75] {
        return t;
    }
    // Stejná monotónní kubika jako pro posuvníky, tentokrát na čtyřech stejně dlouhých dílech.
    let [x, y, z] = r.body;
    let body = [0., x, y, z, 1.];
    let i = ((4. * t) as usize).min(3);
    let okno = Okno {
        a: i,
        b: i + 1,
        t: 4. * t - i as f32,
        leva: body[i],
        prava: body[i + 1],
        pred: i.checked_sub(1).map(|j| (j, body[j])),
        za: body.get(i + 2).map(|&v| (i + 2, v)),
    };
    okno.prolni(|v| v).clamp(0., 1.)
}

struct Okno<T> {
    a: usize,
    b: usize,
    t: f32,
    leva: T,
    prava: T,
    pred: Option<(usize, T)>,
    za: Option<(usize, T)>,
}
impl<T: Copy> Okno<T> {
    fn map<U>(&self, f: impl Fn(T) -> U) -> Okno<U> {
        Okno {
            a: self.a,
            b: self.b,
            t: self.t,
            leva: f(self.leva),
            prava: f(self.prava),
            pred: self.pred.map(|(i, p)| (i, f(p))),
            za: self.za.map(|(i, p)| (i, f(p))),
        }
    }
    fn prolni(&self, f: impl Fn(T) -> f32) -> f32 {
        if f(self.leva) == f(self.prava) {
            f(self.leva)
        } else {
            self.hodnota(f)
        }
    }
    fn hodnota(&self, f: impl Fn(T) -> f32) -> f32 {
        let Okno {
            a,
            b,
            t,
            leva: pa,
            prava: pb,
            pred,
            za,
        } = self.map(f);
        let h = (b - a) as f32;

        let sklon = |d0: f32, h0: f32, d1: f32, h1: f32| {
            if d0 * d1 <= 0. {
                0.
            } else {
                let (w0, w1) = (2. * h1 + h0, h1 + 2. * h0);
                (w0 + w1) / (w0 / d0 + w1 / d1)
            }
        };

        let d = (pb - pa) / h;
        let ma = pred.map_or(d, |(i, p)| {
            let h0 = (a - i) as f32;
            sklon((pa - p) / h0, h0, d, h)
        });
        let mb = za.map_or(d, |(i, p)| {
            let h1 = (i - b) as f32;
            sklon(d, h, (p - pb) / h1, h1)
        });
        let (t2, t3) = (t * t, t * t * t);
        (2. * t3 - 3. * t2 + 1.) * pa
            + (t3 - 2. * t2 + t) * h * ma
            + (3. * t2 - 2. * t3) * pb
            + (t3 - t2) * h * mb
    }
}

impl From<Maska> for MaskaSnimku {
    fn from(m: Maska) -> Self {
        Self {
            id: m.id,
            tvar: m.tvar,
            mekkost: m.mekkost,
            vaha: m.sila / 100.,
            obratit: m.obratit as u8 as f32,
            jas: m.jas.unwrap_or(RozsahJasu {
                od: 0.,
                do_: 1.,
                mekkost: 0.1,
            }),
            jas_vaha: m.jas.is_some() as u8 as f32,
            upravy: m.upravy,
        }
    }
}

fn stejna(m: &Maska, n: &Maska) -> bool {
    m.id == n.id && std::mem::discriminant(&m.tvar) == std::mem::discriminant(&n.tvar)
}

pub fn masky_snimku(klice: &BTreeMap<usize, Upravy>, snimek: usize) -> Vec<MaskaSnimku> {
    masky_v(klice, snimek, &BTreeMap::new())
}

pub(crate) fn masky_v(
    klice: &BTreeMap<usize, Upravy>,
    snimek: usize,
    rozlozeni: &BTreeMap<usize, crate::Rozlozeni>,
) -> Vec<MaskaSnimku> {
    let levy = klice
        .range(..=snimek)
        .next_back()
        .or_else(|| klice.first_key_value());
    let pravy = klice
        .range(snimek..)
        .next()
        .or_else(|| klice.last_key_value());
    let (Some((&a, l)), Some((&b, r))) = (levy, pravy) else {
        return vec![];
    };
    let masky = |u: &Upravy| u.masky.len().min(MASEK);
    let (l, r) = (&l.masky[..masky(l)], &r.masky[..masky(r)]);
    if a == b {
        return l
            .iter()
            .copied()
            .map(MaskaSnimku::from)
            .filter(|m| m.vaha > 0.)
            .collect();
    }
    let t = podil(a, b, snimek, rozlozeni);
    let mut vysledek = vec![];
    for m in l
        .iter()
        .chain(r.iter().filter(|n| !l.iter().any(|m| stejna(m, n))))
    {
        let najdi = |v: &[Maska]| v.iter().copied().find(|n| stejna(m, n));
        let mut v = MaskaSnimku::from(*m);
        match (najdi(l), najdi(r)) {
            (Some(leva), Some(prava)) => {
                let soused = |(&i, u): (&usize, &Upravy)| najdi(&u.masky).map(|p| (i, p));
                let o = Okno {
                    a,
                    b,
                    t,
                    leva,
                    prava,
                    pred: klice.range(..a).next_back().and_then(soused),
                    za: klice
                        .range((std::ops::Bound::Excluded(b), std::ops::Bound::Unbounded))
                        .next()
                        .and_then(soused),
                };
                v.tvar = o.map(|m| m.tvar).tvar();
                v.mekkost = o.prolni(|m| m.mekkost);
                v.vaha = o.prolni(|m| m.sila) / 100.;
                v.obratit = v.obratit * (1. - t) + t * (prava.obratit as u8 as f32);
                macro_rules! mistni {
                    ($($p:ident),*) => {
                        $(v.upravy.$p = o.prolni(|m| m.upravy.$p);)*
                    }
                }
                mistni!(
                    expozice, kontrast, svetla, stiny, teplota, odstin, sytost, zretelnost
                );
                match (leva.jas, prava.jas) {
                    (Some(j), Some(_)) => {
                        let mut rozsah = o.map(|m| m.jas.unwrap_or(j));
                        if o.pred.is_some_and(|(_, m)| m.jas.is_none()) {
                            rozsah.pred = None
                        }
                        if o.za.is_some_and(|(_, m)| m.jas.is_none()) {
                            rozsah.za = None
                        }
                        v.jas.od = rozsah.prolni(|p| p.od);
                        v.jas.do_ = rozsah.prolni(|p| p.do_).max(v.jas.od);
                        v.jas.mekkost = rozsah.prolni(|p| p.mekkost);
                    }
                    (None, Some(j)) => {
                        v.jas = j;
                        v.jas_vaha = t;
                    }
                    (Some(_), None) => v.jas_vaha = 1. - t,
                    _ => {}
                }
            }
            (Some(_), None) => v.vaha *= 1. - t,
            _ => v.vaha *= t,
        }
        if v.vaha > 0. {
            vysledek.push(v)
        }
    }
    vysledek
}

impl Okno<Tvar> {
    fn tvar(&self) -> Tvar {
        let p = self.map(|t| match t {
            Tvar::Prechod { stred, uhel, sirka } => (stred, uhel, [sirka; 2], 360.),
            Tvar::Elipsa {
                stred,
                uhel,
                polomery,
            } => (stred, uhel, polomery, 180.),
        });
        let stred = std::array::from_fn(|i| p.prolni(|v| v.0[i]));
        let delka = |i: usize| {
            if p.leva.2[i] == p.prava.2[i] {
                p.leva.2[i]
            } else {
                p.prolni(|v| v.2[i].ln()).exp()
            }
        };
        let perioda = p.leva.3;
        let blizko = |a: f32, b: f32| a + (b - a + perioda / 2.).rem_euclid(perioda) - perioda / 2.;
        let mut uhly = p.map(|v| v.1);
        uhly.prava = blizko(uhly.leva, uhly.prava);
        if let Some((_, u)) = &mut uhly.pred {
            *u = blizko(uhly.leva, *u);
        }
        if let Some((_, u)) = &mut uhly.za {
            *u = blizko(uhly.prava, *u);
        }
        let uhel = uhly.prolni(|v| v).rem_euclid(perioda);
        match self.leva {
            Tvar::Prechod { .. } => Tvar::Prechod {
                stred,
                uhel,
                sirka: delka(0),
            },
            Tvar::Elipsa { .. } => Tvar::Elipsa {
                stred,
                uhel,
                polomery: std::array::from_fn(delka),
            },
        }
    }
}

/// Geometrie společná pro celou sekvenci.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Geometrie {
    /// Vlevo, nahoře, vpravo, dole jako podíl 0 až 1 po otočení.
    pub orez: [f32; 4],
    /// Narovnání ve stupních, −45 až 45, po směru hodin. Prázdné rohy se oříznou zvětšením.
    pub narovnani: f32,
    /// Počet čtvrtotáček po směru hodin, 0 až 3.
    pub ctvrtky: u8,
}
impl Default for Geometrie {
    fn default() -> Self {
        Self {
            orez: [0., 0., 1., 1.],
            narovnani: 0.,
            ctvrtky: 0,
        }
    }
}

/// Strany po otočení, sinus, kosinus a přiblížení, které schová prázdné rohy.
pub fn otoceni(g: &Geometrie, [w, h]: [f32; 2]) -> (f32, f32, f32, f32, f32) {
    let (a, d) = if g.ctvrtky % 2 == 1 { (h, w) } else { (w, h) };
    let (s, c) = g.narovnani.clamp(-45., 45.).to_radians().sin_cos();
    let zoom = c + s.abs() * (a / d).max(d / a);
    let (s, c) = match g.ctvrtky % 4 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    (a, d, s, c, zoom)
}

/// Bod výřezu na původní fotografii, obě souřadnice v podílech rozměrů.
pub fn na_zdroj(g: &Geometrie, rozmer_zdroje: [f32; 2], bod: [f32; 2]) -> [f32; 2] {
    let [w, h] = rozmer_zdroje;
    let (a, d, s, c, z) = otoceni(g, rozmer_zdroje);
    let [l, t, r, b] = g.orez.map(|x| x.clamp(0., 1.));
    let x = (l - 0.5 + bod[0] * (r - l)) * a / z;
    let y = (t - 0.5 + bod[1] * (b - t)) * d / z;
    [0.5 + (c * x + s * y) / w, 0.5 + (c * y - s * x) / h]
}
/// Bod fotografie ve výřezu. Mimo výřez ponechá hodnoty mimo 0 až 1.
pub fn ze_zdroje(g: &Geometrie, rozmer_zdroje: [f32; 2], bod: [f32; 2]) -> [f32; 2] {
    let [w, h] = rozmer_zdroje;
    let (a, d, s, c, z) = otoceni(g, rozmer_zdroje);
    let [l, t, r, b] = g.orez.map(|x| x.clamp(0., 1.));
    let x = (bod[0] - 0.5) * w;
    let y = (bod[1] - 0.5) * h;
    [
        (0.5 - l + (c * x - s * y) * z / a) / (r - l),
        (0.5 - t + (s * x + c * y) * z / d) / (b - t),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exp(v: f32) -> Upravy {
        Upravy {
            expozice: v,
            ..Default::default()
        }
    }

    #[test]
    fn klice_drzi_kraje_a_neprekmitnou() {
        let k = BTreeMap::from([(10, exp(0.)), (20, exp(1.)), (30, exp(1.)), (40, exp(-1.))]);
        assert_eq!(prolni(&k, 0).expozice, 0.);
        assert_eq!(prolni(&k, 99).expozice, -1.);
        let mut minula = 0.;
        for i in 10..=20 {
            let e = prolni(&k, i).expozice;
            assert!(e >= minula - 1e-6 && e <= 1.0001, "{i}: {e}");
            minula = e;
        }
        for i in 20..=30 {
            assert!((prolni(&k, i).expozice - 1.).abs() < 1e-5);
        }
    }

    #[test]
    fn dva_klice_jsou_primka_a_teplota_v_miredech() {
        let mut a = exp(0.);
        a.teplota = 4000.;
        let mut b = exp(2.);
        b.teplota = 8000.;
        let s = prolni(&BTreeMap::from([(0, a), (10, b)]), 5);
        assert!((s.expozice - 1.).abs() < 1e-5);
        assert!((s.teplota - 5333.33).abs() < 1.);
    }

    #[test]
    fn bez_klicu_vychozi() {
        assert_eq!(prolni(&BTreeMap::new(), 3), Upravy::default());
    }

    #[test]
    fn omezeni_opravi_nesmysly() {
        let mut u = Upravy {
            expozice: f32::NAN,
            sytost: 900.,
            teplota: 0.,
            krivka: [0.5, 0.2, 2., 0.1, 1.],
            ..Default::default()
        };
        u.omez();
        assert_eq!((u.expozice, u.sytost, u.teplota), (0., 100., 2000.));
        assert_eq!(u.krivka, [0.5, 0.5, 1., 1., 1.]);
    }

    fn maska(id: u32) -> Maska {
        Maska {
            id,
            tvar: Tvar::Prechod {
                stred: [0.5; 2],
                uhel: 350.,
                sirka: 0.1,
            },
            mekkost: 10.,
            sila: 100.,
            obratit: false,
            jas: None,
            upravy: Default::default(),
        }
    }
    #[test]
    fn pokrocile_meze() {
        assert_eq!(polomer_skvrny(f32::NAN), 0.008);
        let mut u = exp(0.);
        u.detail.zrno = f32::NAN;
        u.krivky_rgb.0[0][1] = 2.;
        u.masky = vec![maska(1), maska(1)];
        u.masky[1].sila = 0.;
        u.omez();
        assert_eq!(u.detail, Detail::default());
        assert_eq!(u.krivky_rgb.0[0], [0., 1., 1., 1., 1.]);
        assert_eq!(u.masky, vec![maska(1)]);
    }
    #[test]
    fn kola_a_uhly() {
        let mut a = exp(0.);
        a.tonovani.kola[0] = Kolo {
            odstin: 350.,
            sytost: 100.,
            jas: 0.,
        };
        a.masky.push(maska(1));
        let mut b = a.clone();
        b.tonovani.kola[0].odstin = 10.;
        b.masky[0].tvar = Tvar::Prechod {
            stred: [0.5; 2],
            uhel: 10.,
            sirka: 0.4,
        };
        b.masky[0].obratit = true;
        b.masky[0].jas = Some(RozsahJasu {
            od: 0.2,
            do_: 0.8,
            mekkost: 0.1,
        });
        let mut k = BTreeMap::from([(0, a), (10, b)]);
        let h = prolni(&k, 5).tonovani.kola[0].odstin;
        assert!(h.min(360. - h) < 0.001);
        let m = masky_snimku(&k, 5)[0];
        assert_eq!((m.obratit, m.jas_vaha), (0.5, 0.5));
        let Tvar::Prechod { uhel, sirka, .. } = m.tvar else {
            panic!()
        };
        assert!(uhel < 0.001 && (sirka - 0.2).abs() < 0.001);
        k.get_mut(&10).unwrap().tonovani.kola[0].sytost = 0.;
        assert!((prolni(&k, 5).tonovani.kola[0].sytost - 50.).abs() < 0.001);
        assert_eq!(prolni(&k, 10), k[&10]);
    }
    #[test]
    fn vlozeni_klice_s_maskou() {
        for (obratit, jas, pocet) in [(true, false, 2), (false, true, 2), (true, true, 4)] {
            let mut a = exp(0.);
            a.masky = vec![maska(1), maska(2)];
            a.masky[0].sila = 80.;
            a.masky[0].upravy.expozice = 1.5;
            let mut b = a.clone();
            b.masky[0].obratit = obratit;
            b.masky[0].jas = jas.then_some(RozsahJasu {
                od: 0.2,
                do_: 0.8,
                mekkost: 0.1,
            });
            let mut k = BTreeMap::from([(0, a), (10, b)]);
            let prispevek = |m: &MaskaSnimku| {
                m.vaha * (0.2 + 0.6 * m.obratit) * (1. - 0.7 * m.jas_vaha) * m.upravy.expozice
            };
            let pred = prispevek(&masky_snimku(&k, 3)[0]);
            let u = prolni(&k, 3);
            assert_eq!(u.masky.len(), pocet + 1);
            assert_eq!(u.masky[0].id, 1);
            assert_eq!(u, prolni(&k, 3));
            k.insert(3, u);
            let po = masky_snimku(&k, 3).iter().map(prispevek).sum::<f32>();
            assert!((pred - po).abs() < 0.000001);
            assert_eq!(prolni(&k, 10), k[&10]);
        }
    }

    #[test]
    fn plne_masky_zaokrouhli() {
        let mut a = exp(0.);
        a.masky = (0..MASEK as u32).map(maska).collect();
        let mut b = a.clone();
        b.masky[0].obratit = true;
        let k = BTreeMap::from([(0, a), (10, b)]);
        assert_eq!(prolni(&k, 3).masky, k[&0].masky);
        assert_eq!(prolni(&k, 7).masky, k[&10].masky);
    }

    #[test]
    fn elipsa_a_detail() {
        let mut a = exp(0.);
        let mut m = maska(1);
        m.tvar = Tvar::Elipsa {
            stred: [0.; 2],
            polomery: [0.02, 0.2],
            uhel: 170.,
        };
        a.masky.push(m);
        let mut b = a.clone();
        b.detail.textura = 80.;
        b.krivky_rgb.0[2][1] = 0.45;
        b.masky[0].upravy.expozice = 2.;
        b.masky[0].tvar = Tvar::Elipsa {
            stred: [1.; 2],
            polomery: [0.5, 0.2],
            uhel: 10.,
        };
        let k = BTreeMap::from([(10, a), (20, b)]);
        let u = prolni(&k, 15);
        assert_eq!(u.detail.textura, 40.);
        assert!((u.krivky_rgb.0[2][1] - 0.35).abs() < 1e-6);
        assert_eq!(u.masky[0].upravy.expozice, 1.);
        let Tvar::Elipsa {
            stred,
            polomery,
            uhel,
        } = u.masky[0].tvar
        else {
            panic!()
        };
        assert_eq!(stred, [0.5; 2]);
        assert!(uhel < 0.001 && (polomery[0] - 0.1).abs() < 1e-6);
        assert_eq!(masky_snimku(&k, 0), masky_snimku(&k, 10));
        assert_eq!(masky_snimku(&k, 99), masky_snimku(&k, 20));
    }
    #[test]
    fn mizejici_masky() {
        let mut a = exp(0.);
        a.masky = (0..6).map(maska).collect();
        let mut b = exp(0.);
        b.masky = (6..12).map(maska).collect();
        let mut k = BTreeMap::from([(0, a), (10, b)]);
        let v = masky_snimku(&k, 3);
        assert_eq!(v.len(), 12);
        assert_eq!((v[0].vaha, v[6].vaha), (0.7, 0.3));
        assert_eq!(prolni(&k, 3).masky[5].id, 5);
        let b = &mut k.get_mut(&10).unwrap().masky;
        b[0].id = 0;
        b[0].tvar = Tvar::Elipsa {
            stred: [0.; 2],
            polomery: [0.2; 2],
            uhel: 0.,
        };
        assert_eq!(masky_snimku(&k, 7).len(), 12);
        assert!(matches!(prolni(&k, 7).masky[0].tvar, Tvar::Elipsa { .. }));
    }
}
