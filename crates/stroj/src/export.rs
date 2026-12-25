use super::*;
pub(super) mod neutralni;
#[cfg(test)]
mod testy_krajni;
use crate::dokresleni::{chybi, pripravi_zdroj};
use obraz::Vystup;
use rayon::prelude::*;
use std::fs;
use std::ops::Range;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::{collections::VecDeque, sync::mpsc::sync_channel};

#[cfg(windows)]
use crate::windows::{identita, vydat};
#[cfg(unix)]
use std::ffi::CString;
#[cfg(unix)]
fn identita(p: &Path) -> std::io::Result<(u64, u64)> {
    let m = p.metadata()?;
    Ok((m.dev(), m.ino()))
}

const PREDPONA: &str = ".timelapse-";

fn zaznam(cache: &Path, tmp: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    use std::io::Write;
    fs::create_dir_all(cache)?;
    let mut f = tempfile::Builder::new()
        .prefix("export-")
        .rand_bytes(16)
        .tempfile_in(cache)?;
    f.as_file().try_lock()?;
    let cesta = tmp.canonicalize()?;
    let (disk, id) = identita(&cesta)?;
    serde_json::to_writer(&mut f, &(disk, id, cesta))?;
    f.flush()?;
    Ok(f)
}
/// Drží záznam o pracovní složce. Musí zaniknout až po ní.
struct Zaznam {
    soubor: Option<tempfile::NamedTempFile>,
    slozka: PathBuf,
}
impl Zaznam {
    fn novy(cache: &Path, tmp: &Path) -> std::io::Result<Self> {
        Ok(Self {
            soubor: Some(zaznam(cache, tmp)?),
            slozka: tmp.to_owned(),
        })
    }
}
impl Drop for Zaznam {
    fn drop(&mut self) {
        // Ovladač exFAT v macOS po zaplnění disku odmítá smazat prázdnou složku až do
        // nového připojení. Se záznamem ji uklidí příští spuštění.
        // Zachované výsledky obsahují soubory, ty se uklízet nesmí.
        if jen_slozky(&self.slozka)
            && let Some(f) = self.soubor.take()
        {
            let _ = f.keep();
        }
    }
}
/// Složka existuje a kromě podsložek má nejvýš průvodní soubory `._` systému macOS.
fn jen_slozky(c: &Path) -> bool {
    fs::read_dir(c).is_ok_and(|mut d| {
        d.all(|e| {
            e.is_ok_and(|e| {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    jen_slozky(&e.path())
                } else {
                    e.file_name().to_string_lossy().starts_with("._")
                }
            })
        })
    })
}
fn vlastni(jmeno: &str, zacatek: &str) -> bool {
    jmeno
        .strip_prefix(zacatek)
        .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}
pub(super) fn uklid(cache: &Path) {
    let Ok(soubory) = fs::read_dir(cache) else {
        return;
    };
    for e in soubory.flatten() {
        if !vlastni(&e.file_name().to_string_lossy(), "export-")
            || !e.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        let Ok(f) = fs::File::open(e.path()) else {
            continue;
        };
        if f.try_lock().is_err() {
            continue;
        }
        let Ok((disk, id, cesta)) = serde_json::from_reader::<_, (u64, u64, PathBuf)>(&f) else {
            continue;
        };
        if !cesta.is_absolute()
            || !cesta
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| vlastni(n, PREDPONA))
        {
            continue;
        }
        if let Ok(m) = fs::symlink_metadata(&cesta)
            && m.is_dir()
            // Znovu připojený disk může mít jinou identitu. Pak smažeme jen prázdnou složku.
            && (identita(&cesta).ok() == Some((disk, id)) || jen_slozky(&cesta))
            && fs::remove_dir_all(&cesta).is_ok()
        {
            let _ = fs::remove_file(e.path());
        }
    }
}
#[test]
fn uklid_po_padu() {
    let d = tempfile::tempdir().unwrap();
    let cache = d.path().join("cache");
    let nova = |jmeno: &str| {
        let c = d.path().join(jmeno);
        fs::create_dir(&c).unwrap();
        c
    };
    let c = tempfile::Builder::new()
        .prefix(PREDPONA)
        .rand_bytes(16)
        .tempdir_in(d.path())
        .unwrap()
        .keep();
    let jina = nova(".timelapse-1234567890abcdeg");
    let cizi = nova(".timelapse-fotky");
    let f = zaznam(&cache, &c).unwrap();
    uklid(&cache);
    assert!(c.exists());
    drop(f.keep().unwrap());
    drop(zaznam(&cache, &cizi).unwrap().keep().unwrap());
    uklid(&cache);
    assert!(!c.exists() && jina.exists() && cizi.exists());

    // Disk se po novém připojení hlásí jinak: prázdná složka zmizí, s obsahem zůstane.
    for (jmeno, soubor) in [
        (".timelapse-1234567890abcdef", None),
        (".timelapse-1234567890abcdeh", Some("video.mp4")),
    ] {
        let c = nova(jmeno);
        fs::create_dir(c.join("výstup")).unwrap();
        fs::write(c.join("._výstup"), "x").unwrap();
        if let Some(s) = soubor {
            fs::write(c.join("výstup").join(s), "x").unwrap();
        }
        let zapis = serde_json::to_vec(&(0_u64, 0_u64, c.canonicalize().unwrap())).unwrap();
        fs::write(cache.join("export-1234567890abcdef"), zapis).unwrap();
        uklid(&cache);
        assert_eq!(c.exists(), soubor.is_some());
    }
}

#[test]
fn zaznam_zustane_jen_u_nesmazane_prazdne_slozky() {
    let d = tempfile::tempdir().unwrap();
    let cache = d.path().join("cache");
    let zaznamu = || fs::read_dir(&cache).unwrap().count();
    let c = d.path().join(".timelapse-1234567890abcdef");
    fs::create_dir(&c).unwrap();
    // Zachované video se při příštím spuštění smazat nesmí.
    let z = Zaznam::novy(&cache, &c).unwrap();
    fs::write(c.join("video.mp4"), "x").unwrap();
    drop(z);
    assert_eq!(zaznamu(), 0);
    fs::remove_file(c.join("video.mp4")).unwrap();
    // Složka, kterou systém odmítl smazat.
    drop(Zaznam::novy(&cache, &c).unwrap());
    assert_eq!(zaznamu(), 1);
    uklid(&cache);
    assert!(!c.exists() && zaznamu() == 0);
    // Běžně smazaná složka.
    fs::create_dir(&c).unwrap();
    let z = Zaznam::novy(&cache, &c).unwrap();
    fs::remove_dir(&c).unwrap();
    drop(z);
    assert_eq!(zaznamu(), 0);
}

fn video(f: Format) -> bool {
    !matches!(f, Format::Tiff16 | Format::Jpg)
}
fn strany(g: &Geometrie, (mut w, mut h): (f32, f32)) -> (f32, f32) {
    if g.ctvrtky % 2 == 1 {
        std::mem::swap(&mut w, &mut h);
    }
    let [l, t, r, b] = g.orez.map(|x| x.clamp(0., 1.));
    (w * (r - l), h * (b - t))
}

fn geometrie(g: &Geometrie, zdroj: (f32, f32), n: &NastaveniExportu) -> Geometrie {
    let mut g = g.clone();
    let otoceni = n.otoceni % 4;
    if otoceni != 0 {
        let [l, t, r, b] = g.orez.map(|x| x.clamp(0., 1.));
        g.orez = match otoceni {
            1 => [1. - b, l, 1. - t, r],
            2 => [1. - r, 1. - b, 1. - l, 1. - t],
            _ => [t, 1. - r, b, 1. - l],
        };
        g.ctvrtky = (g.ctvrtky % 4 + otoceni) % 4;
    }
    if let Some((w, h)) = n.cil.pevne_rozmery() {
        let (a, b) = strany(&g, zdroj);
        if a > 0. && b > 0. {
            let pomer = w as f32 / h as f32;
            let (osa, podil) = if a > b * pomer {
                (0, b * pomer / a)
            } else {
                (1, a / (b * pomer))
            };
            let posun = if n.posun.is_finite() {
                n.posun.clamp(0., 1.)
            } else {
                0.5
            };
            g.orez = g.orez.map(|x| x.clamp(0., 1.));
            let delka = g.orez[osa + 2] - g.orez[osa];
            g.orez[osa] += delka * (1. - podil) * posun;
            g.orez[osa + 2] = g.orez[osa] + delka * podil;
        }
    }
    g
}

fn vyrez(p: &Projekt, i: usize, n: &NastaveniExportu) -> Option<(f32, f32)> {
    let i = p.predloha(i);
    let m = &p.snimky.get(i)?.fotky.get(p.snimky[i].reference)?.meta;
    let zdroj = (m.sirka as f32, m.vyska as f32);
    let (w, h) = strany(&geometrie(&p.geometrie, zdroj, n), zdroj);
    (w > 0. && h > 0.).then_some((w, h))
}
fn velikost(p: &Projekt, i: usize, n: &NastaveniExportu) -> Option<(u32, u32)> {
    let (w, h) = vyrez(p, i, n)?;
    if let Some((w, h)) = n.cil.pevne_rozmery() {
        let limit = match n.rozliseni {
            Rozliseni::Sd => 854,
            Rozliseni::Hd => 1280,
            _ => return Some((w, h)),
        };
        let delitel = match n.cil {
            CilExportu::Shorts | CilExportu::Reels => 32,
            CilExportu::Prispevek => 10,
            _ => 2,
        };
        let k = limit / delitel * delitel;
        return Some(((w * k / w.max(h)) & !1, (h * k / w.max(h)) & !1));
    }
    let limit = match n.rozliseni_cile() {
        Rozliseni::Sd => 854.,
        Rozliseni::Hd => 1280.,
        Rozliseni::Qhd => 2560.,
        Rozliseni::FullHd => 1920.,
        Rozliseni::K4 => 3840.,
        Rozliseni::K8 => 7680.,
        Rozliseni::K16 => 15360.,
        Rozliseni::Puvodni => w.max(h),
    };
    let k = limit / w.max(h);
    let k = match n.rozliseni_cile() {
        Rozliseni::Sd | Rozliseni::Hd | Rozliseni::FullHd | Rozliseni::Qhd | Rozliseni::K4 => {
            k.min(1.)
        }
        _ => k,
    };
    let strana = |x: f32| {
        let a = (x * k).round().max(1.) as u32;
        if video(n.format_cile()) { a & !1 } else { a }
    };
    let (w, h) = (strana(w), strana(h));
    (w > 0 && h > 0).then_some((w, h))
}
pub(super) fn rozmery(p: &Projekt, n: &NastaveniExportu) -> Option<(u32, u32)> {
    velikost(p, p.snimky.iter().position(|s| !s.vynechan)?, n)
}
#[cfg(unix)]
fn cesta(c: &Path) -> Vysledek<CString> {
    CString::new(c.as_os_str().as_encoded_bytes())
        .map_err(|_| jadro::t!("Neplatná cesta.", "Invalid path.").into())
}
#[cfg(unix)]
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
#[cfg(unix)]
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
#[cfg(unix)]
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
        return Err(jadro::tf!(
            "Výsledky zůstaly v {}. Část už může být v {}. {e}",
            "The results remain in {}. Some may already be in {}. {e}",
            od.display(),
            kam.display()
        )
        .into());
    }
    Ok(())
}

#[test]
#[cfg(unix)]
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

fn dokonci_video(
    tmp: tempfile::TempDir,
    dokonci: impl FnOnce(&mut bool) -> Vysledek<bool>,
) -> Vysledek<(tempfile::TempDir, bool)> {
    let mut zachovano = false;
    match dokonci(&mut zachovano) {
        Ok(bez_optimalizace) => Ok((tmp, bez_optimalizace)),
        Err(e) => {
            if zachovano {
                let _ = tmp.keep();
            }
            Err(e)
        }
    }
}

#[test]
fn video_po_chybe_presunu_zustane() {
    let slozka = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir_in(slozka.path()).unwrap();
    let cesta = tmp.path().join("hotove.mp4");
    fs::write(&cesta, b"hotovo").unwrap();
    let e = dokonci_video(tmp, |zachovano| {
        *zachovano = true;
        Err(cesta.display().to_string().into())
    })
    .unwrap_err();
    assert!(e.to_string().contains(&cesta.display().to_string()));
    assert_eq!(fs::read(cesta).unwrap(), b"hotovo");
}

fn misto(c: &Path, n: usize, w: u32, h: u32, nastaveni: &NastaveniExportu) -> Vysledek<()> {
    if let Some(volno) = crate::mezipamet::volne_misto(c) {
        let volno = volno as f64;
        let odhad = n as f64
            * w as f64
            * h as f64
            * match nastaveni.format {
                Format::Tiff16 => 8.,
                Format::Jpg => 1.,
                Format::ProRes422Hq => 0.45,
                _ => 0.12,
            };
        let odhad = if cfg!(windows) && nastaveni.datovy_tok(w, h) != 0 {
            2. * odhad
        } else {
            odhad
        };
        if volno < odhad {
            // Malý export by v gigabajtech vypadal jako „0.0 GB“.
            let (cislo, jednotka) = if odhad < 1e9 {
                ((odhad / 1e6).ceil(), "MB")
            } else {
                ((odhad / 1e8).ceil() / 10., "GB")
            };
            return Err(jadro::tf!(
                "Na disku není dost místa. Odhad je {cislo}\u{a0}{jednotka}.",
                "Not enough disk space. Estimated requirement: {cislo}\u{a0}{jednotka}."
            )
            .into());
        }
    }
    Ok(())
}
fn nedostupna(slozka: &Path) -> Chyba {
    jadro::tf!(
        "Cílová složka není dostupná: {}",
        "Destination folder unavailable: {}",
        slozka.display()
    )
    .into()
}

/// Kodér ani ImageIO neřeknou, proč zápis selhal. Časté příčiny poznáme na cíli,
/// dokud rozpracované soubory ještě existují.
fn chyba_zapisu(tmp: &Path, slozka: &Path, snimek: u64, e: Chyba) -> Chyba {
    if matches!(e, Chyba::Zruseno) {
        return e;
    }
    // Pracovní složka zmizí spolu s cílem, i když se cíl teprve maže.
    if !tmp.is_dir() {
        return nedostupna(slozka);
    }
    if fat32(slozka)
        && fs::read_dir(tmp).is_ok_and(|d| {
            d.flatten()
                .any(|f| f.metadata().is_ok_and(|m| m.len() > 4_000_000_000))
        })
    {
        return jadro::t!(
            "Disk ve formátu FAT32 neunese soubor nad 4 GB. Exportujte na jiný disk nebo zmenšete rozlišení.",
            "A FAT32 drive can’t hold a file over 4 GB. Export to another drive or lower the resolution."
        )
        .into();
    }
    // Zbývá-li méně než jeden nekomprimovaný snímek, došlo místo.
    if crate::mezipamet::volne_misto(slozka).is_some_and(|v| v < snimek + 4_000_000) {
        return jadro::t!(
            "Na cílovém disku došlo místo.",
            "The destination drive ran out of space."
        )
        .into();
    }
    e
}

#[cfg(target_os = "macos")]
fn fat32(c: &Path) -> bool {
    let Ok(c) = cesta(c) else { return false };
    let mut u = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // Cesta je ukončená nulou, strukturu čteme jen po úspěšném volání.
    unsafe {
        libc::statfs(c.as_ptr(), u.as_mut_ptr()) == 0
            && std::ffi::CStr::from_ptr(u.assume_init_ref().f_fstypename.as_ptr()) == c"msdos"
    }
}
#[cfg(not(target_os = "macos"))]
fn fat32(_: &Path) -> bool {
    false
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
/// Vážený průměr snímků v lineárním světle.
fn prumer(okno: &[(Arc<Vystup>, f32)]) -> Vec<[u16; 4]> {
    use std::sync::OnceLock;
    static TAB: OnceLock<Vec<f32>> = OnceLock::new();
    static KOD: OnceLock<Vec<u16>> = OnceLock::new();
    let tab = TAB.get_or_init(|| (0..65536).map(|i| linear(i as f32 / 65535.)).collect());
    // I v nejstrmější části sRGB je chyba kvantování pod polovinou úrovně.
    const N: usize = 1 << 20;
    let kod = KOD.get_or_init(|| (0..=N).map(|i| srgb(i as f32 / N as f32)).collect());
    let mut data = vec![[65535; 4]; okno[0].0.data.len()];
    let w = okno[0].0.sirka as usize;
    let meritko = N as f32 / okno.iter().map(|(_, v)| v).sum::<f32>();
    data.par_chunks_mut(w).enumerate().for_each(|(y, radek)| {
        let mut suma = vec![[0f32; 3]; w];
        for (o, vaha) in okno {
            for (s, p) in suma.iter_mut().zip(&o.data[y * w..][..w]) {
                for c in 0..3 {
                    s[c] += tab[p[c] as usize] * vaha;
                }
            }
        }
        for (p, s) in radek.iter_mut().zip(suma) {
            for c in 0..3 {
                p[c] = kod[((s[c] * meritko + 0.5) as usize).min(N)];
            }
        }
    });
    data
}
fn delsi_strana(a: f32, b: f32, w: u32, h: u32) -> u32 {
    let (a, b) = (a as f64, b as f64);
    let (x, y) = (w as f64 / a, h as f64 / b);
    let delsi = a.max(b);
    let vejde = x.min(y) * delsi;
    let pokryje = x.max(y) * delsi;
    // Zaokrouhlení rozměrů nedoplňujeme černým pruhem.
    if pokryje - vejde < 4. {
        pokryje.ceil() as u32
    } else {
        vejde.round().max(1.) as u32
    }
}
#[test]
fn pojmenovana_rozliseni() {
    let f = Fotka {
        cesta: "a.jpg".into(),
        meta: Metadata {
            sirka: 6016,
            vyska: 4000,
            ..Default::default()
        },
    };
    let mut p = Projekt::novy("test", seskup(vec![f], 1).0);
    for (r, w, h, po_orezu) in [
        (Rozliseni::FullHd, 1920, 1276, 638),
        (Rozliseni::K4, 3840, 2552, 1276),
        (Rozliseni::K8, 7680, 5106, 2552),
        (Rozliseni::K16, 15360, 10212, 5106),
        (Rozliseni::Puvodni, 6016, 4000, 2000),
    ] {
        p.export.rozliseni = r;
        p.export.format = Format::ProRes422Hq;
        p.geometrie.ctvrtky = 0;
        p.geometrie.orez = [0., 0., 1., 1.];
        assert_eq!(rozmery(&p, &p.export), Some((w, h)));
        p.geometrie.ctvrtky = 1;
        assert_eq!(rozmery(&p, &p.export), Some((h, w)));
        p.geometrie.orez = [0., 0., 0.5, 1.];
        assert_eq!(rozmery(&p, &p.export), Some((po_orezu, w)));
    }
}

#[test]
fn rozmery_cilu_a_posun() {
    for (sirka, vyska) in [(640, 480), (480, 640)] {
        let f = Fotka {
            cesta: "a.jpg".into(),
            meta: Metadata {
                sirka,
                vyska,
                ..Default::default()
            },
        };
        let mut p = Projekt::novy("test", seskup(vec![f], 1).0);
        for (ctvrtky, orez) in [(0, [0., 0., 1., 1.]), (1, [0.1, 0.2, 0.8, 0.9])] {
            p.geometrie = Geometrie {
                ctvrtky,
                orez,
                ..Default::default()
            };
            for otoceni in 0..4 {
                p.export.otoceni = otoceni;
                p.export.cil = CilExportu::Vlastni;
                let vlastni = rozmery(&p, &p.export);
                p.export.cil = CilExportu::YouTube;
                assert_eq!(rozmery(&p, &p.export), vlastni);
                for (cil, w, h) in [
                    (CilExportu::Shorts, 1080, 1920),
                    (CilExportu::Reels, 1080, 1920),
                    (CilExportu::Prispevek, 1080, 1350),
                    (CilExportu::Ctverec, 1080, 1080),
                ] {
                    p.export.cil = cil;
                    assert_eq!(rozmery(&p, &p.export), Some((w, h)));
                    let (a, b) = vyrez(&p, 0, &p.export).unwrap();
                    assert!((a / b - w as f32 / h as f32).abs() < 1e-5);
                }
            }
        }
    }

    let g = Geometrie::default();
    let mut n = NastaveniExportu {
        cil: CilExportu::Ctverec,
        posun: 0.,
        ..Default::default()
    };
    assert_eq!(geometrie(&g, (8., 4.), &n).orez, [0., 0., 0.5, 1.]);
    assert_eq!(geometrie(&g, (4., 8.), &n).orez, [0., 0., 1., 0.5]);
    n.posun = 1.;
    assert_eq!(geometrie(&g, (8., 4.), &n).orez, [0.5, 0., 1., 1.]);
    assert_eq!(geometrie(&g, (4., 8.), &n).orez, [0., 0.5, 1., 1.]);
}

#[test]
fn otoceni_s_narovnanim() {
    let g = Geometrie {
        ctvrtky: 1,
        orez: [0.125, 0.25, 0.75, 0.875],
        narovnani: 13.,
    };
    let n = NastaveniExportu {
        otoceni: 5,
        ..Default::default()
    };
    let zdroj = [640., 480.];
    let q = geometrie(&g, (zdroj[0], zdroj[1]), &n);
    for [x, y] in [[0., 0.], [1., 1.], [0.2, 0.7]] {
        let puvodni = na_zdroj(&g, zdroj, [y, 1. - x]);
        let otoceny = na_zdroj(&q, zdroj, [x, y]);
        assert!((puvodni[0] - otoceny[0]).abs() < 1e-6);
        assert!((puvodni[1] - otoceny[1]).abs() < 1e-6);
    }
    assert_eq!(geometrie(&g, (640., 480.), &NastaveniExportu::default()), g);
}

#[test]
fn souradnice_pixelu_po_otoceni() {
    let n = NastaveniExportu {
        otoceni: 1,
        ..Default::default()
    };
    let zdroj = [4., 2.];
    for (ctvrtky, w, h, x, y) in [(0, 2., 4., 1., 0.), (1, 4., 2., 3., 1.)] {
        let g = Geometrie {
            ctvrtky,
            ..Default::default()
        };
        let q = geometrie(&g, (zdroj[0], zdroj[1]), &n);
        let [a, b] = na_zdroj(&q, zdroj, [(x + 0.5) / w, (y + 0.5) / h]);
        assert_eq!([a * zdroj[0], b * zdroj[1]], [0.5, 0.5]);
    }
}

#[test]
fn sitove_video() {
    let n = NastaveniExportu {
        cil: CilExportu::Reels,
        fps: 30,
        ..Default::default()
    };
    let format = n.format_cile();
    let (w, h) = n.cil.pevne_rozmery().unwrap();
    if !apple::umi(format, w, h) {
        eprintln!("Přeskakuji zkoušku síťového videa. Kodér H.264 není dostupný.");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let c = dir.path().join("reels.mp4");
    let mut film = apple::Video::s_tokem(
        &c,
        format,
        (w, h),
        n.fps,
        n.kvalita,
        (n.datovy_tok(w, h), 25_000_000),
    )
    .unwrap();
    film.pridej(&vec![[32768; 4]; (w * h) as usize]).unwrap();
    assert!(
        !film
            .dokonci_se_stop(&std::sync::atomic::AtomicBool::new(false), &mut false)
            .unwrap()
    );
    let data = fs::read(c).unwrap();
    let mut zbytek = data.as_slice();
    while zbytek.len() >= 8 {
        match &zbytek[4..8] {
            b"moov" => return,
            b"mdat" => panic!("moov musí být před mdat"),
            _ => {}
        }
        let velikost = u32::from_be_bytes(zbytek[..4].try_into().unwrap()) as usize;
        assert!(velikost >= 8);
        zbytek = &zbytek[velikost..];
    }
    panic!("chybí moov");
}

#[test]
fn otoceni_pixelu() {
    let motor = match Motor::samostatny() {
        Ok(motor) => motor,
        Err(e) => {
            eprintln!("Přeskakuji zkoušku GPU. {e}");
            return;
        }
    };
    let zdroj = motor.nahraj(&Obraz::z_funkce(8, 4, |x, y| {
        [if x < 4 && y < 2 { 0.8 } else { 0.1 }; 3]
    }));
    let mut q = Parametry::default();
    let puvodni = motor.vykresli(&zdroj, &q).unwrap();
    q.geometrie = geometrie(&q.geometrie, (8., 4.), &NastaveniExportu::default());
    assert_eq!(motor.vykresli(&zdroj, &q).unwrap().data, puvodni.data);

    let n = NastaveniExportu {
        otoceni: 1,
        ..Default::default()
    };
    for (ctvrtky, w, h, x, y) in [(0, 4, 8, 3, 0), (1, 8, 4, 7, 3)] {
        q.geometrie = geometrie(
            &Geometrie {
                ctvrtky,
                ..Default::default()
            },
            (8., 4.),
            &n,
        );
        let o = motor.vykresli(&zdroj, &q).unwrap();
        assert_eq!((o.sirka, o.vyska), (w, h));
        assert_eq!(o.data[(y * w + x) as usize], puvodni.data[0]);
        assert!(o.data[0][0] < o.data[(y * w + x) as usize][0]);
    }
}

#[test]
fn zaokrouhleni_videa() {
    for (a, b) in [(6016, 4000), (7360, 4912)] {
        let f = Fotka {
            cesta: "a.jpg".into(),
            meta: Metadata {
                sirka: a,
                vyska: b,
                ..Default::default()
            },
        };
        let mut p = Projekt::novy("test", seskup(vec![f], 1).0);
        p.export.format = Format::H264;
        for r in [
            Rozliseni::K4,
            Rozliseni::FullHd,
            Rozliseni::K8,
            Rozliseni::K16,
            Rozliseni::Puvodni,
        ] {
            p.export.rozliseni = r;
            let (w, h) = rozmery(&p, &p.export).unwrap();
            let m = delsi_strana(a as f32, b as f32, w, h);
            assert!(m >= w && (b as f32 * (m as f32 / a as f32)).round() >= h as f32);
            assert_eq!(delsi_strana(b as f32, a as f32, w, h), h);
        }
    }
    let o = Vystup {
        sirka: 4,
        vyska: 1,
        data: (1..=4).map(|x| [x; 4]).collect(),
    };
    assert_eq!(ramecek(o, 2, 1).data, [[2; 4], [3; 4]]);
}
fn vahy(od: usize, do_: usize) -> Vec<([usize; 4], [f32; 4])> {
    (0..do_)
        .map(|i| {
            let x = (i as f64 + 0.5) * od as f64 / do_ as f64 - 0.5;
            let zaklad = x.floor();
            let t = (x - zaklad) as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            (
                [0, 1, 2, 3].map(|j| (zaklad as isize + j - 1).clamp(0, od as isize - 1) as usize),
                [
                    -0.5 * t + t2 - 0.5 * t3,
                    1. - 2.5 * t2 + 1.5 * t3,
                    0.5 * t + 2. * t2 - 1.5 * t3,
                    -0.5 * t2 + 0.5 * t3,
                ],
            )
        })
        .collect()
}

#[inline]
fn interpoluj(v: [[f32; 4]; 4], k: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|c| {
        let [a, b, d, e] = v.map(|p| p[c]);
        (a * k[0] + b * k[1] + d * k[2] + e * k[3]).clamp(b.min(d), b.max(d))
    })
}

fn zvetsi(data: &[[u16; 4]], sw: usize, sh: usize, w: usize, h: usize, ven: &mut Vec<[u16; 4]>) {
    let vodorovne = vahy(sw, w);
    let svisle = vahy(sh, h);
    ven.resize(w * h, [0; 4]);
    // Každé vlákno drží jediný mezilehlý řádek po svislém průchodu.
    ven.par_chunks_mut(w * 8).enumerate().for_each_init(
        || vec![[0.; 4]; sw],
        |mez, (pas, radky)| {
            for (j, radek) in radky.chunks_mut(w).enumerate() {
                let (ys, ky) = svisle[pas * 8 + j];
                for (x, bod) in mez.iter_mut().enumerate() {
                    *bod = interpoluj(ys.map(|y| data[y * sw + x].map(f32::from)), ky);
                }
                for (bod, &(xs, kx)) in radek.iter_mut().zip(&vodorovne) {
                    *bod = interpoluj(xs.map(|x| mez[x]), kx).map(|v| v.round() as u16);
                }
            }
        },
    );
}

#[test]
fn prevzorkovani() {
    let mut ven = Vec::new();
    zvetsi(&[[43210; 4]; 6], 3, 2, 19, 13, &mut ven);
    assert_eq!(ven, vec![[43210; 4]; 19 * 13]);
    let data = [[100; 4], [200; 4], [60000; 4], [60100; 4]];
    zvetsi(&data, 4, 1, 31, 7, &mut ven);
    assert_eq!(ven.len(), 31 * 7);
    for radek in ven.as_chunks::<31>().0 {
        assert_eq!(radek[0], data[0]);
        assert_eq!(radek[30], data[3]);
        assert!(radek.windows(2).all(|p| p[0][0] <= p[1][0]));
    }
}

fn ramecek(o: Vystup, w: u32, h: u32) -> Vystup {
    if (o.sirka, o.vyska) == (w, h) {
        return o;
    }
    let mut data = vec![[0, 0, 0, 65535]; w as usize * h as usize];
    let x = o.sirka.min(w);
    let y = o.vyska.min(h);
    for j in 0..y {
        let a = (((o.vyska - y) / 2 + j) * o.sirka + (o.sirka - x) / 2) as usize;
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
fn over_slozku(cesta: &Path) -> Vysledek<()> {
    if let Some(d) = cesta.parent()
        && !d.as_os_str().is_empty()
        && !d.is_dir()
    {
        return Err(jadro::tf!(
            "Zdrojová složka není dostupná: {}",
            "Source folder unavailable: {}",
            d.display()
        )
        .into());
    }
    Ok(())
}

fn vyber(indexy: &[usize], usek: Option<Range<usize>>, delka: usize) -> (&[usize], Range<usize>) {
    let Some(r) = usek else {
        return (indexy, 0..indexy.len());
    };
    let a = indexy.partition_point(|&i| i < r.start);
    let b = indexy.partition_point(|&i| i < r.end);
    if b <= a {
        return (&[], 0..0);
    }
    let od = a.saturating_sub((delka - 1) / 2);
    (
        &indexy[od..(b + delka / 2).min(indexy.len())],
        a - od..b - od,
    )
}
#[test]
fn sousede_useku() {
    let (plan, r) = vyber(&[0, 1, 2, 4, 5, 6, 7], Some(2..5), 4);
    assert_eq!(plan, [1, 2, 4, 5, 6]);
    assert_eq!(&plan[r], [2, 4]);
}

fn over_zdroje_po_exportu<'a>(
    nahrady: &[usize],
    cesty: impl Iterator<Item = &'a Path>,
) -> Vysledek<()> {
    if !nahrady.is_empty() {
        let mut slozky = std::collections::HashSet::new();
        for cesta in cesty {
            if slozky.insert(cesta.parent()) {
                over_slozku(cesta)?;
            }
        }
    }
    Ok(())
}

#[test]
fn odpojeny_zdroj_po_exportu() {
    let d = tempfile::tempdir().unwrap();
    let cesta = d.path().join("chybi/f.jpg");
    assert!(over_zdroje_po_exportu(&[], std::iter::once(cesta.as_path())).is_ok());
    assert!(over_zdroje_po_exportu(&[1], std::iter::once(cesta.as_path())).is_err());
}

fn omez_nahrady(nahrady: &mut Vec<usize>, indexy: &[usize], zapis: Range<usize>) {
    let indexy = &indexy[zapis];
    nahrady.retain(|&i| indexy.binary_search(&(i - 1)).is_ok());
}

#[test]
fn nahrady_jen_v_exportovanem_useku() {
    let (plan, zapis) = vyber(&[0, 1, 2, 4, 5, 6, 7], Some(2..5), 4);
    let mut nahrady = vec![2, 3, 5, 6, 7];
    omez_nahrady(&mut nahrady, plan, zapis);
    assert_eq!(nahrady, [3, 5]);
}

fn vydat_snimek(p: &Projekt, zbytek: &[PathBuf], od: &Path, cil: &Path) -> Vysledek<()> {
    let cil_meta = match identita(cil) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    for cesta in p
        .snimky
        .iter()
        .flat_map(|s| &s.fotky)
        .map(|f| &f.cesta)
        .chain(zbytek)
    {
        if cesta == cil
            || cil_meta
                .as_ref()
                .is_some_and(|m| identita(cesta).is_ok_and(|f| f == *m))
        {
            return Err(jadro::t!(
                "Zdrojovou fotku nelze přepsat. Zvolte jiný název.",
                "Can’t overwrite a source photo. Choose another name."
            )
            .into());
        }
    }
    if cil_meta.is_some() {
        fs::rename(od, cil)?;
        Ok(())
    } else {
        vydat(od, cil)
    }
}
#[test]
fn nahrada_snimku() {
    let d = tempfile::tempdir().unwrap();
    let zdroj = d.path().join("zdroj.jpg");
    let cil = d.path().join("cil.jpg");
    let tmp = d.path().join("tmp.jpg");
    fs::write(&zdroj, [1]).unwrap();
    fs::write(&tmp, [2]).unwrap();
    fs::hard_link(&zdroj, &cil).unwrap();
    let f = Fotka {
        cesta: zdroj.clone(),
        meta: Default::default(),
    };
    let p = Projekt::novy("test", seskup(vec![f], 1).0);
    assert!(vydat_snimek(&p, &[], &tmp, &zdroj).is_err());
    assert!(vydat_snimek(&p, &[], &tmp, &cil).is_err());
    fs::remove_file(&cil).unwrap();
    let zbytek = d.path().join("hdr.jpg");
    fs::write(&zbytek, [3]).unwrap();
    fs::hard_link(&zbytek, &cil).unwrap();
    assert!(vydat_snimek(&p, std::slice::from_ref(&zbytek), &tmp, &zbytek).is_err());
    assert!(vydat_snimek(&p, &[zbytek], &tmp, &cil).is_err());
    assert_eq!(fs::read(&cil).unwrap(), [3]);
    fs::remove_file(&cil).unwrap();
    fs::write(&cil, [3]).unwrap();
    vydat_snimek(&p, &[], &tmp, &cil).unwrap();
    assert_eq!(fs::read(cil).unwrap(), [2]);
    assert_eq!(fs::read(zdroj).unwrap(), [1]);
}

impl Prace {
    fn vykresli_export(&self, o: Obraz, q: &Parametry) -> Vysledek<Vystup> {
        let motor = &self.s.0.motor;
        #[cfg(windows)]
        if motor.softwarovy() && neutralni::lze(&o, q) {
            return Ok(neutralni::vykresli(&o));
        }
        let z = motor.nahraj(&o);
        drop(o);
        self.over()?;
        motor.vykresli(&z, q)
    }

    pub(super) fn export(
        &self,
        cil: PathBuf,
        jeden: Option<usize>,
        usek: Option<Range<usize>>,
        zbytek: &[PathBuf],
        nastaveni: Option<NastaveniExportu>,
    ) -> Vysledek<Udalost> {
        let v = self.projekt()?;
        let p = &v.p;
        if p.chybi_mereni_pohybu() {
            return Err(jadro::t!("Nejdřív změřte pohyb.", "Measure motion first.").into());
        }
        if p.stabilizace.as_ref().is_some_and(|s| s.zapnuto) && v.plan.is_none() {
            return Err(jadro::t!(
                "Vyrovnání se nepodařilo připravit.",
                "Couldn’t prepare stabilization."
            )
            .into());
        }
        let mut n = nastaveni.unwrap_or_else(|| p.export.clone());
        let slozka = cil
            .parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if !slozka.is_dir() {
            return Err(nedostupna(slozka));
        }
        if jeden.is_none() {
            // Obsazené jméno je i odkaz, který nikam nevede.
            match fs::symlink_metadata(&cil) {
                Ok(_) => {
                    return Err(
                        jadro::t!("Cíl už existuje.", "The destination already exists.").into(),
                    );
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                Err(_) => {}
            }
        } else if cil.is_dir() {
            return Err(jadro::t!(
                "Cíl je složka. Zvolte jiný název.",
                "The destination is a folder. Choose another name."
            )
            .into());
        }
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
                _ => {
                    return Err(jadro::t!(
                        "Zvolte příponu JPG nebo TIFF.",
                        "Choose a JPG or TIFF extension."
                    )
                    .into());
                }
            };
            n.cil = CilExportu::Vlastni;
            n.rozliseni = Rozliseni::Puvodni;
            n.rozmazani = 1;
            vec![i]
        } else {
            (0..p.snimky.len())
                .filter(|&i| !p.snimky[i].vynechan)
                .collect()
        };
        n.format = n.format_cile();
        let delka = n.rozmazani.clamp(1, 9) as usize;
        let prvni = indexy.first().copied();
        let cele = jeden.is_none() && usek.is_none();
        let (indexy, zapis) = vyber(&indexy, usek, delka);
        // Ukázka úseku ani jediný snímek se neprolínají.
        let prolnuti = if cele {
            n.prolnute_snimky(zapis.len())
        } else {
            0
        };
        let pocet = zapis.len() - prolnuti;
        let Some(prvni) = prvni.filter(|_| pocet > 0) else {
            return Err(jadro::t!("Žádné snímky k exportu.", "No frames to export.").into());
        };

        let (w, h) = velikost(p, prvni, &n).ok_or(jadro::t!(
            "Výřez je pro export příliš malý.",
            "The crop is too small to export."
        ))?;
        let (a, b) = vyrez(p, prvni, &n).unwrap();
        let pevne = n.cil.pevne_rozmery().is_some();
        let zvetseni = !pevne && w.max(h) as f32 > a.max(b).round();
        let (rw, rh) = if zvetseni {
            (a.round().max(1.) as u32, b.round().max(1.) as u32)
        } else {
            (w, h)
        };
        let zvetseny = Mutex::new(Vec::new());
        misto(slozka, pocet, w, h, &n)?;
        // Zaniká až po pracovní složce, proto stojí před ní.
        let _zaznam;
        let tmp = tempfile::Builder::new()
            .prefix(PREDPONA)
            .rand_bytes(16)
            .tempdir_in(slozka)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                    Chyba::from(jadro::tf!(
                        "Do cílové složky nelze zapisovat: {}",
                        "Can’t write to the destination folder: {}",
                        slozka.display()
                    ))
                }
                _ => e.into(),
            })?;
        _zaznam = Zaznam::novy(&self.s.0.exporty, tmp.path())?;
        let c = tmp.path().join(cil.file_name().ok_or(jadro::t!(
            "Chybí název cíle.",
            "The destination name is missing."
        ))?);
        let film = if video(n.format) {
            Some(apple::Video::s_tokem(
                &c,
                n.format,
                (w, h),
                n.fps,
                n.kvalita,
                (
                    n.datovy_tok(w, h),
                    if n.cil.instagram() { 25_000_000 } else { 0 },
                ),
            )?)
        } else {
            if jeden.is_none() {
                std::fs::create_dir(&c)?
            }
            None
        };
        let doplnit = indexy.iter().any(|&i| chybi(v.plan.as_deref(), i));
        if doplnit {
            self.zajisti_sit()?;
        }
        let dopocet = indexy.iter().any(|&i| p.snimky[i].dopocet.is_some());
        let skladba = Skladba::nova(indexy.len(), delka, zapis.clone(), prolnuti);
        let mut plan: Vec<_> = skladba
            .mista
            .iter()
            .map(|m| Davka::pro_snimek(p, indexy[m.zdroj]))
            .collect();
        let zapisovacu = if zvetseni || film.is_some() || jeden.is_some() {
            1
        } else {
            3
        };
        let film = Mutex::new(film);
        let bajtu_snimku = w as u64 * h as u64 * 8;
        let rezerva = pamet_zapisu(n.format, w as u64 * h as u64, zvetseni);
        // Při prolnutí drží okno konec i začátek a každý z nich svůj náhradní snímek.
        let okno = if prolnuti > 0 {
            skladba.okno() + 1
        } else {
            delka
        };
        let (mut fronty, volno) = fronty(rw as u64 * rh as u64 * 8, okno, zapisovacu, rezerva);
        let sousede = if doplnit || dopocet {
            // Jedna práce na celou HDR skupinu, i když ji vyžádá soused.
            for d in &mut plan {
                d.pocet = 1;
            }
            let nejvetsi = if doplnit {
                (0..p.snimky.len())
                    .map(|i| Davka::pro_snimek(p, i).bajty)
                    .max()
            } else {
                plan.iter().map(|d| d.bajty).max()
            }
            .unwrap_or(0);
            let foto = p
                .snimky
                .iter()
                .flat_map(|s| s.zdroje())
                .map(|f| (f.meta.sirka as u64 * f.meta.vyska as u64).saturating_mul(8))
                .max()
                .unwrap_or(0);
            // Tři sousedé, zvětšená fotografie s jistotou a slučování HDR.
            let zbyva = if doplnit {
                volno.saturating_sub(foto.saturating_mul(5).saturating_add(nejvetsi))
            } else {
                volno
            };
            // U dopočtu nesmí ani jediná dávka překročit zbytek po odečtení
            // výstupního okna a sousedů potřebných pro dokreslení okrajů.
            if (dopocet || (doplnit && p.ma_dopocet())) && nejvetsi > zbyva {
                return Err(jadro::t!(
                    "Na vytvoření snímku není dost paměti.",
                    "There isn't enough memory to create the frame."
                )
                .into());
            }
            let limit = (zbyva / 2)
                .min(zbyva.saturating_sub(nejvetsi))
                .min(foto.saturating_mul(17));
            fronty.zdroje = fronty
                .zdroje
                .min(zbyva - limit)
                .min(nejvetsi.saturating_mul(8));
            Some(Sousedni::nova(p.snimky.len(), limit))
        } else {
            None
        };
        self.postup(0, pocet, jadro::t!("Export snímků", "Exporting frames"));
        // Zrno patří až na prolnutý obraz, jinak by se průměrováním vytratilo.
        let po_slozeni = delka > 1 || prolnuti > 0;
        let zrno = po_slozeni && p.klice.values().any(|u| u.detail.zrno > 0.);
        let prodlouzene = Mutex::new(Vec::new());
        let mut nahrady = proud(
            &plan,
            &skladba,
            fronty,
            || self.over(),
            |i, k| {
                if let Some(cache) = &sousede {
                    let r = cache.nacti(&|| self.over(), p, i);
                    if r.is_err() {
                        self.over()?;
                        for f in p.snimky[i].zdroje() {
                            over_slozku(&f.cesta)?;
                        }
                    }
                    return Ok(r.map(Arc::unwrap_or_clone));
                }
                let cesta = &p.snimky[i].zdroje()[k].cesta;
                let fotka = apple::nacti(cesta, None, p.raw.as_ref());
                if fotka.is_err() {
                    over_slozku(cesta)?;
                }
                Ok(fotka)
            },
            |i, mut fotky| {
                if sousede.is_some() {
                    Ok(fotky.pop().unwrap())
                } else {
                    snimek::sluc(&p.snimky[i], fotky)
                }
            },
            |i, o| {
                let zdroj = (o.sirka as f32, o.vyska as f32);
                let (o, okraj, nouzove) = pripravi_zdroj(
                    o,
                    v.plan.as_deref().map(|plan| (plan, &p.geometrie)),
                    self.s.0.limity,
                    i,
                    |j| sousede.as_ref().unwrap().nacti(&|| self.over(), p, j),
                    v.sit.get(),
                    || self.over(),
                )?;
                if nouzove {
                    zam(&prodlouzene).push(i + 1);
                }

                self.over()?;
                let mut q = v.param(&self.s, i, Rezim::Po, None);
                v.nastav_okraj(&mut q, i, okraj);
                q.bez_zrna = po_slozeni;
                q.geometrie = geometrie(&q.geometrie, zdroj, &n);
                if pevne {
                    q.max_strana = Some(rw.max(rh));
                } else if let Some((a, b)) = vyrez(p, i, &n) {
                    q.max_strana = Some(delsi_strana(a, b, rw, rh));
                }
                self.over()?;
                let o = self.vykresli_export(o, &q)?;
                self.over()?;
                if pevne && (o.sirka, o.vyska) != (rw, rh) {
                    let mut data = Vec::new();
                    zvetsi(
                        &o.data,
                        o.sirka as usize,
                        o.vyska as usize,
                        rw as usize,
                        rh as usize,
                        &mut data,
                    );
                    return Ok(Vystup {
                        sirka: rw,
                        vyska: rh,
                        data,
                    });
                }
                Ok(ramecek(o, rw, rh))
            },
            |j, mut snimek| {
                if zrno {
                    let i = indexy[zapis.start + prolnuti + j];
                    let mut d = p.upravy(i).detail;
                    if let Some((zacatek, a)) = nabeh(indexy.len(), prolnuti, j) {
                        let z = p.upravy(indexy[zacatek]).detail;
                        d.zrno += (z.zrno - d.zrno) * a;
                        d.velikost_zrna += (z.velikost_zrna - d.velikost_zrna) * a;
                    }
                    if d.zrno > 0. {
                        Arc::make_mut(&mut snimek)
                            .data
                            .par_chunks_mut(rw as usize)
                            .enumerate()
                            .for_each(|(y, radek)| obraz::zrno_radku(radek, y, rh, &d, i as u32));
                    }
                }
                let data = snimek.data.as_slice();
                self.postup(j, pocet, jadro::t!("Export snímků", "Exporting frames"));
                let mut pamet;
                let data = if zvetseni {
                    pamet = zam(&zvetseny);
                    let chybi = (w as usize * h as usize).saturating_sub(pamet.len());
                    pamet.try_reserve_exact(chybi).map_err(|_| {
                        jadro::t!(
                            "Na zvětšený snímek není dost paměti.",
                            "There isn’t enough memory for the enlarged frame."
                        )
                    })?;
                    zvetsi(
                        data,
                        rw as usize,
                        rh as usize,
                        w as usize,
                        h as usize,
                        &mut pamet,
                    );
                    self.over()?;
                    pamet.as_slice()
                } else {
                    data
                };
                if video(n.format) {
                    return zam(&film)
                        .as_mut()
                        .unwrap()
                        .pridej_se_stop(data, &self.stop)
                        .map_err(|e| chyba_zapisu(tmp.path(), slozka, bajtu_snimku, e));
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
                    .map_err(|e| chyba_zapisu(tmp.path(), slozka, bajtu_snimku, e))
            },
        )?;
        drop(zvetseny);
        self.over()?;
        self.postup(
            pocet,
            pocet,
            jadro::t!("Dokončení exportu", "Finishing export"),
        );
        let (tmp, bez_optimalizace) = if let Some(f) = film.into_inner().unwrap() {
            let pracovni = tmp.path().to_owned();
            dokonci_video(tmp, |zachovano| {
                f.dokonci_se_stop(&self.stop, zachovano).map_err(|e| {
                    // Chyba u zachovaného videa říká, kde leží.
                    if *zachovano {
                        e
                    } else {
                        chyba_zapisu(&pracovni, slozka, bajtu_snimku, e)
                    }
                })
            })?
        } else {
            (tmp, false)
        };
        self.over()?;
        over_zdroje_po_exportu(
            &nahrady,
            indexy
                .iter()
                .flat_map(|&i| p.snimky[i].zdroje())
                .map(|f| f.cesta.as_path()),
        )?;
        nahrady.extend(prodlouzene.into_inner().unwrap());
        nahrady.sort_unstable();
        nahrady.dedup();
        omez_nahrady(&mut nahrady, indexy, zapis);
        self.over()?;
        // Složka mohla mezitím zmizet. Pak nemá smysl ukazovat na rozpracované soubory.
        if !c.exists() {
            return Err(nedostupna(slozka));
        }
        if jeden.is_some() {
            vydat_snimek(p, zbytek, &c, &cil)?;
        } else {
            dokonci_vydani(tmp, &c, &cil)?;
        }
        if bez_optimalizace {
            self.zmen(|s| {
                s.udalosti.push(Udalost::Upozorneni(
                    jadro::t!(
                        "Video se nepodařilo upravit pro rychlé spuštění na webu, jinak je v pořádku.",
                        "The video could not be optimized for quick web playback, but is otherwise fine."
                    )
                    .into(),
                ))
            });
        }
        Ok(Udalost::Exportovano(cil, nahrady))
    }
}
#[test]
fn prolnuti_a_okraje() {
    let pixel = |x| Vystup {
        sirka: 1,
        vyska: 1,
        data: vec![[x, x, x, 65535]],
    };
    let a = prumer(&[(Arc::new(pixel(0)), 1.), (Arc::new(pixel(65535)), 1.)]);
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
/// Paměť pro zdrojové i výsledné snímky. Víc než 2,5 GB už export nezrychlí.
#[cfg(unix)]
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
#[cfg(windows)]
fn rozpocet() -> u64 {
    (crate::ram() / 8).min(2_500_000_000)
}
struct Sousedni {
    limit: u64,
    zamky: Vec<Mutex<()>>,
    lru: Mutex<VecDeque<(usize, Arc<Obraz>)>>,
}
impl Sousedni {
    fn nova(n: usize, limit: u64) -> Self {
        Self {
            limit,
            zamky: (0..n).map(|_| Mutex::new(())).collect(),
            lru: Mutex::default(),
        }
    }
    fn nacti(
        &self,
        over: &dyn Fn() -> Vysledek<()>,
        p: &Projekt,
        i: usize,
    ) -> Vysledek<Arc<Obraz>> {
        // Výpočet nikdy nedrží zámek cíle ani dvou zdrojů současně.
        if p.snimky[i].dopocet.is_some() {
            return snimek::dopocitej(p, i, &|| over().is_err(), |j| self.nacti(over, p, j))
                .map(|d| Arc::new(d.obraz));
        }
        self.dej(i, over, || {
            let s = &p.snimky[i];
            let fotky = s
                .zdroje()
                .iter()
                .map(|f| {
                    over()?;
                    apple::nacti(&f.cesta, None, p.raw.as_ref())
                })
                .collect::<Vysledek<_>>()?;
            over()?;
            snimek::sluc(s, fotky)
        })
    }
    fn dej(
        &self,
        i: usize,
        over: impl Fn() -> Vysledek<()>,
        cti: impl FnOnce() -> Vysledek<Obraz>,
    ) -> Vysledek<Arc<Obraz>> {
        // Zámek patří jen samotnému čtení, nikdy přípravě dalších sousedů.
        // Dekodér může pod Rayonem převzít další práci se stejným zdrojem.
        // Při souběhu má každá dávka vlastní rezervu na přímé čtení.
        let _z = if rayon::current_thread_index().is_some() {
            let Ok(z) = self.zamky[i].try_lock() else {
                over()?;
                return cti().map(Arc::new);
            };
            z
        } else {
            zam(&self.zamky[i])
        };
        over()?;
        {
            let mut l = zam(&self.lru);
            if let Some(k) = l.iter().position(|(j, _)| *j == i) {
                let (_, o) = l.remove(k).unwrap();
                l.push_front((i, o.clone()));
                return Ok(o);
            }
        }
        let o = Arc::new(cti()?);

        let mut l = zam(&self.lru);
        l.push_front((i, o.clone()));
        l.truncate(17);
        let mut volno = self.limit;
        l.retain(|(_, o)| {
            let b = o.data.capacity() as u64 * 8;
            if b > volno {
                return false;
            }
            volno -= b;
            true
        });
        Ok(o)
    }
}
#[test]
fn sdileni_sousedu() {
    let cache = Sousedni::nova(3, 2 * 8 * 16 * 16);
    let pocet = AtomicU64::new(0);
    let cti = |i| {
        cache
            .dej(
                i,
                || Ok(()),
                || {
                    pocet.fetch_add(1, Relaxed);
                    thread::sleep(Duration::from_millis(3));
                    Ok(Obraz::z_funkce(16, 16, |_, _| [0.5; 3]))
                },
            )
            .unwrap()
    };
    thread::scope(|s| {
        let a = s.spawn(|| cti(0));
        let b = cti(0);
        assert!(Arc::ptr_eq(&a.join().unwrap(), &b));
    });
    cti(1);
    cti(0);
    cti(2);
    cti(0);
    assert_eq!(pocet.load(Relaxed), 3);
    cti(1);
    assert_eq!(pocet.load(Relaxed), 4);
    assert!(matches!(
        cache.dej(1, || Err(Chyba::Zruseno), || panic!()),
        Err(Chyba::Zruseno)
    ));
}
struct Fronty {
    zapisovacu: usize,
    kapacita: usize,
    zdroje: u64,
}
fn pamet_zapisu(format: Format, pixelu: u64, zvetseni: bool) -> u64 {
    // Tři snímky kodéru a případně zvětšený RGBA16.
    let dvojice = match format {
        Format::ProRes422Hq => 8,
        Format::Hevc10 => 6,
        Format::H264 => 3,
        _ => 0,
    };
    pixelu.saturating_mul(3 * dvojice + if zvetseni { 16 } else { 0 }) / 2
}

fn fronty(bajty: u64, delka: usize, pocet: usize, rezerva: u64) -> (Fronty, u64) {
    let velky = bajty > 100_000_000;
    let zapisovacu = if velky { 1 } else { pocet };
    let kapacita = if velky { 0 } else { 2 };
    // Okno, vykreslování, průměr, čekající a právě zapisované snímky.
    let vystupy = delka + 2 + kapacita + zapisovacu;
    let zbyva = rozpocet()
        .saturating_sub(rezerva)
        .saturating_sub(bajty.saturating_mul(vystupy as u64));
    (
        Fronty {
            zapisovacu,
            kapacita,
            zdroje: if velky {
                zbyva.min(bajty.saturating_mul(2))
            } else {
                zbyva
            },
        },
        zbyva,
    )
}
#[test]
fn pamet_vystupu() {
    let a = fronty(10_000_000, 1, 3, 0).0;
    let rezerva = pamet_zapisu(Format::ProRes422Hq, 10_000_000, true);
    assert_eq!(rezerva, 200_000_000);
    assert_eq!(
        a.zdroje - fronty(10_000_000, 1, 3, rezerva).0.zdroje,
        rezerva
    );
    assert_eq!(pamet_zapisu(Format::Tiff16, 10_000_000, false), 0);
    let b = fronty(10_000_000, 9, 3, 0).0;
    assert_eq!(a.zdroje - b.zdroje, 80_000_000);
    let c = fronty(100_000_001, 9, 3, 0).0;
    assert_eq!((c.zapisovacu, c.kapacita), (1, 0));
    assert!(c.zdroje <= 200_000_002);
}

struct Davka {
    i: usize,
    pocet: usize,
    bajty: u64,
}
impl Davka {
    fn pro_snimek(p: &Projekt, i: usize) -> Self {
        let rozmery = |j: usize| {
            p.snimky[j]
                .zdroje()
                .iter()
                .map(|f| (f.meta.sirka, f.meta.vyska))
        };
        if p.snimky[i].dopocet.is_none() {
            return Self::nova(i, rozmery(i));
        }
        let mut skupina = 0;
        let mut foto = 0;
        if let Some(s) = p.zdroje_dopoctu(i) {
            for j in [s.vlevo, s.vpravo].into_iter().flatten() {
                // Při chybějících rozměrech rezervujeme celých 60 Mpx.
                let velikosti = rozmery(j).map(|(w, h)| {
                    if w == 0 || h == 0 {
                        (10_000, 6_000)
                    } else {
                        (w, h)
                    }
                });
                skupina = skupina.max(Self::nova(j, velikosti.clone()).bajty);
                for (w, h) in velikosti {
                    foto = foto.max((u64::from(w) * u64::from(h)).saturating_mul(8));
                }
            }
        }
        // Dekódujeme postupně. Vedle větší HDR skupiny rezervujeme druhý zdroj a výstup.
        Self {
            i,
            pocet: 1,
            bajty: skupina.saturating_add(foto.saturating_mul(2)),
        }
    }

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

/// Jedno vykreslení v plánu.
struct Misto {
    /// Pořadí mezi exportovanými snímky.
    zdroj: usize,
    /// 0 běží do konce videa, 1 je začátek přidaný k prolnutí. V obou proudech
    /// snímky následují po sobě, náhradu za vadný proto hledáme uvnitř proudu.
    proud: usize,
}
/// Co se vykreslí a z čeho vznikne každý výstupní snímek. Snímky začátku se
/// vykreslují vedle konce, se kterým se prolínají, takže v paměti nečekají.
struct Skladba {
    mista: Vec<Misto>,
    /// Pro každý výstup místa v plánu a jejich váhy.
    vystupy: Vec<Vec<(usize, f32)>>,
}
/// Kterým snímkem začátku a jakou vahou se prolne výstup `j`. `n` je počet
/// snímků a `k` z nich se přesouvá ze začátku na konec.
fn nabeh(n: usize, k: usize, j: usize) -> Option<(usize, f32)> {
    let m = j.checked_sub(n - 2 * k).filter(|&m| m < k)?;
    let t = (m + 1) as f32 / (k + 1) as f32;
    Some((m, t * t * (3. - 2. * t)))
}
impl Skladba {
    /// `delka` je okno rozmazání. Bez prolnutí vzniknou výstupy z `zapis`,
    /// s prolnutím `k` snímků z celé řady `n` snímků a `zapis` ji musí pokrýt.
    fn nova(n: usize, delka: usize, zapis: Range<usize>, k: usize) -> Self {
        let pocet = if k > 0 { n - k } else { zapis.len() };
        let mut mista = Vec::new();
        let mut vystupy = Vec::with_capacity(pocet);
        // Dvojice (snímek, místo v plánu) z předchozího výstupu. Co dál nenavazuje,
        // uvolníme a při další potřebě vykreslíme znovu.
        let mut drzene: Vec<(usize, usize)> = Vec::new();
        for j in 0..pocet {
            let casti = match nabeh(n, k, j) {
                Some((m, a)) => vec![(zapis.start + k + j, 1. - a, 0), (m, a, 1)],
                None => vec![(zapis.start + k + j, 1., 0)],
            };
            let mut nove = Vec::new();
            let mut smes: Vec<(usize, f32)> = Vec::new();
            for &(stred, vaha, proud) in &casti {
                let okno = stred.saturating_sub((delka - 1) / 2)..(stred + 1 + delka / 2).min(n);
                // Samotné okno má celé váhy, průměr tak vyjde přesně.
                let vaha = if casti.len() == 1 {
                    1.
                } else {
                    vaha / okno.len() as f32
                };
                for zdroj in okno {
                    let misto = drzene
                        .iter()
                        .chain(&nove)
                        .find(|x| x.0 == zdroj)
                        .map_or_else(
                            || {
                                mista.push(Misto { zdroj, proud });
                                mista.len() - 1
                            },
                            |x| x.1,
                        );
                    if let Some(x) = smes.iter_mut().find(|x| x.0 == misto) {
                        x.1 += vaha;
                    } else {
                        nove.push((zdroj, misto));
                        smes.push((misto, vaha));
                    }
                }
            }
            drzene = nove;
            vystupy.push(smes);
        }
        Self { mista, vystupy }
    }
    /// Nejvíc snímků, které skládání potřebuje zároveň.
    fn okno(&self) -> usize {
        self.vystupy.iter().map(Vec::len).max().unwrap_or(0)
    }
}

#[allow(clippy::too_many_arguments)]
fn proud(
    plan: &[Davka],
    skladba: &Skladba,
    fronty: Fronty,
    over: impl Fn() -> Vysledek<()> + Sync,
    cti: impl Fn(usize, usize) -> Vysledek<Vysledek<Obraz>> + Sync,
    sluc: impl Fn(usize, Vec<Obraz>) -> Vysledek<Obraz> + Sync,
    vykresli: impl Fn(usize, Obraz) -> Vysledek<Vystup> + Sync,
    zapis: impl Fn(usize, Arc<Vystup>) -> Vysledek<()> + Sync,
) -> Vysledek<Vec<usize>> {
    let stav = StavProudu::default();
    let kontrola = || {
        if zam(&stav.chyba).is_some() {
            return Err(Chyba::Zruseno);
        }
        over()
    };
    let mut nahrady = vec![];
    thread::scope(|s| {
        let stav = &stav;
        let kontrola = &kontrola;
        let (zdroj, zdroje) = sync_channel::<Vysledek<Obraz>>(0);
        let (uvolni, uvolneno) = std::sync::mpsc::channel();
        let (obraz, obrazy) = sync_channel::<(usize, Arc<Vystup>)>(0);
        let (vystup, vystupy) = sync_channel::<(usize, Arc<Vystup>)>(fronty.kapacita);
        // Každý konec kanálu vlastní jen jeho stupeň. Při chybě se sousedé
        // odblokují i při plné frontě. Potvrzení GPU nikdy neblokuje.
        let vystupy = Arc::new(Mutex::new(vystupy));
        for _ in 0..fronty.zapisovacu {
            let rx = vystupy.clone();
            let zapis = &zapis;
            s.spawn(move || {
                stav.spust(|| {
                    loop {
                        let dalsi = zam(&rx).recv();
                        let Ok((j, o)) = dalsi else { return Ok(()) };
                        kontrola()?;
                        zapis(j, o)?;
                    }
                })
            });
        }
        drop(vystupy);
        s.spawn(move || stav.spust(|| rozmaz(&skladba.vystupy, kontrola, obrazy, vystup)));
        let vykresli = &vykresli;
        let nahrady = &mut nahrady;
        s.spawn(move || {
            stav.spust(|| {
                kresli(
                    plan,
                    &skladba.mista,
                    kontrola,
                    vykresli,
                    zdroje,
                    uvolni,
                    obraz,
                    nahrady,
                )
            })
        });
        stav.spust(|| dekoduj(plan, fronty.zdroje, kontrola, &cti, &sluc, zdroj, uvolneno));
    });
    if let Some(e) = stav.chyba.into_inner().unwrap() {
        return Err(e);
    }
    Ok(nahrady)
}

fn dekoduj(
    plan: &[Davka],
    limit: u64,
    kontrola: &(impl Fn() -> Vysledek<()> + Sync),
    cti: &(impl Fn(usize, usize) -> Vysledek<Vysledek<Obraz>> + Sync),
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
            while fronta.is_empty() && !vejde_se(&plan[prvni..dalsi], d, limit) {
                if uvolneno.recv().is_err() {
                    return Ok(());
                }
                prvni += 1;
            }
            while uvolneno.try_recv().is_ok() {
                prvni += 1;
            }
            while dalsi < plan.len() && vejde_se(&plan[prvni..dalsi], &plan[dalsi], limit) {
                let davka = &plan[dalsi];
                let mut skupina = Vec::new();
                for k in 0..davka.pocet {
                    let (tx, rx) = sync_channel(1);
                    pool.spawn_fifo(move |_| {
                        let _ = tx.send(hlidej(|| {
                            kontrola()?;
                            cti(davka.i, k)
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
                match rx.recv().map_err(|_| {
                    jadro::t!("Dekodér skončil předčasně.", "The decoder stopped early.")
                })?? {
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

#[allow(clippy::too_many_arguments)]
fn kresli(
    plan: &[Davka],
    mista: &[Misto],
    kontrola: &impl Fn() -> Vysledek<()>,
    vykresli: &impl Fn(usize, Obraz) -> Vysledek<Vystup>,
    zdroje: Receiver<Vysledek<Obraz>>,
    uvolni: Sender<()>,
    obraz: SyncSender<(usize, Arc<Vystup>)>,
    nahrady: &mut Vec<usize>,
) -> Vysledek<()> {
    // Mezeru vyřeší až nejbližší dobrý snímek zprava. Sdílíme hotové
    // pixely, takže ani dlouhá řada chyb nevyvolá další čtení RAW.
    let mut minuly: [Option<(usize, Arc<Vystup>)>; 2] = [None, None];
    let mut chyby: [Vec<usize>; 2] = Default::default();
    let konec = [0, 1].map(|p| mista.iter().rposition(|m| m.proud == p));
    for (j, d) in plan.iter().enumerate() {
        let Ok(r) = zdroje.recv() else { return Ok(()) };
        kontrola()?;
        let Misto { zdroj, proud } = mista[j];
        if chyby[proud].is_empty() && r.is_ok() {
            minuly[proud] = None;
        }
        let novy = match r {
            Ok(o) => Some((zdroj, Arc::new(vykresli(d.i, o)?))),
            Err(e) if plan.len() == 1 => return Err(e),
            Err(e) => {
                if chyby[proud].len() == 9 {
                    return Err(jadro::tf!(
                        "Nelze přečíst 10 snímků za sebou. Zkontrolujte zdrojový disk. {e}",
                        "Couldn’t read 10 consecutive frames. Check the source drive. {e}"
                    )
                    .into());
                }
                chyby[proud].push(j);
                None
            }
        };
        let _ = uvolni.send(());
        if novy.is_none() && konec[proud] != Some(j) {
            continue;
        }
        for k in chyby[proud].drain(..) {
            kontrola()?;
            let (_, o) = minuly[proud]
                .iter()
                .chain(&novy)
                .min_by_key(|(z, _)| z.abs_diff(mista[k].zdroj))
                // Celý krátký začátek může být vadný, pak poslouží druhý proud.
                .or(minuly[1 - proud].as_ref())
                .ok_or(jadro::t!("Žádný čitelný snímek.", "No readable frames."))?;
            nahrady.push(plan[k].i + 1);
            if obraz.send((k, o.clone())).is_err() {
                return Ok(());
            }
        }
        if let Some((_, o)) = &novy {
            if obraz.send((j, o.clone())).is_err() {
                return Ok(());
            }
            minuly[proud] = novy;
        }
    }
    Ok(())
}

fn rozmaz(
    vystupy: &[Vec<(usize, f32)>],
    kontrola: &impl Fn() -> Vysledek<()>,
    obrazy: Receiver<(usize, Arc<Vystup>)>,
    vystup: SyncSender<(usize, Arc<Vystup>)>,
) -> Vysledek<()> {
    let mut posledni = std::collections::HashMap::new();
    for (j, smes) in vystupy.iter().enumerate() {
        for &(misto, _) in smes {
            posledni.insert(misto, j);
        }
    }
    let mut drzene = std::collections::HashMap::new();
    for (j, smes) in vystupy.iter().enumerate() {
        kontrola()?;
        while smes.iter().any(|(m, _)| !drzene.contains_key(m)) {
            let Ok((m, o)) = obrazy.recv() else {
                return Ok(());
            };
            drzene.insert(m, o);
        }
        kontrola()?;
        let mut vstupy: Vec<(Arc<Vystup>, f32)> = smes
            .iter()
            .map(|&(m, vaha)| {
                let o = if posledni[&m] == j {
                    drzene.remove(&m).unwrap()
                } else {
                    drzene[&m].clone()
                };
                (o, vaha)
            })
            .collect();
        let o = if vstupy.len() == 1 {
            vstupy.pop().unwrap().0
        } else {
            Arc::new(Vystup {
                sirka: vstupy[0].0.sirka,
                vyska: vstupy[0].0.vyska,
                data: prumer(&vstupy),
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
    #[cfg(unix)]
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
    ) -> Vysledek<Vec<usize>> {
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
            &Skladba::nova(plan.len(), 1, 0..plan.len(), 0),
            fronty(8, 1, 1, 0).0,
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
                    return Ok(Err("vada".into()));
                }
                Ok(Ok(Obraz::z_funkce(1, 1, |_, _| [i as f32, k as f32, 0.])))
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
            |i, data| zapis(i, data.data[0][0]),
        )
    }
    #[test]
    fn poradi_a_nahrady() {
        let vysledky = Mutex::new(vec![]);
        let nahrady = simuluj(&[0, 4, 7, 8, 39], &AtomicBool::new(false), |i, x| {
            let mut v = zam(&vysledky);
            assert_eq!(i, v.len());
            v.push(x);
            Ok(())
        })
        .unwrap();
        assert_eq!(nahrady.len(), 5);
        assert_eq!(nahrady, [1, 5, 8, 9, 40]);
        let v = vysledky.into_inner().unwrap();
        assert_eq!(v.len(), 40);
        assert_eq!(&v[..10], &[1, 1, 2, 3, 3, 5, 6, 6, 9, 9]);
        assert_eq!(v[39], 38);
    }
    fn s_limitem(f: impl FnOnce() -> Vysledek<Vec<usize>> + Send + 'static) -> Chyba {
        let (tx, rx) = sync_channel(1);
        thread::spawn(move || tx.send(f()).unwrap());
        rx.recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap_err()
    }
    #[test]
    fn vypadek_zdroje() {
        let d = tempfile::tempdir().unwrap();
        assert!(over_slozku(&d.path().join("chybi/f.jpg")).is_err());
        let e = s_limitem(|| {
            simuluj(
                &(30..40).collect::<Vec<_>>(),
                &AtomicBool::new(false),
                |_, _| Ok(()),
            )
        });
        assert!(e.to_string().contains("10"));
        assert!(
            simuluj(
                &(31..40).collect::<Vec<_>>(),
                &AtomicBool::new(false),
                |_, _| Ok(())
            )
            .is_ok()
        );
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
            &Skladba::nova(plan.len(), 3, 0..plan.len(), 0),
            fronty(8, 3, 3, 0).0,
            || Ok(()),
            |i, k| {
                assert_eq!(k, 0);
                Ok(Ok(Obraz::z_funkce(1, 1, |_, _| [i as f32; 3])))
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
                assert!(zam(&data)[i].replace(p.data[0][0]).is_none());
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

    /// Snímky a váhy každého výstupu podle pořadí ve zdroji, váhy se součtem 1.
    fn slozeni(s: &Skladba) -> Vec<Vec<(usize, f32)>> {
        s.vystupy
            .iter()
            .map(|smes| {
                let soucet: f32 = smes.iter().map(|x| x.1).sum();
                let mut v: Vec<_> = smes
                    .iter()
                    .map(|&(m, v)| (s.mista[m].zdroj, v / soucet))
                    .collect();
                v.sort_by_key(|x| x.0);
                v
            })
            .collect()
    }

    #[test]
    fn skladba_prolnuti() {
        // Bez prolnutí se nic nemění: každý snímek jednou a ve zdrojovém pořadí.
        for delka in [1, 4, 9] {
            let s = Skladba::nova(20, delka, 0..20, 0);
            assert!(s.mista.iter().map(|m| m.zdroj).eq(0..20));
            assert!(s.mista.iter().all(|m| m.proud == 0));
            assert!(s.vystupy.iter().flatten().all(|x| x.1 == 1.));
            assert_eq!(s.okno(), delka);
        }
        let usek = Skladba::nova(6, 4, 1..3, 0);
        assert!(usek.mista.iter().map(|m| m.zdroj).eq(0..5));
        assert_eq!(usek.vystupy.len(), 2);

        // Deset snímků, tři se přesouvají na konec.
        let s = Skladba::nova(10, 1, 0..10, 3);
        let v = slozeni(&s);
        assert_eq!(v.len(), 7);
        for (j, v) in v[..4].iter().enumerate() {
            assert_eq!(v, &[(j + 3, 1.)]);
        }
        for (m, v) in v[4..].iter().enumerate() {
            assert_eq!([v[0].0, v[1].0], [m, 7 + m]);
            assert!((v[0].1 + v[1].1 - 1.).abs() < 1e-6);
        }
        // Začátek nabíhá plynule: 0,25, 0,5 a 0,75 po vyhlazení.
        let zacatek: Vec<_> = v[4..].iter().map(|v| v[0].1).collect();
        assert_eq!(zacatek, [0.15625, 0.5, 0.84375]);
        // Konec a začátek se kreslí vedle sebe, nic se nedrží dopředu.
        let poradi: Vec<_> = s.mista.iter().map(|m| m.zdroj).collect();
        assert_eq!(poradi, [3, 4, 5, 6, 7, 0, 8, 1, 9, 2]);
        assert_eq!(s.okno(), 2);

        // Nejdelší možné prolnutí a okno přes spoj.
        for n in 2..24 {
            for delka in 1..=9 {
                for k in 1..=n / 2 {
                    let s = Skladba::nova(n, delka, 0..n, k);
                    let v = slozeni(&s);
                    assert_eq!(v.len(), n - k);
                    for (j, v) in v.iter().enumerate() {
                        let okno = |x: usize| {
                            x.saturating_sub((delka - 1) / 2)..(x + 1 + delka / 2).min(n)
                        };
                        let a = nabeh(n, k, j);
                        for &(zdroj, vaha) in v {
                            let podil = |x: usize, celek: f32| {
                                if okno(x).contains(&zdroj) {
                                    celek / okno(x).len() as f32
                                } else {
                                    0.
                                }
                            };
                            let cekana = a.map_or_else(
                                || podil(k + j, 1.),
                                |(m, a)| podil(k + j, 1. - a) + podil(m, a),
                            );
                            assert!((vaha - cekana).abs() < 1e-5);
                        }
                        assert!((v.iter().map(|x| x.1).sum::<f32>() - 1.).abs() < 1e-5);
                    }
                    assert!(s.okno() <= 2 * delka);
                    // Uvnitř proudu jdou snímky po sobě vzestupně.
                    for proud in 0..2 {
                        let z = s.mista.iter().filter(|m| m.proud == proud);
                        assert!(z.map(|m| m.zdroj).is_sorted_by(|a, b| a < b));
                    }
                }
            }
        }
        // Rozmazaný první snímek videa sahá i před spoj.
        let v = slozeni(&Skladba::nova(20, 3, 0..20, 5));
        assert!(v[0].iter().map(|x| x.0).eq(4..7));
    }

    #[test]
    fn prolnuti_s_vadnymi_snimky() {
        // Vadný snímek nahradí soused ve zdroji, ne soused v plánu vykreslení.
        for (vady, cekane) in [
            (vec![1], vec![2]),
            (vec![8], vec![9]),
            (vec![0, 1], vec![1, 2]),
        ] {
            let skladba = Skladba::nova(12, 1, 0..12, 3);
            let plan: Vec<_> = skladba
                .mista
                .iter()
                .map(|m| Davka::nova(m.zdroj, [(6000, 4000)].into_iter()))
                .collect();
            let data = Mutex::new(vec![0; 9]);
            let nahrady = proud(
                &plan,
                &skladba,
                fronty(8, 3, 1, 0).0,
                || Ok(()),
                |i, _| {
                    Ok(if vady.contains(&i) {
                        Err("vada".into())
                    } else {
                        Ok(Obraz::z_funkce(1, 1, |_, _| [i as f32; 3]))
                    })
                },
                |_, mut fotky| Ok(fotky.remove(0)),
                |_, o| {
                    Ok(Vystup {
                        sirka: 1,
                        vyska: 1,
                        data: vec![[o.rgb(0, 0)[0] as u16 * 5000; 4]],
                    })
                },
                |j, o| {
                    zam(&data)[j] = o.data[0][0];
                    Ok(())
                },
            )
            .unwrap();
            let mut nahrady = nahrady;
            nahrady.sort_unstable();
            nahrady.dedup();
            assert_eq!(nahrady, cekane);
            let hodnota = |i: usize| {
                let dobry = (0..12)
                    .filter(|x| !vady.contains(x))
                    .min_by_key(|x| x.abs_diff(i))
                    .unwrap();
                linear((dobry * 5000) as f32 / 65535.)
            };
            for (j, &x) in zam(&data).iter().enumerate() {
                let cekane = match nabeh(12, 3, j) {
                    Some((m, a)) => hodnota(j + 3) * (1. - a) + hodnota(m) * a,
                    None => hodnota(j + 3),
                };
                assert!(x.abs_diff(srgb(cekane)) <= 1, "{vady:?} {j}");
            }
        }
    }

    #[test]
    fn predcasny_konec_gpu() {
        let e = s_limitem(|| {
            let plan: Vec<_> = (0..8).map(|i| davka(i, 50000)).collect();
            proud(
                &plan,
                &Skladba::nova(plan.len(), 5, 0..plan.len(), 0),
                fronty(8, 5, 3, 0).0,
                || Ok(()),
                |_, _| Ok(Ok(Obraz::z_funkce(1, 1, |_, _| [0.; 3]))),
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

#[test]
fn vydani_neprepise_cil() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("příprava");
    let b = d.path().join("hotovo");
    fs::write(&a, b"novy").unwrap();
    fs::write(&b, b"stary").unwrap();
    assert!(vydat(&a, &b).is_err());
    assert_eq!(fs::read(&b).unwrap(), b"stary");
    assert_eq!(fs::read(&a).unwrap(), b"novy");
    fs::remove_file(&b).unwrap();
    vydat(&a, &b).unwrap();
    assert_eq!(fs::read(b).unwrap(), b"novy");
}

#[test]
fn dopocet_v_proudu() {
    let d = tempfile::tempdir().unwrap();
    let cesta = d.path().join("zdroj.png");
    image::RgbImage::from_pixel(96, 64, image::Rgb([153; 3]))
        .save(&cesta)
        .unwrap();
    let f = Fotka {
        meta: apple::metadata(&cesta).unwrap(),
        cesta,
    };
    let mut p = Projekt::novy("", seskup(vec![f; 3], 1).0);
    p.oznac_poskozeny(1, true);
    p.snimky[1].fotky[0].meta = Metadata::default();
    p.snimky[1].fotky[0].cesta = "chybi.jpg".into();
    p.vloz_dopoctene(0, 2);
    let b = 96 * 64 * 8;
    let plan: Vec<_> = (0..5).map(|i| Davka::pro_snimek(&p, i)).collect();
    assert_eq!(plan[3].bajty, b * 3);
    assert_eq!(plan[3].pocet, 1);
    assert!(!vejde_se(&plan[1..2], &plan[2], 5 * b));
    let cache = Sousedni::nova(5, 2 * b);
    let pocet = std::sync::atomic::AtomicUsize::new(0);
    let vady = proud(
        &plan,
        &Skladba::nova(plan.len(), 3, 0..plan.len(), 0),
        Fronty {
            zdroje: 3 * b,
            kapacita: 0,
            zapisovacu: 1,
        },
        || Ok(()),
        |i, _| Ok(cache.nacti(&|| Ok(()), &p, i).map(Arc::unwrap_or_clone)),
        |_, mut v| Ok(v.pop().unwrap()),
        |_, o| Ok(neutralni::vykresli(&o)),
        |_, v| {
            assert!((v.data[0][0] >> 8).abs_diff(153) < 4);
            pocet.fetch_add(1, Relaxed);
            Ok(())
        },
    )
    .unwrap();
    assert!(vady.is_empty());
    assert_eq!(pocet.load(Relaxed), 5);
    assert!(matches!(
        cache.nacti(&|| Err(Chyba::Zruseno), &p, 1),
        Err(Chyba::Zruseno)
    ));
    let f = p.snimky[4].hlavni().clone();
    p.snimky[4].fotky.extend([f.clone(), f]);
    assert_eq!(Davka::pro_snimek(&p, 3).bajty, 6 * b);
}

#[test]
fn zdroj_z_rozpracovane_davky_neceka_na_sebe() {
    let cache = Sousedni::nova(1, 1024);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    pool.install(|| {
        let _z = zam(&cache.zamky[0]);
        cache
            .dej(0, || Ok(()), || Ok(Obraz::z_funkce(1, 1, |_, _| [0.; 3])))
            .unwrap();
    });
}
