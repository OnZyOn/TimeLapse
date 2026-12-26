use half::f16;
use image::{DynamicImage, ImageDecoder, ImageEncoder};
use jadro::{Chyba, Metadata, Obraz, VolbyRaw, Vysledek, je_raw, t};
use rawler::{
    RawImage, RawImageData,
    decoders::WellKnownIFD,
    imgop::{
        Point, Rect,
        matrix::{multiply as mul, multiply_row1 as mv, pseudo_inverse as inv, transform_1d},
        sensor::{
            Demosaic, SensorType, bayer::ppg::PPGDemosaic, xtrans::bilinear::XTransBilinearDemosaic,
        },
        xyz::Illuminant,
    },
    pixarray::PixF32,
    rawimage::RawPhotometricInterpretation,
    rawsource::RawSource,
    tags::DngTag,
};
use rayon::prelude::*;
use std::hint::select_unpredictable as vyber;
use std::{
    array::from_fn,
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::Path,
};
type V = [f32; 3];
type M = [V; 3];
pub fn uvolni() {}
fn chyba(e: impl std::fmt::Display) -> Chyba {
    e.to_string().into()
}
fn cti<T>(c: &Path, f: impl FnOnce() -> Vysledek<T>) -> Vysledek<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| {
            Err(t!(
                "Poškozený nebo nepodporovaný obrázek.",
                "Damaged or unsupported image."
            )
            .into())
        })
        .map_err(|e| Chyba::Soubor {
            cesta: c.display().to_string(),
            duvod: e.to_string(),
        })
}
fn orez(r: &RawImage) -> Rect {
    r.crop_area
        .or(r.active_area)
        .unwrap_or(Rect::new(Point::zero(), r.dim()))
}
fn orientace(r: &RawImage) -> u16 {
    r.orientation.to_u16()
}
fn rozmer(w: u32, h: u32, o: u16) -> (u32, u32) {
    if (5..=8).contains(&o) { (h, w) } else { (w, h) }
}
fn cil(w: u32, h: u32, m: u32) -> (u32, u32) {
    let d = w.max(h);
    if m == 0 || m >= d {
        return (w, h);
    }
    let z = |a| ((a as u64 * m as u64 / d as u64) as u32).max(1);
    (z(w), z(h))
}
// Stejně jako ImageIO interpretujeme místní čas z EXIF jako UTC, bez OffsetTimeOriginal.
fn cas(s: &str, z: &str) -> Option<f64> {
    let [mut y, m, d, h, i, v]: [i64; 6] = s
        .trim()
        .split([':', ' '])
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let prestup = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    if !(1..=9999).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=[
            31,
            28 + prestup as i64,
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ][m as usize - 1])
            .contains(&d)
        || !(0..24).contains(&h)
        || !(0..60).contains(&i)
        || !(0..60).contains(&v)
    {
        return None;
    }
    y -= (m <= 2) as i64;
    let dni = 365 * y + y / 4 - y / 100 + y / 400 + (153 * ((m + 9) % 12) + 2) / 5 + d - 719469;
    Some(
        (dni * 86400 + h * 3600 + i * 60 + v) as f64
            + format!("0.{}", z.trim()).parse::<f64>().unwrap_or_default(),
    )
}
pub fn metadata(c: &Path) -> Vysledek<Metadata> {
    crate::pockej_na_soubor(c)?;
    cti(c, || {
        use exif::{In, Tag as T, Value};
        let mut m = Metadata::default();
        let mut o = 1;
        if je_raw(c) {
            let s = RawSource::new(c)?;
            let d = rawler::get_decoder(&s).map_err(chyba)?;
            // DNG dekodér rawleru rozbaluje obraz i v režimu dummy.
            // Při importu stačí načíst DefaultCropSize přímo ze senzorového IFD.
            let info = d.raw_metadata(&s, &Default::default()).ok();
            let velikost =
                if c.extension().is_some_and(|x| x.eq_ignore_ascii_case("dng")) && info.is_some() {
                    d.ifd(WellKnownIFD::Raw).ok().flatten().and_then(|i| {
                        i.get_entry(DngTag::DefaultCropOrigin)?;
                        let a = i.get_entry(DngTag::DefaultCropSize)?;
                        Some((a.force_usize(0) as u32, a.force_usize(1) as u32))
                    })
                } else {
                    None
                };
            if let Some(wh) = velikost {
                (m.sirka, m.vyska) = wh
            } else {
                let r = d.raw_image(&s, &Default::default(), true).map_err(chyba)?;
                let a = orez(&r);
                m.sirka = a.width() as _;
                m.vyska = a.height() as _;
                o = orientace(&r);
                m.fotoaparat = r.model;
            }
            if let Some(info) = info {
                if m.fotoaparat.is_empty() {
                    m.fotoaparat = d
                        .ifd(WellKnownIFD::Root)
                        .ok()
                        .flatten()
                        .and_then(|i| {
                            i.get_entry(rawler::tags::TiffCommonTag::Model)?
                                .value
                                .as_string()
                                .cloned()
                        })
                        .unwrap_or(info.model);
                }
                let e = info.exif;
                o = e.orientation.unwrap_or(o);
                m.zaverka = e.exposure_time.map(|q| q.n as f64 / q.d as f64);
                m.clona = e.fnumber.map(|q| q.n as f64 / q.d as f64);
                m.iso = e
                    .iso_speed_ratings
                    .map(f64::from)
                    .or(e.iso_speed.map(f64::from));
                m.korekce = e.exposure_bias.map(|q| q.n as f64 / q.d as f64);
                m.cas = cas(
                    &e.date_time_original.unwrap_or_default(),
                    &e.sub_sec_time_original.unwrap_or_default(),
                );
                m.objektiv = e.lens_model.unwrap_or_default();
            }
        } else {
            (m.sirka, m.vyska) = rastr(c, false)?.0;
        }
        if (!je_raw(c) || m.cas.is_none() || m.iso.is_none())
            && let Ok(e) =
                exif::Reader::new().read_from_container(&mut BufReader::new(File::open(c)?))
        {
            let pole = |t| e.get_field(t, In::PRIMARY).map(|p| &p.value);
            let text = |t| match pole(t) {
                Some(Value::Ascii(a)) => a.first().map(|b| String::from_utf8_lossy(b).into_owned()),
                _ => None,
            };
            let cislo = |t| match pole(t)? {
                Value::Rational(a) => Some(a.first()?.to_f64()),
                Value::SRational(a) => Some(a.first()?.to_f64()),
                v => v.get_uint(0).map(f64::from),
            };
            if !je_raw(c) {
                o = cislo(T::Orientation).map_or(o, |n| n as u16);
            }
            m.zaverka = cislo(T::ExposureTime).or(m.zaverka);
            m.clona = cislo(T::FNumber).or(m.clona);
            m.korekce = cislo(T::ExposureBiasValue).or(m.korekce);
            m.iso = cislo(T::PhotographicSensitivity)
                .or_else(|| cislo(T::ISOSpeed))
                .or_else(|| cislo(T::StandardOutputSensitivity))
                .or(m.iso);
            m.cas = cas(
                &text(T::DateTimeOriginal).unwrap_or_default(),
                &text(T::SubSecTimeOriginal).unwrap_or_default(),
            )
            .or(m.cas);
            m.fotoaparat = text(T::Model).unwrap_or(m.fotoaparat);
            m.objektiv = text(T::LensModel).unwrap_or(m.objektiv);
        }
        for s in [&mut m.fotoaparat, &mut m.objektiv] {
            *s = s
                .trim_matches(|a: char| a.is_whitespace() || a.is_control())
                .to_owned()
        }
        m.clona = m.clona.filter(|x| *x > 0. && x.is_finite());
        m.zaverka = m.zaverka.filter(|x| x.is_finite());
        m.korekce = m.korekce.filter(|x| x.is_finite());
        (m.sirka, m.vyska) = rozmer(m.sirka, m.vyska, o);
        Ok(m)
    })
}

fn matice(r: &RawImage, k: f32) -> M {
    let najdi = |i| r.color_matrix.get(&i).and_then(|v| transform_1d::<3, 3>(v));
    let b = najdi(Illuminant::D65)
        .or_else(|| {
            r.color_matrix
                .iter()
                .min_by_key(|(i, _)| **i as u16)
                .and_then(|(_, v)| transform_1d(v))
        })
        .unwrap_or_else(|| from_fn(|i| r.xyz_to_cam[i]));
    let a = najdi(Illuminant::A).unwrap_or(b);
    let t = ((1. / k - 1. / 6504.) / (1. / 2856. - 1. / 6504.)).clamp(0., 1.);
    from_fn(|i| from_fn(|j| b[i][j] + t * (a[i][j] - b[i][j])))
}
// Planckova křivka v CIE 1960 uv, odstín ve směru normály.
fn uv(k: f32) -> [f32; 2] {
    [
        (0.86011776 + 1.5411825e-4 * k + 1.286_412e-7 * k * k)
            / (1. + 8.424202e-4 * k + 7.081452e-7 * k * k),
        (0.31739873 + 4.2280625e-5 * k + 4.2048169e-8 * k * k)
            / (1. - 2.8974182e-5 * k + 1.6145605e-7 * k * k),
    ]
}
fn normal(k: f32) -> [f32; 2] {
    let [u, v] = uv(k - 1.);
    let [a, b] = uv(k + 1.);
    let n = (a - u).hypot(b - v);
    [(b - v) / n, (u - a) / n]
}
fn bila(k: f32, t: f32) -> V {
    let [a, b] = normal(k);
    let [x, y] = uv(k);
    let (u, v) = (x + a * t / 3000., y + b * t / 3000.);
    [1.5 * u / v, 1., (2. - 0.5 * u - 5. * v) / v]
}
fn volby(r: &RawImage, zaklad: f32) -> VolbyRaw {
    let mut k = 5500.;
    let mut t = 0.;
    if r.wb_coeffs[..3].iter().all(|x| x.is_finite() && *x > 0.) {
        for _ in 0..10 {
            let [x, y, z] = mv(&inv(matice(r, k)), &from_fn(|i| 1. / r.wb_coeffs[i]));
            let d = x + 15. * y + 3. * z;
            let (u, v) = (4. * x / d, 6. * y / d);
            let chyba = |a| {
                let [p, q] = uv(a);
                (p - u).hypot(q - v)
            };
            let (mut l, mut h) = (1667., 25000.);
            for _ in 0..32 {
                let a = (2. * l + h) / 3.;
                let b = (l + 2. * h) / 3.;
                if chyba(a) < chyba(b) { h = b } else { l = a }
            }
            k = (l + h) * 0.5;
            let [a, b] = normal(k);
            let [p, q] = uv(k);
            t = ((u - p) * a + (v - q) * b) * 3000.;
        }
    }
    VolbyRaw {
        dekoder: "rawler".into(),
        teplota: k,
        odstin: t,
        zaklad,
    }
}
fn prevod(r: &RawImage, v: &VolbyRaw) -> (M, V) {
    let w = bila(v.teplota, v.odstin);
    let m = matice(r, v.teplota);
    let b = mv(&m, &w);
    let br = [
        [0.8951, 0.2664, -0.1614],
        [-0.7502, 1.7135, 0.0367],
        [0.0389, -0.0685, 1.0296],
    ];
    let d = mv(&br, &[0.95047, 1., 1.08883]);
    let a = mv(&br, &w);
    let adapt = mul(&inv(br), &from_fn(|i| br[i].map(|x| x * d[i] / a[i])));
    let rec = [
        [1.716651, -0.355671, -0.253366],
        [-0.666684, 1.616481, 0.015769],
        [0.01764, -0.042771, 0.942103],
    ];
    let z = (v.zaklad + 1.).exp2();
    (
        mul(&mul(&rec, &adapt), &inv(m)).map(|row| row.map(|x| x * b[1] * z)),
        b.map(|x| x / b[1]),
    )
}
#[derive(Default)]
struct Optika {
    warp: Vec<[f32; 6]>,
    stred: [f32; 2],
    vineta: Option<[f32; 7]>,
    mapy: Vec<Mapa>,
}
struct Mapa {
    w: usize,
    h: usize,
    kanaly: usize,
    k: usize,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    data: Vec<f32>,
}
fn cislo(b: &[u8], i: usize) -> usize {
    u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
impl Optika {
    fn pridej(&mut self, b: &[u8]) {
        if b.len() < 4 {
            return;
        }
        let mut p = 4;
        for _ in 0..cislo(b, 0) {
            if p + 16 > b.len() {
                break;
            }
            let id = cislo(b, p);
            let n = cislo(b, p + 12);
            p += 16;
            let Some(d) = b.get(p..p + n) else { break };
            p += n;
            let f = |i: usize| f64::from_be_bytes(d[i..i + 8].try_into().unwrap()) as f32;
            match id {
                1 if n >= 68 => {
                    let k = cislo(d, 0);
                    if matches!(k, 1 | 3) && n >= 20 + 48 * k {
                        self.warp = (0..k).map(|j| from_fn(|i| f(4 + j * 48 + i * 8))).collect();
                        self.stred = [f(4 + 48 * k), f(12 + 48 * k)];
                    }
                }
                3 if n >= 56 => self.vineta = Some(from_fn(|i| f(i * 8))),
                9 if n >= 76 => {
                    let (w, h, kanaly) = (cislo(d, 36), cislo(d, 32), cislo(d, 72));
                    if w > 0
                        && h > 0
                        && matches!(kanaly, 1 | 3)
                        && w.saturating_mul(h).saturating_mul(kanaly) == (n - 76) / 4
                    {
                        self.mapy.push(Mapa {
                            w,
                            h,
                            kanaly,
                            k: cislo(d, 16),
                            x: f(64),
                            y: f(56),
                            dx: 1. / f(48),
                            dy: 1. / f(40),
                            data: d[76..]
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|a| f32::from_be_bytes(*a))
                                .collect(),
                        });
                    }
                }
                _ => {}
            }
        }
    }
    fn body(&self, x: f32, y: f32, w: f32, h: f32) -> [(f32, f32); 3] {
        let [u, v] = self.stred;
        let (dx, dy, r) = polomer(x, y, w, h, u, v);
        let l = ((u.max(1. - u) * w).powi(2) + (v.max(1. - v) * h).powi(2)).sqrt();
        let bod = |[a, b, c, d, e, f]: [f32; 6]| {
            let z = a + r * (b + r * (c + r * d));
            (
                u * w + dx * z + (2. * e * dx * dy + f * (3. * dx * dx + dy * dy)) / l,
                v * h + dy * z + (2. * f * dx * dy + e * (3. * dy * dy + dx * dx)) / l,
            )
        };
        match self.warp.as_slice() {
            [a, b, c] if a != b || a != c => [bod(*a), bod(*b), bod(*c)],
            [a, ..] => [bod(*a); 3],
            [] => [(x, y); 3],
        }
    }
    fn zisk(&self, x: f32, y: f32, w: f32, h: f32) -> V {
        let mut g = [1.; 3];
        if let Some([a, b, c, d, e, u, v]) = self.vineta {
            let (_, _, r) = polomer(x, y, w, h, u, v);
            g = [1. + r * (a + r * (b + r * (c + r * (d + r * e)))); 3]
        }
        for m in &self.mapy {
            let a = ((x / w - m.x) * m.dx).clamp(0., (m.w - 1) as f32);
            let b = ((y / h - m.y) * m.dy).clamp(0., (m.h - 1) as f32);
            let (i, j) = (a as usize, b as usize);
            let (u, v) = (a - i as f32, b - j as f32);
            for (k, z) in g.iter_mut().enumerate() {
                if m.kanaly == 1 && self.mapy.len() > 1 && k != m.k {
                    continue;
                }
                let radek = |r| {
                    let p = (r * m.w + i) * m.kanaly + k % m.kanaly;
                    let q = if i + 1 < m.w { p + m.kanaly } else { p };
                    m.data[p] * (1. - u) + m.data[q] * u
                };
                *z *= radek(j) * (1. - v) + radek((j + 1).min(m.h - 1)) * v;
            }
        }
        g
    }
}
fn polomer(x: f32, y: f32, w: f32, h: f32, u: f32, v: f32) -> (f32, f32, f32) {
    let a = x - u * w;
    let b = y - v * h;
    let r = (a * a + b * b) / ((u.max(1. - u) * w).powi(2) + (v.max(1. - v) * h).powi(2));
    (a, b, r)
}
fn raw(c: &Path, dummy: bool) -> Vysledek<(RawImage, f32, Optika)> {
    let s = RawSource::new(c)?;
    let d = rawler::get_decoder(&s).map_err(chyba)?;
    let mut r = d.raw_image(&s, &Default::default(), dummy).map_err(chyba)?;
    if let Some(o) = d
        .raw_metadata(&s, &Default::default())
        .ok()
        .and_then(|i| i.exif.orientation)
    {
        r.orientation = rawler::Orientation::from_u16(o)
    }
    let mut opt = Optika::default();
    let ev = d
        .ifd(WellKnownIFD::Root)
        .ok()
        .flatten()
        .and_then(|i| {
            i.get_entry(DngTag::BaselineExposure)
                .map(|e| e.force_f32(0))
        })
        .unwrap_or(0.);
    if !dummy && let Ok(Some(i)) = d.ifd(WellKnownIFD::Raw) {
        for tag in [DngTag::OpcodeList2, DngTag::OpcodeList3] {
            if let Some(e) = i.get_entry(tag) {
                opt.pridej(e.value.get_data())
            }
        }
    }
    Ok((r, ev, opt))
}
pub fn volby_raw(c: &Path) -> Vysledek<Option<VolbyRaw>> {
    if !je_raw(c) {
        metadata(c)?;
        return Ok(None);
    }
    crate::pockej_na_soubor(c)?;
    cti(c, || {
        let (r, e, _) = raw(c, true)?;
        Ok(Some(volby(&r, e)))
    })
}
fn mozaika(r: RawImage, pul: bool) -> Vysledek<Vec<V>> {
    if matches!(r.photometric, RawPhotometricInterpretation::LinearRaw) && r.cpp == 3 {
        let b = r.blacklevel.as_vec();
        let a = r.whitelevel.as_vec();
        let data = r.data.as_f32();
        return Ok(data
            .par_chunks_exact(3)
            .map(|p| {
                from_fn(|i| {
                    let c = b[i % b.len()];
                    ((p[i] - c) / (a[i % a.len()] - c).max(1.)).clamp(0., 1.)
                })
            })
            .collect());
    }
    let (w, h) = (r.width, r.height);
    let RawPhotometricInterpretation::Cfa(cfg) = &r.photometric else {
        return Err(t!("Nepodporovaný typ RAW.", "Unsupported RAW type.").into());
    };
    let b = r.blacklevel.as_bayer_array();
    let a = r.whitelevel.as_bayer_array();
    let s: [f32; 4] = from_fn(|i| 1. / (a[i] - b[i]).max(1.));
    let vzorek = |i: usize, k: usize| {
        let p = match &r.data {
            RawImageData::Integer(v) => v[i] as f32,
            RawImageData::Float(v) => v[i],
        };
        ((p - b[k]) * s[k]).clamp(0., 1.)
    };
    if pul {
        let barvy: [usize; 4] = from_fn(|k| cfg.cfa.color_at(k / 2, k % 2));
        return Ok((0..w * h / 4)
            .into_par_iter()
            .map(|j| {
                let i = j / (w / 2) * 2 * w + j % (w / 2) * 2;
                let mut p = [0.; 3];
                for k in 0..4 {
                    p[barvy[k]] += vzorek(i + k / 2 * w + k % 2, k)
                }
                p[1] *= 0.5;
                p
            })
            .collect());
    }
    let mut data = vec![0.; w * h];
    data.par_chunks_mut(w).enumerate().for_each(|(y, radek)| {
        let k = y % 2 * 2;
        let zac = y * w;
        for (x, z) in radek.iter_mut().enumerate() {
            *z = vzorek(zac + x, k + x % 2);
        }
    });
    drop(r.data);
    let p = PixF32::new_with(data, w, h);
    if cfg.sensor == SensorType::Bayer && cfg.cfa.width == 2 && cfg.cfa.height == 2 {
        let barvy = from_fn(|i| cfg.cfa.color_at(i / 2, i % 2));
        if matches!(
            barvy,
            [0, 1, 1, 2] | [2, 1, 1, 0] | [1, 2, 0, 1] | [1, 0, 2, 1]
        ) {
            return Ok(ppg(p.pixels(), w, h, barvy));
        }
    }
    Ok(match cfg.sensor {
        SensorType::Bayer => PPGDemosaic::new().demosaic(&p, &cfg.cfa, &cfg.colors, p.rect()),
        SensorType::Xtrans => {
            XTransBilinearDemosaic::new().demosaic(&p, &cfg.cfa, &cfg.colors, p.rect())
        }
    }
    .data)
}
// PPG na dvou skalárních rovinách. Pro dopočet R/B stačí původní vzorky
// a zelená v místech R/B. Oba směry čtou jen hotové řádky.
fn ppg(p: &[f32], w: usize, h: usize, barvy: [usize; 4]) -> Vec<V> {
    let okraj = |x: usize, y: usize| {
        let mut suma = [0.; 3];
        let mut pocet = [0u8; 3];
        for j in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for i in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let k = barvy[j % 2 * 2 + i % 2];
                suma[k] += p[j * w + i];
                pocet[k] += 1;
            }
        }
        let k = barvy[y % 2 * 2 + x % 2];
        from_fn(|i| {
            if i == k {
                p[y * w + x]
            } else {
                suma[i] / pocet[i].max(1) as f32
            }
        })
    };
    // Každý pás potřebuje navíc jen jeden zelený řádek na každé straně.
    const RADKU: usize = 32;
    let mut rgb = vec![[0.; 3]; p.len()];
    rgb.par_chunks_mut(w * RADKU)
        .enumerate()
        .for_each_init(Vec::new, |zelena, (cislo, pas)| {
            let zac = cislo * RADKU;
            let prvni_radek = zac.saturating_sub(1);
            let konec = (zac + pas.len() / w + 1).min(h);
            zelena.resize((konec - prvni_radek) * w, 0.);
            for (y, g) in (prvni_radek..konec).zip(zelena.chunks_mut(w)) {
                if w < 7 || y < 2 || y + 2 >= h {
                    continue;
                }
                let prvni = 2 + usize::from(barvy[y % 2 * 2] == 1);
                for x in (prvni..w - 2).step_by(2) {
                    if y == 2 || y == h - 3 || x == 2 || x == w - 3 {
                        g[x] = okraj(x, y)[1];
                        continue;
                    }
                    let i = y * w + x;
                    let c = p[i];
                    let (s, v, z, j) = (p[i - w], p[i + 1], p[i - 1], p[i + w]);
                    let (ss, vv, zz, jj) = (p[i - 2 * w], p[i + 2], p[i - 2], p[i + 2 * w]);
                    let a = (s - j).abs();
                    let b = (z - v).abs();
                    let ds = 2. * (c - ss).abs() + a;
                    let dv = 2. * (c - vv).abs() + b;
                    let dz = 2. * (c - zz).abs() + b;
                    let dj = 2. * (c - jj).abs() + a;
                    // Při shodě rozhoduje pořadí sever, východ, západ, jih.
                    let zmensi = |a: f32, b: f32| vyber(a < b, a, b);
                    let d = zmensi(zmensi(ds, dv), zmensi(dz, dj));
                    g[x] = 0.25
                        * vyber(
                            d == ds,
                            3. * s + j + c - ss,
                            vyber(
                                d == dv,
                                3. * v + z + c - vv,
                                vyber(d == dz, 3. * z + v + c - zz, 3. * j + s + c - jj),
                            ),
                        );
                }
            }
            let g = &zelena[..];
            for (y, radek) in (zac..).zip(pas.chunks_mut(w)) {
                let posun = (y - prvni_radek) * w;
                if w < 7 || y < 3 || y + 3 >= h {
                    for (x, q) in radek.iter_mut().enumerate() {
                        *q = okraj(x, y)
                    }
                    continue;
                }
                for x in (0..3).chain(w - 3..w) {
                    radek[x] = okraj(x, y)
                }
                let k = y % 2 * 2;
                let prvni = 3 + usize::from(barvy[k + 1] == 1);
                let prvni_zelena = 3 + usize::from(barvy[k + 1] != 1);
                let cervena = barvy[k + prvni % 2] == 0;
                let pixel = |a, b, c| if cervena { [a, b, c] } else { [c, b, a] };
                for x in (prvni_zelena..w - 3).step_by(2) {
                    let i = y * w + x;
                    let j = posun + x;
                    let osa = |d: usize| odstin(g[j - d], p[i], g[j + d], p[i - d], p[i + d]);
                    radek[x] = pixel(osa(1), p[i], osa(w));
                }
                for x in (prvni..w - 3).step_by(2) {
                    let i = y * w + x;
                    let j = posun + x;
                    let rozdil = |d: usize| {
                        (p[i - d] - p[i + d]).abs()
                            + (p[i - 2 * d] - p[i]).abs()
                            + (p[i] - p[i + 2 * d]).abs()
                            + (g[j - d] - g[j]).abs()
                            + (g[j] - g[j + d]).abs()
                    };
                    let d = vyber(rozdil(w - 1) < rozdil(w + 1), w - 1, w + 1);
                    radek[x] = pixel(
                        p[i],
                        g[j],
                        odstin(g[j - d], g[j], g[j + d], p[i - d], p[i + d]),
                    );
                }
            }
        });
    rgb
}

#[inline]
fn odstin(a: f32, b: f32, c: f32, x: f32, y: f32) -> f32 {
    vyber(
        ((a < b) & (b < c)) | ((a > b) & (b > c)),
        x + (y - x) * (b - a) / (c - a),
        (x + y) * 0.5 + (2. * b - a - c) * 0.25,
    )
}

fn otoc(x: u32, y: u32, w: u32, h: u32, o: u16) -> (u32, u32) {
    let (x, y) = if (5..=8).contains(&o) { (y, x) } else { (x, y) };
    (
        if matches!(o, 2 | 3 | 7 | 8) {
            w - 1 - x
        } else {
            x
        },
        if matches!(o, 3 | 4 | 6 | 7) {
            h - 1 - y
        } else {
            y
        },
    )
}
#[inline]
fn barva(mut q: V, g: V, m: &M, b: V) -> [f32; 4] {
    let svetla = ((q[1] - 0.92) * 12.5).clamp(0., 1.);
    for k in 0..3 {
        q[k] *= g[k]
    }
    let jas = q[1];
    let rgb = mv(m, &from_fn(|k| q[k] * (1. - svetla) + b[k] * jas * svetla));
    [rgb[0], rgb[1], rgb[2], 1.]
}
// Souvislé řádky při měřítku 1:1. Jednotkový řádek bez mapy udržuje
// stejnou vektorizovatelnou smyčku pro oba případy.
fn primo(
    p: &[V],
    rw: usize,
    [sirka, vyska]: [usize; 2],
    m: M,
    b: V,
    mapa: Option<&Mapa>,
) -> Vec<[f16; 4]> {
    use half::slice::HalfFloatSliceExt;
    let (aw, ah) = (sirka as f32, vyska as f32);
    // Vodorovná interpolace se opakuje pro všechny řádky v pásu mapy.
    let zisky: Vec<V> = mapa
        .map(|m| {
            (0..m.h * sirka)
                .map(|i| {
                    let x = (i % sirka) as f32 + 0.5;
                    let a = ((x / aw - m.x) * m.dx).clamp(0., (m.w - 1) as f32);
                    let j = a as usize;
                    let u = a - j as f32;
                    from_fn(|k| {
                        let p = (i / sirka * m.w + j) * m.kanaly + k % m.kanaly;
                        let q = if j + 1 < m.w { p + m.kanaly } else { p };
                        m.data[p] * (1. - u) + m.data[q] * u
                    })
                })
                .collect()
        })
        .unwrap_or_else(|| vec![[1.; 3]; sirka]);
    let mut data = vec![[f16::ZERO; 4]; sirka * vyska];
    data.par_chunks_mut(sirka).enumerate().for_each(|(y, out)| {
        let zac = y * rw;
        let radek = &p[zac..zac + sirka];
        let mut buf = [[0.; 4]; 128];
        let (j, l, v) = mapa
            .map(|m| {
                let a = (((y as f32 + 0.5) / ah - m.y) * m.dy).clamp(0., (m.h - 1) as f32);
                let j = a as usize;
                (j * sirka, (j + 1).min(m.h - 1) * sirka, a - j as f32)
            })
            .unwrap_or((0, 0, 0.));
        for (i, d) in out.chunks_mut(128).enumerate() {
            let rgb = &mut buf[..d.len()];
            let start = i * 128;
            let vstup = &radek[start..start + d.len()];

            let a = &zisky[j + start..j + start + d.len()];
            let c = &zisky[l + start..l + start + d.len()];
            for x in 0..rgb.len() {
                rgb[x] = barva(
                    vstup[x],
                    from_fn(|k| a[x][k] * (1. - v) + c[x][k] * v),
                    &m,
                    b,
                );
            }
            d.as_flattened_mut()
                .convert_from_f32_slice(rgb.as_flattened());
        }
    });
    data
}
fn vyvolej(c: &Path, max: u32, v: Option<&VolbyRaw>) -> Vysledek<Obraz> {
    let (r, ev, opt) = raw(c, false)?;
    let o = orientace(&r);
    let a = orez(&r);
    let v = v.cloned().unwrap_or_else(|| volby(&r, ev));
    if v.dekoder != "rawler" {
        return Err(t!(
            "Požadovaná verze RAW dekodéru není dostupná.",
            "The requested RAW decoder version is unavailable."
        )
        .into());
    }
    let (m, b) = prevod(&r, &v);
    let (w, h) = cil(a.width() as _, a.height() as _, max);
    let (ow, oh) = rozmer(w, h, o);
    let pul = matches!(&r.photometric,RawPhotometricInterpretation::Cfa(cfg) if cfg.sensor==SensorType::Bayer)
        && r.width % 2 == 0
        && r.height % 2 == 0
        && w as f32 * 1.95 <= a.width() as f32;
    let krok = if pul { 2 } else { 1 };
    let rw = r.width / krok;
    let rh = r.height / krok;
    let p = mozaika(r, pul)?;
    let (aw, ah) = (
        a.width() as f32 / krok as f32,
        a.height() as f32 / krok as f32,
    );
    let (sx, sy) = (aw / w as f32, ah / h as f32);
    let (ox, oy) = (a.x() as f32 / krok as f32, a.y() as f32 / krok as f32);
    let vzorek = |x: f32, y: f32, k: usize| {
        let x = (x + ox - 0.5).clamp(0., (rw - 1) as f32);
        let y = (y + oy - 0.5).clamp(0., (rh - 1) as f32);
        let (i, j) = (x as usize, y as usize);
        let u = x - i as f32;
        let v = y - j as f32;
        let radek = |r: usize| p[r * rw + i][k] * (1. - u) + p[r * rw + (i + 1).min(rw - 1)][k] * u;
        radek(j) * (1. - v) + radek((j + 1).min(rh - 1)) * v
    };
    let n = sx.round().max(1.) as usize;
    // U nezkreslené geometrie počítáme přesný plošný průměr i pro neceločíselné měřítko.
    let bez_warpu = opt.warp.iter().all(|k| *k == [1., 0., 0., 0., 0., 0.]);
    // U velkých map ponecháme výpočet po pixelech kvůli paměti.
    if bez_warpu
        && o == 1
        && sx == 1.
        && sy == 1.
        && ox.fract() == 0.
        && oy.fract() == 0.
        && opt.vineta.is_none()
        && opt.mapy.len() <= 1
        && opt.mapy.first().is_none_or(|m| m.h <= 128)
    {
        let zac = oy as usize * rw + ox as usize;
        let data = primo(
            &p[zac..],
            rw,
            [w as usize, h as usize],
            m,
            b,
            opt.mapy.first(),
        );
        return Ok(Obraz::novy(ow, oh, data));
    }
    let data = (0..ow as usize * oh as usize)
        .into_par_iter()
        .map(|i| {
            let (x, y) = otoc(i as u32 % ow, i as u32 / ow, w, h, o);
            let (x, y) = ((x as f32 + 0.5) * sx, (y as f32 + 0.5) * sy);
            let q: V = if bez_warpu && sx == 1. && sy == 1. && ox.fract() == 0. && oy.fract() == 0.
            {
                p[(y + oy) as usize * rw + (x + ox) as usize]
            } else if bez_warpu && sx >= 1. && sy >= 1. {
                let x0 = x + ox - sx * 0.5;
                let y0 = y + oy - sy * 0.5;
                let x1 = x0 + sx;
                let y1 = y0 + sy;
                let mut suma = [0.; 3];
                for j in y0 as usize..(y1.ceil() as usize).min(rh) {
                    let dy = y1.min((j + 1) as f32) - y0.max(j as f32);
                    for i in x0 as usize..(x1.ceil() as usize).min(rw) {
                        let vaha = (x1.min((i + 1) as f32) - x0.max(i as f32)) * dy;
                        for k in 0..3 {
                            suma[k] += p[j * rw + i][k] * vaha
                        }
                    }
                }
                suma.map(|v| v / (sx * sy))
            } else {
                let body = if bez_warpu {
                    [(x, y); 3]
                } else {
                    opt.body(x, y, aw, ah)
                };
                from_fn(|k| {
                    let (xx, yy) = body[k];
                    if n == 1 {
                        return vzorek(xx, yy, k);
                    }
                    let mut t = 0.;
                    for j in 0..n {
                        for i in 0..n {
                            t += vzorek(
                                xx + ((i as f32 + 0.5) / n as f32 - 0.5) * sx,
                                yy + ((j as f32 + 0.5) / n as f32 - 0.5) * sy,
                                k,
                            )
                        }
                    }
                    t / (n * n) as f32
                })
            };
            let g = opt.zisk(x, y, aw, ah);
            barva(q, g, &m, b).map(f16::from_f32)
        })
        .collect();
    Ok(Obraz::novy(ow, oh, data))
}
const SRGB: M = [
    [0.627404, 0.329283, 0.043313],
    [0.069097, 0.91954, 0.011362],
    [0.016391, 0.088013, 0.895595],
];
fn profil(b: &[u8]) -> (M, bool) {
    let mut red = 0.;
    if b.len() >= 132 {
        for tag in b[132..].as_chunks::<12>().0.iter().take(cislo(b, 128)) {
            if &tag[..4] == b"rXYZ" {
                let i = cislo(tag, 4);
                if i + 20 <= b.len() {
                    red = cislo(b, i + 8) as f32 / 65536.
                }
            }
        }
    }
    let jmeno = String::from_utf8_lossy(b)
        .replace('\0', "")
        .to_ascii_lowercase();
    if (red - 0.61).abs() < 0.01 || jmeno.contains("adobe rgb") {
        (
            [
                [0.87733, 0.07749, 0.04518],
                [0.09662, 0.89152, 0.01186],
                [0.02292, 0.04304, 0.93404],
            ],
            true,
        )
    } else if (red - 0.515).abs() < 0.01 || jmeno.contains("display p3") {
        (
            [
                [0.753833, 0.198597, 0.04757],
                [0.045744, 0.941777, 0.012479],
                [-0.00121, 0.017602, 0.983608],
            ],
            false,
        )
    } else {
        (SRGB, false)
    }
}
fn linearni(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn uplny_jpeg(b: &[u8]) -> bool {
    if !b.starts_with(&[255, 216]) {
        return false;
    }
    let mut i = 2;
    let mut sken = false;
    while i < b.len() {
        if b[i] != 255 {
            if !sken {
                return false;
            }
            i += 1;
            continue;
        }
        while b.get(i) == Some(&255) {
            i += 1
        }
        let Some(&znacka) = b.get(i) else {
            return false;
        };
        i += 1;
        if znacka == 217 {
            return sken;
        }
        if sken && matches!(znacka, 0 | 208..=215) {
            continue;
        }
        if i + 2 > b.len() {
            return false;
        }
        let n = u16::from_be_bytes([b[i], b[i + 1]]) as usize;
        if n < 2 {
            return false;
        }
        i += n;
        sken |= znacka == 218;
    }
    false
}
type Raster = ((u32, u32), Option<(DynamicImage, Vec<u8>)>);
fn rastr(c: &Path, pix: bool) -> Vysledek<Raster> {
    use std::io::{Read, Seek, SeekFrom};
    let ext = c
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "heic" | "heif") {
        return Err(t!(
            "Formát HEIC není ve Windows podporován.",
            "HEIC is unsupported on Windows."
        )
        .into());
    }
    let mut soubor = BufReader::new(File::open(c)?);
    if matches!(ext.as_str(), "tif" | "tiff") {
        use tiff::{
            ColorType::*,
            decoder::{Decoder, DecodingResult},
            tags::Tag,
        };
        let mut d = Decoder::new(soubor).map_err(chyba)?;
        let (w, h) = d.dimensions().map_err(chyba)?;
        if !pix {
            return Ok(((w, h), None));
        }
        let icc = d.get_tag_u8_vec(Tag::IccProfile).unwrap_or_default();
        let o = d.get_tag_u32(Tag::Orientation).unwrap_or(1);
        let typ = d.colortype().map_err(chyba)?;
        let v = match d.read_image().map_err(chyba)? {
            DecodingResult::U16(v) => v,
            DecodingResult::U8(v) => v.into_iter().map(|x| x as u16 * 257).collect(),
            _ => return Err(t!("Nepodporovaná hloubka TIFF.", "Unsupported TIFF depth.").into()),
        };
        macro_rules! obraz {
            ($t:ident) => {
                DynamicImage::$t(image::ImageBuffer::from_raw(w, h, v).ok_or("TIFF")?)
            };
        }
        let mut im = match typ {
            RGB(_) => obraz!(ImageRgb16),
            RGBA(_) => obraz!(ImageRgba16),
            Gray(_) => obraz!(ImageLuma16),
            GrayA(_) => obraz!(ImageLumaA16),
            _ => {
                return Err(t!("Nepodporované barvy TIFF.", "Unsupported TIFF color type.").into());
            }
        };
        im.apply_orientation(
            image::metadata::Orientation::from_exif(o as u8)
                .unwrap_or(image::metadata::Orientation::NoTransforms),
        );
        return Ok(((w, h), Some((im, icc))));
    }
    if matches!(ext.as_str(), "jpg" | "jpeg") {
        let n = soubor.get_ref().metadata()?.len().min(4096);
        soubor.seek(SeekFrom::End(-(n as i64)))?;
        let mut b = Vec::new();
        soubor.read_to_end(&mut b)?;
        if !b.windows(2).any(|p| p == [255, 217]) {
            return Err(t!(
                "Obrázek JPEG je poškozený nebo neúplný.",
                "The JPEG image is damaged or incomplete."
            )
            .into());
        }
        soubor.rewind()?;
        if pix {
            let mut b = Vec::new();
            soubor.read_to_end(&mut b)?;
            if !uplny_jpeg(&b) {
                return Err(t!(
                    "Obrázek JPEG je poškozený nebo neúplný.",
                    "The JPEG image is damaged or incomplete."
                )
                .into());
            }
            soubor.rewind()?;
        }
    }
    let mut d = image::ImageReader::new(soubor)
        .with_guessed_format()?
        .into_decoder()
        .map_err(chyba)?;
    let wh = d.dimensions();
    if !pix {
        return Ok((wh, None));
    }
    let icc = d.icc_profile().ok().flatten().unwrap_or_default();
    let o = d.orientation().map_err(chyba)?;
    let mut im = DynamicImage::from_decoder(d).map_err(chyba)?;
    im.apply_orientation(o);
    Ok((wh, Some((im, icc))))
}
pub fn nacti(c: &Path, max_strana: Option<u32>, raw: Option<&VolbyRaw>) -> Vysledek<Obraz> {
    crate::pockej_na_soubor(c)?;
    let max = max_strana.unwrap_or(0);
    cti(c, || {
        if je_raw(c) {
            return vyvolej(c, max, raw);
        }
        let (mut im, icc) = rastr(c, true)?.1.unwrap();
        let (m, adobe) = profil(&icc);
        let (w, h) = cil(im.width(), im.height(), max);
        if (w, h) != (im.width(), im.height()) {
            im = im.resize_exact(w, h, image::imageops::FilterType::Lanczos3)
        }
        let preved = |i: u32| {
            let x = i as f32 / 65535.;
            if adobe {
                x.powf(2.199_218_8)
            } else {
                linearni(x)
            }
        };
        // JPEG je zpravidla RGB8. Stejné rozšíření na 16 bitů jako
        // into_rgba16, ale pouze pro tabulku, bez mezikopie celé fotografie.
        if let DynamicImage::ImageRgb8(rgb) = &im {
            let lut: [f32; 256] = from_fn(|i| preved(i as u32 * 257));
            let data = rgb
                .as_raw()
                .par_chunks_exact(3)
                .map(|p| {
                    let [r, g, b] = mv(&m, &from_fn(|i| lut[p[i] as usize])).map(f16::from_f32);
                    [r, g, b, f16::ONE]
                })
                .collect();
            return Ok(Obraz::novy(w, h, data));
        }
        let lut: Vec<_> = (0..65536).map(preved).collect();
        let data = im
            .into_rgba16()
            .as_raw()
            .par_chunks_exact(4)
            .map(|p| {
                let [r, g, b] = mv(&m, &from_fn(|i| lut[p[i] as usize])).map(f16::from_f32);
                [r, g, b, f16::from_f32(p[3] as f32 / 65535.)]
            })
            .collect();
        Ok(Obraz::novy(w, h, data))
    })
}
fn srgb(o: &Obraz) -> Vec<[u8; 4]> {
    let m = inv(SRGB);
    o.data
        .par_iter()
        .map(|p| {
            let [r, g, b] = mv(&m, &from_fn(|i| p[i].to_f32())).map(|x| {
                let y = if x < 0.0031308 {
                    x * 12.92
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                };
                (y * 255. + 0.5) as u8
            });
            [r, g, b, 255]
        })
        .collect()
}
pub fn nahled(c: &Path, max_strana: u32) -> Vysledek<(u32, u32, Vec<[u8; 4]>)> {
    crate::pockej_na_soubor(c)?;
    if je_raw(c)
        && max_strana > 0
        && let Ok(im) = cti(c, || {
            let s = RawSource::new(c)?;
            let d = rawler::get_decoder(&s).map_err(chyba)?;
            let mut im = d
                .preview_image(&s, &Default::default())
                .ok()
                .flatten()
                .filter(|im| im.width().max(im.height()) >= max_strana)
                .or_else(|| d.full_image(&s, &Default::default()).ok().flatten())
                .ok_or("RAW")?;
            if im.width().max(im.height()) < max_strana {
                return Err("RAW".into());
            }
            let o = d
                .raw_metadata(&s, &Default::default())
                .ok()
                .and_then(|i| i.exif.orientation)
                .unwrap_or(1);
            if let Some(o) = image::metadata::Orientation::from_exif(o as u8) {
                im.apply_orientation(o)
            }
            Ok(im.thumbnail(max_strana, max_strana).into_rgb8())
        })
    {
        return Ok((
            im.width(),
            im.height(),
            im.pixels().map(|p| [p[0], p[1], p[2], 255]).collect(),
        ));
    }
    let im = nacti(c, Some(max_strana), None)?;
    Ok((im.sirka, im.vyska, srgb(&im)))
}
#[cfg(test)]
#[test]
#[ignore]
fn vzorek() {
    let cesta = std::env::var("RAW_VZOREK").unwrap();
    let c = Path::new(&cesta);
    let v = volby_raw(c).unwrap();
    eprintln!("{:?} {:?}", metadata(c), v);
    let (w, h, p) = nahled(c, 640).unwrap();
    assert!(w.max(h) <= 640 && p.len() == w as usize * h as usize);
    for max in [Some(2048), None] {
        let zac = std::time::Instant::now();
        let a = nacti(c, max, v.as_ref()).unwrap();
        eprintln!("{}x{} {:?}", a.sirka, a.vyska, zac.elapsed());
        if max.is_some() {
            let im =
                image::RgbaImage::from_raw(a.sirka, a.vyska, srgb(&a).into_flattened()).unwrap();
            let (w, h) = cil(a.sirka, a.vyska, 900);
            image::imageops::thumbnail(&im, w, h)
                .save(std::env::temp_dir().join(format!(
                    "fotky-{}.png",
                    c.file_stem().unwrap().to_string_lossy()
                )))
                .unwrap();
            #[cfg(target_os = "macos")]
            {
                eprintln!(
                    "Core Image {:?} {:?}",
                    crate::metadata(c),
                    crate::volby_raw(c)
                );
                match crate::nacti(c, max, None) {
                    Ok(b) => porovnej(&a, &b),
                    Err(e) => eprintln!("Porovnání vynecháno: {e}"),
                }
            }
        } else {
            let m = metadata(c).unwrap();
            assert_eq!((a.sirka, a.vyska), (m.sirka, m.vyska));
        }
    }
}
// Maticový ICC v2, souřadnice primárních barev adaptované na D50.
fn icc() -> Vec<u8> {
    fn zapis(b: &mut [u8], i: usize, n: u32) {
        b[i..i + 4].copy_from_slice(&n.to_be_bytes())
    }
    fn xyz(v: V) -> Vec<u8> {
        let mut b = b"XYZ \0\0\0\0".to_vec();
        for x in v {
            b.extend(((x * 65536.).round() as i32).to_be_bytes())
        }
        b
    }
    let mut b = vec![0; 132 + 9 * 12];
    zapis(&mut b, 8, 0x02400000);
    b[12..24].copy_from_slice(b"mntrRGB XYZ ");
    b[24..30].copy_from_slice(&[7, 234, 0, 1, 0, 1]);
    b[36..40].copy_from_slice(b"acsp");
    let w = xyz([0.9642, 1., 0.8249]);
    b[68..80].copy_from_slice(&w[8..]);
    zapis(&mut b, 128, 9);
    let mut desc = b"desc\0\0\0\0\0\0\0\x05sRGB\0".to_vec();
    desc.resize(desc.len() + 78, 0);
    let mut trc = b"curv\0\0\0\0\0\0\x04\0".to_vec();
    for i in 0..1024 {
        trc.extend(((linearni(i as f32 / 1023.) * 65535.).round() as u16).to_be_bytes())
    }
    for (i, (tag, data)) in [
        (b"desc", desc),
        (b"cprt", b"text\0\0\0\0Public domain\0".to_vec()),
        (b"wtpt", w),
        (b"rXYZ", xyz([0.436075, 0.222505, 0.013932])),
        (b"gXYZ", xyz([0.385065, 0.716879, 0.097105])),
        (b"bXYZ", xyz([0.14308, 0.060617, 0.714173])),
        (b"rTRC", trc.clone()),
        (b"gTRC", trc.clone()),
        (b"bTRC", trc),
    ]
    .into_iter()
    .enumerate()
    {
        let p = 132 + i * 12;
        let l = b.len();
        b[p..p + 4].copy_from_slice(tag);
        zapis(&mut b, p + 4, l as _);
        zapis(&mut b, p + 8, data.len() as _);
        b.extend(data);
        b.resize(b.len().next_multiple_of(4), 0);
    }
    let n = b.len();
    zapis(&mut b, 0, n as _);
    b
}
fn uloz(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]], jpg: Option<u8>) -> Vysledek<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static ID: AtomicU64 = AtomicU64::new(0);
    if w == 0 || h == 0 || w as usize * h as usize != rgba.len() {
        return Err(t!(
            "Počet pixelů nesouhlasí s rozměry obrazu.",
            "The pixel count doesn’t match the image dimensions."
        )
        .into());
    }
    let existuje = t!(
        "Cílový soubor už existuje.",
        "The destination file already exists."
    );
    if c.try_exists()? {
        return Err(existuje.into());
    }
    let (tmp, file) = loop {
        let p = c.with_file_name(format!(
            ".timelapse-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        match File::create_new(&p) {
            Ok(f) => break (p, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let vysledek = (|| -> Vysledek<()> {
        let mut b = BufWriter::new(file);
        if let Some(q) = jpg {
            let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, q.clamp(1, 100));
            e.set_icc_profile(icc()).map_err(chyba)?;
            let rgb: Vec<[u8; 3]> = rgba
                .par_iter()
                .with_min_len(16384)
                .map(|p| from_fn(|i| ((p[i] as u32 + 128) / 257) as u8))
                .collect();
            e.encode(
                bytemuck::cast_slice(&rgb),
                w,
                h,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(chyba)?;
        } else {
            use tiff::{
                encoder::{TiffEncoder, colortype::RGBA16},
                tags::Tag,
            };
            let mut t = TiffEncoder::new(&mut b).map_err(chyba)?;
            let mut im = t.new_image::<RGBA16>(w, h).map_err(chyba)?;
            im.encoder()
                .write_tag(Tag::IccProfile, &icc()[..])
                .map_err(chyba)?;
            im.encoder()
                .write_tag(Tag::ExtraSamples, &[2u16][..])
                .map_err(chyba)?;
            im.write_data(bytemuck::cast_slice(rgba)).map_err(chyba)?;
        }
        b.flush()?;
        drop(b);
        match fs::hard_link(&tmp, c) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(existuje.into()),
            Err(_) => {
                drop(File::create_new(c)?);
                if let Err(e) = fs::rename(&tmp, c) {
                    let _ = fs::remove_file(c);
                    return Err(e.into());
                }
                Ok(())
            }
        }
    })();
    let _ = fs::remove_file(tmp);
    vysledek
}
pub fn uloz_jpg(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]], kvalita: u8) -> Vysledek<()> {
    uloz(c, w, h, rgba, Some(kvalita))
}
pub fn uloz_tiff(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]]) -> Vysledek<()> {
    uloz(c, w, h, rgba, None)
}
#[test]
fn zapis_a_cteni() {
    let d = tempfile::tempdir().unwrap();
    let p = [[32768, 16384, 8192, 65535]; 32 * 16];
    for ext in ["jpg", "tiff"] {
        let c = d.path().join(format!("test.{ext}"));
        if ext == "jpg" {
            uloz_jpg(&c, 32, 16, &p, 100).unwrap()
        } else {
            uloz_tiff(&c, 32, 16, &p).unwrap()
        }
        assert!(uloz_tiff(&c, 32, 16, &p).is_err());
        assert_eq!(metadata(&c).unwrap().sirka, 32);
        assert_eq!(rastr(&c, true).unwrap().1.unwrap().1, icc());
        let o = nacti(&c, None, None).unwrap();
        assert!((o.data[0][0].to_f32() - 0.152).abs() < 0.005);
        assert_eq!(nahled(&c, 8).unwrap().1, 4);
    }
    assert_eq!(cas("1970:01:01 00:00:00", "125"), Some(0.125));
    uvolni()
}
#[cfg(all(test, target_os = "macos"))]
fn porovnej(a: &Obraz, b: &Obraz) {
    let w = a.sirka.min(b.sirka) as i32;
    let h = a.vyska.min(b.vyska) as i32;
    let pixel = |o: &Obraz, x: i32, y: i32| -> V {
        let p = o.data[y as usize * o.sirka as usize + x as usize];
        from_fn(|i| p[i].to_f32())
    };
    let jas = |[r, g, b]: V| 0.2627 * r + 0.678 * g + 0.0593 * b;
    let korelace = |(dx, dy): (i32, i32)| {
        let (mut x1, mut y1, mut x2, mut y2, mut xy, mut n) = (0f64, 0., 0., 0., 0., 0.);
        for j in (16..h - 16).step_by(9) {
            for i in (16..w - 16).step_by(9) {
                let x = jas(pixel(a, i, j)) as f64;
                let y = jas(pixel(b, i + dx, j + dy)) as f64;
                x1 += x;
                y1 += y;
                x2 += x * x;
                y2 += y * y;
                xy += x * y;
                n += 1.;
            }
        }
        (
            (n * xy - x1 * y1) / ((n * x2 - x1 * x1) * (n * y2 - y1 * y1)).sqrt(),
            dx,
            dy,
        )
    };
    let (r, dx, dy) = (-12..=12)
        .flat_map(|x| (-12..=12).map(move |y| (x, y)))
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(korelace)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let (mut rozdil, mut barva, mut n, mut sa, mut sb) = (0f64, 0f64, 0., 0., 0.);
    for j in 16..h - 16 {
        for i in 16..w - 16 {
            let x = pixel(a, i, j);
            let y = pixel(b, i + dx, j + dy);
            let (u, v) = (jas(x), jas(y));
            if v < 0.005 || u < 0.005 {
                continue;
            }
            sa += u as f64;
            sb += v as f64;
            rozdil += ((u - v).abs() / v) as f64;
            for k in 0..3 {
                barva += (x[k] / u - y[k] / v).abs() as f64
            }
            n += 1.;
        }
    }
    eprintln!(
        "Core Image {}×{}, posun ({dx},{dy}) px, korelace {r:.5}, průměr |ΔY|/Y {:.2} %, poměr jasů {:.4}, průměr |Δ(RGB/Y)| {:.4}",
        b.sirka,
        b.vyska,
        100. * rozdil / n,
        sa / sb,
        barva / (3. * n)
    );
}

#[test]
fn orientace_a_barvy() {
    let body: Vec<_> = (0..3)
        .flat_map(|y| (0..2).map(move |x| otoc(x, y, 3, 2, 6)))
        .collect();
    assert_eq!(body, [(0, 1), (0, 0), (1, 1), (1, 0), (2, 1), (2, 0)]);
    assert_eq!(profil(b"Display P3").0[0][0], 0.753833);
    assert!(profil(b"Adobe RGB (1998)").1);
    assert_eq!(profil(&icc()), (SRGB, false));
    assert!(!uplny_jpeg(&[255, 216, 255, 225, 0, 4, 255, 217]));
}

#[test]
#[ignore = "Měření JPEG v režimu release"]
fn rychlost_jpeg() {
    use std::time::Instant;
    let d = tempfile::tempdir().unwrap();
    let data: Vec<_> = (0..1500 * 1000u32)
        .map(|i| {
            let v = i.wrapping_mul(2654435761);
            [v as u16, (v >> 8) as u16, (v >> 16) as u16, 65535]
        })
        .collect();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    pool.install(|| {
        let od = Instant::now();
        for i in 0..10 {
            uloz_jpg(&d.path().join(format!("{i}.jpg")), 1500, 1000, &data, 90).unwrap();
        }
        eprintln!("Zápis JPG: {:?}/snímek", od.elapsed() / 10);
        let od = Instant::now();
        for i in 0..10 {
            std::hint::black_box(nacti(&d.path().join(format!("{i}.jpg")), None, None).unwrap());
        }
        eprintln!("Čtení JPG: {:?}/snímek", od.elapsed() / 10);
    });
}

#[test]
fn rgb8_shodne_s_rgba16() {
    let d = tempfile::tempdir().unwrap();
    let cesta = d.path().join("barvy.jpg");
    let pixely: Vec<_> = (0..4096u32)
        .map(|i| {
            let v = i.wrapping_mul(2654435761);
            [v as u16, (v >> 8) as u16, (v >> 16) as u16, 65535]
        })
        .collect();
    uloz_jpg(&cesta, 256, 16, &pixely, 95).unwrap();
    let (im, icc) = rastr(&cesta, true).unwrap().1.unwrap();
    assert!(matches!(im, DynamicImage::ImageRgb8(_)));
    let (m, adobe) = profil(&icc);
    assert!(!adobe);
    let stary: Vec<_> = im
        .into_rgba16()
        .pixels()
        .map(|p| {
            let [r, g, b] = mv(&m, &from_fn(|i| linearni(p[i] as f32 / 65535.))).map(f16::from_f32);
            [r, g, b, f16::from_f32(p[3] as f32 / 65535.)]
        })
        .collect();
    assert_eq!(nacti(&cesta, None, None).unwrap().data, stary);
}

#[test]
fn shoda_ppg() {
    for vzor in ["RGGB", "BGGR", "GBRG", "GRBG"] {
        let cfa = rawler::CFA::new(vzor);
        let barvy = from_fn(|i| cfa.color_at(i / 2, i % 2));
        for (w, h) in [(6, 6), (7, 7), (8, 9), (9, 8), (16, 12), (35, 67)] {
            let data = (0..w * h)
                .map(|i| ((i * i * 17 + i * 31) % 101) as f32 / 100.)
                .collect();
            let p = PixF32::new_with(data, w, h);
            let puvodni = PPGDemosaic::new().demosaic(&p, &cfa, &Default::default(), p.rect());
            assert_eq!(ppg(p.pixels(), w, h, barvy), puvodni.data, "{vzor} {w}×{h}");
        }
        // Pro menší rozměry rawler odečítá šest od usize.
        assert_eq!(ppg(&[0.5; 12], 3, 4, barvy), [[0.5; 3]; 12]);
    }
}

#[test]
fn shoda_optiky() {
    let (w, h) = (259, 13);
    let p: Vec<V> = (0..(w + 2) * h)
        .map(|i| from_fn(|k| ((i * 7 + k * 41) % 111) as f32 / 100.))
        .collect();
    let m = [[1.4, -0.2, 0.1], [0.2, 0.9, -0.1], [0.3, -0.1, 1.1]];
    let b = [0.6, 1., 0.8];
    let mut opt = Optika {
        stred: [0.45, 0.52],
        ..Default::default()
    };
    for kanaly in [0, 1, 3] {
        if kanaly > 0 {
            opt.mapy = vec![Mapa {
                w: 4,
                h: 3,
                kanaly,
                k: 0,
                x: 0.1,
                y: 0.2,
                dx: 4.,
                dy: 3.,
                data: (0..12 * kanaly).map(|i| 0.9 + i as f32 * 0.01).collect(),
            }];
        }
        let data = primo(&p, w + 2, [w, h], m, b, opt.mapy.first());
        for (i, pixel) in data.iter().enumerate() {
            let (x, y) = (i % w, i / w);
            let g = opt.zisk(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32);
            let q = p[y * (w + 2) + x];
            let s = ((q[1] - 0.92) * 12.5).clamp(0., 1.);
            let rgb = mv(
                &m,
                &from_fn(|k| q[k] * g[k] * (1. - s) + b[k] * (q[1] * g[1]) * s),
            );
            assert_eq!(*pixel, [rgb[0], rgb[1], rgb[2], 1.].map(f16::from_f32));
        }
    }
    let a = [1., 0.02, -0.01, 0.003, 0.001, -0.002];
    let b = [0.99, -0.04, 0.01, 0., 0., 0.];
    for warp in [vec![a], vec![a; 3], vec![a, b, a]] {
        opt.warp = warp;
        for (x, y) in [(0.5, 0.5), (120.5, 6.5), (258.5, 12.5)] {
            let (w, h) = (w as f32, h as f32);
            let body = opt.body(x, y, w, h);
            let [u, v] = opt.stred;
            let (dx, dy, r) = polomer(x, y, w, h, u, v);
            let l = ((u.max(1. - u) * w).powi(2) + (v.max(1. - v) * h).powi(2)).sqrt();
            for (k, &bod) in body.iter().enumerate() {
                let [a, b, c, d, e, f] = opt.warp[k % opt.warp.len()];
                let z = a + r * (b + r * (c + r * d));
                let xx = u * w + dx * z + (2. * e * dx * dy + f * (3. * dx * dx + dy * dy)) / l;
                let yy = v * h + dy * z + (2. * f * dx * dy + e * (3. * dy * dy + dx * dx)) / l;
                assert_eq!(bod, (xx, yy));
            }
        }
    }
}
