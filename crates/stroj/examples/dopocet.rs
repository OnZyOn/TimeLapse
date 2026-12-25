//! cargo run --offline --release -p stroj --example dopocet -- SLOŽKA VÝSTUP [krok] [delší_strana]
use dokresleni::{Metoda, mezisnimek, zarovnany_prumer};
use image::{Rgb, RgbImage};
use jadro::Obraz;
use std::{path::PathBuf, time::Instant};

fn median(mut a: Vec<f32>) -> f32 {
    if a.is_empty() {
        return 0.;
    }
    a.sort_unstable_by(f32::total_cmp);
    (a[(a.len() - 1) / 2] + a[a.len() / 2]) * 0.5
}

fn expozice(a: &Obraz, b: &Obraz) -> f32 {
    let mut z = Vec::new();
    for y in (0..a.vyska).step_by(7) {
        for x in (0..a.sirka).step_by(7) {
            let (l, r) = (a.jas(x, y), b.jas(x, y));
            if (0.002..0.98).contains(&l) && (0.002..0.98).contains(&r) {
                z.push(l / r);
            }
        }
    }
    if z.is_empty() { 1. } else { median(z) }
}

// Měříme jas po přibližné gama korekci 2, sousední rozdíly a
// medián absolutní odezvy diagonálního filtru [1,-1;-1,1].
fn mer(a: &Obraz, b: &Obraz, g: f32) -> ([f32; 5], (u32, u32)) {
    let (mut chyba, mut ssim, mut dlazdice) = (0., 0., Vec::new());
    let mut energie = [0f64; 2];
    let mut sum = [Vec::new(), Vec::new()];
    let jas = |x, y| [a.jas(x, y), b.jas(x, y) * g].map(|v| v.clamp(0., 1.).sqrt() as f64);
    for v in (0..a.vyska).step_by(32) {
        for u in (0..a.sirka).step_by(32) {
            let (mut l, mut r, mut ll, mut rr, mut lr, mut n) = (0., 0., 0., 0., 0., 0.);
            let mut nahore = [[0.; 2]; 32];
            for y in v..(v + 32).min(a.vyska) {
                let (mut pred, mut roh) = ([0.; 2], [0.; 2]);
                for x in u..(u + 32).min(a.sirka) {
                    let p = jas(x, y);
                    let [i, j] = p;
                    l += i;
                    r += j;
                    ll += i * i;
                    rr += j * j;
                    lr += i * j;
                    n += 1.;
                    let q = &mut nahore[(x - u) as usize];
                    if x > u && y > v {
                        for k in 0..2 {
                            energie[k] += (p[k] - pred[k]).powi(2) + (p[k] - q[k]).powi(2);
                            if x % 4 == 1 && y % 4 == 1 {
                                sum[k].push((p[k] + roh[k] - pred[k] - q[k]).abs() as f32);
                            }
                        }
                    }
                    roh = *q;
                    *q = p;
                    pred = p;
                }
            }
            let e = (ll + rr - 2. * lr).max(0.);
            chyba += e;
            dlazdice.push((e / n, (u, v)));
            l /= n;
            r /= n;
            ssim += (2. * l * r + 0.0001) * (2. * (lr / n - l * r) + 0.0009)
                / ((l * l + r * r + 0.0001) * ((ll + rr) / n - l * l - r * r + 0.0009));
        }
    }
    dlazdice.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let n = dlazdice.len().div_ceil(100);
    let db = |e: f64| (-10. * e.max(1e-12).log10()) as f32;
    let nej = dlazdice[..n].iter().map(|d| db(d.0)).sum::<f32>() / n as f32;
    let [l, r] = sum.map(median);
    (
        [
            db(chyba / a.data.len() as f64),
            (ssim / dlazdice.len() as f64) as f32,
            nej,
            ((energie[1] + 1e-12) / (energie[0] + 1e-12)) as f32,
            (r + 1e-7) / (l + 1e-7),
        ],
        dlazdice[0].1,
    )
}

fn pruh(cesta: PathBuf, obrazy: [(&Obraz, f32); 3], (x, y): (u32, u32)) {
    let a = obrazy[0].0;
    let s = a.sirka.max(a.vyska).div_ceil(1000);
    let (w, h) = (a.sirka / s, a.vyska / s);
    let (cw, ch) = (a.sirka.min(320), a.vyska.min(320));
    let (u, v) = (
        x.saturating_sub((cw / 2).saturating_sub(16))
            .min(a.sirka - cw),
        y.saturating_sub((ch / 2).saturating_sub(16))
            .min(a.vyska - ch),
    );
    let sirka = w.max(cw);
    let img = RgbImage::from_fn(3 * sirka, h + 4 + ch, |i, j| {
        let (o, g) = obrazy[(i / sirka) as usize];
        let i = i % sirka;
        let (x, y) = if j < h && i < w {
            (i * s, j * s)
        } else if j >= h + 4 && i < cw {
            (u + i, v + j - h - 4)
        } else {
            return Rgb([0; 3]);
        };
        let [r, g, b] = o.rgb(x, y).map(|c| c * g);
        // Lineární Rec.2020 do primárních barev displeje.
        Rgb([
            1.66 * r - 0.588 * g - 0.072 * b,
            -0.125 * r + 1.133 * g - 0.008 * b,
            -0.018 * r - 0.101 * g + 1.119 * b,
        ]
        .map(|c| (255. * c.clamp(0., 1.).sqrt()).round() as u8))
    });
    let soubor = tempfile::NamedTempFile::new_in(cesta.parent().unwrap()).unwrap();
    img.save_with_format(soubor.path(), image::ImageFormat::Png)
        .unwrap();
    soubor.persist(cesta).unwrap();
}

fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    assert!(a.len() >= 3, "SLOŽKA VÝSTUP [krok] [delší_strana]");
    let vstup = PathBuf::from(&a[1]).canonicalize().unwrap();
    let ven = std::env::current_dir().unwrap().join(&a[2]);
    let f = jadro::najdi_fotky(&vstup).unwrap();
    assert!(f.len() >= 3, "Chybí sousední fotografie");
    let krok = a
        .get(3)
        .map(|s| s.to_str().unwrap().parse::<usize>().unwrap().max(1));
    let max = a
        .get(4)
        .map_or(1920, |s| s.to_str().unwrap().parse::<u32>().unwrap());
    let rodic = ven
        .ancestors()
        .find(|p| p.exists())
        .unwrap()
        .canonicalize()
        .unwrap();
    assert!(
        !rodic.starts_with(&vstup),
        "Výstup musí být mimo vstupní složku"
    );
    std::fs::create_dir_all(&ven).unwrap();
    assert!(
        !ven.canonicalize().unwrap().starts_with(&vstup),
        "Výstup musí být mimo vstupní složku"
    );
    let nacti = |i: usize| apple::nacti(&f[i], (max > 0).then_some(max), None);
    println!(
        "mezera metoda       n   PSNR   SSIM  1% dB energie    šum      ms   jistota   Pohyb/Zarovnani/Nejblizsi"
    );
    for d in [1, 2] {
        let mezera = 2 * d - 1;
        let pocet = f.len().saturating_sub(2 * d);
        let mut vysledky: [Vec<[f32; 6]>; 4] = Default::default();
        let mut metody = [0; 3];
        let mut jistoty = Vec::new();
        let indexy: Vec<_> = if let Some(k) = krok {
            (d..d + pocet).step_by(k).collect()
        } else {
            (0..pocet.min(12))
                .map(|j| d + j * (pocet - 1) / pocet.min(12).saturating_sub(1).max(1))
                .collect()
        };
        for i in indexy {
            let (Ok(l), Ok(a), Ok(r)) = (nacti(i - d), nacti(i), nacti(i + d)) else {
                eprintln!("Přeskakuji {i}, chyba čtení");
                continue;
            };
            if [&l, &r]
                .iter()
                .any(|o| o.sirka != a.sirka || o.vyska != a.vyska)
            {
                eprintln!("Přeskakuji {i}, jiné rozměry");
                continue;
            }
            let mut zmer = |k: usize, b: &Obraz, cas: Instant| {
                let ms = cas.elapsed().as_secs_f32() * 1000.;
                let g = expozice(&a, b);
                let ([p, s, h, e, n], bod) = mer(&a, b, g);
                vysledky[k].push([p, s, h, e, n, ms]);
                (g, bod)
            };
            zmer(1, &l, Instant::now());
            let cas = Instant::now();
            let b = zarovnany_prumer(&l, &r);
            zmer(3, &b, cas);
            drop(b);
            let cas = Instant::now();
            let m = mezisnimek(&l, &r, 0.5, &|| false).unwrap();
            let (g, bod) = zmer(0, &m.obraz, cas);
            jistoty.push(m.jistota);
            metody[match m.metoda {
                Metoda::Pohyb => 0,
                Metoda::Zarovnani => 1,
                Metoda::Nejblizsi => 2,
            }] += 1;
            let cas = Instant::now();
            let b = Obraz::z_funkce(l.sirka, l.vyska, |x, y| {
                let (l, r) = (l.rgb(x, y), r.rgb(x, y));
                std::array::from_fn(|i| (l[i] + r[i]) * 0.5)
            });
            let (z, _) = zmer(2, &b, cas);
            pruh(
                ven.join(format!("{mezera}-{i:05}.png")),
                [(&a, 1.), (&m.obraz, g), (&b, z)],
                bod,
            );
        }
        for (k, v) in vysledky.iter().enumerate() {
            if v.is_empty() {
                continue;
            }
            let nazev = ["dopočet", "nejbližší", "průměr", "zarovnaný"][k];
            let [p, s, h, e, n, ms] =
                std::array::from_fn(|j| median(v.iter().map(|x| x[j]).collect()));
            print!(
                "{mezera:6} {nazev:11} {:3} {p:6.2} {s:6.3} {h:6.2} {e:7.3} {n:6.3} {ms:7.2}",
                v.len()
            );
            if k == 0 {
                print!(
                    "    {:6.3}   {:?}",
                    median(std::mem::take(&mut jistoty)),
                    metody
                );
            }
            println!();
        }
    }
}
