use super::*;
use half::f16;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
};
const LIMIT: u64 = 30_000_000_000;
const REZERVA: u64 = 5_000_000_000;
struct Misto {
    cas: Instant,
    volno: u64,
    limit: u64,
}
impl Misto {
    fn nove(velikost: u64, volno: u64) -> Self {
        Self {
            cas: Instant::now(),
            volno,
            limit: LIMIT.min(velikost.saturating_add(volno / 4)),
        }
    }
}
#[cfg(windows)]
pub(super) use crate::windows::volne_misto;
#[cfg(unix)]
pub(super) fn volne_misto(cesta: &Path) -> Option<u64> {
    let c = std::ffi::CString::new(cesta.as_os_str().as_encoded_bytes()).ok()?;
    let mut udaje = std::mem::MaybeUninit::uninit();
    if unsafe { libc::statvfs(c.as_ptr(), udaje.as_mut_ptr()) } != 0 {
        return None;
    }
    let v = unsafe { udaje.assume_init() };
    Some(u64::from(v.f_bavail).saturating_mul(v.f_frsize))
}
pub(super) struct Disk {
    misto: Mutex<Option<Misto>>,
    cesta: PathBuf,
    pub bajty: AtomicU64,
    rozpracovane: Mutex<HashSet<PathBuf>>,
}
impl Disk {
    pub fn novy(cesta: PathBuf) -> Self {
        Self {
            misto: Mutex::default(),
            cesta: cesta.join("stroj-v3"),
            bajty: AtomicU64::new(0),
            rozpracovane: Mutex::default(),
        }
    }
    fn klic(&self, p: &Projekt, i: usize, maly: bool) -> Option<PathBuf> {
        let s = &p.snimky[i];
        // U dopočtu potřebujeme s obrazem i aktuální metodu a jistotu.
        s.dopocet.is_none().then_some(())?;
        let mut h = Sha256::new();
        h.update(b"stroj-v3");
        h.update([maly as u8]);
        h.update(s.reference.to_le_bytes());
        if s.jen_reference {
            h.update(b"reference");
        }
        h.update(serde_json::to_vec(&p.raw).ok()?);
        for f in s.zdroje() {
            let a = f.cesta.as_os_str().as_encoded_bytes();
            h.update(a.len().to_le_bytes());
            h.update(a);
            let m = fs::metadata(&f.cesta).ok()?;
            h.update(m.len().to_le_bytes());
            h.update(
                m.modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_nanos()
                    .to_le_bytes(),
            );
            h.update(serde_json::to_vec(&f.meta.ev()).ok()?);
        }
        Some(self.cesta.join(format!("{:x}.tl", h.finalize())))
    }
    pub(super) fn klic_site(&self, p: &Projekt) -> Option<PathBuf> {
        let mut h = Sha256::new();
        h.update(b"dokresleni-v1");
        for (i, s) in p.snimky.iter().enumerate() {
            if s.vynechan {
                continue;
            }
            if s.dopocet.is_some() {
                let z = p.zdroje_dopoctu(i)?;
                h.update(b"dopocet-v1");
                h.update(z.t.to_le_bytes());
                h.update([z.jen_nejblizsi as u8]);
                for j in [z.vlevo, z.vpravo] {
                    h.update(j.unwrap_or(usize::MAX).to_le_bytes());
                }
            } else {
                h.update(self.klic(p, i, false)?.file_name()?.as_encoded_bytes());
            }
        }
        Some(self.cesta.join(format!("{:x}.tl", h.finalize())))
    }
    pub(super) fn nacti_sit(&self, k: &Path) -> Option<::dokresleni::Sit> {
        if fs::metadata(k).ok()?.len() > 16 << 20 {
            return None;
        }
        let (_, _, b) = self.cti(k, 16 << 20, 1)?;
        ::dokresleni::Sit::nacti(&b)
    }
    pub(super) fn uloz_sit(&self, k: &Path, sit: &::dokresleni::Sit) {
        let b = sit.uloz();
        let _ = self.zapis(k, b.len() as u32, 1, &b);
    }
    fn cti(&self, k: &Path, strana: u32, krok: usize) -> Option<(u32, u32, Vec<u8>)> {
        let mut f = fs::File::open(k).ok()?;
        let mut hlavicka = [0; 8];
        f.read_exact(&mut hlavicka).ok()?;
        let w = u32::from_le_bytes(hlavicka[..4].try_into().ok()?);
        let h = u32::from_le_bytes(hlavicka[4..].try_into().ok()?);
        if w.min(h) == 0 || w.max(h) > strana {
            return None;
        }
        let n = (w as usize).checked_mul(h as usize)?.checked_mul(krok)?;
        if f.metadata().ok()?.len() != n as u64 + 40 {
            return None;
        }
        let mut b = vec![0; n];
        f.read_exact(&mut b).ok()?;
        let mut otisk = [0; 32];
        f.read_exact(&mut otisk).ok()?;
        if Sha256::new()
            .chain_update(hlavicka)
            .chain_update(&b)
            .finalize()[..]
            != otisk
        {
            return None;
        }
        let _ = f.set_times(fs::FileTimes::new().set_accessed(std::time::SystemTime::now()));
        Some((w, h, b))
    }
    fn zapis(&self, k: &Path, w: u32, h: u32, b: &[u8]) -> std::io::Result<()> {
        fs::create_dir_all(&self.cesta)?;
        // Průchod při spuštění nesmí započítat rozpracovaný zápis podruhé.
        let mut zapisy = zam(&self.rozpracovane);
        let mut stav = zam(&self.misto);
        if stav
            .as_ref()
            .is_none_or(|m| m.cas.elapsed() >= Duration::from_secs(3))
        {
            *stav = Some(Misto::nove(
                self.bajty.load(Relaxed),
                volne_misto(&self.cesta).unwrap_or(0),
            ));
        }
        let m = stav.as_mut().unwrap();
        let velikost = b.len() as u64 + 40;
        if m.volno.saturating_sub(velikost) < REZERVA {
            return Ok(());
        }
        let mut f = tempfile::Builder::new()
            .prefix(".stroj-")
            .rand_bytes(6)
            .tempfile_in(&self.cesta)?;
        m.volno -= velikost;
        drop(stav);
        zapisy.insert(f.path().to_owned());
        drop(zapisy);
        let a = [w.to_le_bytes(), h.to_le_bytes()].concat();
        let zapis = f
            .write_all(&a)
            .and_then(|_| f.write_all(b))
            .and_then(|_| f.write_all(&Sha256::new().chain_update(a).chain_update(b).finalize()));
        let mut zapisy = zam(&self.rozpracovane);
        zapisy.remove(f.path());
        zapis?;
        let pred = fs::metadata(k).map_or(0, |m| m.len());
        f.persist(k).map_err(|e| e.error)?;
        let n = self.bajty.load(Relaxed).saturating_sub(pred) + 40 + b.len() as u64;
        self.bajty.store(n, Relaxed);
        if n > self.limit() {
            self.projdi(false, false, &zapisy)
        }
        Ok(())
    }
    fn limit(&self) -> u64 {
        zam(&self.misto).as_ref().map_or(LIMIT, |m| m.limit)
    }
    fn projdi(&self, vse: bool, start: bool, zapisy: &HashSet<PathBuf>) {
        let mut soubory = vec![];
        let mut n = 0;
        if !fs::symlink_metadata(&self.cesta).is_ok_and(|m| m.is_dir()) {
            return;
        }
        for e in fs::read_dir(&self.cesta).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() {
                continue;
            }
            let cesta = e.path();
            if cesta.extension().is_some_and(|x| x == "tl") {
                n += m.len();
                soubory.push((m.accessed().ok(), m.len(), cesta))
            } else if e.file_name().to_str().is_some_and(docasny) && !zapisy.contains(&cesta) {
                let stary = m
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|vek| vek > Duration::from_secs(3600));
                if start && stary && fs::remove_file(cesta).is_ok() {
                    continue;
                }
                n += m.len();
            }
        }
        let limit = self.limit();
        if vse || n > limit {
            soubory.sort_unstable();
            for (_, vel, c) in soubory {
                if !vse && n <= limit * 98 / 100 {
                    break;
                }
                if fs::remove_file(c).is_ok() {
                    n -= vel
                }
            }
        }
        self.bajty.store(n, Relaxed);
    }
    #[cfg(test)]
    pub fn pracovni(&self, p: &Projekt, i: usize) -> Vysledek<Obraz> {
        self.s_nactenim(p, i, || snimek::nacti(p, i, Some(1024)))
    }
    pub fn s_nactenim(
        &self,
        p: &Projekt,
        i: usize,
        nacti: impl FnOnce() -> Vysledek<Obraz>,
    ) -> Vysledek<Obraz> {
        let k = self.klic(p, i, false);
        if let Some((w, h, b)) = k.as_ref().and_then(|k| self.cti(k, 1024, 6)) {
            let data = b
                .as_chunks::<6>()
                .0
                .iter()
                .map(|a| {
                    let [r, g, b]: [f16; 3] = bytemuck::pod_read_unaligned(a);
                    [r, g, b, f16::ONE]
                })
                .collect();
            return Ok(Obraz::novy(w, h, data));
        }
        let o = nacti()?;
        if let Some(k) = k {
            let rgb: Vec<_> = o.data.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let _ = self.zapis(&k, o.sirka, o.vyska, bytemuck::cast_slice(&rgb));
        }
        Ok(o)
    }
    pub fn maly(&self, p: &Projekt, i: usize) -> Vysledek<Maly> {
        let k = self.klic(p, i, true);
        if let Some((sirka, vyska, data)) = k.as_ref().and_then(|k| self.cti(k, 240, 4)) {
            return Ok(Maly { sirka, vyska, data });
        }
        let (sirka, vyska, b) = apple::nahled(&p.snimky[i].hlavni().cesta, 240)?;
        let data = b.into_flattened();
        if let Some(k) = k {
            let _ = self.zapis(&k, sirka, vyska, &data);
        }
        Ok(Maly { sirka, vyska, data })
    }
}
impl Stroj {
    pub(super) fn uklid(&self, vse: bool) {
        let s = self.clone();
        let _ = vlakno("Úklid mezipaměti", move || {
            let d = &s.0.disk;
            d.projdi(vse, !vse, &zam(&d.rozpracovane));
            s.bud()
        });
    }
}

// Starší verze používaly výchozí jméno knihovny tempfile.
fn docasny(jmeno: &str) -> bool {
    jmeno
        .strip_prefix(".stroj-")
        .or_else(|| jmeno.strip_prefix(".tmp"))
        .is_some_and(|x| x.len() == 6 && x.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[test]
fn uklid_po_padu() {
    let c = tempfile::tempdir().unwrap();
    let d = Disk::novy(c.path().into());
    fs::create_dir(&d.cesta).unwrap();
    let stare = std::time::SystemTime::now() - Duration::from_secs(7200);
    for j in [
        ".tmpaB1234",
        ".stroj-abc123",
        ".tmpcizi",
        ".stroj-abc123.bak",
        "nova.tl",
    ] {
        let f = fs::File::create(d.cesta.join(j)).unwrap();
        (&f).write_all(b"abc").unwrap();
        f.set_modified(stare).unwrap();
    }
    fs::write(d.cesta.join(".tmpABC123"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(d.cesta.join("nova.tl"), d.cesta.join(".tmpABC124")).unwrap();
    let zapis = d.cesta.join(".stroj-abcd12");
    fs::write(&zapis, b"zapis").unwrap();
    d.projdi(false, true, &HashSet::from([zapis.clone()]));
    assert!(zapis.exists());
    assert!(!d.cesta.join(".tmpaB1234").exists());
    assert!(!d.cesta.join(".stroj-abc123").exists());
    #[cfg(unix)]
    assert!(d.cesta.join(".tmpABC124").is_symlink());
    assert!(d.cesta.join(".tmpcizi").exists() && d.cesta.join(".stroj-abc123.bak").exists());
    assert_eq!(d.bajty.load(Relaxed), 4);
}

#[test]
fn misto_na_diskove_nahledy() {
    assert_eq!(Misto::nove(100, 800).limit, 300);
    assert_eq!(Misto::nove(LIMIT, 800).limit, LIMIT);
    let c = tempfile::tempdir().unwrap();
    let d = Disk::novy(c.path().into());
    let k = d.cesta.join("test.tl");
    *zam(&d.misto) = Some(Misto::nove(0, REZERVA - 1));
    d.zapis(&k, 1, 1, &[0; 4]).unwrap();
    assert!(!k.exists());
    *zam(&d.misto) = Some(Misto::nove(0, REZERVA + 44));
    d.zapis(&k, 1, 1, &[0; 4]).unwrap();
    assert!(k.exists());
    d.zapis(&d.cesta.join("dalsi.tl"), 1, 1, &[0; 4]).unwrap();
    assert_eq!(d.bajty.load(Relaxed), 44);
}
