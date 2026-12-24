use jadro::{Geometrie, Korekce, Upravy, Vysledek, otoceni};

#[derive(Default, Clone, Debug)]
pub struct Parametry {
    /// Přidané pixely zdroje vlevo, nahoře, vpravo a dole.
    pub okraj: [u32; 4],
    pub upravy: Upravy,
    pub masky: Option<Vec<jadro::MaskaSnimku>>,
    pub skvrny: Vec<jadro::Skvrna>,
    pub zrno_semeno: u32,
    pub bez_zrna: bool,
    pub geometrie: Geometrie,
    /// Vyrovnání pohybu kamery a zkreslení objektivu.
    pub zobrazeni: Option<jadro::Zobrazeni>,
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

const MASKY: usize = 32;
const SKVRNY: usize = MASKY + 2 * jadro::MASEK * 6;
const ZOBRAZENI: usize = SKVRNY + 2 * jadro::SKVRN;
pub(crate) type Blok = [[f32; 4]; ZOBRAZENI + 4];
impl Parametry {
    pub(crate) fn blok(&self, w: u32, h: u32) -> Vysledek<([u32; 2], Blok)> {
        let [vlevo, nahore, vpravo, dole] = self.okraj;
        let w = w.saturating_sub(vlevo).saturating_sub(vpravo);
        let h = h.saturating_sub(nahore).saturating_sub(dole);
        if w == 0 || h == 0 {
            return Err(jadro::t!(
                "Okraj zabírá celou fotografii.",
                "Border covers the entire photo."
            )
            .into());
        }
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
        let (a, d, s, c, zoom) = otoceni(g, [w, h]);
        let (x, y) = (a * (r - l), d * (b - t));
        let k = (self.max_strana.unwrap_or(u32::MAX) as f32 / x.max(y)).min(1.);
        let (m, n) = ((x * k).round().max(1.), (y * k).round().max(1.));
        let (dx, dy) = (x / m / zoom, y / n / zoom);
        let (ox, oy) = ((l - 0.5) * a / zoom, (t - 0.5) * d / zoom);
        let mut p = std::array::from_fn(|_| [0.; 4]);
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
        let d = u.detail;
        p[18][1] = d.barevny_sum / 100.;
        p[18][2] = self.skvrny.len().min(jadro::SKVRN) as f32;
        p[19] = [
            d.textura / 100.,
            d.polomer,
            d.maskovani / 100.,
            if self.bez_zrna { 0. } else { d.zrno / 100. },
        ];
        p[20] = [
            (d.vinetace_stred - 50.) / 50.,
            d.vinetace_kulatost / 100.,
            (d.vinetace_mekkost - 50.) / 50.,
            d.velikost_zrna,
        ];
        p[21] = [
            w,
            h,
            (self.zrno_semeno & 65535) as f32,
            (self.zrno_semeno >> 16) as f32,
        ];
        for (i, k) in u.krivky_rgb.0.into_iter().enumerate() {
            if k != jadro::KrivkyRgb::default().0[i] {
                p[22 + i * 2] = [k[0], k[1], k[2], k[3]];
                p[23 + i * 2] = [k[4], 1., 0., 0.];
            }
        }
        for (i, k) in u.tonovani.kola.into_iter().enumerate() {
            let (s, c) = k.odstin.to_radians().sin_cos();
            p[28 + i] = [
                k.jas * 0.0015,
                k.sytost * c * 0.0012,
                k.sytost * s * 0.0012,
                0.,
            ];
            if k.jas != 0. || k.sytost != 0. {
                p[30][3] = 1.;
            }
        }
        p[28][3] = u.tonovani.vyvazeni * 0.002;
        p[29][3] = 0.025 + u.tonovani.prolnuti * 0.0025;
        // Volná složka posledního kola. Pevné rameno nad 0,99 platí i bez úprav.
        p[31][3] =
            u8::from(cfg!(windows) && u.kontrast == 0. && u.krivka == [0., 0.25, 0.5, 0.75, 1.])
                .into();
        let delka = w.max(h);
        let vlastni;
        let masky = if let Some(v) = &self.masky {
            v
        } else {
            vlastni = u.masky.into_iter().map(Into::into).collect();
            &vlastni
        };
        for (i, m) in masky
            .iter()
            .take(2 * jadro::MASEK)
            .filter(|m| !cfg!(windows) || (m.vaha != 0. && m.upravy != jadro::Mistni::default()))
            .enumerate()
        {
            let j = MASKY + i * 6;
            let ([x, y], uhel, [rx, ry]) = match m.tvar {
                jadro::Tvar::Prechod { stred, uhel, sirka } => (stred, uhel, [sirka, 0.]),
                jadro::Tvar::Elipsa {
                    stred,
                    uhel,
                    polomery,
                } => (stred, uhel, polomery),
            };
            let (s, c) = uhel.to_radians().sin_cos();
            p[j] = [x * w, y * h, c, s];
            p[j + 1] = [rx * delka, ry * delka, m.mekkost / 100., m.vaha];
            p[j + 2] = [m.jas.od, m.jas.do_, m.jas.mekkost, m.jas_vaha];
            let v = m.upravy;
            p[j + 3] = [
                v.expozice,
                v.kontrast / 100.,
                v.svetla / 100.,
                v.stiny / 100.,
            ];
            p[j + 4] = [v.teplota, v.odstin, v.sytost, v.zretelnost].map(|x| x / 100.);
            p[18][3] += 1.;
            p[j + 5][0] = m.obratit;
        }
        for (i, v) in self.skvrny.iter().take(jadro::SKVRN).enumerate() {
            let j = SKVRNY + 2 * i;
            p[j] = [v.cil[0] * w, v.cil[1] * h, v.zdroj[0] * w, v.zdroj[1] * h];
            p[j + 1][0] = v.polomer * delka;
        }
        if let Some(z) = self.zobrazeni {
            let k = z.k as f32;
            let matice = z.matice.map(|radek| radek.map(|v| v as f32));
            if !k.is_finite() || matice.iter().flatten().any(|v| !v.is_finite()) {
                return Err(jadro::t!(
                    "Neplatné zobrazení stabilizace.",
                    "Invalid stabilization transform."
                )
                .into());
            }
            p[ZOBRAZENI] = [1., k, w.hypot(h) * 0.5, 0.];
            for (i, [a, b, c]) in matice.into_iter().enumerate() {
                p[ZOBRAZENI + 1 + i] = [a, b, c, 0.];
            }
            p[ZOBRAZENI + 1][3] = c * ox + s * oy;
            p[ZOBRAZENI + 2][3] = -s * ox + c * oy;
        }
        // 21.xy je vnitřní rozměr. Volné složky 232.w a 235.w určují
        // počátek fotografie v textuře i při vypnuté stabilizaci.
        p[ZOBRAZENI][3] = vlevo as f32;
        p[ZOBRAZENI + 3][3] = nahore as f32;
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
    use jadro::{na_zdroj, ze_zdroje};
    #[test]
    fn rozlozeni_shaderu() {
        use wgpu::naga::{ArraySize, TypeInner, front::wgsl, valid};
        let kod = include_str!("shadery/editor.wgsl");
        let modul = wgsl::parse_str(kod).unwrap_or_else(|e| panic!("{}", e.emit_to_string(kod)));
        valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
            .validate(&modul)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(kod)));
        let (_, v) = modul
            .global_variables
            .iter()
            .find(|(_, v)| v.name.as_deref() == Some("p"))
            .unwrap();
        let TypeInner::Array {
            size: ArraySize::Constant(n),
            stride,
            ..
        } = modul.types[v.ty].inner
        else {
            panic!()
        };
        assert_eq!(
            (stride, n.get() as usize),
            (16, std::mem::size_of::<Blok>() / 16)
        );
    }
    #[test]
    fn vnitrni_rozmer() {
        let mut p = Parametry {
            max_strana: Some(350),
            ..Default::default()
        };
        for z in [None, Some(jadro::Zobrazeni::default())] {
            p.zobrazeni = z;
            p.okraj = [0; 4];
            let (rozmer, mut vzor) = p.blok(800, 600).unwrap();
            p.okraj = [24, 17, 3, 7];
            vzor[ZOBRAZENI][3] = 24.;
            vzor[ZOBRAZENI + 3][3] = 17.;
            assert_eq!(p.blok(827, 624).unwrap(), (rozmer, vzor));
        }
        for okraj in [[4, 0, 6, 0], [0, 2, 0, 9], [u32::MAX; 4]] {
            p.okraj = okraj;
            assert!(p.blok(10, 10).is_err());
        }
    }

    #[test]
    fn blok_zobrazeni() {
        let mut p = Parametry::default();
        let ([w, h], puvodni) = p.blok(800, 600).unwrap();
        assert_eq!([w, h], [800, 600]);
        assert_eq!(ZOBRAZENI, 232);
        assert_eq!(puvodni[0], [1., 0., 0., 1.]);
        assert_eq!(puvodni[1], [0., 0., 800., 600.]);
        assert_eq!(puvodni[9], [1., 1., 1., 0.]);
        assert_eq!(puvodni[21], [800., 600., 0., 0.]);
        assert_eq!(puvodni[ZOBRAZENI..], [[0.; 4]; 4]);

        let z = jadro::Zobrazeni {
            matice: [[1., 0.25, 0.125], [-0.25, 1., -0.125], [0.5, 0.25, 1.]],
            k: -0.125,
        };
        p.zobrazeni = Some(z);
        let (_, blok) = p.blok(800, 600).unwrap();
        assert_eq!(blok[..ZOBRAZENI], puvodni[..ZOBRAZENI]);
        assert_eq!(
            blok[ZOBRAZENI..],
            [
                [1., -0.125, 500., 0.],
                [1., 0.25, 0.125, -400.],
                [-0.25, 1., -0.125, -300.],
                [0.5, 0.25, 1., 0.],
            ]
        );
        p.zobrazeni = Some(jadro::Zobrazeni { k: f64::NAN, ..z });
        assert!(p.blok(800, 600).is_err());
        let mut z = z;
        z.matice[2][1] = f64::INFINITY;
        p.zobrazeni = Some(z);
        assert!(p.blok(800, 600).is_err());
    }
    #[test]
    fn presnost_zobrazeni() {
        let z = jadro::Zobrazeni {
            matice: jadro::Poza::ze_slozek([0.08, -0.06, 5f64.to_radians(), 0.]).matice(0.7),
            k: -0.08,
        };
        let p = Parametry {
            geometrie: Geometrie {
                orez: [0.07, 0.11, 0.95, 0.88],
                ctvrtky: 1,
                narovnani: 13.,
            },
            zobrazeni: Some(z),
            ..Default::default()
        };
        for w in [8192, 16384] {
            let h = w * 3 / 4;
            let rozmer = [w as f32, h as f32];
            let ([m, n], b) = p.blok(w, h).unwrap();
            let [_, k, r, _] = b[ZOBRAZENI];
            for i in 0..=32 {
                for j in 0..=32 {
                    let uv = [
                        (m - 1) as f32 * i as f32 / 32. + 0.5,
                        (n - 1) as f32 * j as f32 / 32. + 0.5,
                    ];
                    let [x, y] = [0, 1].map(|c| {
                        (b[ZOBRAZENI + 1 + c][3] + uv[0] * b[0][c] + uv[1] * b[0][c + 2]) / r
                    });
                    let [a, d, w] = [1, 2, 3].map(|i| {
                        let [a, d, e, _] = b[ZOBRAZENI + i];
                        a * x + d * y + e
                    });
                    let (x, y) = (a / w, d / w);
                    let f = 1. + k * (x * x + y * y);
                    let skutecne = [x, y].map(|v| v * f * r);
                    let podil =
                        na_zdroj(&p.geometrie, rozmer, [uv[0] / m as f32, uv[1] / n as f32]);
                    let r64 = f64::from(rozmer[0]).hypot(f64::from(rozmer[1])) * 0.5;
                    let ocekavane = z.na_fotku(
                        [0, 1].map(|c| (f64::from(podil[c]) - 0.5) * f64::from(rozmer[c]) / r64),
                    );
                    let [dx, dy] = [0, 1].map(|c| {
                        f64::from(skutecne[c] + rozmer[c] * 0.5 - 0.5)
                            - (ocekavane[c] * r64 + f64::from(rozmer[c]) * 0.5 - 0.5)
                    });
                    assert!(dx.hypot(dy) < 0.05, "{dx}, {dy}");
                }
            }
        }
    }
    #[test]
    fn masky_a_skvrny_v_pracovnim_rozliseni() {
        let m = jadro::Maska {
            id: 1,
            tvar: jadro::Tvar::Elipsa {
                stred: [0.25, 0.5],
                polomery: [0.125, 0.25],
                uhel: 0.,
            },
            sila: 50.,
            mekkost: 25.,
            obratit: true,
            jas: None,
            upravy: jadro::Mistni {
                expozice: 1.,
                ..Default::default()
            },
        };
        let mut p = Parametry {
            masky: Some(vec![m.into(); 12]),
            skvrny: vec![
                jadro::Skvrna {
                    cil: [0.5, 0.25],
                    zdroj: [0.75, 0.5],
                    polomer: 0.125
                };
                64
            ],
            ..Default::default()
        };
        for k in [1, 4] {
            let (_, b) = p.blok(800 / k, 400 / k).unwrap();
            let s = k as f32;
            assert_eq!(b[18], [0., 0., 64., 12.]);
            assert_eq!(b[98], [200. / s, 200. / s, 1., 0.]);
            assert_eq!(b[99], [100. / s, 200. / s, 0.25, 0.5]);
            assert_eq!(b[101][0], 1.);
            assert_eq!(b[103][0], 1.);
            assert_eq!(b[230], [400. / s, 100. / s, 600. / s, 200. / s]);
            assert_eq!(b[231][0], 100. / s);
        }
        let mut prazdna = jadro::MaskaSnimku::from(m);
        prazdna.upravy = Default::default();
        p.masky = Some(vec![prazdna, m.into()]);
        let (_, b) = p.blok(800, 400).unwrap();
        assert_eq!(b[18][3], if cfg!(windows) { 1. } else { 2. });
        if cfg!(windows) {
            assert_eq!(b[MASKY + 3][0], 1.);
        }
        p.upravy.masky.push(m);
        p.masky = None;
        assert_eq!(p.blok(800, 400).unwrap().1[18][3], 1.);
        p.masky = Some(vec![]);
        assert_eq!(p.blok(800, 400).unwrap().1[18][3], 0.);
    }
    #[test]
    fn prevod_souradnic() {
        for ctvrtky in 0..4 {
            for narovnani in [-45., 0., 16.5] {
                let g = Geometrie {
                    ctvrtky,
                    narovnani,
                    orez: [0.12, 0.21, 0.93, 0.77],
                };
                let (_, p) = Parametry {
                    geometrie: g.clone(),
                    ..Default::default()
                }
                .blok(751, 333)
                .unwrap();
                let r = [751., 333.];
                for bod in [[0., 0.], [0.2, 0.7], [1., 1.]] {
                    let z = na_zdroj(&g, r, bod);
                    let v = ze_zdroje(&g, r, z);
                    for i in 0..2 {
                        assert!((v[i] - bod[i]).abs() < 1e-5);
                        assert!(
                            (z[i] * r[i]
                                - p[1][i]
                                - p[0][i] * bod[0] * p[1][2]
                                - p[0][i + 2] * bod[1] * p[1][3])
                                .abs()
                                < 0.001
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn neutralni_zisky_a_korekce() {
        let mut p = Parametry::default();
        let (_, b) = p.blok(1, 1).unwrap();
        assert_eq!(b[2], [1., 1., 1., 0.]);
        assert_eq!(b[3], [1., 1., 1., 0.]);
        assert_eq!(b[31][3] > 0., cfg!(windows));
        p.upravy.krivka[2] = 0.6;
        assert_eq!(p.blok(1, 1).unwrap().1[31][3], 0.);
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
