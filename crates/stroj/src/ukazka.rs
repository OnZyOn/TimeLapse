use super::*;
use rayon::prelude::*;
fn zrnko(x: u32, y: u32) -> f32 {
    let a = x.wrapping_mul(173303).wrapping_add(y.wrapping_mul(48271));
    let a = (a ^ (a >> 13)).wrapping_mul(0x85ebca6b);
    (a ^ (a >> 16)) as f32 / u32::MAX as f32
}
fn sum(x: f32, y: f32) -> f32 {
    let (i, j) = (x as u32, y as u32);
    let hladce = |t: f32| t * t * (3. - 2. * t);
    let radek = |j| {
        let a = zrnko(i, j);
        a + (zrnko(i + 1, j) - a) * hladce(x.fract())
    };
    radek(j) + (radek(j + 1) - radek(j)) * hladce(y.fract())
}
/// Vytvoří ukázkovou sekvenci JPG s blikáním a vrátí její složku.
pub fn ukazka(cil: &Path) -> Vysledek<PathBuf> {
    let nazev = jadro::t!("Soumrak", "Dusk");
    let lokalizovany;
    let cil = if cil.file_name().is_some_and(|jmeno| jmeno == "Soumrak") {
        lokalizovany = cil.with_file_name(nazev);
        lokalizovany.as_path()
    } else {
        cil
    };
    std::fs::create_dir_all(cil)?;
    let mut mraky = vec![0u8; 1800 * 660];
    for (i, m) in mraky.iter_mut().enumerate() {
        let x = (i % 1800) as f32 / 190.;
        let y = (i / 1800) as f32 / 38.;
        *m = ((sum(x, y)
            + 0.5 * sum(2. * x, 2. * y)
            + 0.23 * sum(6. * x, 6. * y)
            + 0.1 * sum(18. * x, 18. * y)
            - 0.96)
            * 410.) as u8
    }
    let mut krajina = vec![[0u8; 3]; 1600 * 900];
    let mut obzor = [0usize; 1600];
    for (x, mez) in obzor.iter_mut().enumerate() {
        let a = x as f32;
        let hreben = |k: f32| sum(a / 350., k) * 115. + sum(a / 64., k) * 23. + sum(a / 9., k) * 6.;
        let h1 = 640. - hreben(2.);
        let h2 = 709. - hreben(4.);
        *mez = h1.min(h2) as usize;
        let h3 = 900. - hreben(8.) - zrnko(x as u32, 11) * 17.;
        for y in 0..900 {
            let b = y as f32;
            let t = (b / 595.).min(1.);
            let v = zrnko(x as u32, y as u32);
            let rgb = if b > h3 {
                [22., 23., 39.]
            } else if y >= 696 {
                let svetlo = (1. - (a - 1050.).abs() / 210.).max(0.) * v * v;
                [
                    93. + 170. * svetlo,
                    79. + 104. * svetlo,
                    117. + 26. * svetlo,
                ]
            } else if b > h2 {
                [55., 46., 79.]
            } else if b > h1 {
                [123., 80., 107.]
            } else {
                [45. + 210. * t, 69. + 74. * t, 147. + 92. * t - 163. * t * t]
            };
            krajina[y * 1600 + x] = rgb.map(|c| (c + v * 3.) as u8)
        }
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(6)
        .build()
        .map_err(|_| jadro::t!("Nelze vytvořit vlákna.", "Couldn’t create worker threads."))?;
    pool.install(|| {
        (0..90usize)
            .into_par_iter()
            .try_for_each(|i| -> Vysledek<()> {
                let ev = if i % 2 == 0 { 0.15 } else { -0.15 };
                let zisk = 2f32.powf((ev - i as f32 * 0.006) / 2.2);
                let tab: [u16; 256] = std::array::from_fn(|j| (j as f32 * 257. * zisk) as u16);
                let mut data = Vec::with_capacity(krajina.len());
                for y in 0..900 {
                    let dy = y as i32 - 417 - i as i32;
                    for (x, &mez) in obzor.iter().enumerate() {
                        let mut rgb = krajina[y * 1600 + x];
                        if y <= mez {
                            let dx = x as i32 - 1050;
                            let r = dx * dx + dy * dy;
                            let halo = 1800000 / (r + 12000);
                            let oblak = mraky[y * 1800 + x + 178 - 2 * i] as i32;
                            for c in 0..3 {
                                let jas = if r < 1900 {
                                    [255, 251, 198][c]
                                } else {
                                    (rgb[c] as i32 + halo * [2, 2, 1][c] / 3).min(255)
                                };
                                rgb[c] =
                                    ((jas * (256 - oblak) + [147, 104, 144][c] * oblak) / 256) as u8
                            }
                        }
                        let [r, g, b] = rgb.map(|c| tab[c as usize]);
                        data.push([r, g, b, 65535])
                    }
                }
                apple::uloz_jpg(
                    &cil.join(format!("{nazev}-{:03}.jpg", i + 1)),
                    1600,
                    900,
                    &data,
                    91,
                )
            })
    })?;
    Ok(cil.into())
}
