use rayon::prelude::*;
use std::sync::LazyLock;

pub(super) fn tok(w: u32, h: u32, fps: u32, kvalita: u8, cil: u32) -> u32 {
    let hustota = 0.35 * (kvalita.clamp(1, 100) as f64 / 85.).powi(2);
    let b = if cil == 0 {
        w as f64 * h as f64 * fps as f64 * hustota
    } else {
        cil as f64
    };
    b.clamp(64000., i32::MAX as f64) as u32
}

static PRENOS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..=65535)
        .map(|i| {
            let v = i as f64 / 65535.;
            let l = if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            };
            (if l < 0.018 {
                4.5 * l
            } else {
                1.099 * l.powf(0.45) - 0.099
            }) as f32
        })
        .collect()
});

pub(super) fn srgb(v: f32) -> u8 {
    static ZPET: LazyLock<[u8; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f64 / 255.;
            let l = if v < 0.081 {
                v / 4.5
            } else {
                ((v + 0.099) / 1.099).powf(1. / 0.45)
            };
            let s = if l <= 0.0031308 {
                12.92 * l
            } else {
                1.055 * l.powf(1. / 2.4) - 0.055
            };
            (s * 255.).round() as u8
        })
    });
    ZPET[v.round() as u8 as usize]
}

// Dva řádky Y sdílejí jeden řádek UV. P010 ukládá deset horních bitů.
pub(super) fn preved(data: &[[u16; 4]], w: usize, deset: bool) -> Vec<u8> {
    let tab = &*PRENOS;
    let krok = if deset { 2 } else { 1 };
    let zapis = |radek: &mut [u8], i: usize, v: f32| {
        if deset {
            radek[2 * i..2 * i + 2].copy_from_slice(&(((4. * v).round() as u16) << 6).to_le_bytes())
        } else {
            radek[i] = v.round() as u8
        }
    };
    let mut ven = vec![0; data.len() * krok * 3 / 2];
    let (jas, barva) = ven.split_at_mut(data.len() * krok);
    jas.par_chunks_mut(2 * w * krok)
        .zip(barva.par_chunks_mut(w * krok))
        .zip(data.par_chunks(2 * w))
        .for_each(|((y, uv), rgb)| {
            for x in (0..w).step_by(2) {
                let (mut cb, mut cr) = (0., 0.);
                for i in [x, x + 1, x + w, x + w + 1] {
                    let [r, g, b, _] = rgb[i];
                    let (r, g, b) = (tab[r as usize], tab[g as usize], tab[b as usize]);
                    let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    zapis(y, i, 16. + 219. * l);
                    cb += (b - l) / 1.8556;
                    cr += (r - l) / 1.5748;
                }
                zapis(uv, x, 128. + 56. * cb);
                zapis(uv, x + 1, 128. + 56. * cr);
            }
        });
    ven
}

#[cfg(test)]
mod testy {
    use super::*;
    #[test]
    fn rozsah() {
        let a = [[0; 4], [65535; 4], [0; 4], [65535; 4]];
        assert_eq!(preved(&a, 2, false), [16, 235, 16, 235, 128, 128]);
        let b = preved(&a, 2, true);
        assert_eq!(
            b.as_chunks::<2>()
                .0
                .iter()
                .map(|v| u16::from_le_bytes([v[0], v[1]]))
                .collect::<Vec<_>>(),
            [64, 940, 64, 940, 512, 512].map(|v| v << 6)
        );
        let mut a = [[0; 4]; 4];
        a[3][0] = 65535;
        assert_eq!(preved(&a, 2, false), [16, 16, 16, 63, 122, 156]);
        let p010 = preved(&a, 2, true);
        assert_eq!(u16::from_le_bytes([p010[6], p010[7]]), 250 << 6);
        assert_eq!(srgb(PRENOS[32768] * 255.), 128);
    }
    #[test]
    fn datovy_tok() {
        assert_eq!(tok(1920, 1080, 25, 85, 0), 18144000);
        assert_eq!(tok(640, 360, 30, 85, 123456), 123456);
        assert_eq!(tok(2, 2, 1, 1, 0), 64000);
        assert_eq!(tok(8192, 8192, 120, 100, 0), i32::MAX as u32);
    }
}

#[test]
#[ignore = "Měření převodu pro video v režimu release"]
fn rychlost_videa() {
    let data: Vec<_> = (0..1500 * 1000u32)
        .map(|i| {
            let v = i.wrapping_mul(2654435761);
            [v as u16, (v >> 8) as u16, (v >> 16) as u16, 65535]
        })
        .collect();
    for n in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        pool.install(|| {
            for deset in [false, true] {
                std::hint::black_box(preved(&data, 1500, deset));
                let od = std::time::Instant::now();
                for _ in 0..30 {
                    std::hint::black_box(preved(&data, 1500, deset));
                }
                eprintln!("{n} vláken, P010={deset}: {:?}/snímek", od.elapsed() / 30);
            }
        });
    }
}
