use super::*;
use std::fs;
fn slozka() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("Říční údolí ")
        .tempdir()
        .unwrap()
}
fn fotky(c: &Path, n: usize) -> Vec<Fotka> {
    (0..n)
        .map(|i| {
            let cesta = c.join(format!("řeka {i}.jpg"));
            let data: Vec<_> = (0..320 * 180)
                .map(|j| {
                    let a = if i % 2 == 0 { 29000 } else { 35000 } + (j % 320) as u16 * 12;
                    [a, a, a, 65535]
                })
                .collect();
            apple::uloz_jpg(&cesta, 320, 180, &data, 98).unwrap();
            Fotka {
                meta: apple::metadata(&cesta).unwrap(),
                cesta,
            }
        })
        .collect()
}
fn projekt(f: Vec<Fotka>) -> Projekt {
    Projekt::novy("Řeka", seskup(f, 1).0)
}
#[test]
fn disk_a_poskozeni() {
    let c = slozka();
    let p = projekt(fotky(c.path(), 1));
    let d = mezipamet::Disk::novy(c.path().into());
    let o = d.pracovni(&p, 0).unwrap();
    let k = fs::read_dir(c.path().join("stroj-v3"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let m = fs::metadata(&k).unwrap();
    assert_eq!(m.len(), 320 * 180 * 6 + 40);
    let b = d.pracovni(&p, 0).unwrap();
    assert_eq!(o, b);
    assert_eq!(
        fs::metadata(&k).unwrap().modified().unwrap(),
        m.modified().unwrap()
    );
    let mut data = fs::read(&k).unwrap();
    data[500] ^= 128;
    fs::write(&k, &data).unwrap();
    assert_eq!(o, d.pracovni(&p, 0).unwrap());
    assert_ne!(data, fs::read(&k).unwrap());
    fs::write(&k, [0]).unwrap();
    assert_eq!(o, d.pracovni(&p, 0).unwrap());
    let a = d.maly(&p, 0).unwrap();
    assert_eq!(a.sirka, 240);
    assert_eq!(a.data, d.maly(&p, 0).unwrap().data)
}
#[test]
fn hdr_z_jpg() {
    let c = slozka();
    let mut f = fotky(c.path(), 6);
    for (i, a) in f.iter_mut().enumerate() {
        a.meta.iso = Some(100.);
        a.meta.clona = Some(4.);
        a.meta.zaverka = Some(0.01 * 2f64.powi((i % 3) as i32))
    }
    let p = Projekt::novy("HDR", seskup(f, 3).0);
    assert_eq!(p.snimky.len(), 2);
    for i in 0..2 {
        let o = snimek::nacti(&p, i, Some(1024)).unwrap();
        assert_eq!(o.sirka, 320);
        assert!(o.jas(80, 40).is_finite())
    }
}
#[test]
fn velikosti_a_klice() {
    let mut p = projekt(vec![Fotka {
        cesta: "libovolná.jpg".into(),
        meta: Metadata {
            sirka: 6000,
            vyska: 4000,
            ..Default::default()
        },
    }]);
    assert_eq!(export::rozmery(&p, &p.export), Some((3840, 2560)));
    p.geometrie.ctvrtky = 1;
    p.geometrie.orez = [0., 0., 1., 0.5];
    assert_eq!(export::rozmery(&p, &p.export), Some((3840, 2880)));
    p.geometrie.orez = [0., 0., 0.25, 0.25];
    for r in [Rozliseni::FullHd, Rozliseni::K4] {
        p.export.rozliseni = r;
        assert_eq!(export::rozmery(&p, &p.export), Some((1000, 1500)));
    }
    p.geometrie.orez = [0., 0., 1., 0.5];
    p.export.rozliseni = Rozliseni::K8;
    assert_eq!(export::rozmery(&p, &p.export), Some((7680, 5760)));
    assert_eq!(
        uloha_deflicker::klice(&[0., 1., 2., 3., 2., 1., 0.], 3),
        [0, 3, 6]
    );
    assert!(hlidej::<()>(|| panic!("Zkouška")).is_err());
}
fn cekej<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let t = Instant::now();
    loop {
        if let Some(x) = f() {
            return x;
        }
        assert!(t.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10))
    }
}
fn udalost(s: &Stroj) -> Udalost {
    cekej(|| s.udalosti().into_iter().next())
}
fn stroj(c: &Path) -> Option<Stroj> {
    match Motor::samostatny() {
        Ok(m) => Some(Stroj::novy(m, c.join("mezipaměť"), Box::new(|| {}))),
        Err(e) => {
            eprintln!("Přeskakuji zkoušku GPU. {e}");
            None
        }
    }
}
fn korekce(s: &Stroj) -> Vec<Korekce> {
    s.deflickeruj();
    match udalost(s) {
        Udalost::Deflicker { korekce, rms, .. } => {
            assert!(rms.is_finite());
            korekce
        }
        e => panic!("{e:?}"),
    }
}
fn chveni(a: &[f32]) -> f32 {
    (a.windows(3)
        .map(|x| (x[0] - 2. * x[1] + x[2]).powi(2))
        .sum::<f32>()
        / (a.len() - 2) as f32)
        .sqrt()
}
#[test]
fn tok_a_video() {
    let c = slozka();
    let c = c.path();
    let Some(s) = stroj(c) else { return };
    let f = fotky(c, 32);
    fs::write(c.join("vadná.jpg"), b"x").unwrap();
    s.importuj(vec![c.into(), f[2].cesta.clone()]);
    let Udalost::Importovano(a) = udalost(&s) else {
        panic!()
    };
    assert_eq!(a.fotky, f);
    assert_eq!(a.vadne.len(), 1);
    let mut p = a.projekt(1).0;
    s.nastav(&p);
    cekej(|| s.nahled(0, Rezim::Po, 320).filter(|a| !a.docasny));
    cekej(|| s.histogram(0));
    cekej(|| s.maly(1));
    let k = cekej(|| {
        let k = s.krivky();
        k.cil.iter().all(|a| a.is_finite()).then_some(k)
    });
    p.korekce = korekce(&s);
    s.nastav(&p);
    assert_eq!(p.korekce, korekce(&s));
    assert!(chveni(&s.krivky().po) * 10. < chveni(&k.puvodni));
    let (_, jpg) = s.podklady(true, &[]).unwrap();
    assert_eq!(jpg.len(), 6);
    assert!(jpg.iter().all(|(_, b)| b.starts_with(&[255, 216])));
    p.export.rozliseni = Rozliseni::Puvodni;
    s.nastav(&p);
    let cil = c.join("výsledek.mp4");
    if apple::umi(Format::H264, 320, 180) {
        s.exportuj(cil.clone(), None);
        assert!(matches!(udalost(&s), Udalost::Exportovano(..)));
        let v = apple::info_videa(&cil).unwrap();
        assert_eq!((v.sirka, v.vyska, v.snimku), (320, 180, 32))
    } else {
        eprintln!("Přeskakuji zkoušku H.264.")
    }
    p.export.format = Format::Jpg;
    p.export.rozliseni = Rozliseni::Puvodni;
    s.nastav(&p);
    let cil = c.join("výstup");
    s.exportuj(cil.clone(), None);
    assert!(matches!(udalost(&s), Udalost::Exportovano(..)));
    let y: Vec<_> = najdi_fotky(&cil)
        .unwrap()
        .iter()
        .map(|f| deflicker::zmer(&apple::nacti(f, None, None).unwrap(), &[]).median as f32)
        .collect();
    assert_eq!(y.len(), 32);
    assert!(chveni(&y) * 10. < chveni(&k.puvodni));
    s.exportuj(cil, None);
    assert!(matches!(
        udalost(&s),
        Udalost::Chyba {
            uloha: Uloha::Export,
            ..
        }
    ))
}
#[test]
fn export_s_prolnutim_konce() {
    let c = slozka();
    let c = c.path();
    let Some(s) = stroj(c) else { return };
    // Šedé snímky s rostoucím jasem, ať je z výstupu poznat, z čeho vznikl.
    let fotky: Vec<_> = (0..12)
        .map(|i| {
            let cesta = c.join(format!("{i:02}.jpg"));
            apple::uloz_jpg(&cesta, 64, 48, &vec![[8000 + i * 4000; 4]; 64 * 48], 100).unwrap();
            Fotka {
                meta: apple::metadata(&cesta).unwrap(),
                cesta,
            }
        })
        .collect();
    let mut p = projekt(fotky);
    p.export.format = Format::Jpg;
    p.export.rozliseni = Rozliseni::Puvodni;
    p.export.kvalita = 100;
    p.export.fps = 4;
    let exportuj = |p: &Projekt, jmeno: &str| {
        s.nastav(p);
        let cil = c.join(jmeno);
        s.exportuj(cil.clone(), None);
        let u = udalost(&s);
        assert!(matches!(u, Udalost::Exportovano(..)), "{u:?}");
        najdi_fotky(&cil)
            .unwrap()
            .iter()
            .map(|f| apple::nacti(f, None, None).unwrap().rgb(32, 24)[0])
            .collect::<Vec<_>>()
    };
    let bez = exportuj(&p, "bez");
    assert_eq!(bez.len(), 12);
    p.export.prolnuti = 1;
    let s_prolnutim = exportuj(&p, "s prolnutím");
    assert_eq!(s_prolnutim.len(), 8);
    // Načtený obraz je v lineárním světle, šedou proto můžeme přímo míchat.
    for (j, a) in [(0, 0.), (3, 0.), (4, 0.104), (6, 0.648), (7, 0.896)] {
        let konec = bez[j + 4];
        let zacatek = bez[j.saturating_sub(4)];
        let cekane = konec * (1. - a) + zacatek * a;
        assert!(
            (s_prolnutim[j] - cekane).abs() < 0.006,
            "{j}: {} {cekane}",
            s_prolnutim[j]
        );
    }
    // Ukázka úseku se neprolíná.
    s.nastav(&p);
    let cil = c.join("úsek");
    s.exportuj(cil.clone(), Some(0..6));
    assert!(matches!(udalost(&s), Udalost::Exportovano(..)));
    assert_eq!(najdi_fotky(&cil).unwrap().len(), 6);
}
#[test]
fn preruseni_a_vymena() {
    let c = slozka();
    let c = c.path();
    let Some(s) = stroj(c) else { return };
    let f = fotky(c, 20);
    let mut p = projekt(f.clone());
    p.export.format = Format::Jpg;
    p.export.rozliseni = Rozliseni::Puvodni;
    s.nastav(&p);
    s.deflickeruj();
    for n in 1..=2 {
        s.nastav(&projekt(f[..n].to_vec()));
        assert_eq!(korekce(&s).len(), n)
    }
    fs::write(&f[9].cesta, b"").unwrap();
    s.nastav(&p);
    assert_eq!(korekce(&s).len(), 20);
    assert!(matches!(s.stav(9), StavSnimku::Vadny(_)));
    let cil = c.join("série");
    s.exportuj(cil.clone(), None);
    s.zrus(Uloha::Export);
    assert!(matches!(udalost(&s), Udalost::Zruseno(Uloha::Export)));
    assert!(!cil.exists());
    assert!(
        !fs::read_dir(c)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".timelapse"))
    );
    s.exportuj(cil.clone(), None);
    assert!(matches!(udalost(&s), Udalost::Exportovano(_, nahrady) if nahrady == [10]));
    assert_eq!(najdi_fotky(&cil).unwrap().len(), 20);
    s.zavri();
    assert!(s.prubeh().is_empty())
}
#[test]
fn import_bez_gpu() {
    let c = slozka();
    let f = fotky(c.path(), 12);
    fs::write(c.path().join("špatná.jpg"), [0]).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    let a = snimek::nacti_import(
        &pool,
        &snimek::Cloud,
        vec![c.path().into(), f[2].cesta.clone()],
        || Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(a.fotky, f);
    assert_eq!(a.vadne.len(), 1);
    assert!(!a.upozorneni.is_empty());
    let mut v = a.fotky;
    for x in &mut v {
        x.meta.cas = Some(2.)
    }
    v[10].meta.cas = Some(1.);
    snimek::serad(&mut v);
    assert_eq!(v[0].cesta, f[10].cesta);
    assert_eq!(v[1].cesta, f[0].cesta);
    v[2].meta.cas = None;
    snimek::serad(&mut v);
    assert_eq!(v[0].cesta, f[0].cesta);
}
#[test]
fn import_bez_citelne_fotky_hlasi_duvod() {
    let c = slozka();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let nacti = || {
        let slozky = vec![c.path().into()];
        snimek::nacti_import(&pool, &snimek::Cloud, slozky, || Ok(()), |_, _, _| {})
    };
    // Prázdná složka není chyba, rozhraní ji ohlásí samo.
    assert!(nacti().unwrap().vadne.is_empty());
    fs::write(c.path().join("prázdná.jpg"), []).unwrap();
    assert!(nacti().unwrap_err().to_string().contains("prázdná.jpg"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let prava = |m| fs::set_permissions(c.path(), fs::Permissions::from_mode(m)).unwrap();
        prava(0o000);
        let r = nacti();
        prava(0o700);
        assert!(r.unwrap_err().to_string().contains("Složku"));
    }
}
// Vybrané soubory jsou „v cloudu“, dokud o ně neuplyne daný počet dotazů.
struct Falesny {
    chybi: std::cell::RefCell<std::collections::HashMap<PathBuf, usize>>,
    zadano: std::cell::RefCell<Vec<PathBuf>>,
    volno: u64,
    limit: Duration,
}
impl Falesny {
    fn novy(chybi: impl IntoIterator<Item = (PathBuf, usize)>) -> Self {
        Self {
            chybi: std::cell::RefCell::new(chybi.into_iter().collect()),
            zadano: Default::default(),
            volno: u64::MAX,
            limit: Duration::from_millis(600),
        }
    }
}
impl snimek::Oblak for Falesny {
    fn chybi(&self, c: &std::path::Path) -> bool {
        let mut chybi = self.chybi.borrow_mut();
        let Some(n) = chybi.get_mut(c) else {
            return false;
        };
        let jeste = *n > 0;
        *n = n.saturating_sub(1);
        jeste
    }
    fn stahni(&self, c: &std::path::Path) -> bool {
        self.zadano.borrow_mut().push(c.into());
        true
    }
    fn volno(&self, _: &std::path::Path) -> Option<u64> {
        Some(self.volno)
    }
    fn limit(&self) -> Duration {
        self.limit
    }
}
fn jedno_vlakno() -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
}
fn importuj(pool: &rayon::ThreadPool, oblak: &Falesny, f: &[Fotka]) -> Vysledek<Import> {
    let cesty = f.iter().map(|f| f.cesta.clone()).collect();
    snimek::nacti_import(pool, oblak, cesty, || Ok(()), |_, _, _| {})
}
#[test]
fn import_z_cloudu_pocka_a_zachova_poradi() {
    let c = slozka();
    let f = fotky(c.path(), 6);
    let pool = jedno_vlakno();
    let oblak = Falesny::novy([(f[1].cesta.clone(), 3), (f[4].cesta.clone(), 2)]);
    let a = importuj(&pool, &oblak, &f).unwrap();
    assert_eq!(a.fotky, f);
    assert!(a.vadne.is_empty());
    assert_eq!(oblak.zadano.borrow().len(), 2);
}
#[test]
fn import_z_cloudu_skonci_i_bez_stazeni() {
    let c = slozka();
    let f = fotky(c.path(), 4);
    let pool = jedno_vlakno();
    let oblak = Falesny::novy([(f[2].cesta.clone(), usize::MAX)]);
    let a = importuj(&pool, &oblak, &f).unwrap();
    assert_eq!(a.fotky.len(), 3);
    assert_eq!(
        a.vadne,
        [(f[2].cesta.clone(), apple::nestazeno().to_string())]
    );
    // Bez jediné čitelné fotky se ohlásí důvod a bazén dál funguje.
    let e = importuj(&pool, &oblak, &f[2..3]).unwrap_err();
    assert_eq!(e.to_string(), apple::nestazeno());
    assert_eq!(importuj(&pool, &oblak, &f[..2]).unwrap().fotky, f[..2]);
}
#[test]
fn import_z_cloudu_lze_hned_zrusit() {
    let c = slozka();
    let f = fotky(c.path(), 2);
    let pool = jedno_vlakno();
    let mut oblak = Falesny::novy([(f[1].cesta.clone(), usize::MAX)]);
    oblak.limit = Duration::from_secs(60);
    let zacatek = Instant::now();
    let r = snimek::nacti_import(
        &pool,
        &oblak,
        f.iter().map(|f| f.cesta.clone()).collect(),
        || {
            if zacatek.elapsed() > Duration::from_millis(300) {
                Err(Chyba::Zruseno)
            } else {
                Ok(())
            }
        },
        |_, _, _| {},
    );
    assert!(matches!(r, Err(Chyba::Zruseno)));
    assert!(zacatek.elapsed() < Duration::from_secs(5));
}
#[test]
fn import_z_cloudu_bez_mista_nestahuje() {
    let c = slozka();
    let f = fotky(c.path(), 3);
    let pool = jedno_vlakno();
    let mut oblak = Falesny::novy([(f[0].cesta.clone(), usize::MAX)]);
    oblak.volno = 2_000_000_000;
    let a = importuj(&pool, &oblak, &f).unwrap();
    assert_eq!(a.fotky.len(), 2);
    assert_eq!(a.vadne.len(), 1);
    assert!(a.vadne[0].1.contains("místo") || a.vadne[0].1.contains("space"));
    assert!(oblak.zadano.borrow().is_empty());
}
#[test]
fn import_z_cloudu_zada_jen_o_nekolik_najednou() {
    let c = slozka();
    let f = fotky(c.path(), 12);
    let pool = jedno_vlakno();
    let oblak = Falesny::novy(f.iter().map(|f| (f.cesta.clone(), usize::MAX)));
    assert!(importuj(&pool, &oblak, &f).is_err());
    assert_eq!(oblak.zadano.borrow().len(), 8);
}
#[test]
fn mereni_ohlasi_poskozene_fotky() {
    let c = slozka();
    let cesty: Vec<PathBuf> = (0..16)
        .map(|i| {
            let cesta = c.path().join(format!("{i:02}.png"));
            image::RgbImage::from_fn(192, 144, |x, y| {
                // Snímek 9 je posunutý a s purpurovým nádechem.
                let x = if i == 9 { x + 37 } else { x };
                let v = (60 + ((x / 16 * 73) ^ (y / 12 * 131)) % 160) as u8;
                image::Rgb([v, if i == 9 { v / 4 } else { v }, v])
            })
            .save(&cesta)
            .unwrap();
            cesta
        })
        .collect();
    let s = Stroj::novy(
        obraz::Motor::samostatny().unwrap(),
        c.path().join("mezipamet"),
        Box::new(|| ()),
    );
    s.importuj(cesty);
    let Udalost::Importovano(import) = udalost(&s) else {
        panic!()
    };
    let mut p = import.projekt(1).0;
    s.nastav(&p);
    // Už příprava náhledů najde poškozenou.
    let zacatek = std::time::Instant::now();
    while s.prubeh().iter().any(|q| q.uloha == Uloha::Nahledy) {
        assert!(zacatek.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.vezmi_podezrele(Uloha::Nahledy), Some(vec![9]));
    s.zmer_pohyb();
    assert!(matches!(udalost(&s), Udalost::Stabilizace(_)));
    assert_eq!(s.vezmi_podezrele(Uloha::Stabilizace), Some(vec![9]));
    p.nastav_podezrele(&[9]);
    s.nastav(&p);
    s.deflickeruj();
    assert!(matches!(udalost(&s), Udalost::Deflicker { .. }));
    assert_eq!(s.vezmi_podezrele(Uloha::Deflicker), Some(vec![9]));
    assert_eq!(s.vezmi_podezrele(Uloha::Deflicker), None);
}
#[test]
fn soumrak() {
    let c = slozka();
    ukazka(c.path()).unwrap();
    let f = najdi_fotky(c.path()).unwrap();
    assert_eq!(f.len(), 90);
    for i in [0, 1, 89] {
        let m = apple::metadata(&f[i]).unwrap();
        assert_eq!((m.sirka, m.vyska), (1600, 900))
    }
    let jas =
        |i: usize| deflicker::zmer(&apple::nacti(&f[i], Some(240), None).unwrap(), &[]).median;
    assert!(jas(0) - jas(1) > 0.2);
}
#[test]
fn pruchody_bez_gpu() {
    let c = slozka();
    let mut p = projekt(fotky(c.path(), 32));
    let snimky: Vec<_> = (0..32)
        .map(|i| snimek::nacti(&p, i, None).unwrap())
        .collect();
    let mer = |i: usize, k: Korekce| {
        let o = &snimky[i];
        let zisk = k.ev().exp2();
        let o = Obraz::z_funkce(96, 54, |x, y| o.rgb(3 * x, 3 * y).map(|x| x * zisk));
        Ok(deflicker::zmer(&o, &[]))
    };
    let jas = |p: &Projekt| {
        (0..32)
            .map(|i| mer(i, p.korekce(i)).unwrap().median as f32)
            .collect::<Vec<_>>()
    };
    let pred = jas(&p);
    let vypocti =
        |p: &Projekt| match uloha_deflicker::vypocet(p, mer, || Ok(()), |_, _, _| {}).unwrap() {
            Udalost::Deflicker {
                korekce,
                rms,
                pruchody,
            } => {
                assert!(rms < 0.01);
                assert!(pruchody > 0);
                korekce
            }
            _ => panic!(),
        };
    p.korekce = vypocti(&p);
    assert_eq!(p.korekce, vypocti(&p));
    assert!(chveni(&jas(&p)) * 10. < chveni(&pred));
    assert!(matches!(
        uloha_deflicker::vypocet(&p, mer, || Err(Chyba::Zruseno), |_, _, _| {}),
        Err(Chyba::Zruseno)
    ))
}

#[test]
#[ignore = "Vyžaduje GPU a kodér ProRes s podporou 16K"]
fn export_16k_prores() {
    let c = slozka();
    let s = stroj(c.path()).expect("GPU pro export 16K");
    let mut p = projekt(fotky(c.path(), 2));
    p.export.rozliseni = Rozliseni::K16;
    p.export.format = Format::ProRes422Hq;
    p.export.rozmazani = 2;
    s.nastav(&p);
    let cil = c.path().join("16K.mov");
    s.exportuj(cil.clone(), None);
    let vysledek = udalost(&s);
    assert!(matches!(vysledek, Udalost::Exportovano(..)), "{vysledek:?}");
    let v = apple::info_videa(&cil).unwrap();
    assert_eq!((v.sirka, v.vyska, v.snimku), (15360, 8640, 2));
}

#[test]
fn dopocet_bez_gpu() {
    let c = slozka();
    let mut p = projekt(fotky(c.path(), 3));
    let disk = mezipamet::Disk::novy(c.path().into());
    let puvodni = disk.pracovni(&p, 1).unwrap();
    let vlevo = disk.pracovni(&p, 0).unwrap();
    assert_ne!(puvodni, vlevo);
    p.oznac_poskozeny(1, true);
    fs::write(&p.snimky[2].hlavni().cesta, []).unwrap();
    assert_eq!(disk.pracovni(&p, 1).unwrap(), vlevo);
    fs::remove_file(&p.snimky[1].hlavni().cesta).unwrap();
    assert!(p.chybejici().is_empty());
    assert_eq!(snimek::nacti(&p, 1, None).unwrap(), vlevo);
    fs::remove_file(&p.snimky[0].hlavni().cesta).unwrap();
    assert!(snimek::nacti(&p, 1, None).is_err());
    let stop = AtomicBool::new(false);
    assert!(matches!(
        snimek::dopocitej(&p, 1, &|| stop.load(Relaxed), |j| {
            assert_eq!(j, 0);
            stop.store(true, Relaxed);
            Err("chyba".into())
        }),
        Err(Chyba::Zruseno)
    ));
    assert!(matches!(
        snimek::dopocitej(&p, 1, &|| false, |_| Err(Chyba::Zruseno)),
        Err(Chyba::Zruseno)
    ));
    let d = snimek::dopocitej(&p, 1, &|| false, |j| {
        if j == 0 {
            Err("chyba".into())
        } else {
            Ok(Arc::new(puvodni.clone()))
        }
    })
    .unwrap();
    assert_eq!(d.obraz, puvodni);
    assert_eq!(d.metoda, Metoda::Nejblizsi);
}

#[test]
fn dopocet_nahled_a_ulozeni() {
    let c = slozka();
    let Some(s) = stroj(c.path()) else { return };
    let mut p = projekt(fotky(c.path(), 3));
    s.nastav(&p);
    cekej(|| s.maly(1));
    p.vloz_dopoctene(0, 1);
    p.oznac_poskozeny(2, true);
    fs::remove_file(&p.snimky[2].hlavni().cesta).unwrap();
    p.snimky[0].vynechan = true;
    s.nastav(&p);
    assert_eq!(cekej(|| s.metoda_dopoctu(1)).0, Metoda::Nejblizsi);
    assert_eq!(cekej(|| s.maly(2)).sirka, 240);
    let cil = c.path().join("vysledek.tiff");
    s.uloz_snimek(2, cil.clone());
    assert!(matches!(udalost(&s), Udalost::Exportovano(..)));
    assert_eq!(apple::metadata(&cil).unwrap().sirka, 320);
    s.ukonci(Duration::from_secs(2));
}
