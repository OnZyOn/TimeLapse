use jadro::{Geometrie, Korekce, Upravy, Vysledek};

#[derive(Default, Clone, Debug)]
pub struct Parametry {
    pub upravy: Upravy,
    pub geometrie: Geometrie,
    pub korekce: Korekce,
    pub opar_svetlo: Option<[f32; 3]>,
    pub max_strana: Option<u32>,
    /// Přidat základní tónovou křivku pro RAW, který Core Image předává plochý.
    pub raw: bool,
}

#[derive(Clone, Debug)]
pub struct Vystup {
    pub sirka: u32,
    pub vyska: u32,
    pub data: Vec<[u16; 4]>,
}

pub(crate) type Blok = [[f32; 4]; 19];
impl Parametry {
    pub(crate) fn blok(&self, w: u32, h: u32) -> Vysledek<([u32; 2], Blok)> {
        let g = &self.geometrie;
        let [l, t, r, b] = g.orez.map(|x| x.clamp(0., 1.));
        if !(r > l && b > t && g.narovnani.is_finite()) || self.max_strana == Some(0) {
            return Err(jadro::t!(
                "Neplatný ořez nebo velikost výstupu.",
                "Invalid crop or output size."
            )
            .into());
        }
        let (w, h) = (w as f32, h as f32);
        let (a, d) = if g.ctvrtky % 2 == 1 { (h, w) } else { (w, h) };
        let (s, c) = g.narovnani.clamp(-45., 45.).to_radians().sin_cos();
        let zoom = c + s.abs() * (a / d).max(d / a);
        let (s, c) = match g.ctvrtky % 4 {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        };
        let (x, y) = (a * (r - l), d * (b - t));
        let k = (self.max_strana.unwrap_or(u32::MAX) as f32 / x.max(y)).min(1.);
        let (m, n) = ((x * k).round().max(1.), (y * k).round().max(1.));
        let (dx, dy) = (x / m / zoom, y / n / zoom);
        let (ox, oy) = ((l - 0.5) * a / zoom, (t - 0.5) * d / zoom);
        let mut p = [[0.; 4]; 19];
        p[0] = [c * dx, -s * dx, s * dy, c * dy];
        p[1] = [w * 0.5 + c * ox + s * oy, h * 0.5 - s * ox + c * oy, m, n];
        let mut u = self.upravy.clone();
        u.omez();
        let v = &self.korekce;
        let ev = |x: f32| {
            if x.is_finite() {
                x.clamp(-24., 24.).exp2()
            } else {
                1.
            }
        };
        let e = ev(u.expozice + v.ev());
        p[2] = [e * ev(v.barva[0]), e, e * ev(v.barva[1]), u.sum / 100.];
        // Zisky v prostoru Bradford, relativní posun vůči dennímu světlu.
        let teplo = (u.teplota / 6500.).log2();
        let ton = u.odstin / 100.;
        p[3] = [
            ev(0.19 * teplo + 0.12 * ton),
            ev(-0.06 * teplo - 0.23 * ton),
            ev(-0.66 * teplo + 0.18 * ton),
            u.opar / 100.,
        ];
        let [r, g, b] = self
            .opar_svetlo
            .unwrap_or([1.; 3])
            .map(|x| if x.is_finite() { x.clamp(0., 64.) } else { 1. });
        p[4] = [r, g, b, u.zretelnost / 100.];
        p[5] = [u.svetla, u.stiny, u.bila, u.cerna].map(|x| x / 100.);
        p[6] = [u.kontrast, u.zivost, u.sytost, u.vinetace].map(|x| x / 100.);
        p[7] = [u.krivka[0], u.krivka[1], u.krivka[2], u.krivka[3]];
        p[8] = [
            u.krivka[4],
            u.doostreni / 100.,
            (u.hsl != [[0.; 3]; 8] || u.zivost != 0. || u.sytost != 0.) as u8 as f32,
            n * dy,
        ];
        p[9] = [dx, dy, c, s];
        for (i, [h, s, l]) in u.hsl.into_iter().enumerate() {
            p[10 + i] = [
                h / 100.,
                s / 100.,
                l / 100.,
                [29., 55., 105., 145., 195., 264., 300., 338.][i],
            ];
        }
        p[18][0] = u8::from(self.raw).into();
        Ok(([m as u32, n as u32], p))
    }
}

/// Pevná výstupní křivka pro nezáporný lineární jas RAW.
pub fn raw_krivka(x: f32) -> f32 {
    let x = x.max(0.);
    x * ((x + 0.168) / (x * (x + 0.23515) + 0.21))
}

#[cfg(test)]
mod testy {
    use super::*;
    #[test]
    fn neutralni_zisky_a_korekce() {
        let mut p = Parametry::default();
        let (_, b) = p.blok(1, 1).unwrap();
        assert_eq!(b[2], [1., 1., 1., 0.]);
        assert_eq!(b[3], [1., 1., 1., 0.]);
        p.korekce = Korekce {
            skok: 2.,
            blikani: -0.5,
            barva: [1., -1.],
        };
        p.upravy.expozice = -0.5;
        let (_, b) = p.blok(1, 1).unwrap();
        assert_eq!(b[2], [4., 2., 1., 0.]);
        p.geometrie.orez = [0.6, 0., 0.1, 1.];
        assert!(p.blok(1, 1).is_err());
    }
    #[test]
    fn rohy_po_narovnani() {
        let mut p = Parametry::default();
        for (w, h) in [(1, 1), (3, 2), (130, 800), (10000, 6000)] {
            for c in 0..4 {
                p.geometrie.ctvrtky = c;
                for uhel in [-45., -8., 0., 19., 45.] {
                    p.geometrie.narovnani = uhel;
                    let ([m, n], b) = p.blok(w, h).unwrap();
                    assert_eq!([m, n], if c % 2 == 0 { [w, h] } else { [h, w] });
                    for i in [0., m as f32] {
                        for j in [0., n as f32] {
                            for (k, mez) in [w, h].into_iter().enumerate() {
                                let bod = b[1][k] + i * b[0][k] + j * b[0][k + 2];
                                assert!((-0.002..=mez as f32 + 0.002).contains(&bod));
                            }
                        }
                    }
                }
            }
        }
    }
}
