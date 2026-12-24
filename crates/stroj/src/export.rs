use super::*;
use obraz::Vystup;
use rayon::prelude::*;
use std::fs;
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::{collections::VecDeque, ffi::CString, sync::mpsc::sync_channel};
fn video(f: Format) -> bool {
    !matches!(f, Format::Tiff16 | Format::Jpg)
}
fn velikost(p: &Projekt, i: usize, n: &NastaveniExportu) -> Option<(u32, u32)> {
    let m = &p.snimky.get(i)?.fotky.get(p.snimky[i].reference)?.meta;
    let (mut w, mut h) = (m.sirka as f32, m.vyska as f32);
    if p.geometrie.ctvrtky % 2 == 1 {
        std::mem::swap(&mut w, &mut h)
    }
    let [l, t, r, b] = p.geometrie.orez.map(|x| x.clamp(0., 1.));
    w *= r - l;
    h *= b - t;
    if w <= 0. || h <= 0. {
        return None;
    }
    let limit = match n.rozliseni {
        Rozliseni::FullHd => 1920.,
        Rozliseni::K4 => 3840.,
        Rozliseni::K8 => 7680.,
        Rozliseni::Puvodni => f32::INFINITY,
    };
    let k = (limit / w.max(h)).min(1.);
    let strana = |x: f32| {
        let a = (x * k).round().max(1.) as u32;
        if video(n.format) { a & !1 } else { a }
    };
    let (w, h) = (strana(w), strana(h));
    (w > 0 && h > 0).then_some((w, h))
}
pub(super) fn rozmery(p: &Projekt, n: &NastaveniExportu) -> Option<(u32, u32)> {
    velikost(p, p.snimky.iter().position(|s| !s.vynechan)?, n)
}
fn cesta(c: &Path) -> Vysledek<CString> {
    CString::new(c.as_os_str().as_encoded_bytes()).map_err(|_| "Neplatná cesta.".into())
}
fn vydat(od: &Path, kam: &Path) -> Vysledek<()> {
    let (a, b) = (cesta(od)?, cesta(kam)?);
    // Oba řetězce platí po dobu volání. Výhradní přejmenování chrání i souběžně vzniklý cíl.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) } != 0 {
        let e = std::io::Error::last_os_error();
        if matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
            return Ok(vydat_bez_priznaku(od, kam)?);
        }
        return Err(e.into());
    }
    Ok(())
}
// exFAT neumí RENAME_EXCL. Každé jméno obsadíme výhradně, včetně snímků
// v nové složce, do které už mezitím může zapisovat i někdo jiný.
fn vydat_bez_priznaku(od: &Path, kam: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(od)?.is_dir() {
        fs::create_dir(kam)?;
        let jmena = fs::read_dir(od)?
            .map(|e| e.map(|p| p.file_name()))
            .collect::<std::io::Result<Vec<_>>>()?;
        // Doplňky „._“ si macOS na exFAT vytváří a přesouvá sám spolu s hlavním souborem.
        for jmeno in jmena
            .into_iter()
            .filter(|j| !j.as_encoded_bytes().starts_with(b"._"))
        {
            vydat_bez_priznaku(&od.join(&jmeno), &kam.join(jmeno))?;
        }
        fs::remove_dir_all(od)
    } else {
        presun_soubor(od, kam)
    }
}
fn presun_soubor(od: &Path, kam: &Path) -> std::io::Result<()> {
    let _rezervace = fs::File::create_new(kam)?;
    if let Err(e) = fs::rename(od, kam) {
        let _ = fs::remove_file(kam);
        return Err(e);
    }
    Ok(())
}

fn dokonci_vydani(tmp: tempfile::TempDir, od: &Path, kam: &Path) -> Vysledek<()> {
    if let Err(e) = vydat(od, kam) {
        // Po částečném přesunu mohou být hotové snímky na obou místech.
        let _ = tmp.keep();
        return Err(format!(
            "Výsledky zůstaly v {}. Část už může být v {}. {e}",
            od.display(),
            kam.display()
        )
        .into());
    }
    Ok(())
}

#[test]
fn vydani_na_exfat() {
    let d = tempfile::tempdir().unwrap();
    let od = d.path().join("zdroj");
    let kam = d.path().join("cíl");
    assert!(presun_soubor(&od, &kam).is_err());
    assert!(!kam.exists());
    fs::create_dir(&od).unwrap();
    fs::write(od.join("1.jpg"), b"foto").unwrap();
    vydat_bez_priznaku(&od, &kam).unwrap();
    assert!(!od.exists());
    assert_eq!(fs::read(kam.join("1.jpg")).unwrap(), b"foto");
    let tmp = tempfile::tempdir_in(d.path()).unwrap();
    let zdroj = tmp.path().join("hotovo");
    fs::create_dir(&zdroj).unwrap();
    fs::write(zdroj.join("1.jpg"), b"nova").unwrap();
    assert!(vydat_bez_priznaku(&zdroj, &kam).is_err());
    assert!(vydat_bez_priznaku(&zdroj.join("1.jpg"), &kam.join("1.jpg")).is_err());
    let e = dokonci_vydani(tmp, &zdroj, &kam).unwrap_err();
    assert!(e.to_string().contains(&zdroj.display().to_string()));
    assert_eq!(fs::read(zdroj.join("1.jpg")).unwrap(), b"nova");
    assert_eq!(fs::read(kam.join("1.jpg")).unwrap(), b"foto");
}

fn misto(c: &Path, n: usize, w: u32, h: u32, f: Format) -> Vysledek<()> {
    let c = cesta(c)?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // Systém vyplní strukturu pouze při úspěchu.
    if unsafe { libc::statvfs(c.as_ptr(), stat.as_mut_ptr()) } == 0 {
        let a = unsafe { stat.assume_init() };
        let volno = a.f_bavail as f64 * a.f_frsize as f64;
        let odhad = n as f64
            * w as f64
            * h as f64
            * match f {
                Format::Tiff16 => 8.,
                Format::Jpg => 1.,
                Format::ProRes422Hq => 0.7,
                _ => 0.12,
            };
        if volno < odhad {
            return Err(
                format!("Na disku není dost místa. Odhad je {:.1} GB.", odhad / 1e9).into(),
            );
        }
    }
    Ok(())
}
pub(super) fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(x: f32) -> u16 {
    let y = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (y * 65535.).round() as u16
}
fn prumer(okno: &VecDeque<Arc<Vystup>>) -> Vec<[u16; 4]> {
    use std::sync::OnceLock;
    static TAB: OnceLock<Vec<f32>> = OnceLock::new();
    static KOD: OnceLock<Vec<u16>> = OnceLock::new();
    let tab = TAB.get_or_init(|| (0..65536).map(|i| linear(i as f32 / 65535.)).collect());
    // I v nejstrmější části sRGB je chyba kvantování pod polovinou úrovně.
    const N: usize = 1 << 20;
    let kod = KOD.get_or_init(|| (0..=N).map(|i| srgb(i as f32 / N as f32)).collect());
    let mut data = vec![[65535; 4]; okno[0].data.len()];
    let w = okno[0].sirka as usize;
    let meritko = N as f32 / okno.len() as f32;
    data.par_chunks_mut(w).enumerate().for_each(|(y, radek)| {
        let mut suma = vec![[0f32; 3]; w];
        for o in okno {
            for (s, p) in suma.iter_mut().zip(&o.data[y * w..][..w]) {
                for c in 0..3 {
                    s[c] += tab[p[c] as usize];
                }
            }
        }
        for (p, s) in radek.iter_mut().zip(suma) {
            for c in 0..3 {
                p[c] = kod[(s[c] * meritko + 0.5) as usize];
            }
        }
    });
    data
}
fn ramecek(o: Vystup, w: u32, h: u32) -> Vystup {
    if (o.sirka, o.vyska) == (w, h) {
        return o;
    }
    let mut data = vec![[0, 0, 0, 65535]; w as usize * h as usize];
    let x = o.sirka.min(w);
    let y = o.vyska.min(h);
    for j in 0..y {
        let a = (j * o.sirka) as usize;
        let b = (((h - y) / 2 + j) * w + (w - x) / 2) as usize;
        data[b..b + x as usize].copy_from_slice(&o.data[a..a + x as usize])
    }
    Vystup {
        sirka: w,
        vyska: h,
        data,
    }
}
fn uloz(c: &Path, f: Format, w: u32, h: u32, data: &[[u16; 4]], k: u8) -> Vysledek<()> {
    if f == Format::Jpg {
        apple::uloz_jpg(c, w, h, data, k)
    } else {
        apple::uloz_tiff(c, w, h, data)
    }
}
impl Prace {
    pub(super) fn export(&self, cil: PathBuf, jeden: Option<usize>) -> Vysledek<Udalost> {
        let v = self.projekt()?;
        let p = &v.p;
        let mut n = p.export.clone();
        if cil.try_exists()? {
            return Err("Cíl už existuje.".into());
        }
        let slozka = cil
            .parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let indexy: Vec<_> = if let Some(i) = jeden {
            n.format = match cil
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .as_str()
            {
                "jpg" | "jpeg" => Format::Jpg,
                "tif" | "tiff" => Format::Tiff16,
                _ => return Err("Zvolte příponu JPG nebo TIFF.".into()),
            };
            n.rozliseni = Rozliseni::Puvodni;
            n.rozmazani = 1;
            vec![i]
        } else {
            (0..p.snimky.len())
                .filter(|&i| !p.snimky[i].vynechan)
                .collect()
        };
        let pocet = indexy.len();
        let (w, h) = velikost(p, *indexy.first().ok_or("Žádné snímky k exportu.")?, &n)
            .ok_or("Neplatné rozměry.")?;
        misto(slozka, pocet, w, h, n.format)?;
        let tmp = tempfile::Builder::new()
            .prefix(".timelapse")
            .tempdir_in(slozka)?;
        let c = tmp.path().join(cil.file_name().ok_or("Chybí název cíle.")?);
        let film = if video(n.format) {
            Some(apple::Video::novy(&c, n.format, w, h, n.fps, n.kvalita)?)
        } else {
            if jeden.is_none() {
                std::fs::create_dir(&c)?
            }
            None
        };
        let plan: Vec<_> = indexy
            .iter()
            .map(|&i| {
                let s = &p.snimky[i];
                Davka::nova(i, s.zdroje().iter().map(|f| (f.meta.sirka, f.meta.vyska)))
            })
            .collect();
        let zapisovacu = if film.is_some() || jeden.is_some() {
            1
        } else {
            3
        };
        let film = Mutex::new(film);
        self.postup(0, pocet, "Export snímků");
        let zpravy = proud(
            &plan,
            n.rozmazani.clamp(1, 9) as usize,
            zapisovacu,
            || self.over(),
            |i, k| apple::nacti(&p.snimky[i].zdroje()[k].cesta, None, p.raw.as_ref()),
            |i, fotky| snimek::sluc(&p.snimky[i], fotky),
            |i, o| {
                let z = self.s.0.motor.nahraj(&o);
                drop(o);
                self.over()?;
                let mut q = v.param(&self.s, i, Rezim::Po, None);
                let mut plne = n.clone();
                plne.rozliseni = Rozliseni::Puvodni;
                plne.format = Format::Jpg;
                if let Some((a, b)) = velikost(p, i, &plne) {
                    let k = (w as f64 / a as f64).min(h as f64 / b as f64);
                    if k < 1. {
                        q.max_strana = Some((k * a.max(b) as f64).round().max(1.) as u32)
                    }
                }

                self.over()?;
                let o = self.s.0.motor.vykresli(&z, &q)?;
                drop(z);
                self.over()?;
                Ok(ramecek(o, w, h))
            },
            |j, data| {
                self.postup(j, pocet, "Export snímků");
                if video(n.format) {
                    return zam(&film).as_mut().unwrap().pridej(data);
                }
                let ext = if n.format == Format::Jpg {
                    "jpg"
                } else {
                    "tiff"
                };
                let soubor = if jeden.is_some() {
                    c.clone()
                } else {
                    c.join(format!("{:06}.{ext}", j + 1))
                };
                uloz(&soubor, n.format, w, h, data, n.kvalita)
            },
        )?;
        self.over()?;
        self.postup(pocet, pocet, "Dokončení exportu");
        if let Some(f) = film.into_inner().unwrap() {
            f.dokonci()?
        }
        self.over()?;
        dokonci_vydani(tmp, &c, &cil)?;
        if !zpravy.is_empty() {
            self.zmen(|s| s.udalosti.push(Udalost::Upozorneni(zpravy.join("\n"))))
        }
        Ok(Udalost::Exportovano(cil))
    }
}
#[test]
fn prolnuti_a_okraje() {
    let pixel = |x| Vystup {
        sirka: 1,
        vyska: 1,
        data: vec![[x, x, x, 65535]],
    };
    let a = prumer(&VecDeque::from([
        Arc::new(pixel(0)),
        Arc::new(pixel(65535)),
    ]));
    assert!(a[0][0].abs_diff(48192) < 2);
    let b = ramecek(pixel(444), 3, 3);
    assert_eq!(b.data[4][1], 444);
    assert_eq!(b.data[5], [0, 0, 0, 65535]);
    let c = tempfile::tempdir().unwrap();
    let od = c.path().join("nový");
    let do_cile = c.path().join("původní");
    std::fs::write(&od, [1]).unwrap();
    std::fs::write(&do_cile, [2]).unwrap();
    assert!(vydat(&od, &do_cile).is_err());
    assert_eq!(std::fs::read(do_cile).unwrap(), [2])
}

const DEKODERY: usize = 6;
/// Paměť pro zdrojové fotky v plném rozlišení. Víc než 2,5 GB už export nezrychlí.
fn rozpocet() -> u64 {
    static R: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        let mut ram = 0u64;
        let mut n = size_of::<u64>();
        // Jádro zapíše nejvýš `n` bajtů do platné proměnné.
        let r = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&raw mut ram).cast(),
                &mut n,
                std::ptr::null_mut(),
                0,
            )
        };
        if r == 0 {
            (ram / 8).min(2_500_000_000)
        } else {
            1_000_000_000
        }
    })
}
struct Davka {
    i: usize,
    pocet: usize,
    bajty: u64,
}
impl Davka {
    fn nova(i: usize, rozmery: impl Iterator<Item = (u32, u32)>) -> Self {
        let mut pocet = 0;
        let mut bajty = 0u64;
        let mut nejvetsi = 0;
        for (w, h) in rozmery {
            let b = (u64::from(w) * u64::from(h)).saturating_mul(8);
            nejvetsi = nejvetsi.max(b);
            bajty = bajty.saturating_add(b);
            pocet += 1;
        }
        // Při slučování ještě žijí všechny vstupy vedle nového výsledku.
        if pocet > 1 {
            bajty = bajty.saturating_add(nejvetsi);
        }
        Self { i, pocet, bajty }
    }
}
// Dvě vlny práce stačí pro překrytí dekódování a slučování. Počet
// omezujeme i u malých fotek a při chybějících rozměrech v metadatech.
fn vejde_se(aktivni: &[Davka], dalsi: &Davka, rozpocet: u64) -> bool {
    aktivni.is_empty()
        || (aktivni.iter().map(|d| d.pocet.max(1)).sum::<usize>() + dalsi.pocet.max(1)
            <= 2 * DEKODERY
            && aktivni
                .iter()
                .fold(dalsi.bajty, |b, d| b.saturating_add(d.bajty))
                <= rozpocet)
}

#[derive(Default)]
struct StavProudu {
    chyba: Mutex<Option<Chyba>>,
}
impl StavProudu {
    fn spust(&self, f: impl FnOnce() -> Vysledek<()>) {
        if let Err(e) = hlidej(f) {
            zam(&self.chyba).get_or_insert(e);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn proud(
    plan: &[Davka],
    delka: usize,
    zapisovacu: usize,
    over: impl Fn() -> Vysledek<()> + Sync,
    cti: impl Fn(usize, usize) -> Vysledek<Obraz> + Sync,
    sluc: impl Fn(usize, Vec<Obraz>) -> Vysledek<Obraz> + Sync,
    vykresli: impl Fn(usize, Obraz) -> Vysledek<Vystup> + Sync,
    zapis: impl Fn(usize, &[[u16; 4]]) -> Vysledek<()> + Sync,
) -> Vysledek<Vec<String>> {
    let stav = StavProudu::default();
    let kontrola = || {
        if zam(&stav.chyba).is_some() {
            return Err(Chyba::Zruseno);
        }
        over()
    };
    let mut zpravy = vec![];
    thread::scope(|s| {
        let stav = &stav;
        let kontrola = &kontrola;
        let (zdroj, zdroje) = sync_channel::<Vysledek<Obraz>>(0);
        let (uvolni, uvolneno) = std::sync::mpsc::channel();
        let (obraz, obrazy) = sync_channel::<Arc<Vystup>>(0);
        let (vystup, vystupy) = sync_channel::<(usize, Arc<Vystup>)>(2);
        // Každý konec kanálu vlastní jen jeho stupeň. Při chybě se sousedé
        // odblokují i při plné frontě. Potvrzení GPU nikdy neblokuje.
        let vystupy = Arc::new(Mutex::new(vystupy));
        for _ in 0..zapisovacu {
            let rx = vystupy.clone();
            let zapis = &zapis;
            s.spawn(move || {
                stav.spust(|| {
                    loop {
                        let dalsi = zam(&rx).recv();
                        let Ok((j, o)) = dalsi else { return Ok(()) };
                        kontrola()?;
                        zapis(j, &o.data)?;
                    }
                })
            });
        }
        drop(vystupy);
        s.spawn(move || stav.spust(|| rozmaz(plan.len(), delka, kontrola, obrazy, vystup)));
        let vykresli = &vykresli;
        let zpravy = &mut zpravy;
        s.spawn(move || {
            stav.spust(|| kresli(plan, kontrola, vykresli, zdroje, uvolni, obraz, zpravy))
        });
        stav.spust(|| dekoduj(plan, kontrola, &cti, &sluc, zdroj, uvolneno));
    });
    if let Some(e) = stav.chyba.into_inner().unwrap() {
        return Err(e);
    }
    Ok(zpravy)
}

fn dekoduj(
    plan: &[Davka],
    kontrola: &(impl Fn() -> Vysledek<()> + Sync),
    cti: &(impl Fn(usize, usize) -> Vysledek<Obraz> + Sync),
    sluc: &impl Fn(usize, Vec<Obraz>) -> Vysledek<Obraz>,
    zdroj: SyncSender<Vysledek<Obraz>>,
    uvolneno: Receiver<()>,
) -> Vysledek<()> {
    let bazen = rayon::ThreadPoolBuilder::new()
        .num_threads(DEKODERY)
        .build()
        .map_err(|e| e.to_string())?;
    bazen.in_place_scope_fifo(|pool| {
        let mut fronta = VecDeque::new();
        let mut prvni = 0;
        let mut dalsi = 0;
        for d in plan {
            kontrola()?;
            // Rozpočet držíme až do potvrzení od GPU, včetně výsledků
            // hotových mimo pořadí. Příliš velká skupina projde sama.
            while fronta.is_empty() && !vejde_se(&plan[prvni..dalsi], d, rozpocet()) {
                if uvolneno.recv().is_err() {
                    return Ok(());
                }
                prvni += 1;
            }
            while uvolneno.try_recv().is_ok() {
                prvni += 1;
            }
            while dalsi < plan.len() && vejde_se(&plan[prvni..dalsi], &plan[dalsi], rozpocet()) {
                let davka = &plan[dalsi];
                let mut skupina = Vec::new();
                for k in 0..davka.pocet {
                    let (tx, rx) = sync_channel(1);
                    pool.spawn_fifo(move |_| {
                        let _ = tx.send(hlidej(|| {
                            kontrola()?;
                            Ok(cti(davka.i, k))
                        }));
                    });
                    skupina.push(rx);
                }
                fronta.push_back(skupina);
                dalsi += 1;
            }
            let mut fotky = Vec::new();
            let mut chyba = None;
            for rx in fronta.pop_front().unwrap() {
                kontrola()?;
                match rx.recv().map_err(|_| "Dekodér skončil předčasně.")?? {
                    Ok(o) => fotky.push(o),
                    Err(e) => {
                        chyba.get_or_insert(e);
                    }
                }
            }
            kontrola()?;
            let r = match chyba {
                Some(e) => {
                    drop(fotky);
                    Err(e)
                }
                None => sluc(d.i, fotky),
            };
            if zdroj.send(r).is_err() {
                break;
            }
        }
        Ok(())
    })
}

fn kresli(
    plan: &[Davka],
    kontrola: &impl Fn() -> Vysledek<()>,
    vykresli: &impl Fn(usize, Obraz) -> Vysledek<Vystup>,
    zdroje: Receiver<Vysledek<Obraz>>,
    uvolni: Sender<()>,
    obraz: SyncSender<Arc<Vystup>>,
    zpravy: &mut Vec<String>,
) -> Vysledek<()> {
    // Mezeru vyřeší až nejbližší dobrý snímek zprava. Sdílíme hotové
    // pixely, takže ani dlouhá řada chyb nevyvolá další čtení RAW.
    let mut minuly: Option<(usize, Arc<Vystup>)> = None;
    let mut chyby = Vec::new();
    for (j, d) in plan.iter().enumerate() {
        let Ok(r) = zdroje.recv() else { return Ok(()) };
        kontrola()?;
        if chyby.is_empty() && r.is_ok() {
            minuly = None;
        }
        let novy = match r {
            Ok(o) => Some((j, Arc::new(vykresli(d.i, o)?))),
            Err(e) if plan.len() == 1 => return Err(e),
            Err(e) => {
                chyby.push((j, e));
                None
            }
        };
        let _ = uvolni.send(());
        if novy.is_none() && j + 1 < plan.len() {
            continue;
        }
        for (k, e) in chyby.drain(..) {
            kontrola()?;
            let (l, o) = minuly
                .iter()
                .chain(&novy)
                .min_by_key(|(l, _)| l.abs_diff(k))
                .ok_or("Žádný čitelný snímek.")?;
            zpravy.push(format!(
                "Snímek {} nahradil snímek {}. {e}",
                plan[*l].i + 1,
                plan[k].i + 1
            ));
            if obraz.send(o.clone()).is_err() {
                return Ok(());
            }
        }
        if let Some((_, o)) = &novy
            && obraz.send(o.clone()).is_err()
        {
            return Ok(());
        }
        minuly = novy;
    }
    Ok(())
}

fn rozmaz(
    pocet: usize,
    delka: usize,
    kontrola: &impl Fn() -> Vysledek<()>,
    obrazy: Receiver<Arc<Vystup>>,
    vystup: SyncSender<(usize, Arc<Vystup>)>,
) -> Vysledek<()> {
    let mut okno = VecDeque::new();
    let mut prvni = 0;
    let mut dalsi = 0;
    for j in 0..pocet {
        kontrola()?;
        while prvni < j.saturating_sub((delka - 1) / 2) {
            okno.pop_front();
            prvni += 1;
        }
        while dalsi < (j + 1 + delka / 2).min(pocet) {
            let Ok(o) = obrazy.recv() else { return Ok(()) };
            okno.push_back(o);
            dalsi += 1;
        }
        kontrola()?;
        let o = if delka == 1 {
            prvni += 1;
            okno.pop_front().unwrap()
        } else if okno.len() == 1 {
            okno[0].clone()
        } else {
            Arc::new(Vystup {
                sirka: okno[0].sirka,
                vyska: okno[0].vyska,
                data: prumer(&okno),
            })
        };
        if vystup.send((j, o)).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod testy_proudu {
    use super::*;
    fn davka(i: usize, w: u32) -> Davka {
        Davka::nova(i, [(w, 4000); 3].into_iter())
    }
    #[test]
    fn rozpocet() {
        let male = [davka(0, 6000), davka(1, 6000)];
        let velke = [davka(0, 15000), davka(1, 15000)];
        assert_eq!(male[0].bajty, 768_000_000);
        let (mac_24_gb, mac_8_gb) = (2_500_000_000, 1_073_741_824);
        assert!(vejde_se(&male, &male[0], mac_24_gb));
        assert!(!vejde_se(&velke, &velke[0], mac_24_gb));
        // Menší paměť drží méně fotek, jedna dávka ale projde vždy.
        assert!(!vejde_se(&male[..1], &male[1], mac_8_gb));
        assert!(vejde_se(&[], &davka(0, 50000), mac_8_gb));
    }

    fn simuluj(
        vady: &[usize],
        stop: &AtomicBool,
        zapis: impl Fn(usize, u16) -> Vysledek<()> + Sync,
    ) -> Vysledek<Vec<String>> {
        let plan: Vec<_> = (0..40)
            .map(|i| {
                if i % 7 == 6 {
                    davka(i, 50000)
                } else {
                    davka(i, 6000)
                }
            })
            .collect();
        proud(
            &plan,
            1,
            1,
            || {
                if stop.load(Relaxed) {
                    Err(Chyba::Zruseno)
                } else {
                    Ok(())
                }
            },
            |i, k| {
                if k == 0 {
                    thread::sleep(Duration::from_millis(1));
                }
                if k == 1 && vady.contains(&i) {
                    return Err("vada".into());
                }
                Ok(Obraz::z_funkce(1, 1, |_, _| [i as f32, k as f32, 0.]))
            },
            |i, mut fotky| {
                for (k, o) in fotky.iter().enumerate() {
                    assert_eq!(o.rgb(0, 0), [i as f32, k as f32, 0.]);
                }
                Ok(fotky.remove(0))
            },
            |_, o| {
                Ok(Vystup {
                    sirka: 1,
                    vyska: 1,
                    data: vec![[o.rgb(0, 0)[0] as u16; 4]],
                })
            },
            |i, data| zapis(i, data[0][0]),
        )
    }
    #[test]
    fn poradi_a_nahrady() {
        let vysledky = Mutex::new(vec![]);
        let zpravy = simuluj(&[0, 4, 7, 8, 39], &AtomicBool::new(false), |i, x| {
            let mut v = zam(&vysledky);
            assert_eq!(i, v.len());
            v.push(x);
            Ok(())
        })
        .unwrap();
        assert_eq!(zpravy.len(), 5);
        assert_eq!(zpravy[1], "Snímek 4 nahradil snímek 5. vada");
        let v = vysledky.into_inner().unwrap();
        assert_eq!(v.len(), 40);
        assert_eq!(&v[..10], &[1, 1, 2, 3, 3, 5, 6, 6, 9, 9]);
        assert_eq!(v[39], 38);
    }
    fn s_limitem(f: impl FnOnce() -> Vysledek<Vec<String>> + Send + 'static) -> Chyba {
        let (tx, rx) = sync_channel(1);
        thread::spawn(move || tx.send(f()).unwrap());
        rx.recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap_err()
    }
    #[test]
    fn zruseni_uprostred() {
        let e = s_limitem(|| {
            let stop = AtomicBool::new(false);
            simuluj(&[], &stop, |i, _| {
                if i == 8 {
                    stop.store(true, Relaxed)
                }
                Ok(())
            })
        });
        assert!(matches!(e, Chyba::Zruseno));
    }
    #[test]
    fn chyba_koderu() {
        let e = s_limitem(|| {
            simuluj(&[], &AtomicBool::new(false), |i, _| {
                if i == 4 {
                    thread::sleep(Duration::from_millis(20));
                    return Err("kodér".into());
                }
                Ok(())
            })
        });
        assert_eq!(e.to_string(), "kodér");
    }
    #[test]
    fn jednotlive_fotky_s_rozmazanim() {
        let plan: Vec<_> = (0..20)
            .map(|i| Davka::nova(i, [(6000, 4000)].into_iter()))
            .collect();
        let data = Mutex::new([None; 20]);
        proud(
            &plan,
            3,
            3,
            || Ok(()),
            |i, k| {
                assert_eq!(k, 0);
                Ok(Obraz::z_funkce(1, 1, |_, _| [i as f32; 3]))
            },
            |_, mut fotky| Ok(fotky.remove(0)),
            |i, _| {
                Ok(Vystup {
                    sirka: 1,
                    vyska: 1,
                    data: vec![[(i * 3000) as u16; 4]],
                })
            },
            |i, p| {
                assert!(zam(&data)[i].replace(p[0][0]).is_none());
                Ok(())
            },
        )
        .unwrap();
        for (i, p) in data.into_inner().unwrap().into_iter().enumerate() {
            let rozsah = i.saturating_sub(1)..(i + 2).min(plan.len());
            let n = rozsah.len();
            let x = rozsah
                .map(|k| linear((k * 3000) as f32 / 65535.))
                .sum::<f32>()
                / n as f32;
            assert!(p.unwrap().abs_diff(srgb(x)) <= 1);
        }
    }

    #[test]
    fn predcasny_konec_gpu() {
        let e = s_limitem(|| {
            let plan: Vec<_> = (0..8).map(|i| davka(i, 50000)).collect();
            proud(
                &plan,
                5,
                3,
                || Ok(()),
                |_, _| Ok(Obraz::z_funkce(1, 1, |_, _| [0.; 3])),
                |_, mut fotky| Ok(fotky.remove(0)),
                |_, _| Err("GPU".into()),
                |_, _| panic!("Neočekávaný zápis"),
            )
        });
        assert_eq!(e.to_string(), "GPU");
    }

    #[test]
    fn panika_koderu() {
        let e = s_limitem(|| {
            simuluj(&[], &AtomicBool::new(false), |i, _| {
                assert_ne!(i, 4);
                Ok(())
            })
        });
        assert!(e.to_string().contains("pracovního vlákna"));
    }
}
