//! Obrazové a video služby macOS.
use half::f16;
use jadro::{Chyba, Format, Metadata, Obraz, VolbyRaw, Vysledek, je_raw};
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

type Text = *mut c_char;
type Alokuj = extern "C" fn(*mut c_void, u32, u32) -> *mut c_void;
pub type SnimekVidea = (u32, u32, Vec<[u8; 4]>);

unsafe extern "C" {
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
        stav: *mut *mut c_void,
    ) -> Text;
    fn tl_pridej(stav: *mut c_void, rgba: *const u16) -> Text;
    fn tl_dokonci(stav: *mut c_void) -> Text;
    fn tl_zrus(stav: *mut c_void);
    fn tl_info(c: *const c_char, cisla: *mut u32, fps: *mut f64, kodek: *mut u32) -> Text;
    fn tl_snimek(c: *const c_char, index: u32, stav: *mut c_void, alokuj: Alokuj) -> Text;
}

fn retezec(s: &[u8]) -> Vysledek<CString> {
    CString::new(s).map_err(|_| "Cesta nebo název obsahuje nulový znak.".into())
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

pub fn metadata(c: &Path) -> Vysledek<Metadata> {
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
        .ok_or_else(|| "Neplatné rozměry obrazu.".into())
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
        return Err("Počet pixelů nesouhlasí s rozměry obrazu.".into());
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
        let n = pocet(w, h)?;
        let druh = druh(format).ok_or("Tento formát není video.")?;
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
                &mut stav,
            )
        })?;
        let stav = NonNull::new(stav).ok_or("Zapisovač videa se nepodařilo otevřít.")?;
        Ok(Self { stav, pocet: n })
    }

    pub fn pridej(&mut self, rgba: &[[u16; 4]]) -> Vysledek<()> {
        over_data(self.pocet, rgba)?;
        vysledek(unsafe { tl_pridej(self.stav.as_ptr(), rgba.as_ptr().cast()) })
    }

    pub fn dokonci(self) -> Vysledek<()> {
        vysledek(unsafe { tl_dokonci(self.stav.as_ptr()) })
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
