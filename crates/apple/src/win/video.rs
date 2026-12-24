#[path = "barvy.rs"]
mod barvy;
use jadro::{Chyba, Format, Vysledek, t};
use std::{
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::*,
        Storage::FileSystem::MoveFileW,
        System::{Com::*, LibraryLoader::*},
    },
    core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, Result as Win, s, w},
};

type Ptr = *mut c_void;
type Ven = *mut Ptr;
type Vytvor = unsafe extern "system" fn(Ven) -> HRESULT;
struct Mf {
    atributy: unsafe extern "system" fn(Ven, u32) -> HRESULT,
    typ: Vytvor,
    vzorek: Vytvor,
    pamet: unsafe extern "system" fn(u32, Ven) -> HRESULT,
    zapis: unsafe extern "system" fn(PCWSTR, Ptr, Ptr, Ven) -> HRESULT,
    cteni: unsafe extern "system" fn(PCWSTR, Ptr, Ven) -> HRESULT,
}

// DLL zůstávají načtené po dobu procesu. Server bez MF může dál pracovat s fotkami.
static MF: LazyLock<Option<Mf>> = LazyLock::new(|| unsafe {
    let knihovna = |jmeno: PCWSTR| LoadLibraryExW(jmeno, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok();
    let p = knihovna(w!("mfplat.dll"))?;
    let rw = knihovna(w!("mfreadwrite.dll"))?;
    macro_rules! funkce {
        ($dll:expr, $jmeno:literal, $typ:ty) => {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, $typ>(GetProcAddress(
                $dll,
                s!($jmeno),
            )?)
        };
    }
    let start: unsafe extern "system" fn(u32, u32) -> HRESULT = funkce!(
        p,
        "MFStartup",
        unsafe extern "system" fn(u32, u32) -> HRESULT
    );
    let mf = Mf {
        atributy: funkce!(
            p,
            "MFCreateAttributes",
            unsafe extern "system" fn(Ven, u32) -> HRESULT
        ),
        typ: funkce!(p, "MFCreateMediaType", Vytvor),
        vzorek: funkce!(p, "MFCreateSample", Vytvor),
        pamet: funkce!(
            p,
            "MFCreateMemoryBuffer",
            unsafe extern "system" fn(u32, Ven) -> HRESULT
        ),
        zapis: funkce!(
            rw,
            "MFCreateSinkWriterFromURL",
            unsafe extern "system" fn(PCWSTR, Ptr, Ptr, Ven) -> HRESULT
        ),
        cteni: funkce!(
            rw,
            "MFCreateSourceReaderFromURL",
            unsafe extern "system" fn(PCWSTR, Ptr, Ven) -> HRESULT
        ),
    };
    start(MF_VERSION, MFSTARTUP_FULL).ok().ok()?;
    Some(mf)
});

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn spust() -> Vysledek<(Com, &'static Mf)> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(chyba)?;
    }
    let com = Com;
    Ok((
        com,
        MF.as_ref().ok_or(t!(
            "Nainstalujte součást Windows Media Foundation.",
            "Please install the Windows Media Foundation feature."
        ))?,
    ))
}
fn chyba(e: windows::core::Error) -> Chyba {
    format!("Media Foundation: {e}").into()
}
fn dlouha_cesta(p: &Path) -> std::io::Result<Vec<u16>> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };

    let p = std::path::absolute(p)?;
    let mut cesta = p.as_os_str().encode_wide();
    let mut v: Vec<_> = match p.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => r"\\?\".encode_utf16().collect(),
            Prefix::UNC(..) => {
                cesta.next();
                cesta.next();
                r"\\?\UNC\".encode_utf16().collect()
            }
            _ => Vec::new(),
        },
        _ => return Err(std::io::ErrorKind::InvalidInput.into()),
    };
    v.extend(cesta);
    if v.contains(&0) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    v.push(0);
    Ok(v)
}
fn cesta(p: &Path) -> Vysledek<HSTRING> {
    let s = HSTRING::from(p.as_os_str());
    if s.contains(&0) {
        return Err(t!("Neplatná cesta.", "Invalid path.").into());
    }
    Ok(s)
}
// Výstupní ukazatel továrny vlastní jednu referenci COM.
unsafe fn vytvor<T: Interface>(f: impl FnOnce(Ven) -> HRESULT) -> Win<T> {
    let mut p = null_mut();
    f(&mut p).ok()?;
    if p.is_null() {
        return Err(E_FAIL.into());
    }
    Ok(unsafe { T::from_raw(p) })
}
impl Mf {
    fn atributy(&self) -> Win<IMFAttributes> {
        unsafe { vytvor(|p| (self.atributy)(p, 6)) }
    }
    fn typ(&self, kod: GUID) -> Win<IMFMediaType> {
        unsafe {
            let t: IMFMediaType = vytvor(|p| (self.typ)(p))?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &kod)?;
            Ok(t)
        }
    }
}

#[derive(Clone, Copy)]
struct Volby {
    w: u32,
    h: u32,
    fps: u32,
    deset: bool,
    tok: u32,
    mez: u32,
    sit: bool,
}
fn dvojice(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
impl Volby {
    fn typ(self, m: &Mf, kod: GUID) -> Win<IMFMediaType> {
        unsafe {
            let t = m.typ(kod)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, dvojice(self.w, self.h))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, dvojice(self.fps, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, dvojice(1, 1))?;
            for (k, v) in [
                (MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0),
                (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0),
                (MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0),
                (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0),
                (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0),
                (MF_MT_VIDEO_CHROMA_SITING, MFVideoChromaSubsampling_MPEG1.0),
            ] {
                t.SetUINT32(&k, v as u32)?
            }
            Ok(t)
        }
    }
    fn otevri(self, m: &Mf, c: &HSTRING, hw: bool) -> Win<(IMFSinkWriter, u32)> {
        unsafe {
            let a = m.atributy()?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hw as u32)?;
            let z: IMFSinkWriter =
                vytvor(|p| (m.zapis)(PCWSTR(c.as_ptr()), null_mut(), a.as_raw(), p))?;
            let (kod, profil, barva) = if self.deset {
                (
                    MFVideoFormat_HEVC,
                    eAVEncH265VProfile_Main_420_10.0,
                    MFVideoFormat_P010,
                )
            } else {
                (
                    MFVideoFormat_H264,
                    eAVEncH264VProfile_High.0,
                    MFVideoFormat_NV12,
                )
            };
            let ven = self.typ(m, kod)?;
            ven.SetUINT32(&MF_MT_MPEG2_PROFILE, profil as u32)?;
            ven.SetUINT32(&MF_MT_AVG_BITRATE, self.tok)?;
            ven.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, self.fps)?;
            let i = z.AddStream(&ven)?;
            let param = m.atributy()?;
            param.SetUINT32(&CODECAPI_AVEncMPVGOPSize, self.fps)?;
            param.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
            if self.mez > 0 {
                param.SetUINT32(
                    &CODECAPI_AVEncCommonRateControlMode,
                    eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
                )?;
                param.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, self.mez)?;
            }
            let vstup = self.typ(m, barva)?;
            vstup.SetUINT32(
                &MF_MT_DEFAULT_STRIDE,
                self.w * if self.deset { 2 } else { 1 },
            )?;
            z.SetInputMediaType(i, &vstup, &param)?;
            z.BeginWriting()?;
            Ok((z, i))
        }
    }
}

fn zapis(m: &Mf, z: &IMFSinkWriter, i: u32, data: &[u8], n: i64, fps: u32) -> Win<()> {
    let cas = |n: i64| n * 10_000_000 / fps as i64;
    let delka = data.len() as u32;
    unsafe {
        let b: IMFMediaBuffer = vytvor(|p| (m.pamet)(delka, p))?;
        let mut ptr = null_mut();
        b.Lock(&mut ptr, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        b.Unlock()?;
        b.SetCurrentLength(delka)?;
        let s: IMFSample = vytvor(|p| (m.vzorek)(p))?;
        s.AddBuffer(&b)?;
        s.SetSampleTime(cas(n))?;
        s.SetSampleDuration(cas(n + 1) - cas(n))?;
        z.WriteSample(i, &s)
    }
}

struct Docasny {
    cesta: PathBuf,
    smazat: bool,
}
impl Drop for Docasny {
    fn drop(&mut self) {
        if self.smazat {
            let _ = fs::remove_file(&self.cesta);
        }
    }
}
impl Docasny {
    fn novy(c: &Path) -> Vysledek<Self> {
        let (guard, file) = Self::vytvor(c)?;
        // Media Foundation opens the reserved path itself.
        drop(file);
        Ok(guard)
    }
    fn vytvor(c: &Path) -> Vysledek<(Self, fs::File)> {
        let id = unsafe { CoCreateGuid() }.map_err(chyba)?;
        let p = c.with_file_name(format!(".timelapse-{id:?}.mp4"));
        let file = fs::File::create_new(&p)?;
        Ok((
            Self {
                cesta: p,
                smazat: true,
            },
            file,
        ))
    }
}
fn platny(f: Format, w: u32, h: u32) -> bool {
    w > 0
        && h > 0
        && w.is_multiple_of(2)
        && h.is_multiple_of(2)
        && match f {
            Format::H264 => w.min(h) <= 4320 && w as u64 * h as u64 <= 7680 * 4320,
            Format::Hevc10 => w.max(h) <= 8192,
            _ => false,
        }
}
// Při selhání až ve Finalize si zapamatujeme funkční softwarovou cestu.
#[derive(Clone, Copy, PartialEq)]
enum Podpora {
    HardwareNeboSoftware,
    PouzeSoftware,
    Chybi,
}
type Klic = (bool, u32, u32);
static PODPORA: Mutex<std::collections::BTreeMap<Klic, Podpora>> =
    Mutex::new(std::collections::BTreeMap::new());
pub fn umi(format: Format, w: u32, h: u32) -> bool {
    if !platny(format, w, h) {
        return false;
    }
    let deset = format == Format::Hevc10;
    let mut cache = PODPORA.lock().unwrap_or_else(|e| e.into_inner());
    let klic = (deset, w, h);
    if let Some(&v) = cache.get(&klic) {
        return v != Podpora::Chybi;
    }
    let ok = thread::spawn(move || -> Vysledek<Podpora> {
        let (_com, m) = spust()?;
        let v = Volby {
            w,
            h,
            deset,
            fps: 30,
            tok: barvy::tok(w, h, 30, 85, 0),
            mez: 0,
            sit: false,
        };
        let data = vec![0; (w * h) as usize * 3 / 2 * if deset { 2 } else { 1 }];
        for hw in [true, false] {
            let tmp = Docasny::novy(&std::env::temp_dir().join("test.mp4"))?;
            let c = cesta(&tmp.cesta)?;
            if v.otevri(m, &c, hw)
                .and_then(|(z, i)| {
                    zapis(m, &z, i, &data, 0, 30)?;
                    unsafe { z.Finalize() }
                })
                .is_ok()
            {
                return Ok(if hw {
                    Podpora::HardwareNeboSoftware
                } else {
                    Podpora::PouzeSoftware
                });
            }
        }
        Ok(Podpora::Chybi)
    })
    .join();
    if let Ok(Ok(v)) = ok {
        cache.insert(klic, v);
        v != Podpora::Chybi
    } else {
        false
    }
}

fn kodovani(e: windows::core::Error, deset: bool) -> Chyba {
    let kod = if deset { "HEVC Main10" } else { "H.264 High" };
    jadro::tf!(
        "Kodér {kod} není dostupný nebo nepodporuje nastavení videa. {e}",
        "The {kod} encoder is unavailable or does not support these video settings. {e}"
    )
    .into()
}
type Odpoved = Vysledek<Option<(Docasny, bool)>>;
fn pracuj(
    c: &Path,
    v: Volby,
    rx: mpsc::Receiver<Option<Vec<u8>>>,
    tx: &mpsc::Sender<Odpoved>,
    prepis: &AtomicBool,
) -> Odpoved {
    let vytvareni = t!("vytváření", "creating");
    let zapisovani = t!("zápis", "writing");
    let dokonceni = t!("dokončení", "finishing");
    let krok = |krok, e: Chyba| -> Chyba { format!("Media Foundation ({krok}): {e}").into() };
    let (_com, m) = spust().map_err(|e| krok(vytvareni, e))?;
    let tmp = Docasny::novy(c)?;
    let cesta = cesta(&tmp.cesta)?;
    let otevri = |hw| {
        v.otevri(m, &cesta, hw)
            .map_err(|e| krok(vytvareni, kodovani(e, v.deset)))
    };
    let mut hw = PODPORA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&(v.deset, v.w, v.h))
        != Some(&Podpora::PouzeSoftware);
    let (mut z, mut i) = otevri(hw).or_else(|e| {
        if !hw {
            return Err(e);
        }
        hw = false;
        otevri(false)
    })?;
    let mut n = 0;
    while tx.send(Ok(None)).is_ok() {
        match rx.recv() {
            Err(_) => return Err(Chyba::Zruseno),
            Ok(None) => {
                if n == 0 {
                    return Err(t!("Video nemá snímky.", "Video has no frames.").into());
                }
                unsafe { z.Finalize() }.map_err(|e| krok(dokonceni, e.to_string().into()))?;
                drop(z);
                if v.sit {
                    prepis.store(true, Ordering::Release);
                    let mut novy = None;
                    let mut zruseno = false;
                    let vysledek = fs::File::open(&tmp.cesta).and_then(|file| {
                        crate::mp4::fast_start(
                            &mut io::BufReader::new(file),
                            || {
                                let (guard, file) = Docasny::vytvor(c)
                                    .map_err(|e| io::Error::other(e.to_string()))?;
                                novy = Some(guard);
                                Ok(io::BufWriter::new(file))
                            },
                            || {
                                zruseno = rx.try_recv() == Err(mpsc::TryRecvError::Disconnected);
                                if zruseno {
                                    return Err(io::Error::new(
                                        io::ErrorKind::Interrupted,
                                        "MP4 rewrite cancelled",
                                    ));
                                }
                                Ok(())
                            },
                        )
                    });
                    return match vysledek {
                        Err(_) if zruseno => Err(Chyba::Zruseno),
                        Err(_) => Ok(Some((tmp, true))),
                        Ok(_) => Ok(Some((novy.unwrap_or(tmp), false))),
                    };
                }
                return Ok(Some((tmp, false)));
            }
            Ok(Some(data)) => {
                if let Err(e) = zapis(m, &z, i, &data, n, v.fps) {
                    // Před prvním přijatým snímkem lze celý zápis bezpečně opakovat.
                    if n != 0 || !hw {
                        return Err(krok(zapisovani, kodovani(e, v.deset)));
                    }
                    drop(z);
                    hw = false;
                    (z, i) = otevri(false)?;
                    zapis(m, &z, i, &data, n, v.fps)
                        .map_err(|e| krok(zapisovani, kodovani(e, v.deset)))?;
                }
                n += 1;
            }
        }
    }
    Err(Chyba::Zruseno)
}

// COM i zapisovač žijí na jediném vlákně. Video přenáší jen vlastněná data.
pub struct Video {
    cil: PathBuf,
    v: Volby,
    tx: Option<mpsc::Sender<Option<Vec<u8>>>>,
    rx: mpsc::Receiver<Odpoved>,
    vlakno: Option<thread::JoinHandle<()>>,
    prepis: Arc<AtomicBool>,
}
impl Drop for Video {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.vlakno.take() {
            let _ = h.join();
        }
    }
}
impl Video {
    pub fn novy(c: &Path, format: Format, w: u32, h: u32, fps: u32, kvalita: u8) -> Vysledek<Self> {
        Self::s_tokem(c, format, (w, h), fps, kvalita, (0, 0))
    }
    pub fn s_tokem(
        c: &Path,
        format: Format,
        (w, h): (u32, u32),
        fps: u32,
        kvalita: u8,
        (tok, mez): (u32, u32),
    ) -> Vysledek<Self> {
        if format == Format::ProRes422Hq {
            return Err(t!(
                "ProRes není ve Windows dostupný.",
                "ProRes is unavailable on Windows."
            )
            .into());
        }
        if !platny(format, w, h) {
            return Err(t!(
                "Video vyžaduje kladné sudé rozměry v mezích kodeku.",
                "Video requires positive even dimensions within codec limits."
            )
            .into());
        }
        if fps == 0 || fps > i32::MAX as u32 {
            return Err(t!("Neplatná snímková frekvence.", "Invalid frame rate.").into());
        }
        let cil = std::path::absolute(c)?;
        if cil.try_exists()? {
            return Err(t!(
                "Cílový soubor už existuje.",
                "The destination file already exists."
            )
            .into());
        }
        let v = Volby {
            w,
            h,
            fps,
            deset: format == Format::Hevc10,
            tok: barvy::tok(w, h, fps, kvalita, tok),
            mez,
            sit: tok != 0,
        };
        let (tx, vstup) = mpsc::channel();
        let (odp, rx) = mpsc::channel();
        let p = cil.clone();
        let prepis = Arc::new(AtomicBool::new(false));
        let prepis_vlakna = Arc::clone(&prepis);
        let vlakno = thread::Builder::new().spawn(move || {
            let vysledek = pracuj(&p, v, vstup, &odp, &prepis_vlakna);
            let _ = odp.send(vysledek);
        })?;
        let mut video = Self {
            cil,
            v,
            tx: Some(tx),
            rx,
            vlakno: Some(vlakno),
            prepis,
        };
        video.cekej(&AtomicBool::new(false))?;
        Ok(video)
    }
    fn cekej(&mut self, stop: &AtomicBool) -> Odpoved {
        let zacatek = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed)
                || (zacatek.elapsed() >= Duration::from_secs(300)
                    && !self.prepis.load(Ordering::Acquire))
            {
                self.tx.take();
                if !self.prepis.load(Ordering::Acquire) {
                    self.vlakno.take();
                }
                return Err(if stop.load(Ordering::Relaxed) {
                    Chyba::Zruseno
                } else {
                    t!(
                        "Kodér pět minut nereaguje.",
                        "The encoder has not responded for five minutes."
                    )
                    .into()
                });
            }
            match self.rx.recv_timeout(Duration::from_millis(25)) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(t!("Zápis videa selhal.", "Video writing failed.").into());
                }
                Err(_) => {}
            }
        }
    }
    fn posli(&mut self, data: Option<Vec<u8>>, stop: &AtomicBool) -> Odpoved {
        self.tx
            .as_ref()
            .ok_or(Chyba::Zruseno)?
            .send(data)
            .map_err(|_| t!("Zápis videa selhal.", "Video writing failed."))?;
        self.cekej(stop)
    }
    pub fn pridej(&mut self, rgba: &[[u16; 4]]) -> Vysledek<()> {
        self.pridej_se_stop(rgba, &AtomicBool::new(false))
    }
    pub fn pridej_se_stop(&mut self, rgba: &[[u16; 4]], stop: &AtomicBool) -> Vysledek<()> {
        if rgba.len() != (self.v.w * self.v.h) as usize {
            return Err(t!("Neplatná velikost snímku.", "Invalid frame size.").into());
        }
        if stop.load(Ordering::Relaxed) {
            return Err(Chyba::Zruseno);
        }
        let data = barvy::preved(rgba, self.v.w as usize, self.v.deset);
        self.posli(Some(data), stop)?;
        Ok(())
    }
    pub fn dokonci(self) -> Vysledek<()> {
        self.dokonci_se_stop(&AtomicBool::new(false), &mut false)
            .map(|_| ())
    }
    /// Vrací příznak selhání optimalizace. Při chybě přesunu označí zachované video.
    pub fn dokonci_se_stop(mut self, stop: &AtomicBool, zachovano: &mut bool) -> Vysledek<bool> {
        *zachovano = false;
        if stop.load(Ordering::Relaxed) {
            return Err(Chyba::Zruseno);
        }
        let (mut tmp, bez_optimalizace) = self.posli(None, stop)?.ok_or(Chyba::Zruseno)?;
        if stop.load(Ordering::Relaxed) {
            return Err(Chyba::Zruseno);
        }
        let presun = || -> Vysledek<()> {
            let od = dlouha_cesta(&tmp.cesta)?;
            let kam = dlouha_cesta(&self.cil)?;
            unsafe { MoveFileW(PCWSTR(od.as_ptr()), PCWSTR(kam.as_ptr())) }.map_err(chyba)
        };
        presun().map(|()| bez_optimalizace).map_err(|e| {
            tmp.smazat = false;
            *zachovano = true;
            jadro::tf!(
                "Přejmenování videa selhalo ({e}). Hotové video zůstalo v {}.",
                "Could not rename the video ({e}). The finished video was kept at {}.",
                tmp.cesta.display()
            )
            .into()
        })
    }
}

#[derive(Debug)]
pub struct InfoVidea {
    pub sirka: u32,
    pub vyska: u32,
    pub snimku: u32,
    pub fps: f64,
    pub kodek: String,
}
pub type SnimekVidea = (u32, u32, Vec<[u8; 4]>);
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn cti<T: Send + 'static>(
    c: &Path,
    dekoduj: bool,
    f: impl FnOnce(&IMFSourceReader) -> Win<T> + Send + 'static,
) -> Vysledek<T> {
    let p = std::path::absolute(c)?;
    let jmeno = p.display().to_string();
    thread::Builder::new()
        .spawn(move || {
            let (_com, m) = spust()?;
            let url = cesta(&p)?;
            let cteni = || unsafe {
                let a = m.atributy()?;
                if dekoduj {
                    a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
                }
                let r: IMFSourceReader =
                    vytvor(|p| (m.cteni)(PCWSTR(url.as_ptr()), a.as_raw(), p))?;
                r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
                r.SetStreamSelection(VIDEO, true)?;
                if dekoduj {
                    if r.SetCurrentMediaType(VIDEO, None, &m.typ(MFVideoFormat_NV12)?)
                        .is_err()
                    {
                        r.SetCurrentMediaType(VIDEO, None, &m.typ(MFVideoFormat_RGB32)?)?;
                    }
                } else {
                    let t = r.GetNativeMediaType(VIDEO, 0)?;
                    r.SetCurrentMediaType(VIDEO, None, &t)?;
                }
                f(&r)
            };
            cteni().map_err(|e| Chyba::Soubor {
                cesta: jmeno,
                duvod: chyba(e).to_string(),
            })
        })?
        .join()
        .map_err(|_| t!("Čtení videa selhalo.", "Could not read video."))?
}
fn dalsi(r: &IMFSourceReader) -> Win<Option<IMFSample>> {
    loop {
        let mut s = None;
        let mut priznaky = 0;
        unsafe { r.ReadSample(VIDEO, 0, None, Some(&mut priznaky), None, Some(&mut s))? }
        if priznaky & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            return Err(E_FAIL.into());
        }
        if s.is_some() || priznaky & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return Ok(s);
        }
    }
}
fn rozmery(t: &IMFMediaType) -> Win<(u32, u32)> {
    let n = unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE)? };
    let (w, h) = ((n >> 32) as u32, n as u32);
    if w == 0 || h == 0 || w.checked_mul(h).is_none() {
        return Err(E_FAIL.into());
    }
    Ok((w, h))
}
fn viditelna_oblast(
    r: &IMFSourceReader,
    t: &IMFMediaType,
    (w, h): (u32, u32),
) -> (u32, u32, u32, u32) {
    for klic in [MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_GEOMETRIC_APERTURE] {
        let mut blob = [0; size_of::<MFVideoArea>()];
        let mut delka = 0;
        if unsafe { t.GetBlob(&klic, &mut blob, Some(&mut delka)) }.is_ok()
            && delka as usize == blob.len()
        {
            // MFVideoArea contains only integer fields. Round fractional offsets to pixels.
            let a = unsafe { blob.as_ptr().cast::<MFVideoArea>().read_unaligned() };
            let posun =
                |o: MFOffset| u32::try_from(i32::from(o.value) + i32::from(o.fract >= 32768));
            if let (Ok(x), Ok(y), Ok(s), Ok(v)) = (
                posun(a.OffsetX),
                posun(a.OffsetY),
                u32::try_from(a.Area.cx),
                u32::try_from(a.Area.cy),
            ) && s > 0
                && v > 0
                && x <= w
                && y <= h
                && s <= w - x
                && v <= h - y
            {
                return (x, y, s, v);
            }
        }
    }
    if let Ok(n) = unsafe { r.GetNativeMediaType(VIDEO, 0) }
        && let Ok((s, v)) = rozmery(&n)
        && s <= w
        && v <= h
    {
        return (0, 0, s, v);
    }
    (0, 0, w, h)
}
pub fn info_videa(c: &Path) -> Vysledek<InfoVidea> {
    cti(c, false, |r| unsafe {
        let t = r.GetCurrentMediaType(VIDEO)?;
        let (_, _, sirka, vyska) = viditelna_oblast(r, &t, rozmery(&t)?);
        let pomer = t.GetUINT64(&MF_MT_FRAME_RATE)?;
        let fps = (pomer >> 32) as f64 / (pomer as u32).max(1) as f64;
        let kod = t.GetGUID(&MF_MT_SUBTYPE)?;
        let kodek = if kod == MFVideoFormat_H264 {
            "avc1".into()
        } else if kod == MFVideoFormat_HEVC {
            "hvc1".into()
        } else {
            String::from_utf8_lossy(&kod.data1.to_le_bytes()).into_owned()
        };
        let mut snimku = 0u32;
        while dalsi(r)?.is_some() {
            snimku = snimku.checked_add(1).ok_or(E_FAIL)?
        }
        Ok(InfoVidea {
            sirka,
            vyska,
            snimku,
            fps,
            kodek,
        })
    })
}

fn pixely(r: &IMFSourceReader, s: &IMFSample, t: &IMFMediaType) -> Win<SnimekVidea> {
    let (w, h) = rozmery(t)?;
    let (x, y) = (w as usize, h as usize);
    let kod = unsafe { t.GetGUID(&MF_MT_SUBTYPE)? };
    let nv = kod == MFVideoFormat_NV12;
    if (nv && (x % 2 != 0 || y % 2 != 0)) || (!nv && kod != MFVideoFormat_RGB32) {
        return Err(E_FAIL.into());
    }
    let b = unsafe { s.ConvertToContiguousBuffer()? };
    // Lock u 2D bufferu zpřístupní souvislou kopii bez výplně GPU.
    let mut p = null_mut();
    let mut n = 0;
    unsafe { b.Lock(&mut p, None, Some(&mut n))? }
    if p.is_null() || n == 0 {
        unsafe { b.Unlock()? }
        return Err(E_FAIL.into());
    }
    let data = unsafe { std::slice::from_raw_parts(p, n as usize) }.to_vec();
    unsafe { b.Unlock()? }
    let krok = if nv { x } else { 4 * x };
    let radky = if nv { y + y / 2 } else { y };
    let stride = unsafe { t.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.unwrap_or(krok as u32) as i32;
    let sirka = stride.unsigned_abs() as usize;
    let krok = if sirka >= krok && sirka.checked_mul(radky) == Some(data.len()) {
        if nv && (stride < 0 || !sirka.is_multiple_of(2)) {
            return Err(E_FAIL.into());
        }
        sirka
    } else {
        krok
    };
    if radky.checked_mul(krok).is_none_or(|n| data.len() < n) {
        return Err(E_FAIL.into());
    }
    use barvy::srgb;
    let (ox, oy, w, h) = viditelna_oblast(r, t, (w, h));
    let mut rgba = Vec::with_capacity(w as usize * h as usize);
    for j in oy as usize..(oy + h) as usize {
        for i in ox as usize..(ox + w) as usize {
            let [r, g, b] = if nv {
                let l = (data[j * krok + i] as f32 - 16.) * 255. / 219.;
                let uv = (y + j / 2) * krok + (i & !1);
                let u = (data[uv] as f32 - 128.) * 255. / 224.;
                let v = (data[uv + 1] as f32 - 128.) * 255. / 224.;
                [
                    l + 1.5748 * v,
                    l - 0.187324 * u - 0.468124 * v,
                    l + 1.8556 * u,
                ]
            } else {
                let k = (if stride < 0 { y - 1 - j } else { j }) * krok + 4 * i;
                [data[k + 2] as f32, data[k + 1] as f32, data[k] as f32]
            };
            rgba.push([srgb(r), srgb(g), srgb(b), 255]);
        }
    }
    Ok((w, h, rgba))
}
pub fn snimek_videa(c: &Path, index: u32) -> Vysledek<SnimekVidea> {
    cti(c, true, move |r| {
        for _ in 0..index {
            dalsi(r)?.ok_or(E_FAIL)?;
        }
        let s = dalsi(r)?.ok_or(E_FAIL)?;
        pixely(r, &s, &unsafe { r.GetCurrentMediaType(VIDEO)? })
    })
}

#[cfg(all(test, windows))]
mod testy {
    use super::*;
    fn pozice(data: &[u8], typ: &[u8; 4]) -> usize {
        let mut i = 0;
        while i + 8 <= data.len() {
            if &data[i + 4..i + 8] == typ {
                return i;
            }
            let n = u32::from_be_bytes(data[i..i + 4].try_into().unwrap());
            let n = if n == 1 {
                u64::from_be_bytes(data[i + 8..i + 16].try_into().unwrap()) as usize
            } else {
                n as usize
            };
            assert!(n >= 8);
            i += n;
        }
        panic!("Chybí atom {typ:?}")
    }
    #[test]
    fn h264_sit() -> Vysledek<()> {
        let d = tempfile::tempdir()?;
        let c = d.path().join("Žlutý snímek.mp4");
        assert!(umi(Format::H264, 640, 360));
        assert!(!umi(Format::ProRes422Hq, 640, 360));
        let mut v = Video::s_tokem(&c, Format::H264, (640, 360), 30, 85, (2_000_000, 3_000_000))?;
        for i in 0..30 {
            v.pridej(&vec![
                [(60 + i * 4) * 257, 135 * 257, 205 * 257, 65535];
                640 * 360
            ])?;
        }
        assert!(!c.exists());
        thread::spawn(move || v.dokonci()).join().unwrap()?;
        let data = fs::read(&c)?;
        assert!(pozice(&data, b"moov") < pozice(&data, b"mdat"));
        let info = info_videa(&c)?;
        assert_eq!((info.sirka, info.vyska, info.snimku), (640, 360, 30));
        assert!((info.fps - 30.).abs() < 0.01);
        assert_eq!(info.kodek, "avc1");
        let (w, h, p) = snimek_videa(&c, 29)?;
        assert_eq!((w, h), (640, 360));
        for (a, b) in p[180 * 640 + 320].into_iter().zip([176, 135, 205, 255]) {
            assert!(a.abs_diff(b) <= 5, "{a} {b}")
        }
        assert!(snimek_videa(&c, 30).is_err());
        assert!(Video::novy(&c, Format::H264, 640, 360, 30, 85).is_err());
        Ok(())
    }
    #[test]
    fn zruseni() -> Vysledek<()> {
        let d = tempfile::tempdir()?;
        let c = d.path().join("test.mp4");
        let stop = AtomicBool::new(true);
        let snimek = vec![[0; 4]; 640 * 360];
        let novy = || Video::novy(&c, Format::H264, 640, 360, 30, 85);
        let mut v = novy()?;
        assert!(v.pridej_se_stop(&snimek, &stop).is_err());
        drop(v);
        let mut v = novy()?;
        v.pridej(&snimek)?;
        assert!(v.dokonci_se_stop(&stop, &mut false).is_err());
        assert_eq!(fs::read_dir(d.path())?.count(), 0);
        let mut v = novy()?;
        v.pridej(&snimek)?;
        fs::write(&c, b"original")?;
        let err = v.dokonci().unwrap_err().to_string();
        assert_eq!(fs::read(&c)?, b"original");
        let soubory = fs::read_dir(d.path())?.collect::<Result<Vec<_>, _>>()?;
        assert_eq!(soubory.len(), 2);
        let tmp = soubory.iter().map(|s| s.path()).find(|p| *p != c).unwrap();
        assert!(err.contains(&tmp.display().to_string()));
        assert!(fs::metadata(tmp)?.len() > 0);
        Ok(())
    }
}
