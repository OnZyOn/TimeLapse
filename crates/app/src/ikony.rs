//! Vlastní sada ikon. Každá se kreslí do pevného čtverce 20 × 20 bodů, tah 1,5 bodu,
//! souřadnice −10 až 10 od středu. Těžiště tvaru leží opticky ve středu.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ikona {
    Znak,
    Slozka,
    Projekt,
    Ukazka,
    Hrat,
    Pauza,
    Zacatek,
    Konec,
    Predchozi,
    Dalsi,
    Zpet,
    Vpred,
    Klic,
    KlicPlny,
    KlicPlus,
    KlicMinus,
    KlicPredchozi,
    KlicDalsi,
    Kopirovat,
    Vlozit,
    Nastaveni,
    Ucty,
    Asistent,
    Export,
    Ulozit,
    Porovnat,
    DelenePorovnani,
    Orez,
    OtocitVlevo,
    OtocitVpravo,
    Prizpusobit,
    Varovani,
    Info,
    Hotovo,
    Krizek,
    Kos,
    Dolu,
    Vpravo,
    Tabulka,
    Film,
    Prepaly,
    Stahnout,
    Obnovit,
    Vynulovat,
    Plus,
    Minus,
    Ochrana,
    Strih,
    Skok,
    Oblast,
    Preskocit,
    Klavesnice,
    VsechnyKlice,
    Prechod,
    Elipsa,
    Skvrna,
    Vzhledy,
}

struct Pero<'a> {
    p: &'a Painter,
    s: Pos2,
    barva: Color32,
}
impl Pero<'_> {
    fn t(&self, x: f32, y: f32) -> Pos2 {
        self.s + vec2(x, y)
    }
    fn tah(&self) -> Stroke {
        Stroke::new(1.5, self.barva)
    }
    fn cara(&self, b: &[(f32, f32)]) {
        let v: Vec<_> = b.iter().map(|&(x, y)| self.t(x, y)).collect();
        // Zaoblené konce drží u tenkých tvarů stejnou váhu jako zaoblené rohy.
        for k in [v[0], v[v.len() - 1]] {
            self.p.circle_filled(k, 0.7, self.barva);
        }
        self.p.add(Shape::line(v, self.tah()));
    }
    fn obrys(&self, b: &[(f32, f32)]) {
        let v = b.iter().map(|&(x, y)| self.t(x, y)).collect();
        self.p.add(Shape::closed_line(v, self.tah()));
    }
    fn plocha(&self, b: &[(f32, f32)]) {
        let v = b.iter().map(|&(x, y)| self.t(x, y)).collect();
        self.p
            .add(Shape::convex_polygon(v, self.barva, Stroke::NONE));
    }
    fn kruh(&self, x: f32, y: f32, r: f32) {
        // Vlastní mnohoúhelník: malé kružnice kreslí egui hranatě.
        let b: Vec<_> = (0..32)
            .map(|i| {
                let a = i as f32 / 32. * TAU;
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        self.obrys(&b);
    }
    fn bod(&self, x: f32, y: f32, r: f32) {
        self.p.circle_filled(self.t(x, y), r, self.barva);
    }
    /// Úhly v násobcích celého kruhu, 0 vpravo, po směru hodin.
    fn oblouk(&self, x: f32, y: f32, r: f32, od: f32, do_: f32) {
        let b: Vec<_> = (0..=24)
            .map(|i| {
                let a = (od + (do_ - od) * i as f32 / 24.) * TAU;
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        self.cara(&b);
    }
    fn ram(&self, l: f32, t: f32, r: f32, b: f32, z: f32) {
        self.p.rect_stroke(
            Rect::from_min_max(self.t(l, t), self.t(r, b)),
            z,
            self.tah(),
            StrokeKind::Middle,
        );
    }
    fn plny(&self, l: f32, t: f32, r: f32, b: f32, z: f32) {
        self.p.rect_filled(
            Rect::from_min_max(self.t(l, t), self.t(r, b)),
            z,
            self.barva,
        );
    }
    fn klic(&self, r: f32, plny: bool) {
        let b = [(0., -r), (r, 0.), (0., r), (-r, 0.)];
        if plny {
            self.plocha(&b)
        } else {
            self.obrys(&b)
        }
    }
}

pub fn kresli(p: &Painter, stred: Pos2, ikona: Ikona, barva: Color32) {
    use Ikona::*;
    let i = Pero { p, s: stred, barva };
    match ikona {
        Znak => {
            i.oblouk(0., 0., 7.5, -0.13, 0.76);
            i.cara(&[(0., -4.), (0., 0.), (3.4, 2.)]);
            i.bod(4.9, -5.7, 1.4);
        }
        Slozka => i.obrys(&[
            (-7.5, -5.75),
            (-2.5, -5.75),
            (-0.5, -3.75),
            (7.5, -3.75),
            (7.5, 5.75),
            (-7.5, 5.75),
        ]),
        Projekt => {
            i.obrys(&[
                (-5.5, -7.5),
                (1.5, -7.5),
                (5.5, -3.5),
                (5.5, 7.5),
                (-5.5, 7.5),
            ]);
            i.cara(&[(-2.5, 0.), (2.5, 0.)]);
            i.cara(&[(-2.5, 3.5), (2.5, 3.5)]);
        }
        Ukazka => {
            i.ram(-7.5, -6., 7.5, 6., 2.);
            i.plocha(&[(-2., -3.), (3.2, 0.), (-2., 3.)]);
        }
        Hrat => i.plocha(&[(-4.2, -6.5), (7., 0.), (-4.2, 6.5)]),
        Pauza => {
            i.plny(-5., -6., -1.6, 6., 1.);
            i.plny(1.6, -6., 5., 6., 1.);
        }
        Zacatek => {
            i.cara(&[(-5.5, -5.), (-5.5, 5.)]);
            i.plocha(&[(5.5, -5.), (-2.5, 0.), (5.5, 5.)]);
        }
        Konec => {
            i.cara(&[(5.5, -5.), (5.5, 5.)]);
            i.plocha(&[(-5.5, -5.), (2.5, 0.), (-5.5, 5.)]);
        }
        Predchozi => i.cara(&[(2.25, -5.), (-2.75, 0.), (2.25, 5.)]),
        Dalsi => i.cara(&[(-2.25, -5.), (2.75, 0.), (-2.25, 5.)]),
        Zpet | Vpred => {
            let z = if ikona == Zpet { 1. } else { -1. };
            let b: Vec<_> = [(-6.5, -2.5), (2.75, -2.5)]
                .into_iter()
                .chain((0..=12).map(|k| {
                    let a = -PI / 2. + PI * k as f32 / 12.;
                    (2.75 + 4. * a.cos(), 1.5 + 4. * a.sin())
                }))
                .chain([(-1.5, 5.5)])
                .map(|(x, y)| (x * z, y))
                .collect();
            i.cara(&b);
            i.cara(&[(-3. * z, -6.), (-6.5 * z, -2.5), (-3. * z, 1.)]);
        }
        Klic => i.klic(5.5, false),
        KlicPlny => i.klic(6., true),
        KlicPlus | KlicMinus => {
            i.klic(7.5, false);
            i.cara(&[(-2.5, 0.), (2.5, 0.)]);
            if ikona == KlicPlus {
                i.cara(&[(0., -2.5), (0., 2.5)]);
            }
        }
        KlicPredchozi | KlicDalsi => {
            let z = if ikona == KlicDalsi { 1. } else { -1. };
            let d = 2.75 * z;
            i.obrys(
                &[(d, -4.5), (d + 4.5, 0.), (d, 4.5), (d - 4.5, 0.)].map(|(x, y)| (x - 5. * z, y)),
            );
            i.cara(&[(3. * z, -4.), (7. * z, 0.), (3. * z, 4.)]);
        }
        Kopirovat => {
            i.ram(-3., -3., 6.5, 6.5, 1.5);
            i.cara(&[(-6.5, 3.), (-6.5, -6.5), (3., -6.5)]);
        }
        Vlozit => {
            i.ram(-5.5, -5.5, 5.5, 7., 1.5);
            i.plny(-2.75, -7.5, 2.75, -4., 1.);
            i.cara(&[(-2.5, 0.), (2.5, 0.)]);
            i.cara(&[(-2.5, 3.25), (2.5, 3.25)]);
        }
        Nastaveni => {
            for (y, x) in [(-3.75, 3.), (3.75, -3.)] {
                i.cara(&[(-7.25, y), (x - 2.75, y)]);
                i.cara(&[(x + 2.75, y), (7.25, y)]);
                i.kruh(x, y, 2.75);
            }
        }
        Ucty => {
            i.kruh(0., -3.75, 3.25);
            let b: Vec<_> = (0..=16)
                .map(|k| {
                    let a = PI + PI * k as f32 / 16.;
                    (6.5 * a.cos(), 7. + 5.5 * a.sin())
                })
                .collect();
            i.obrys(&b);
        }
        Asistent => {
            // Čtyři prohnuté strany hvězdy, každá zvlášť, aby hroty zůstaly zaoblené.
            for k in 0..4 {
                let b: Vec<_> = (0..=8)
                    .map(|j| {
                        let a = TAU * (k as f32 + j as f32 / 8.) / 4.;
                        let f = |v: f32| v.signum() * v.abs().powf(2.6) * 6.75;
                        (-1. + f(a.cos()), 1. + f(a.sin()))
                    })
                    .collect();
                i.cara(&b);
            }
            i.cara(&[(5.5, -7.5), (5.5, -3.5)]);
            i.cara(&[(3.5, -5.5), (7.5, -5.5)]);
        }
        Export => {
            i.cara(&[(0., 2.5), (0., -7.)]);
            i.cara(&[(-3.75, -3.5), (0., -7.25), (3.75, -3.5)]);
            i.cara(&[(-6.5, 1.), (-6.5, 6.75), (6.5, 6.75), (6.5, 1.)]);
        }
        Stahnout => {
            i.cara(&[(0., -7.), (0., 2.5)]);
            i.cara(&[(-3.75, -1.), (0., 2.75), (3.75, -1.)]);
            i.cara(&[(-6.5, 3.), (-6.5, 6.75), (6.5, 6.75), (6.5, 3.)]);
        }
        Ulozit => {
            i.obrys(&[
                (-6.5, -6.5),
                (3.5, -6.5),
                (6.5, -3.5),
                (6.5, 6.5),
                (-6.5, 6.5),
            ]);
            i.cara(&[(-3., -6.), (-3., -2.75), (2., -2.75), (2., -6.)]);
            i.cara(&[(-3.5, 6.), (-3.5, 1.5), (3.5, 1.5), (3.5, 6.)]);
        }
        DelenePorovnani => {
            i.ram(-7.5, -5.5, 7.5, 5.5, 1.5);
            i.cara(&[(0., -7.5), (0., 7.5)]);
            i.cara(&[(-3., -2.), (-5., 0.), (-3., 2.)]);
            i.cara(&[(3., -2.), (5., 0.), (3., 2.)]);
        }
        Porovnat => {
            i.ram(-7.5, -5.5, 7.5, 5.5, 1.5);
            i.plny(-7., -5., 0., 5., 0.);
            i.cara(&[(0., -7.5), (0., 7.5)]);
        }
        Orez => {
            i.cara(&[(-4.5, -7.5), (-4.5, 4.5), (7.5, 4.5)]);
            i.cara(&[(-7.5, -4.5), (4.5, -4.5), (4.5, 7.5)]);
        }
        OtocitVlevo | OtocitVpravo => {
            let z = if ikona == OtocitVpravo { 1. } else { -1. };
            let b: Vec<_> = (0..=24)
                .map(|k| {
                    let a = (-0.12 - 0.76 * k as f32 / 24.) * TAU;
                    (6.5 * a.cos() * z, 6.5 * a.sin())
                })
                .collect();
            i.cara(&b);
            i.cara(&[(6. * z, -8.), (5. * z, -4.2), (1.2 * z, -5.2)]);
        }
        Prizpusobit => {
            for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                i.cara(&[(7. * x, 2.75 * y), (7. * x, 6. * y), (3.25 * x, 6. * y)]);
            }
        }
        Varovani => {
            i.obrys(&[(0., -7.), (7.75, 6.25), (-7.75, 6.25)]);
            i.cara(&[(0., -2.), (0., 1.75)]);
            i.bod(0., 4., 0.95);
        }
        Info => {
            i.kruh(0., 0., 7.25);
            i.cara(&[(0., -0.5), (0., 3.5)]);
            i.bod(0., -3.5, 0.95);
        }
        Hotovo => i.cara(&[(-5., 0.25), (-1.5, 3.75), (5., -3.75)]),
        Krizek => {
            i.cara(&[(-4.5, -4.5), (4.5, 4.5)]);
            i.cara(&[(4.5, -4.5), (-4.5, 4.5)]);
        }
        Kos => {
            i.cara(&[(-6.5, -4.75), (6.5, -4.75)]);
            i.cara(&[(-2.25, -4.75), (-2.25, -7.), (2.25, -7.), (2.25, -4.75)]);
            i.cara(&[(-5., -4.75), (-4.25, 7.), (4.25, 7.), (5., -4.75)]);
            i.cara(&[(-1.6, -1.5), (-1.6, 4.)]);
            i.cara(&[(1.6, -1.5), (1.6, 4.)]);
        }
        Dolu => i.cara(&[(-4., -2.), (0., 2.), (4., -2.)]),
        Vpravo => i.cara(&[(-2., -4.), (2., 0.), (-2., 4.)]),
        Tabulka => {
            i.ram(-7.5, -6., 7.5, 6., 1.5);
            i.cara(&[(-7., -2.), (7., -2.)]);
            i.cara(&[(-7., 2.), (7., 2.)]);
            i.cara(&[(-2.5, -5.5), (-2.5, 5.5)]);
        }
        Film => {
            i.ram(-7.5, -5.5, 7.5, 5.5, 1.5);
            i.cara(&[(-2.5, -5.), (-2.5, 5.)]);
            i.cara(&[(2.5, -5.), (2.5, 5.)]);
        }
        Prepaly => {
            i.kruh(0., 0., 3.25);
            for k in 0..8 {
                let a = TAU * k as f32 / 8.;
                i.cara(&[
                    (5.6 * a.cos(), 5.6 * a.sin()),
                    (7.6 * a.cos(), 7.6 * a.sin()),
                ]);
            }
        }
        Obnovit => {
            i.oblouk(0., 0., 6.25, 0.04, 0.4);
            i.oblouk(0., 0., 6.25, 0.54, 0.9);
            i.cara(&[(6.4, -7.), (5.4, -3.4), (1.8, -4.4)]);
            i.cara(&[(-6.4, 7.), (-5.4, 3.4), (-1.8, 4.4)]);
        }
        Vynulovat => {
            i.oblouk(0., 0.5, 6., -0.36, 0.42);
            i.cara(&[(-5., -7.25), (-4.4, -3.4), (-0.6, -4.)]);
        }
        Plus => {
            i.cara(&[(-5.5, 0.), (5.5, 0.)]);
            i.cara(&[(0., -5.5), (0., 5.5)]);
        }
        Minus => i.cara(&[(-5.5, 0.), (5.5, 0.)]),
        Ochrana => i.obrys(&[
            (0., -7.5),
            (6.25, -5.25),
            (6.25, 0.5),
            (4., 4.75),
            (0., 7.5),
            (-4., 4.75),
            (-6.25, 0.5),
            (-6.25, -5.25),
        ]),
        Strih => {
            i.kruh(-4., 5., 2.25);
            i.kruh(4., 5., 2.25);
            i.cara(&[(-2.75, 3.), (3.75, -7.25)]);
            i.cara(&[(2.75, 3.), (-3.75, -7.25)]);
        }
        Skok => i.cara(&[(-7.5, 4.5), (0., 4.5), (0., -4.5), (7.5, -4.5)]),
        Oblast => {
            i.ram(-6., -5., 6., 5., 0.);
            for (x, y) in [(-6., -5.), (6., -5.), (6., 5.), (-6., 5.)] {
                i.plny(x - 1.9, y - 1.9, x + 1.9, y + 1.9, 0.5);
            }
        }
        Preskocit => {
            i.kruh(0., 0., 7.);
            i.cara(&[(-4.9, -4.9), (4.9, 4.9)]);
        }
        VsechnyKlice => {
            for x in [-5.75, 0., 5.75] {
                i.plocha(&[(x, -4.), (x + 2.5, 0.), (x, 4.), (x - 2.5, 0.)]);
            }
        }
        Prechod => {
            for y in [-5., 0., 5.] {
                i.cara(&[(-7., y), (7., y)]);
            }
            i.bod(0., 0., 2.);
        }
        Elipsa => {
            let body: Vec<_> = (0..32)
                .map(|k| {
                    let (s, c) = (TAU * k as f32 / 32.).sin_cos();
                    (7. * c, 5. * s)
                })
                .collect();
            i.obrys(&body);
            i.bod(0., 0., 1.5);
        }
        Skvrna => {
            i.kruh(-3., 3., 4.);
            i.kruh(4., -4., 3.);
            i.bod(-3., 3., 1.);
        }
        Vzhledy => {
            for (x, y) in [(0., -2.9), (-2.9, 2.4), (2.9, 2.4)] {
                i.kruh(x, y, 4.4);
            }
        }
        Klavesnice => {
            i.ram(-8., -5.25, 8., 5.25, 1.5);
            for x in [-4.5, -1.5, 1.5, 4.5] {
                i.bod(x, -1.9, 0.9);
            }
            i.cara(&[(-3.5, 2.), (3.5, 2.)]);
        }
    }
}

pub const VSECHNY: &[Ikona] = {
    use Ikona::*;
    &[
        Znak,
        Slozka,
        Projekt,
        Ukazka,
        Hrat,
        Pauza,
        Zacatek,
        Konec,
        Predchozi,
        Dalsi,
        Zpet,
        Vpred,
        Klic,
        KlicPlny,
        KlicPlus,
        KlicMinus,
        KlicPredchozi,
        KlicDalsi,
        Kopirovat,
        Vlozit,
        Nastaveni,
        Ucty,
        Asistent,
        Export,
        Ulozit,
        Porovnat,
        DelenePorovnani,
        Orez,
        OtocitVlevo,
        OtocitVpravo,
        Prizpusobit,
        Varovani,
        Info,
        Hotovo,
        Krizek,
        Kos,
        Dolu,
        Vpravo,
        Tabulka,
        Film,
        Prepaly,
        Stahnout,
        Obnovit,
        Vynulovat,
        Plus,
        Minus,
        Ochrana,
        Strih,
        Skok,
        Oblast,
        Preskocit,
        Klavesnice,
        VsechnyKlice,
        Prechod,
        Elipsa,
        Skvrna,
        Vzhledy,
    ]
};

/// Střed ikony přesně v zadaném bodě, zaokrouhlený na polovinu bodu obrazovky.
pub fn stred(r: Rect) -> Pos2 {
    pos2(
        (r.center().x * 2.).round() / 2.,
        (r.center().y * 2.).round() / 2.,
    )
}
