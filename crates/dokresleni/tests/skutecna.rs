use dokresleni::{Okraj, Sit, Zdroj, dopln};
use half::f16;
use jadro::Obraz;
use std::{array::from_fn, fs, path::Path, time::Instant};

fn nacti(p: &Path) -> Obraz {
    let b = fs::read(p).unwrap();
    let roz = |i| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let data = b[8..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|a| from_fn(|i| f16::from_le_bytes([a[2 * i], a[2 * i + 1]])))
        .collect();
    Obraz::novy(roz(0), roz(4), data)
}
fn orez(o: &Obraz) -> (Obraz, Okraj, f64) {
    let (w, h) = (o.sirka, o.vyska);
    let (x, y) = ((w + 12) / 25, (h + 12) / 25);
    let a = Obraz::z_funkce(w - 2 * x, h - 2 * y, |i, j| o.rgb(i + x, j + y));
    // Po zaokrouhlení na celé body rozhoduje poměr polovičních úhlopříček.
    let c = (a.sirka as f64).hypot(a.vyska as f64) / (w as f64).hypot(h as f64);
    (
        a,
        Okraj {
            vlevo: x,
            vpravo: x,
            nahore: y,
            dole: y,
        },
        c,
    )
}
fn krivka(o: &Obraz) -> Vec<f64> {
    let mut hist = vec![0usize; 65536];
    for p in &o.data {
        for v in &p[..3] {
            hist[v.max(f16::ZERO).to_bits() as usize] += 1
        }
    }
    let mut n = 0;
    let i = hist
        .iter()
        .position(|v| {
            n += v;
            n >= o.data.len() * 3 * 995 / 1000
        })
        .unwrap();
    let mez = f16::from_bits(i as u16).to_f64().max(1e-6);
    (0..=u16::MAX)
        .map(|i| {
            let a = (f16::from_bits(i).to_f64() / mez).clamp(0., 1.);
            if a <= 0.0031308 {
                12.92 * a
            } else {
                1.055 * a.powf(1. / 2.4) - 0.055
            }
        })
        .collect()
}
#[derive(Default)]
struct Metriky {
    chyba: f64,
    n: usize,
    hf: f64,
    vzor: f64,
    blok: f64,
    sev: f64,
    m: usize,
}
impl Metriky {
    fn pridej(&mut self, o: &Obraz, a: &Obraz, k: Okraj, lut: &[f64]) {
        let (w, h) = (o.sirka as usize, o.vyska as usize);
        let (u, v) = (k.vlevo as usize, k.nahore as usize);
        let uvnitr = |x, y| x >= u && x < w - u && y >= v && y < h - v;
        let mut bloky = vec![([0.; 3], 0); w.div_ceil(32) * h.div_ceil(32)];
        for y in 0..h {
            for x in 0..w {
                if uvnitr(x, y) {
                    continue;
                }
                let p = y * w + x;
                let (s, n) = &mut bloky[y / 32 * w.div_ceil(32) + x / 32];
                *n += 1;
                for (l, z) in s.iter_mut().enumerate() {
                    let c = |b: &Obraz, i: usize| lut[b.data[i][l].to_bits() as usize];
                    let e = c(a, p) - c(o, p);
                    *z += e;
                    self.chyba += e * e;
                    self.n += 1;
                    for (i, j) in [
                        (x + 1, y),
                        (x, y + 1),
                        (x.wrapping_sub(1), y),
                        (x, y.wrapping_sub(1)),
                    ] {
                        if i >= w || j >= h {
                            continue;
                        }
                        let q = j * w + i;
                        let g = |b: &Obraz| (c(b, p) - c(b, q)).abs();
                        if uvnitr(i, j) {
                            self.sev += g(a) - g(o);
                            self.m += 1
                        } else if q > p {
                            self.hf += g(a).powi(2);
                            self.vzor += g(o).powi(2)
                        }
                    }
                }
            }
        }
        for (s, n) in bloky {
            if n == 1024 {
                for z in s {
                    self.blok = self.blok.max(z.abs() / 1024.)
                }
            }
        }
    }
    fn rms(&self) -> f64 {
        (self.chyba / self.n as f64).sqrt()
    }
}
#[test]
#[ignore = "Vyžaduje DOKRESLENI_DATA"]
fn skutecna() {
    let cesta = std::env::var("DOKRESLENI_DATA").unwrap();
    for jmeno in ["100_0301", "100_0057", "100_0197"] {
        let dir = Path::new(&cesta).join(jmeno);
        let mut soubory: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|p| p.unwrap().path())
            .filter(|p| p.to_string_lossy().ends_with("-1024.f16"))
            .collect();
        soubory.sort();
        let trenink: Vec<_> = soubory.iter().map(|p| orez(&nacti(p)).0).collect();
        assert_eq!(trenink.len(), 24);
        let start = Instant::now();
        let sit = Sit::nauc(&trenink, || Ok(()), |_, _| {}).unwrap();
        eprintln!("{jmeno} učení {:.2}s", start.elapsed().as_secs_f32());
        let mut vysl: [Metriky; 5] = Default::default();
        let mut blik = Metriky::default();
        let obraz =
            |i: &str| nacti(&dir.join(format!("{:05}-2048.f16", i.parse::<usize>().unwrap())));
        let popis = fs::read_to_string(dir.join("popis.txt")).unwrap();
        for cil in popis.split("cil ").skip(1) {
            let mut radky = cil.lines();
            let mut hlavicka = radky.next().unwrap().split_whitespace();
            let o = obraz(hlavicka.next().unwrap());
            let lut = krivka(&o);
            let (mut a, k, c) = orez(&o);
            let zk = hlavicka.next().unwrap().parse::<f64>().unwrap() * c * c;
            let zdroje: Vec<_> = radky
                .filter(|r| r.starts_with("zdroj "))
                .map(|r| {
                    let mut sl = r
                        .split([' ', '[', ']', ','])
                        .filter(|s| !s.is_empty())
                        .skip(1);
                    let b = orez(&obraz(sl.next().unwrap())).0;
                    let s = [c, c, 1.];
                    let m = from_fn(|i| {
                        from_fn(|j| sl.next().unwrap().parse::<f64>().unwrap() * s[j] / s[i])
                    });
                    (b, m)
                })
                .collect();
            let z: Vec<_> = zdroje
                .iter()
                .map(|(b, m)| Zdroj {
                    obraz: b,
                    matice: *m,
                })
                .collect();
            let hrana = Obraz::z_funkce(o.sirka, o.vyska, |x, y| {
                a.rgb(
                    x.saturating_sub(k.vlevo).min(a.sirka - 1),
                    y.saturating_sub(k.nahore).min(a.vyska - 1),
                )
            });
            vysl[0].pridej(&o, &hrana, k, &lut);
            let mut b = dopln(&a, k, zk, &[], || Ok(())).unwrap();
            vysl[1].pridej(&o, &b.obraz, k, &lut);
            sit.dokresli(&mut b, || Ok(())).unwrap();
            vysl[2].pridej(&o, &b.obraz, k, &lut);
            let mut d = dopln(&a, k, zk, &z, || Ok(())).unwrap();
            vysl[3].pridej(&o, &d.obraz, k, &lut);
            sit.dokresli(&mut d, || Ok(())).unwrap();
            vysl[4].pridej(&o, &d.obraz, k, &lut);
            let mut r = 42u32;
            for p in &mut a.data {
                for v in &mut p[..3] {
                    r = r.wrapping_mul(1664525).wrapping_add(1013904223);
                    *v = f16::from_f32(v.to_f32() + (r as f32 / u32::MAX as f32 - 0.5) * 0.0002);
                }
            }
            let mut e = dopln(&a, k, zk, &[], || Ok(())).unwrap();
            sit.dokresli(&mut e, || Ok(())).unwrap();
            blik.pridej(&b.obraz, &e.obraz, k, &lut);
        }
        eprintln!("blik {:.6} | PSNR HF blok šev", blik.rms());
        for (nazev, m) in ["hrana", "hladká", "síť", "sousedé", "obojí"]
            .iter()
            .zip(vysl)
        {
            eprintln!(
                "{nazev} {:.3} {:.3} {:.4} {:+.5}",
                -20. * m.rms().log10(),
                m.hf / m.vzor,
                m.blok,
                m.sev / m.m as f64
            );
        }
    }
}

#[test]
#[ignore = "Vyžaduje plné snímky v DOKRESLENI_DATA/plne"]
fn plne() {
    let root =
        std::env::var("DOKRESLENI_DATA").unwrap_or_else(|_| "/private/tmp/dokresleni-data".into());
    let dir = Path::new(&root).join("plne");
    let out = Path::new(&root).join("nahled");
    fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with("-1024.f16"))
        .collect();
    files.sort();
    let trenink: Vec<_> = files.iter().map(|p| nacti(p)).collect();
    assert_eq!(trenink.len(), 24);
    let sit = Sit::nauc(&trenink, || Ok(()), |_, _| {}).unwrap();
    for popis in fs::read_to_string(dir.join("popis.txt"))
        .unwrap()
        .split("okraj ")
        .skip(1)
    {
        let mut cisla = popis
            .split([' ', ',', '[', ']', '\n'])
            .filter_map(|s| s.parse::<f64>().ok());
        let f: [_; 4] = from_fn(|_| cisla.next().unwrap());
        let id = cisla.next().unwrap() as usize;
        let zk = cisla.next().unwrap();
        let n = cisla.next().unwrap() as usize;
        let obraz = |i| nacti(&dir.join(format!("{i:05}-8192.f16")));
        let a = obraz(id);
        let b = obraz(n);
        let (w, h) = (a.sirka, a.vyska);
        let [vlevo, nahore, vpravo, dole] =
            from_fn(|i| (f[i] * [w, h, w, h][i] as f64).ceil() as u32);
        let k = Okraj {
            vlevo,
            nahore,
            vpravo,
            dole,
        };
        let z = Zdroj {
            obraz: &b,
            matice: from_fn(|_| from_fn(|_| cisla.next().unwrap())),
        };
        let lut = krivka(&a);
        let start = Instant::now();
        let mut d = dopln(&a, k, zk, &[z], || Ok(())).unwrap();
        eprintln!("{id} {k:?} {:?}", start.elapsed());
        let mut roh = b"P6\n600 600\n255\n".to_vec();
        for y in d.obraz.vyska - 600..d.obraz.vyska {
            for x in 0..600 {
                for c in &d.obraz.data[(y * d.obraz.sirka + x) as usize][..3] {
                    roh.push((255. * lut[c.to_bits() as usize]) as u8);
                }
            }
        }
        fs::write(out.join(format!("{id}-roh.ppm")), roh).unwrap();
        for faze in ["cil", "dopln", "sit"] {
            if faze == "sit" {
                let start = Instant::now();
                sit.dokresli(&mut d, || Ok(())).unwrap();
                eprintln!("Síť {:?}", start.elapsed());
            }
            let (o, l, t) = if faze == "cil" {
                (&a, 0, 0)
            } else {
                (&d.obraz, vlevo, nahore)
            };
            if faze != "cil" {
                let sev = |s| {
                    if s > 0 {
                        (w.min(h) * 15 / 1000).max(12)
                    } else {
                        0
                    }
                };
                for y in sev(nahore)..h - sev(dole) {
                    let i = (y * w + sev(vlevo)) as usize;
                    let j = ((t + y) * o.sirka + l + sev(vlevo)) as usize;
                    let len = (w - sev(vlevo) - sev(vpravo)) as usize;
                    assert!(
                        a.data[i..i + len]
                            .iter()
                            .zip(&o.data[j..j + len])
                            .all(|(p, q)| p.map(f16::to_bits) == q.map(f16::to_bits))
                    );
                }
                kontrola(&a, o, k, faze);
            }
            let mut bok = format!("P6\n{h} {}\n255\n", l + 100).into_bytes();
            for x in (0..l + 100).rev() {
                for y in t..t + h {
                    for c in &o.data[(y * o.sirka + x) as usize][..3] {
                        bok.push((255. * lut[c.to_bits() as usize]) as u8);
                    }
                }
            }
            fs::write(out.join(format!("{id}-{faze}-bok.ppm")), bok).unwrap();
            let mut ppm = format!("P6\n{w} {}\n255\n", o.vyska - t - h + 128).into_bytes();
            for y in t + h - 128..o.vyska {
                for x in l..l + w {
                    for c in &o.data[(y * o.sirka + x) as usize][..3] {
                        ppm.push((255. * lut[c.to_bits() as usize]) as u8);
                    }
                }
            }
            fs::write(out.join(format!("{id}-{faze}.ppm")), ppm).unwrap();
        }
    }
}

// Průměr jasu v blocích 32 × 32, na úzkém okraji jen po šev.
// Porovnání s oběma sousedy potlačí plynulé přechody.
fn kontrola(a: &Obraz, o: &Obraz, k: Okraj, faze: &str) {
    for (i, s) in [k.vlevo, k.nahore, k.vpravo, k.dole]
        .into_iter()
        .enumerate()
    {
        if s == 0 {
            continue;
        }
        let delka = if i % 2 == 0 { o.vyska } else { o.sirka };
        let xy = |u, d| match i {
            0 => (d, u),
            1 => (u, d),
            2 => (o.sirka - 1 - d, u),
            _ => (u, o.vyska - 1 - d),
        };
        for (pas, od, do_) in [("okraj", 0, s), ("šev", s, s + a.sirka.min(a.vyska) / 50)] {
            let mut nej = (0., 0, 0, 0.);
            let mut pocet = 0;
            for v in (od..do_).step_by(32) {
                let konec = (v + 32).min(do_);
                let zacatek = konec.saturating_sub(32).max(od);
                let blok = |u: u32| {
                    let mut suma = [0.; 2];
                    for j in u..u + 32 {
                        for d in zacatek..konec {
                            let (x, y) = xy(j, d);
                            let jas = |[r, g, b]: [f32; 3]| 0.2627 * r + 0.678 * g + 0.0593 * b;
                            suma[0] += jas(o.rgb(x, y));
                            suma[1] += jas(a.rgb(
                                x.saturating_sub(k.vlevo).min(a.sirka - 1),
                                y.saturating_sub(k.nahore).min(a.vyska - 1),
                            ));
                        }
                    }
                    suma.map(|x| x / (32 * (konec - zacatek)) as f32)
                };
                for u in (32..=delka - 64).step_by(8) {
                    let [l, m, r] = [u - 32, u, u + 32].map(blok);
                    let kontrast = |c: usize| {
                        let mez = m[c].clamp(l[c].min(r[c]), l[c].max(r[c]));
                        (m[c] - mez) / mez.max(0.001)
                    };
                    let (po, pred) = (kontrast(0), kontrast(1));
                    if po.abs() > 0.3 {
                        pocet += 1
                    }
                    if po.abs() > f32::abs(nej.0) {
                        nej = (po, u + 16, zacatek, pred)
                    }
                }
            }
            let (po, u, d, pred) = nej;
            let strana = ["vlevo", "nahoře", "vpravo", "dole"][i];
            eprintln!(
                "{faze} {strana} {pas}: {pocet} nad 30 %, maximum {po:+.3} (vzor {pred:+.3}) u={u} d={d}"
            );
        }
    }
}
