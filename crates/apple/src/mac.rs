//! Obrazové a video služby macOS.
use half::f16;
use jadro::{Chyba, Format, Jazyk, Metadata, Obraz, VolbyRaw, Vysledek, je_raw};
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

use std::sync::atomic::{AtomicBool, Ordering};
type Kontrola = extern "C" fn(*const c_void) -> bool;
extern "C" fn zruseno(stop: *const c_void) -> bool {
    // Swift kontroluje příznak jen během synchronního volání.
    unsafe { &*stop.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}
#[test]
fn kontrola_zruseni() {
    let stop = AtomicBool::new(false);
    let p = (&raw const stop).cast();
    assert!(!zruseno(p));
    stop.store(true, Ordering::Relaxed);
    assert!(zruseno(p));
}
type Text = *mut c_char;
type Alokuj = extern "C" fn(*mut c_void, u32, u32) -> *mut c_void;
pub type SnimekVidea = (u32, u32, Vec<[u8; 4]>);

pub fn uvolni() {
    unsafe { tl_uvolni() }
}

unsafe extern "C" {
    fn tl_uvolni();
    fn tl_stahni(c: *const c_char) -> Text;
    fn tl_jazyk(anglicky: bool);
    fn tl_system_cesky() -> bool;
    fn tl_meta(c: *const c_char, rozmery: *mut u32, cisla: *mut f64, texty: *mut Text) -> Text;
    fn tl_dekoder(c: *const c_char, verze: *mut Text, hodnoty: *mut f32) -> Text;
    fn tl_nahled(c: *const c_char, max: u32, stav: *mut c_void, alokuj: Alokuj) -> Text;
    fn tl_nacti(
        c: *const c_char,
        raw: bool,
        max: u32,
        verze: *const c_char,
        hodnoty: *const f32,
        stav: *mut c_void,
        alokuj: Alokuj,
    ) -> Text;
    fn tl_uloz(c: *const c_char, w: u32, h: u32, rgba: *const u16, kvalita: u8, tiff: bool)
    -> Text;
    fn tl_umi(druh: u32, w: u32, h: u32) -> bool;
    fn tl_video(
        c: *const c_char,
        druh: u32,
        w: u32,
        h: u32,
        fps: u32,
        kvalita: u8,
        tok: u32,
        mez_toku: u32,
        stav: *mut *mut c_void,
    ) -> Text;
    fn tl_pridej(
        stav: *mut c_void,
        rgba: *const u16,
        stop: *const c_void,
        kontrola: Kontrola,
    ) -> Text;
    fn tl_dokonci(stav: *mut c_void, stop: *const c_void, kontrola: Kontrola) -> Text;
    fn tl_zrus(stav: *mut c_void);
    fn tl_info(c: *const c_char, cisla: *mut u32, fps: *mut f64, kodek: *mut u32) -> Text;
    fn tl_snimek(c: *const c_char, index: u32, stav: *mut c_void, alokuj: Alokuj) -> Text;
}

/// Jazyk zpráv, které vznikají ve Swiftu.
pub fn nastav_jazyk(j: Jazyk) {
    unsafe { tl_jazyk(j == Jazyk::Anglictina) }
}
/// Čeština pro češtinu a slovenštinu, jinak angličtina.
pub fn jazyk_systemu() -> Jazyk {
    if unsafe { tl_system_cesky() } {
        Jazyk::Cestina
    } else {
        Jazyk::Anglictina
    }
}

fn retezec(s: &[u8]) -> Vysledek<CString> {
    CString::new(s).map_err(|_| {
        jadro::t!(
            "Cesta nebo název obsahuje nulový znak.",
            "The path or name contains a null character."
        )
        .into()
    })
}

fn cesta(c: &Path) -> Vysledek<CString> {
    retezec(c.as_os_str().as_bytes())
}

fn vezmi_text(p: Text) -> Option<String> {
    let p = NonNull::new(p)?;
    // Swift předává ukončený řetězec vlastněný volajícím a vyhrazený přes strdup.
    unsafe {
        let s = CStr::from_ptr(p.as_ptr()).to_string_lossy().into_owned();
        libc::free(p.as_ptr().cast());
        Some(s)
    }
}

fn vysledek(p: Text) -> Vysledek<()> {
    vezmi_text(p).map_or(Ok(()), |s| Err(s.into()))
}

fn cteni(p: Text, c: &Path) -> Vysledek<()> {
    vezmi_text(p).map_or(Ok(()), |duvod| {
        Err(Chyba::Soubor {
            cesta: c.display().to_string(),
            duvod,
        })
    })
}

/// `false`, když soubor není v iCloudu nebo ho systém odmítl stáhnout.
pub(crate) fn stahni_z_icloudu(c: &Path) -> bool {
    cesta(c).is_ok_and(|a| vysledek(unsafe { tl_stahni(a.as_ptr()) }).is_ok())
}

pub fn metadata(c: &Path) -> Vysledek<Metadata> {
    crate::pockej_na_soubor(c)?;
    let adresa = cesta(c)?;
    let mut rozmery = [0; 2];
    let mut cisla = [f64::NAN; 5];
    let mut texty = [null_mut(); 2];
    cteni(
        unsafe {
            tl_meta(
                adresa.as_ptr(),
                rozmery.as_mut_ptr(),
                cisla.as_mut_ptr(),
                texty.as_mut_ptr(),
            )
        },
        c,
    )?;
    let [zaverka, clona, iso, korekce, cas] = cisla.map(|v| v.is_finite().then_some(v));
    let [fotoaparat, objektiv] = texty.map(|p| {
        // Fotoaparáty text často doplňují mezerami nebo nulami.
        vezmi_text(p)
            .unwrap_or_default()
            .trim_matches(|c: char| c.is_whitespace() || c.is_control())
            .to_owned()
    });
    Ok(Metadata {
        sirka: rozmery[0],
        vyska: rozmery[1],
        cas,
        zaverka,
        clona,
        iso,
        korekce,
        fotoaparat,
        objektiv,
    })
}

/// Nastavení, se kterým by se tento RAW vyvolal. `None` u JPG a dalších rastrů.
pub fn volby_raw(c: &Path) -> Vysledek<Option<VolbyRaw>> {
    if !je_raw(c) {
        metadata(c)?;
        return Ok(None);
    }
    crate::pockej_na_soubor(c)?;
    let adresa = cesta(c)?;
    let mut verze = null_mut();
    let mut h = [0f32; 3];
    cteni(
        unsafe { tl_dekoder(adresa.as_ptr(), &mut verze, h.as_mut_ptr()) },
        c,
    )?;
    Ok(vezmi_text(verze).map(|dekoder| VolbyRaw {
        dekoder,
        teplota: h[0],
        odstin: h[1],
        zaklad: h[2],
    }))
}

/// Rychlý náhled v sRGB. U RAW je to obrázek vložený fotoaparátem.
pub fn nahled(c: &Path, max_strana: u32) -> Vysledek<(u32, u32, Vec<[u8; 4]>)> {
    crate::pockej_na_soubor(c)?;
    let adresa = cesta(c)?;
    let mut v: SnimekVidea = (0, 0, Vec::new());
    let stav = std::ptr::from_mut(&mut v).cast();
    cteni(
        unsafe { tl_nahled(adresa.as_ptr(), max_strana, stav, alokuj::<u8>) },
        c,
    )?;
    v.2.iter_mut().for_each(|p| p[3] = 255);
    Ok(v)
}

fn pocet(w: u32, h: u32) -> Vysledek<usize> {
    (w as usize)
        .checked_mul(h as usize)
        .filter(|&n| n > 0 && n <= isize::MAX as usize / 8)
        .ok_or_else(|| jadro::t!("Neplatné rozměry obrazu.", "Invalid image dimensions.").into())
}

extern "C" fn alokuj<T: Copy + Default>(stav: *mut c_void, w: u32, h: u32) -> *mut c_void {
    // Můstek volá funkci synchronně a předá ukazatel na výstup s odpovídajícím typem.
    let vystup = unsafe { &mut *stav.cast::<(u32, u32, Vec<[T; 4]>)>() };
    let Ok(n) = pocet(w, h) else {
        return null_mut();
    };
    if vystup.2.try_reserve_exact(n).is_err() {
        return null_mut();
    }
    vystup.0 = w;
    vystup.1 = h;
    vystup.2.resize(n, [T::default(); 4]);
    vystup.2.as_mut_ptr().cast()
}

pub fn nacti(c: &Path, max_strana: Option<u32>, raw: Option<&VolbyRaw>) -> Vysledek<Obraz> {
    crate::pockej_na_soubor(c)?;
    let adresa = cesta(c)?;
    let verze = raw.map(|r| retezec(r.dekoder.as_bytes())).transpose()?;
    let hodnoty = raw.map(|r| [r.teplota, r.odstin, r.zaklad]);
    let mut vystup: (u32, u32, Vec<[f16; 4]>) = (0, 0, Vec::new());
    cteni(
        unsafe {
            tl_nacti(
                adresa.as_ptr(),
                je_raw(c),
                max_strana.unwrap_or(0),
                verze.as_ref().map_or(null(), |s| s.as_ptr()),
                hodnoty.as_ref().map_or(null(), |h| h.as_ptr()),
                std::ptr::from_mut(&mut vystup).cast(),
                alokuj::<f16>,
            )
        },
        c,
    )?;
    Ok(Obraz::novy(vystup.0, vystup.1, vystup.2))
}

fn over_data(n: usize, rgba: &[[u16; 4]]) -> Vysledek<()> {
    if rgba.len() != n {
        return Err(jadro::t!(
            "Počet pixelů nesouhlasí s rozměry obrazu.",
            "The pixel count doesn’t match the image dimensions."
        )
        .into());
    }
    Ok(())
}

fn uloz(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]], kvalita: u8, tiff: bool) -> Vysledek<()> {
    over_data(pocet(w, h)?, rgba)?;
    let adresa = cesta(c)?;
    vysledek(unsafe {
        tl_uloz(
            adresa.as_ptr(),
            w,
            h,
            rgba.as_ptr().cast(),
            kvalita.clamp(1, 100),
            tiff,
        )
    })
}

pub fn uloz_jpg(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]], kvalita: u8) -> Vysledek<()> {
    uloz(c, w, h, rgba, kvalita, false)
}

pub fn uloz_tiff(c: &Path, w: u32, h: u32, rgba: &[[u16; 4]]) -> Vysledek<()> {
    uloz(c, w, h, rgba, 100, true)
}

fn druh(format: Format) -> Option<u32> {
    match format {
        Format::H264 => Some(0),
        Format::Hevc10 => Some(1),
        Format::ProRes422Hq => Some(2),
        _ => None,
    }
}

pub fn umi(format: Format, w: u32, h: u32) -> bool {
    druh(format).is_some_and(|f| unsafe { tl_umi(f, w, h) })
}

pub struct Video {
    stav: NonNull<c_void>,
    pocet: usize,
}

// Zapisovač lze přesunout na jiné vlákno. Přístup k němu je výhradní.
unsafe impl Send for Video {}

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
        (tok, mez_toku): (u32, u32),
    ) -> Vysledek<Self> {
        let n = pocet(w, h)?;
        let druh = druh(format).ok_or(jadro::t!(
            "Tento formát není video.",
            "This isn’t a video format."
        ))?;
        let adresa = cesta(c)?;
        let mut stav = null_mut();
        vysledek(unsafe {
            tl_video(
                adresa.as_ptr(),
                druh,
                w,
                h,
                fps,
                kvalita.clamp(1, 100),
                tok,
                mez_toku,
                &mut stav,
            )
        })?;
        let stav = NonNull::new(stav).ok_or(jadro::t!(
            "Zapisovač videa se nepodařilo otevřít.",
            "Couldn’t open the video writer."
        ))?;
        Ok(Self { stav, pocet: n })
    }

    pub fn pridej(&mut self, rgba: &[[u16; 4]]) -> Vysledek<()> {
        self.pridej_se_stop(rgba, &AtomicBool::new(false))
    }
    pub fn pridej_se_stop(&mut self, rgba: &[[u16; 4]], stop: &AtomicBool) -> Vysledek<()> {
        over_data(self.pocet, rgba)?;
        vysledek(unsafe {
            tl_pridej(
                self.stav.as_ptr(),
                rgba.as_ptr().cast(),
                std::ptr::from_ref(stop).cast(),
                zruseno,
            )
        })
    }

    pub fn dokonci(self) -> Vysledek<()> {
        self.dokonci_se_stop(&AtomicBool::new(false), &mut false)
            .map(|_| ())
    }
    pub fn dokonci_se_stop(self, stop: &AtomicBool, zachovano: &mut bool) -> Vysledek<bool> {
        *zachovano = false;
        vysledek(unsafe {
            tl_dokonci(self.stav.as_ptr(), std::ptr::from_ref(stop).cast(), zruseno)
        })
        .map(|()| false)
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        unsafe { tl_zrus(self.stav.as_ptr()) }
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

pub fn info_videa(c: &Path) -> Vysledek<InfoVidea> {
    let adresa = cesta(c)?;
    let mut rozmery = [0; 3];
    let mut fps = 0.;
    let mut kodek = 0_u32;
    cteni(
        unsafe { tl_info(adresa.as_ptr(), rozmery.as_mut_ptr(), &mut fps, &mut kodek) },
        c,
    )?;
    Ok(InfoVidea {
        sirka: rozmery[0],
        vyska: rozmery[1],
        snimku: rozmery[2],
        fps,
        kodek: String::from_utf8_lossy(&kodek.to_be_bytes()).into_owned(),
    })
}

pub fn snimek_videa(c: &Path, index: u32) -> Vysledek<SnimekVidea> {
    let adresa = cesta(c)?;
    let mut vystup: SnimekVidea = (0, 0, Vec::new());
    cteni(
        unsafe {
            tl_snimek(
                adresa.as_ptr(),
                index,
                std::ptr::from_mut(&mut vystup).cast(),
                alokuj::<u8>,
            )
        },
        c,
    )?;
    Ok(vystup)
}

unsafe extern "C" {
    fn tl_cinnost_zacni() -> NonNull<c_void>;
    fn tl_cinnost_ukonci(cinnost: NonNull<c_void>);
}

#[must_use]
pub struct Cinnost(NonNull<c_void>);

pub fn zacni_cinnost() -> Cinnost {
    Cinnost(unsafe { tl_cinnost_zacni() })
}

// Počítání odkazů i ukončení činnosti ve Foundation smí běžet z libovolného vlákna.
unsafe impl Send for Cinnost {}
unsafe impl Sync for Cinnost {}

impl Drop for Cinnost {
    fn drop(&mut self) {
        unsafe { tl_cinnost_ukonci(self.0) }
    }
}

type Budik = Box<dyn Fn() + Send>;
static OTEVRENE: std::sync::Mutex<(Vec<std::path::PathBuf>, Option<Budik>)> =
    std::sync::Mutex::new((vec![], None));

extern "C" fn prijmi_soubor(c: *const c_char) {
    use std::os::unix::ffi::OsStrExt;
    let mut o = OTEVRENE.lock().unwrap_or_else(|e| e.into_inner());
    if c.is_null() {
        if let Some(budik) = &o.1 {
            budik()
        }
    } else {
        // Swift předává platný řetězec ukončený nulou, platí jen během volání.
        let c = unsafe { std::ffi::CStr::from_ptr(c) };
        o.0.push(std::ffi::OsStr::from_bytes(c.to_bytes()).into());
    }
}

/// Začne přijímat soubory otevřené z Finderu. Volat před spuštěním okna.
pub fn prijimej_soubory() {
    unsafe extern "C" {
        fn tl_prijem_souboru(prijmi: extern "C" fn(*const c_char));
    }
    unsafe { tl_prijem_souboru(prijmi_soubor) }
}

/// Zavolá se po každé dávce souborů, aby se okno překreslilo.
pub fn pri_otevreni(budik: impl Fn() + Send + 'static) {
    OTEVRENE.lock().unwrap_or_else(|e| e.into_inner()).1 = Some(Box::new(budik));
}

pub fn otevrene_soubory() -> Vec<std::path::PathBuf> {
    std::mem::take(&mut OTEVRENE.lock().unwrap_or_else(|e| e.into_inner()).0)
}

#[test]
fn soubory_ze_systemu() {
    let c = c"/tmp/Můj záběr.timelapse";
    let volano = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let v = volano.clone();
    pri_otevreni(move || v.store(true, std::sync::atomic::Ordering::Relaxed));
    prijmi_soubor(c.as_ptr());
    prijmi_soubor(std::ptr::null());
    assert!(volano.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(
        otevrene_soubory(),
        [std::path::PathBuf::from("/tmp/Můj záběr.timelapse")]
    );
    assert!(otevrene_soubory().is_empty());
}

#[test]
fn kontrola_jpeg() {
    unsafe extern "C" {
        fn tl_test_jpeg(c: *const c_char, cely: bool) -> bool;
    }
    let f = tempfile::NamedTempFile::new().unwrap();
    let c = cesta(f.path()).unwrap();
    let over = |cely| unsafe { tl_test_jpeg(c.as_ptr(), cely) };
    let mut b = vec![255, 216, 255, 218, 0, 2];
    b.resize(8192, 0);
    std::fs::write(f.path(), &b).unwrap();
    assert!(!over(false) && !over(true));
    b.extend([255, 217, 0]);
    std::fs::write(f.path(), &b).unwrap();
    assert!(over(false) && over(true));
    b[4] = 255;
    std::fs::write(f.path(), &b).unwrap();
    assert!(over(false) && !over(true));
}

#[test]
fn uvolneni_bez_kontextu() {
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(uvolni);
        }
    });
}
