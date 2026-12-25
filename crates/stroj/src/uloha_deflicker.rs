use super::*;
use deflicker::{Krivka, Mereni, Zjemneni, krivka, zmer};
use rayon::prelude::*;
use std::sync::LazyLock;

// Tři současné přenosy přes GPU, společný limit pro graf i deflicker.
pub(super) static MERENI: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .expect("Nelze založit vlákna měření")
});

fn exif(p: &Projekt, m: &[Mereni]) -> Vec<Option<f64>> {
    p.snimky
        .iter()
        .zip(m)
        .map(|(s, a)| {
            if s.dopocet.is_some() || a.dlazdice.is_empty() {
                None
            } else {
                s.hlavni().meta.ev()
            }
        })
        .collect()
}
fn po(p: &Projekt, k: &mut Krivky) {
    k.po = k
        .puvodni
        .iter()
        .enumerate()
        .map(|(i, x)| x + p.korekce(i).ev())
        .collect()
}
impl Verze {
    pub(super) fn prepocitej_po(&self) {
        let a = zam(&self.data.ram).krivky.clone();
        let mut k = (*a).clone();
        po(&self.p, &mut k);
        let mut r = zam(&self.data.ram);
        if Arc::ptr_eq(&a, &r.krivky) {
            r.krivky = Arc::new(k)
        }
    }
    fn param_mereni(&self, s: &Stroj, i: usize, max: Option<u32>) -> Parametry {
        let mut q = self.param(s, i, Rezim::Po, max);
        if let Some(p) = &self.plan
            && !p.okraje.is_empty()
        {
            q.zobrazeni = p.bez_okraju.as_ref().map(|b| b.zobrazeni[i]);
        }
        q
    }
    fn zmer(
        &self,
        s: &Stroj,
        i: usize,
        k: Korekce,
        over: impl Fn() -> Vysledek<()>,
    ) -> Vysledek<Mereni> {
        if self.p.snimky[i].vynechan {
            return Ok(Mereni::default());
        }
        let vzorek = zam(&self.data.ram).vzorky[i].clone();
        let vzorek = match vzorek {
            Some(v) => v,
            None => {
                if self.pracovni(s, i).is_err() {
                    return Ok(Mereni::default());
                }
                zam(&self.data.ram).vzorky[i].clone().ok_or(jadro::t!(
                    "Chybí vzorek jasu.",
                    "A brightness sample is missing."
                ))?
            }
        };
        over()?;
        let mut q = self.param_mereni(s, i, None);
        q.korekce = k;
        let vstup = vzorek.obraz();
        over()?;
        let z = s.0.motor.nahraj(&vstup);
        let o = s.0.motor.vykresli_linearne(&z, &q)?;
        over()?;
        Ok(zmer(&o, &self.p.deflicker.oblasti))
    }
}
#[derive(Default)]
struct Poradi {
    prevzato: usize,
    cekaji: Vec<usize>,
    zarazene: std::collections::HashSet<usize>,
    pripravene: Vec<usize>,
}
impl Poradi {
    fn dopln(&mut self, a: &nahledy::Ram, bezi: bool, opar: impl Fn(usize) -> bool) {
        if bezi && self.prevzato == a.hotove.len() {
            return;
        }
        self.cekaji.extend(
            a.hotove[self.prevzato..]
                .iter()
                .copied()
                .filter(|&i| self.zarazene.insert(i)),
        );
        self.prevzato = a.hotove.len();
        // Po přerušení přípravy může další změna znovu vyžádat měření.
        if !bezi {
            self.cekaji.extend(
                (0..a.stav.len())
                    .filter(|&i| a.stav[i] == StavSnimku::Ceka && self.zarazene.insert(i)),
            );
        }
        self.cekaji.retain(|&i| {
            if bezi && a.ceka_na_svetlo(i) && opar(i) {
                return true;
            }
            self.pripravene.push(i);
            false
        });
    }
}
impl Stroj {
    pub(super) fn mer(&self, v: Verze, id: u64) {
        let s = self.clone();
        self.0.rizeni.spawn(move || {
            let aktualni = || {
                s.verze()
                    .filter(|a| Arc::ptr_eq(&a.data, &v.data) && v.data.mereni.load(Relaxed) == id)
                    .ok_or(Chyba::Zruseno)
            };
            let zverejni = |mut k: Krivky| -> Vysledek<()> {
                let stav = zam(&s.0.stav);
                let a = stav
                    .v
                    .as_ref()
                    .filter(|a| Arc::ptr_eq(&a.data, &v.data) && v.data.mereni.load(Relaxed) == id)
                    .ok_or(Chyba::Zruseno)?;
                po(&a.p, &mut k);
                zam(&v.data.ram).krivky = Arc::new(k);
                s.bud();
                Ok(())
            };
            let r = hlidej(|| {
                for _ in 0..25 {
                    aktualni()?;
                    thread::sleep(Duration::from_millis(10))
                }
                let _bdi = apple::zacni_cinnost();
                let n = v.p.snimky.len();
                let mut m = vec![Mereni::default(); n];
                let mut k = Krivky {
                    prepaly: vec![f32::NAN; n],
                    puvodni: vec![f32::NAN; n],
                    cil: vec![f32::NAN; n],
                    ..Default::default()
                };
                let mut cas = Instant::now();
                let mut zmena = false;
                let mut dalsi = 0;
                let mut poradi = Poradi::default();
                while dalsi < n {
                    aktualni()?;
                    if dalsi == poradi.pripravene.len() {
                        let bezi = zam(&s.0.stav).bezi.contains_key(&Uloha::Nahledy);
                        poradi.dopln(&zam(&v.data.ram), bezi, |i| v.p.upravy(i).opar != 0.);
                    }
                    if zmena && cas.elapsed() >= Duration::from_millis(150) {
                        zverejni(k.clone())?;
                        cas = Instant::now();
                        zmena = false;
                    }
                    if dalsi == poradi.pripravene.len() {
                        thread::sleep(Duration::from_millis(8));
                        continue;
                    }
                    // Během exportu pozastavíme jen automatický graf. Nezabíráme
                    // přitom vlákna sdílená s ručně spuštěným deflickerem.
                    let davka = if s.0.motor.softwarovy() {
                        if zam(&s.0.stav).bezi.contains_key(&Uloha::Export) {
                            thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                        3
                    } else {
                        24
                    };
                    let konec = (dalsi + davka).min(poradi.pripravene.len());
                    let cast = MERENI.install(|| {
                        poradi.pripravene[dalsi..konec]
                            .par_iter()
                            .map(|&i| {
                                aktualni()?;
                                Ok((
                                    i,
                                    v.zmer(&s, i, Korekce::default(), || aktualni().map(|_| ()))?,
                                ))
                            })
                            .collect::<Vysledek<Vec<_>>>()
                    })?;
                    for (i, a) in cast {
                        if !a.dlazdice.is_empty() {
                            k.puvodni[i] = a.median as f32;
                            k.prepaly[i] = a.prepaly as f32;
                        }
                        m[i] = a;
                    }
                    dalsi = konec;
                    zmena = true;
                }
                aktualni()?;
                let a = krivka(&m, &v.p.deflicker.strihy);
                let p = aktualni()?.p;
                k.puvodni = a.ev.iter().map(|&x| x as f32).collect();
                k.nejiste = (0..n)
                    .filter(|&i| a.nejisty[i] || m[i].dlazdice.is_empty())
                    .collect();
                let exif = exif(&p, &m);
                k.skoky = deflicker::najdi_skoky(&a, &exif, &p.deflicker);
                k.cil = cil_grafu(&a, &exif, &p.deflicker);
                zverejni(k)
            });
            if let Err(e) = r
                && aktualni().is_ok()
            {
                zam(&s.0.stav).udalosti.push(Udalost::Chyba {
                    uloha: Uloha::Nahledy,
                    text: e.to_string(),
                });
                s.bud()
            }
        });
    }
    #[allow(clippy::type_complexity)]
    pub(super) fn prehled(
        &self,
        s_nahledy: bool,
        oznacene: &[usize],
    ) -> Vysledek<(asistent::Prehled, Vec<(usize, Vec<u8>)>)> {
        let v = self
            .verze()
            .ok_or(jadro::t!("Chybí projekt.", "No project found."))?;
        let p = &v.p;
        let n = p.snimky.len();
        let k = zam(&v.data.ram).krivky.clone();
        let klice: Vec<_> = p.klice.keys().copied().collect();
        let cile = if !oznacene.is_empty() {
            oznacene.to_vec()
        } else if klice.is_empty() && n > 0 {
            vec![0]
        } else {
            klice.clone()
        };
        let mut a = asistent::Prehled {
            klice,
            upravy_oznacenych: cile
                .into_iter()
                .filter(|&i| i < n)
                .map(|i| (i, p.upravy(i)))
                .collect(),
            snimku: n,
            raw: p
                .snimky
                .iter()
                .filter(|s| {
                    s.dopocet.is_none()
                        && s.fotky.get(s.reference).is_some_and(|f| je_raw(&f.cesta))
                })
                .count(),
            hdr: p
                .snimky
                .iter()
                .filter(|s| s.dopocet.is_none() && s.je_hdr())
                .count(),
            fps: p.export.fps,
            skoky: k.skoky.clone(),
            krivka: rozloz(n, 200)
                .filter_map(|i| {
                    k.puvodni
                        .get(i)
                        .copied()
                        .filter(|v| v.is_finite())
                        .map(|v| (i, v))
                })
                .collect(),
            statistiky: vec![],
            upravy: p.upravy(n / 2),
            deflicker: p.deflicker.clone(),
            export: p.export.clone(),
        };
        let mut fotky = vec![];
        for i in vyber_podkladu(p, oznacene) {
            let Ok(z) = v.zdroj(self, i) else { continue };
            let q = v.param_mereni(self, i, Some(768));
            let o = self.0.motor.vykresli_linearne(&z, &q)?;
            let m = zmer(&o, &[]);
            a.statistiky.push(asistent::Statistika {
                snimek: i,
                jas_ev: m.median as f32,
                prepaly: m.prepaly as f32,
            });
            if s_nahledy {
                let o = self.0.motor.vykresli(&z, &q)?;
                let rgb: Vec<u8> = o
                    .data
                    .iter()
                    .flat_map(|&[r, g, b, _]| [r, g, b].map(|x| (x / 257) as u8))
                    .collect();
                let mut b = vec![];
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, 80)
                    .encode(&rgb, o.sirka, o.vyska, image::ExtendedColorType::Rgb8)
                    .map_err(|e| {
                        Chyba::from(jadro::tf!(
                            "Nelze vytvořit JPG. {e}",
                            "Couldn’t create the JPG. {e}"
                        ))
                    })?;
                fotky.push((i, b))
            }
        }
        Ok((a, fotky))
    }
}
fn vyber_podkladu(p: &Projekt, oznacene: &[usize]) -> Vec<usize> {
    let (vyber, max) = if oznacene.is_empty() {
        (
            p.snimky
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (!s.vynechan).then_some(i))
                .collect::<Vec<_>>(),
            6,
        )
    } else {
        (
            oznacene
                .iter()
                .copied()
                .filter(|&i| i < p.snimky.len())
                .collect(),
            8,
        )
    };
    rozloz(vyber.len(), max).map(|j| vyber[j]).collect()
}

#[test]
fn vyber_oznacenych_podkladu() {
    let snimek = Snimek {
        fotky: vec![],
        reference: 0,
        vynechan: false,
        jen_reference: false,
        dopocet: None,
    };
    let p = Projekt::novy("Test", vec![snimek; 32]);
    let oznacene: Vec<_> = (1..32).step_by(2).collect();
    let vyber = vyber_podkladu(&p, &oznacene);
    assert_eq!(vyber, [1, 5, 9, 13, 17, 21, 25, 31]);
    assert_eq!(vyber_podkladu(&p, &[4, 6, 32]), [4, 6]);
}

fn rozloz(n: usize, max: usize) -> impl Iterator<Item = usize> {
    let m = n.min(max);
    (0..m).map(move |i| i * (n - 1) / m.saturating_sub(1).max(1))
}
pub(super) fn klice(y: &[f32], pocet: usize) -> Vec<usize> {
    let n = y.len();
    if n <= 2 || pocet <= 2 {
        return rozloz(n, pocet).collect();
    }
    let mut body = vec![0, n - 1];
    let d = (n / pocet / 2).max(1);
    let mut kandidati: Vec<_> = (1..n - 1)
        .filter(|&i| y[i].is_finite())
        .map(|i| {
            let krok = d.min(i).min(n - i - 1);
            let a = y[i - krok];
            let b = y[i + krok];
            (i, (a + b - 2. * y[i]).abs() + 0.2 * (b - a).abs())
        })
        .collect();
    kandidati.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, _) in kandidati {
        if body.iter().all(|&j| j.abs_diff(i) >= d) {
            body.push(i);
            if body.len() == pocet {
                break;
            }
        }
    }
    body.sort_unstable();
    body
}
impl Prace {
    pub(super) fn vyrovnej(&self) -> Vysledek<Udalost> {
        let v = self.projekt()?;
        vypocet(
            &v.p,
            |i, k| v.zmer(&self.s, i, k, || self.over()),
            || self.over(),
            |i, n, t| self.postup(i, n, t),
        )
    }
}

// Vykreslení je oddělené, aby šlo zkontrolovat stejné průchody i bez grafické karty.
pub(super) fn vypocet(
    p: &Projekt,
    mer: impl Fn(usize, Korekce) -> Vysledek<Mereni> + Sync,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize, &str) + Sync,
) -> Vysledek<Udalost> {
    let n = p.snimky.len();
    let mut nast = p.deflicker.clone();
    nast.zapnuto = true;
    let mut m = vec![Mereni::default(); n];
    let pruchod =
        |m: &mut [Mereni], indexy: &[usize], korekce: &[Korekce], popis: &str| -> Vysledek<()> {
            let hotovo = std::sync::atomic::AtomicUsize::new(0);
            let vysledky = MERENI.install(|| {
                indexy
                    .par_iter()
                    .map(|&i| {
                        over()?;
                        postup(hotovo.fetch_add(1, Relaxed), indexy.len(), popis);
                        mer(i, korekce[i])
                    })
                    .collect::<Vysledek<Vec<_>>>()
            })?;
            for (&i, a) in indexy.iter().zip(vysledky) {
                m[i] = a;
            }
            Ok(())
        };
    pruchod(
        &mut m,
        &(0..n).collect::<Vec<_>>(),
        &vec![Korekce::default(); n],
        jadro::t!(
            "Příprava a měření jasu",
            "Preparing and measuring brightness"
        ),
    )?;
    if m.iter().all(|x| x.dlazdice.is_empty()) {
        return Err(jadro::t!("Chybí čitelný snímek.", "A readable frame is required.").into());
    }
    let kriv = |m: &[Mereni]| -> Krivka { krivka(m, &nast.strihy) };
    let puvodni = kriv(&m);
    let skoky = deflicker::vyrovnej_skoky(&puvodni, &exif(p, &m), &nast);
    let mut korekce: Vec<_> = skoky
        .iter()
        .map(|&x| Korekce {
            skok: x as f32,
            ..Default::default()
        })
        .collect();
    let skoky: Vec<_> = (0..n)
        .filter(|&i| skoky[i] != 0. && !m[i].dlazdice.is_empty())
        .collect();
    pruchod(
        &mut m,
        &skoky,
        &korekce,
        jadro::t!("Vyrovnání skoků", "Evening out exposure jumps"),
    )?;
    let mut z = Zjemneni::novy(&kriv(&m), &nast);
    let mut pruchody = 0;
    let mut rms = 0.;
    while !z.hotovo() {
        over()?;
        pruchody += 1;
        let popis = jadro::tf!(
            "Průchod {pruchody} z {}",
            "Pass {pruchody} of {}",
            nast.pruchody
        );
        let indexy = z.ke_kresleni();
        let mut platne = Vec::new();
        for &i in &indexy {
            korekce[i].blikani = z.korekce()[i] as f32;
            korekce[i].barva = z.barva()[i].map(|x| x as f32);
            if !m[i].dlazdice.is_empty() {
                platne.push(i)
            }
        }
        pruchod(&mut m, &platne, &korekce, &popis)?;
        let k = kriv(&m);
        rms = z.dalsi(&(0..n).map(|i| (i, k.ev[i], k.barva[i])).collect::<Vec<_>>());
    }
    if pruchody == 0 {
        rms = z.dalsi(&[])
    }
    over()?;
    puvodni.dopln_vypadky(&mut korekce, &nast.strihy);
    Ok(Udalost::Deflicker {
        korekce,
        rms,
        pruchody,
    })
}

#[test]
fn meri_podle_dokonceni() {
    let mut a = nahledy::Ram::default();
    a.stav = vec![StavSnimku::Ceka; 4];
    let mut p = Poradi::default();
    for i in [3, 2, 0, 1] {
        a.stav[i] = StavSnimku::Pripraven;
        a.hotove.push(i);
        p.dopln(&a, true, |j| j == 2);
        if i == 3 {
            assert_eq!(p.pripravene, [3]);
        }
    }
    assert_eq!(p.pripravene, [3, 0, 2, 1]);
}

fn cil_grafu(a: &Krivka, exif: &[Option<f64>], nast: &jadro::NastaveniDeflickeru) -> Vec<f32> {
    let mut ev = deflicker::vyrovnej_skoky(a, exif, nast);
    for (posun, jas) in ev.iter_mut().zip(&a.ev) {
        *posun += jas;
    }
    deflicker::cil(&ev, nast)
        .into_iter()
        .map(|x| x as f32)
        .collect()
}

#[test]
fn oprava_cil_po_skoku() {
    let a = Krivka {
        ev: vec![0., 1., -2., -2.],
        ..Default::default()
    };
    let nast = jadro::NastaveniDeflickeru {
        strihy: vec![2],
        rucni_skoky: vec![1],
        ..Default::default()
    };
    let cil = cil_grafu(&a, &[], &nast);
    assert!((cil[1] - cil[0]).abs() < 0.03);
    assert_eq!(&cil[2..], &[-2., -2.]);
}

#[test]
fn oprava_vypnuta_korekce() {
    let f = Fotka {
        cesta: "a.jpg".into(),
        meta: Default::default(),
    };
    let mut p = Projekt::novy("test", jadro::seskup(vec![f; 16], 1).0);
    p.deflicker.zapnuto = false;
    let mer = |i: usize, k: Korekce| {
        let jas = (if i.is_multiple_of(2) { 0.2 } else { 0.3 }) * k.ev().exp2();
        Ok(zmer(&Obraz::z_funkce(96, 54, |_, _| [jas; 3]), &[]))
    };
    let Udalost::Deflicker {
        pruchody, korekce, ..
    } = vypocet(&p, mer, || Ok(()), |_, _, _| {}).unwrap()
    else {
        panic!()
    };
    assert!(pruchody > 0 && korekce.iter().any(|k| k.blikani.abs() > 0.01));
    assert!(!p.deflicker.zapnuto);
}

#[test]
fn po_zruseni_pripravy_meri_kazdy_snimek_jednou() {
    let mut a = nahledy::Ram::default();
    a.stav = vec![StavSnimku::Ceka; 3];
    a.hotove = vec![0, 1];
    let mut p = Poradi::default();
    p.dopln(&a, true, |i| i == 1);
    assert_eq!(p.pripravene, [0]);
    assert_eq!(p.cekaji, [1]);
    p.dopln(&a, false, |_| false);
    assert_eq!(p.pripravene, [0, 1, 2]);
}

#[test]
fn jas_pri_chveni_svetleho_okraje() {
    let tmp = tempfile::tempdir().unwrap();
    let posuny = [28, -28, 0, -28, 28];
    let mut fotky = vec![];
    for (i, posun) in posuny.iter().enumerate() {
        let cesta = tmp.path().join(format!("{i}.png"));
        image::RgbImage::from_fn(320, 240, |x, _| {
            let x = x as i32 + posun;
            image::Rgb(
                [if (28..34).contains(&x) || x >= 178 {
                    200u8
                } else {
                    70
                }; 3],
            )
        })
        .save(&cesta)
        .unwrap();
        fotky.push(Fotka {
            meta: apple::metadata(&cesta).unwrap(),
            cesta,
        });
    }
    let mut p = Projekt::novy("Dron", seskup(fotky, 1).0);
    p.stabilizace = Some(Stabilizace {
        mereni: Some(MereniPohybu {
            pozy: posuny
                .map(|x| Poza::ze_slozek([f64::from(x) / 200., 0., 0., 0.]))
                .to_vec(),
            ..Default::default()
        }),
        ..Default::default()
    });
    let plan = p.plan_stabilizace().unwrap();
    assert!(plan.okraje[0][0] > 0.);
    let maly = dokresleni::plan_pro_gpu(&p, (320, u64::MAX)).unwrap();
    assert!(maly.okraje.is_empty() && maly.priblizeni > 1.);
    assert_eq!(plan.bez_okraju.as_deref(), Some(&maly));
    let Ok(m) = Motor::samostatny() else { return };
    let s = Stroj::novy(m, tmp.path().into(), Box::new(|| {}));
    s.nastav(&p);
    let v = s.verze().unwrap();
    let jas: Vec<_> = (0..posuny.len())
        .map(|i| {
            let m = v.zmer(&s, i, Korekce::default(), || Ok(())).unwrap();
            assert!(!m.dlazdice.is_empty());
            m.median
        })
        .collect();
    assert!(jas.iter().all(|x| (x - jas[0]).abs() < 0.01), "{jas:?}");
    p.snimky[2].vynechan = true;
    s.nastav(&p);
    assert!(Arc::ptr_eq(&v.sit, &s.verze().unwrap().sit));
}
