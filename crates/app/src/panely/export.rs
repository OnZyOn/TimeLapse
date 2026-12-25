//! Krok Export: formát, rozměry, umístění a průběh.
use crate::aplikace::Aplikace;
use crate::ikony::{self, Ikona};
use crate::prvky::*;
use crate::soubory::*;
use crate::vzhled::*;
use eframe::egui::{Align2, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2};
use jadro::*;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use stroj::Uloha;

// Při čekání se uživatel může přesunout na jiný snímek. Začátek ukázky zachováme.
#[derive(Clone, Copy)]
enum Ceka {
    Blikani(usize),
    Koder(usize),
    Pohyb(usize, bool),
}

#[derive(Default)]
pub struct Stav {
    pub nazev: Option<String>,
    cil: Option<PathBuf>,
    hotovo: Option<PathBuf>,
    nahrady: Vec<usize>,
    jen_usek: bool,
    ceka: Option<Ceka>,
}
impl Stav {
    pub(crate) fn zrus_cekani(&mut self) {
        self.ceka = None;
    }

    pub(crate) fn ceka_na_blikani(&self) -> bool {
        matches!(self.ceka, Some(Ceka::Blikani(_)))
    }

    /// Výsledek zapíšeme přes uprav(), které ruší čekání jako každá úprava.
    /// Jen tento běh může po zápisu předat svůj požadavek kodéru.
    pub(crate) fn vezmi_blikani(&mut self) -> Option<usize> {
        let Some(Ceka::Blikani(od)) = self.ceka else {
            return None;
        };
        self.ceka = None;
        Some(od)
    }

    pub(crate) fn po_blikani(&mut self, od: Option<usize>, plati: Option<bool>) {
        self.ceka = od.filter(|_| plati == Some(true)).map(Ceka::Koder);
    }

    fn vezmi_pohyb(&mut self) -> Option<(usize, bool)> {
        let Some(Ceka::Pohyb(od, blikani)) = self.ceka else {
            return None;
        };
        self.ceka = None;
        Some((od, blikani))
    }

    pub(crate) fn zrus_cekani_na_pohyb(&mut self) {
        self.vezmi_pohyb();
    }

    fn vezmi_export(&mut self) -> Option<usize> {
        let Some(Ceka::Koder(od)) = self.ceka else {
            return None;
        };
        self.ceka = None;
        Some(od)
    }

    pub fn hotovo(&mut self, c: PathBuf, nahrady: Vec<usize>) {
        if self.cil.as_deref() == Some(&c) {
            self.hotovo = Some(c);
            self.nahrady = nahrady;
            self.cil = None;
        }
    }
}

fn souhrn(nahrady: &[usize]) -> String {
    let n = nahrady.len();
    let mut seznam = nahrady
        .iter()
        .take(6)
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    if n > 6 {
        seznam.push_str(", …");
    }
    jadro::tf!(
        "Nahrazené snímky: {n} ({seznam})",
        "Replaced frames: {n} ({seznam})"
    )
}
#[test]
fn kratky_souhrn() {
    assert!(souhrn(&[12, 40, 41]).ends_with("3 (12, 40, 41)"));
    assert!(souhrn(&[1, 2, 3, 4, 5, 6, 7]).ends_with("7 (1, 2, 3, 4, 5, 6, …)"));
}

fn nastav_cil(e: &mut NastaveniExportu, cil: CilExportu) {
    e.cil = cil;
    if cil != CilExportu::Vlastni {
        e.format = Format::H264;
        e.rucni_rozliseni = false;
        e.rozliseni = if cil == CilExportu::YouTube {
            Rozliseni::K4
        } else {
            Rozliseni::FullHd
        };
        e.fps = 30;
        e.kvalita = 85;
    }
}

fn volby_cile(ui: &mut Ui, e: &mut NastaveniExportu) {
    use CilExportu::*;
    let cile = [
        (Vlastni, jadro::t!("Vlastní", "Custom")),
        (YouTube, "YouTube"),
        (Shorts, "YouTube Shorts"),
        (Reels, "Instagram Reels"),
        (
            Prispevek,
            jadro::t!("Instagram příspěvek 4:5", "Instagram post 4:5"),
        ),
        (Ctverec, jadro::t!("Instagram čtverec", "Instagram square")),
    ];
    let volby = cile.map(|(_, s)| (s.to_owned(), None));
    let k = cile.iter().position(|(c, _)| *c == e.cil).unwrap_or(0);
    if let Some(k) = radek_vyber(
        ui,
        jadro::t!("Pro co to bude", "Where it’s going"),
        &volby[k].0,
        &volby,
    ) {
        nastav_cil(e, cile[k].0);
    }
    e.format = e.format_cile();
    e.rozliseni = e.rozliseni_cile();
    let otoceni = [
        jadro::t!("Bez otočení", "No rotation"),
        jadro::t!("Doprava o 90°", "90° clockwise"),
        "180°",
        jadro::t!("Doleva o 90°", "90° counterclockwise"),
    ]
    .map(|s| (s.to_owned(), None));
    if let Some(k) = radek_vyber(
        ui,
        jadro::t!("Otočení", "Rotation"),
        &otoceni[(e.otoceni % 4) as usize].0,
        &otoceni,
    ) {
        e.otoceni = k as u8;
    }
    if e.cil.pevne_rozmery().is_some() {
        let mut posun = e.posun.clamp(0., 1.) * 100.;
        if posuvnik_id(
            ui,
            "Poloha výřezu",
            jadro::t!("Poloha výřezu", "Crop position"),
            &mut posun,
            Rozsah {
                vychozi: 50.,
                jednotka: "%",
                ..Rozsah::KLADNY
            },
            None,
        ) {
            e.posun = posun / 100.;
        }
    }
}

fn varovani_delky(e: &NastaveniExportu, snimku: usize) -> Option<&'static str> {
    let fps = e.fps.max(1) as usize;
    if e.cil == CilExportu::Shorts && snimku > fps.saturating_mul(180) {
        Some(jadro::t!(
            "YouTube ho vezme jako běžné video.",
            "YouTube will treat it as a regular video."
        ))
    } else if e.cil == CilExportu::Reels
        && !(fps.saturating_mul(3)..=fps.saturating_mul(900)).contains(&snimku)
    {
        Some(jadro::t!(
            "Reels musí trvat 3 sekundy až 15 minut.",
            "Reels must be 3 seconds to 15 minutes long."
        ))
    } else {
        None
    }
}

fn varovani_velikosti(e: &NastaveniExportu, w: u32, h: u32, snimku: usize) -> Option<String> {
    if e.cil != CilExportu::Reels {
        return None;
    }
    let bajty = odhad(e, w, h, snimku);
    (bajty > 300_000_000).then(|| {
        let mb = cislo(bajty as f64 / 1e6, 0);
        jadro::tf!(
            "Soubor bude mít asi {mb} MB, Instagram bere přes rozhraní nejvýš 300 MB.",
            "The file will be about {mb} MB. The Instagram API limit is 300 MB."
        )
    })
}

/// Počet snímků výsledku. Celý export s prolnutím je o prolnuté snímky kratší.
fn pocet_snimku(p: &Projekt, usek: bool, od: usize, e: &NastaveniExportu) -> usize {
    let rozsah = if usek {
        ukazka(p, od, e.fps)
    } else {
        0..p.snimky.len()
    };
    let n = rozsah.filter(|&i| !p.snimky[i].vynechan).count();
    if usek { n } else { n - e.prolnute_snimky(n) }
}

/// Věta pod volbou prolnutí, když je zapnutá. `snimku` je počet před prolnutím.
fn popis_prolnuti(e: &NastaveniExportu, snimku: usize) -> String {
    let fps = e.fps.max(1) as usize;
    let prolnute = e.prolnute_snimky(snimku);
    let veta = jadro::t!(
        "Začátek videa se na konci prolne přes závěr, takže ve smyčce není vidět spoj.",
        "The beginning fades in over the ending, so the loop has no visible seam."
    );
    if prolnute == 0 {
        jadro::t!(
            "Na prolnutí je video moc krátké.",
            "The video is too short to crossfade."
        )
        .to_owned()
    } else if prolnute < fps * usize::from(e.prolnuti) {
        let s = cislo(prolnute as f64 / fps as f64, 1);
        jadro::tf!(
            "{veta} Video je krátké, prolnutí potrvá jen {s} s.",
            "{veta} The video is short, so the crossfade lasts only {s} s."
        )
    } else {
        veta.to_owned()
    }
}

fn formaty() -> [(Format, &'static str, &'static str); 5] {
    [
        (
            Format::H264,
            "H.264",
            jadro::t!(
                "Přehraje ho každé zařízení i web.",
                "Plays on any device and on the web."
            ),
        ),
        (
            Format::Hevc10,
            jadro::t!("HEVC 10 bitů", "10-bit HEVC"),
            jadro::t!(
                "Menší soubor a jemnější přechody na obloze.",
                "Smaller files and smoother gradients in the sky."
            ),
        ),
        (
            Format::ProRes422Hq,
            "ProRes 422 HQ",
            jadro::t!(
                "Velký soubor pro další střih.",
                "Large file for further editing."
            ),
        ),
        (
            Format::Jpg,
            jadro::t!("Sekvence JPG", "JPG sequence"),
            jadro::t!(
                "Složka s jednotlivými snímky.",
                "Folder of individual frames."
            ),
        ),
        (
            Format::Tiff16,
            jadro::t!("Sekvence TIFF 16 bitů", "16-bit TIFF sequence"),
            jadro::t!(
                "Složka snímků v nejvyšší kvalitě.",
                "Folder of full-quality frames."
            ),
        ),
    ]
}
pub const ROZLISENI: [(Rozliseni, &str); 8] = [
    (Rozliseni::Sd, "SD"),
    (Rozliseni::Hd, "720p"),
    (Rozliseni::FullHd, "Full HD"),
    (Rozliseni::Qhd, "1440p"),
    (Rozliseni::K4, "4K"),
    (Rozliseni::K8, "8K"),
    (Rozliseni::K16, "16K"),
    (Rozliseni::Puvodni, "Původní"),
];

fn rozliseni_menu(
    cil: CilExportu,
    windows: bool,
    zvolene: Rozliseni,
) -> Vec<(Rozliseni, &'static str)> {
    use Rozliseni::*;
    ROZLISENI
        .into_iter()
        .filter(|&(r, _)| {
            if windows && cil.pevne_rozmery().is_some() {
                matches!(r, Sd | Hd | FullHd)
            } else {
                (windows || !matches!(r, Sd | Hd | Qhd) || r == zvolene)
                    && (cil != CilExportu::YouTube || !matches!(r, K16 | Puvodni))
            }
        })
        .map(|(r, s)| {
            (
                r,
                if r == Puvodni {
                    jadro::t!(s, "Original")
                } else {
                    s
                },
            )
        })
        .collect()
}

fn mensi_rozliseni(
    e: &NastaveniExportu,
    (w, h): (u32, u32),
    rozmery: impl Fn(&NastaveniExportu) -> Option<(u32, u32)>,
    umi: impl Fn(Format, u32, u32) -> Option<bool>,
) -> Option<Option<(Rozliseni, &'static str)>> {
    let mut mensi: Vec<_> = rozliseni_menu(e.cil, true, e.rozliseni)
        .into_iter()
        .filter_map(|(r, s)| {
            let (a, b) = rozmery(&NastaveniExportu {
                rozliseni: r,
                ..e.clone()
            })?;
            (a <= w && b <= h && (a, b) != (w, h)).then_some((r, s, a, b))
        })
        .collect();
    mensi.sort_by_key(|&(_, _, a, b)| std::cmp::Reverse(u64::from(a) * u64::from(b)));
    mensi.dedup_by_key(|v| (v.2, v.3));
    for (r, s, a, b) in mensi {
        if umi(e.format_cile(), a, b)? {
            return Some(Some((r, s)));
        }
    }
    Some(None)
}

fn automaticke_rozliseni(
    e: &NastaveniExportu,
    (w, h): (u32, u32),
    rozmery: impl Fn(&NastaveniExportu) -> Option<(u32, u32)>,
    umi: impl Fn(Format, u32, u32) -> Option<bool>,
) -> (NastaveniExportu, Option<bool>) {
    let podpora = umi(e.format_cile(), w, h);
    let vychozi = !e.rucni_rozliseni && e.format == Format::H264 && e.rozliseni == Rozliseni::K4;
    if podpora == Some(false) && (e.cil != CilExportu::Vlastni || vychozi) {
        return match mensi_rozliseni(e, (w, h), rozmery, umi) {
            Some(Some((r, _))) => (
                NastaveniExportu {
                    rozliseni: r,
                    ..e.clone()
                },
                Some(true),
            ),
            Some(None) => (e.clone(), Some(false)),
            None => (e.clone(), None),
        };
    }
    (e.clone(), podpora)
}

fn oprava_windows(
    e: &NastaveniExportu,
    (w, h): (u32, u32),
    rozmery: impl Fn(&NastaveniExportu) -> Option<(u32, u32)>,
    umi: impl Fn(Format, u32, u32) -> Option<bool>,
) -> Option<(NastaveniExportu, String)> {
    if matches!(e.format, Format::H264 | Format::ProRes422Hq)
        && e.cil.pevne_rozmery().is_none()
        && umi(Format::Hevc10, w, h)?
    {
        return Some((
            NastaveniExportu {
                format: Format::Hevc10,
                ..e.clone()
            },
            jadro::t!("Přepnout na HEVC", "Switch to HEVC").into(),
        ));
    }
    let (r, s) = mensi_rozliseni(e, (w, h), rozmery, umi)??;
    Some((
        NastaveniExportu {
            rozliseni: r,
            rucni_rozliseni: true,
            ..e.clone()
        },
        jadro::tf!("Zmenšit na {s}", "Reduce to {s}"),
    ))
}

pub fn nazev_formatu(f: Format) -> &'static str {
    formaty().iter().find(|x| x.0 == f).map_or("", |x| x.1)
}
fn pripona(f: Format) -> Option<&'static str> {
    match f {
        Format::H264 | Format::Hevc10 => Some("mp4"),
        Format::ProRes422Hq => Some("mov"),
        Format::Jpg | Format::Tiff16 => None,
    }
}
pub fn ceka_na_export() -> &'static str {
    jadro::t!(
        "Snímek můžete uložit, až skončí probíhající export.",
        "You can save this frame when the current export finishes."
    )
}

fn nazev_exportu(s: &str, format: Format) -> String {
    let s = s.replace(['/', '\\', ':'], "");
    let s = s.trim();
    let zaklad = match (s.rsplit_once('.'), pripona(format)) {
        (Some((jmeno, koncovka)), Some(p)) if koncovka.eq_ignore_ascii_case(p) => jmeno,
        _ => s,
    };
    if jadro::anglicky() && zaklad.trim().trim_start_matches('.').is_empty() {
        "Timelapse".into()
    } else {
        bezpecny_nazev(zaklad)
    }
}

#[cfg(windows)]
pub use crate::windows::{otevri, ukaz_ve_finderu};
#[cfg(unix)]
pub fn ukaz_ve_finderu(p: &Path) {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(p)
        .spawn();
}
#[cfg(unix)]
pub fn otevri(p: &Path) {
    let _ = std::process::Command::new("/usr/bin/open").arg(p).spawn();
}

/// Odhad velikosti v bajtech podle datového toku kodéru. ProRes podle tabulek Applu.
fn odhad(n: &NastaveniExportu, w: u32, h: u32, snimku: usize) -> u64 {
    let tok = n.datovy_tok(w, h);
    if tok != 0 {
        return (tok as f64 * snimku as f64 / (8. * n.fps.max(1) as f64)) as u64;
    }
    let bodu = w as f64 * h as f64;
    let na_snimek = match n.format {
        Format::H264 | Format::Hevc10 => bodu * 0.35 * (n.kvalita as f64 / 85.).powi(2) / 8.,
        Format::ProRes422Hq => bodu * 0.45,
        Format::Jpg => bodu * 0.45 * (n.kvalita as f64 / 85.).powi(2),
        Format::Tiff16 => bodu * 6.,
    };
    (na_snimek * snimku as f64) as u64
}

fn ukazka(p: &Projekt, od: usize, fps: u32) -> std::ops::Range<usize> {
    let konec = (od..p.snimky.len())
        .filter(|&i| !p.snimky[i].vynechan)
        .take(5 * fps.max(1) as usize)
        .last()
        .map_or(od, |i| i + 1);
    od..konec
}
#[test]
fn pet_sekund() {
    let f = Fotka {
        cesta: "a.jpg".into(),
        meta: Default::default(),
    };
    let mut p = Projekt::novy("test", seskup(vec![f; 200], 1).0);
    p.snimky[12].vynechan = true;
    assert_eq!(ukazka(&p, 10, 24), 10..131);
    assert_eq!(ukazka(&p, 190, 30), 190..200);
}

#[cfg(windows)]
fn vychozi_slozka_exportu() -> PathBuf {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut, sync::OnceLock};
    use windows_sys::Win32::UI::Shell::{CSIDL_MYVIDEO, SHGFP_TYPE_CURRENT, SHGetFolderPathW};

    static VIDEA: OnceLock<Option<PathBuf>> = OnceLock::new();
    let videa = VIDEA.get_or_init(|| {
        let mut cesta = [0; 260];
        let stav = unsafe {
            SHGetFolderPathW(
                null_mut(),
                CSIDL_MYVIDEO as i32,
                null_mut(),
                SHGFP_TYPE_CURRENT as u32,
                cesta.as_mut_ptr(),
            )
        };
        let konec = cesta.iter().position(|&znak| znak == 0)?;
        (stav >= 0 && konec > 0).then(|| PathBuf::from(OsString::from_wide(&cesta[..konec])))
    });
    videa
        .as_ref()
        .filter(|p| p.is_dir())
        .cloned()
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
        })
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(not(windows))]
fn vychozi_slozka_exportu() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let f = d.join("Movies");
    if f.is_dir() { f } else { d }
}

pub fn nazev_ukladaneho_snimku(p: &Projekt, i: usize) -> Option<String> {
    let s = p.snimky.get(i)?;
    if s.dopocet == Some(Dopocet::Vlozeny) {
        Some(jadro::tf!(
            "Vytvořený snímek {}.jpg",
            "Created frame {}.jpg",
            i + 1
        ))
    } else {
        Some(jadro::tf!(
            "{} upravený.jpg",
            "{} edited.jpg",
            nazev_slozky(&s.hlavni().cesta)
        ))
    }
}

impl Aplikace {
    pub fn slozka_exportu(&self) -> PathBuf {
        self.nastaveni
            .slozka_exportu
            .clone()
            .filter(|p| p.is_dir())
            .unwrap_or_else(vychozi_slozka_exportu)
    }
    fn cil_exportu(&self) -> Option<PathBuf> {
        let p = self.projekt()?;
        let mut nazev = nazev_exportu(
            self.panel.export.nazev.as_deref().unwrap_or(&p.nazev),
            p.export.format_cile(),
        );
        if self.panel.export.jen_usek {
            nazev.push_str(jadro::t!(" – ukázka", " – sample"));
        }
        Some(volna_cesta(
            &self.slozka_exportu(),
            &nazev,
            pripona(p.export.format_cile()),
        ))
    }
    pub(crate) fn ceka_export(&mut self) {
        if matches!(self.panel.export.ceka, Some(Ceka::Pohyb(..))) {
            if self.projekt().is_some_and(Projekt::chybi_mereni_pohybu) {
                self.zmer_pohyb();
                return;
            }
            if let Some((od, blikani)) = self.panel.export.vezmi_pohyb() {
                if blikani && self.chybi_deflicker() {
                    self.blikani_pred_exportem(od);
                } else {
                    self.exportuj_od(od);
                }
                return;
            }
        }
        if let Some(od) = self.panel.export.vezmi_export() {
            self.exportuj_od(od);
        }
    }
    pub fn exportuj(&mut self) {
        self.exportuj_od(self.pohled.snimek);
    }
    fn exportuj_od(&mut self, od: usize) {
        self.panel.export.zrus_cekani();
        if self.uloha(Uloha::Export).is_some() {
            return;
        }
        if self.cekej_na_pohyb(od, false) {
            return;
        }
        let Some(c) = self.cil_exportu() else { return };
        self.asist.ukaz_navrh = false;
        self.synchronizuj();
        let windows = if cfg!(windows) {
            let Some(p) = self.projekt() else { return };
            let (e, podpora) = self.ucinne_nastaveni(&p.export);
            // Dokud není jasné, co kodér umí, export počká a spustí ho `ceka_export`.
            self.panel.export.ceka = podpora.is_none().then_some(Ceka::Koder(od));
            match podpora {
                Some(true) => {}
                Some(false) => return self.nastav_krok(crate::panely::Krok::Export),
                None => return,
            }
            Some(e)
        } else {
            None
        };
        self.panel.export.hotovo = None;
        self.panel.export.cil = Some(c.clone());
        self.pohled.hraje = None;
        let usek = self.projekt().and_then(|p| {
            self.panel
                .export
                .jen_usek
                .then(|| ukazka(p, od, p.export.fps))
        });
        if let Some(e) = windows {
            self.stroj.exportuj_s_nastavenim(c, usek, e);
        } else {
            self.stroj.exportuj(c, usek);
        }
    }
    fn cekej_na_pohyb(&mut self, od: usize, blikani: bool) -> bool {
        if !self.projekt().is_some_and(Projekt::chybi_mereni_pohybu) {
            return false;
        }
        self.zmer_pohyb();
        self.panel.export.ceka = Some(Ceka::Pohyb(od, blikani));
        true
    }

    fn blikani_pred_exportem(&mut self, od: usize) {
        if !self.cekej_na_pohyb(od, true) && self.deflickeruj() {
            self.panel.export.ceka = Some(Ceka::Blikani(od));
        }
    }

    pub fn uloz_tento_snimek(&mut self) {
        if self.uloha(Uloha::Export).is_some() {
            return;
        }
        let Some(p) = self.projekt() else { return };
        if p.chybi_mereni_pohybu() {
            self.zmer_pohyb();
            self.hlaska(jadro::t!(
                "Po měření pohybu uložte snímek znovu.",
                "Save the frame again after motion measurement."
            ));
            return;
        }
        let i = self.pohled.snimek;
        let Some(nazev) = nazev_ukladaneho_snimku(p, i) else {
            return;
        };
        if let Some(c) = rfd::FileDialog::new()
            .set_title(jadro::t!("Uložit snímek", "Save frame"))
            .set_directory(self.slozka_exportu())
            .set_file_name(nazev)
            .add_filter(
                jadro::t!("Obrázek JPG nebo TIFF", "JPG or TIFF image"),
                &["jpg", "tiff"],
            )
            .save_file()
        {
            self.panel.export.zrus_cekani();
            self.synchronizuj();
            let zbytek = self
                .otevreny
                .as_ref()
                .unwrap()
                .bok
                .zbytek
                .iter()
                .map(|f| f.cesta.clone())
                .collect();
            self.stroj.uloz_snimek_se_zbytkem(i, c, zbytek);
        }
    }

    pub(super) fn panel_export(&mut self, ui: &mut Ui) {
        let Some(p) = self.projekt() else { return };
        let mut e = p.export.clone();
        let pred = e.clone();

        let bezi = self.uloha(Uloha::Export).is_some() || self.panel.export.ceka.is_some();

        if self.panel.export.ceka_na_blikani() {
            self.prubeh_ui(
                ui,
                Uloha::Deflicker,
                jadro::t!("Zrušit odstranění blikání", "Cancel flicker removal"),
            );
            delitko(ui);
        } else if matches!(self.panel.export.ceka, Some(Ceka::Pohyb(..))) {
            if !self.prubeh_ui(
                ui,
                Uloha::Stabilizace,
                jadro::t!("Zrušit měření pohybu", "Cancel motion measurement"),
            ) && Tl::nove(jadro::t!("Zrušit export", "Cancel export"))
                .ukaz(ui)
                .clicked()
            {
                self.panel.export.zrus_cekani();
            }
            delitko(ui);
        } else if matches!(self.panel.export.ceka, Some(Ceka::Koder(_))) {
            if Tl::nove(jadro::t!("Zrušit export", "Cancel export"))
                .sirka(ui.available_width())
                .ukaz(ui)
                .clicked()
            {
                self.panel.export.zrus_cekani();
            }
            delitko(ui);
        } else if self.prubeh_ui(
            ui,
            Uloha::Export,
            jadro::t!("Zrušit export", "Cancel export"),
        ) {
            delitko(ui);
        } else if let Some(c) = self.panel.export.hotovo.clone() {
            zprava(
                ui,
                Ikona::Hotovo,
                HOTOVO,
                &jadro::tf!(
                    "Export je hotový: {}",
                    "Export complete: {}",
                    nazev_souboru(&c)
                ),
            );
            if !self.panel.export.nahrady.is_empty() {
                zprava(
                    ui,
                    Ikona::Varovani,
                    VAROVANI,
                    &souhrn(&self.panel.export.nahrady),
                );
            }
            ui.add_space(8.);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.) / 2.;
                if Tl::nove(if cfg!(windows) {
                    jadro::t!("Zobrazit v Průzkumníku", "Show in File Explorer")
                } else {
                    jadro::t!("Ukázat ve Finderu", "Show in Finder")
                })
                .sirka(w)
                .ukaz(ui)
                .clicked()
                {
                    ukaz_ve_finderu(&c);
                }
                if Tl::nove(jadro::t!("Otevřít", "Open"))
                    .sirka(w)
                    .ukaz(ui)
                    .clicked()
                {
                    otevri(&c);
                }
            });
            delitko(ui);
        }
        ui.add_enabled_ui(!bezi, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            nadpis(ui, "Video");
            let rozmery = |e: &NastaveniExportu| self.stroj.rozmery_exportu(e);
            use CilExportu::*;
            volby_cile(ui, &mut e);
            let formaty = formaty();
            let formaty: Vec<_> = formaty[..match e.cil { Vlastni => 5, YouTube => 2, _ => 1 }]
                .iter()
                .filter(|(f, _, _)| !cfg!(windows) || *f != Format::ProRes422Hq)
                .collect();
            if formaty.len() > 1 {
                let volby: Vec<_> = formaty.iter().map(|(_, s, _)| ((*s).to_owned(), None)).collect();
                if let Some(k) = radek_vyber(
                    ui,
                    jadro::t!("Formát", "Format"),
                    nazev_formatu(e.format),
                    &volby,
                ) {
                    e.format = formaty[k].0;
                }
            }
            if e.cil.pevne_rozmery().is_none() {
                let rozliseni = rozliseni_menu(e.cil, cfg!(windows), e.rozliseni);
                let aktualni = if cfg!(windows) {
                    self.ucinne_nastaveni(&e).0.rozliseni
                } else {
                    e.rozliseni
                };
                let volby: Vec<_> = rozliseni
                    .iter()
                    .map(|(r, s)| {
                        let q = NastaveniExportu {
                            rozliseni: *r,
                            ..e.clone()
                        };
                        let s =
                            rozmery(&q).map_or((*s).to_owned(), |(w, h)| format!("{s} ({w} × {h})"));
                        (s, None)
                    })
                    .collect();
                let k = rozliseni
                    .iter()
                    .position(|x| x.0 == aktualni)
                    .unwrap_or(0);
                if let Some(k) = radek_vyber(
                    ui,
                    jadro::t!("Rozlišení", "Resolution"),
                    &volby[k].0,
                    &volby,
                ) {
                    e.rozliseni = rozliseni[k].0;
                    if cfg!(windows) {
                        e.rucni_rozliseni = true;
                    }
                }
            }
            let (mut ucinne, podpora) = self.ucinne_nastaveni(&e);
            if let Some((w, h)) = rozmery(&ucinne) {
                if podpora == Some(false) {
                    let d = if !cfg!(windows) && e.rozliseni == Rozliseni::K16
                        && matches!(e.format, Format::H264 | Format::Hevc10)
                    {
                        jadro::t!("16K umí jen ProRes.", "16K needs ProRes.").to_owned()
                    } else if cfg!(windows) {
                        jadro::tf!(
                            "Kodér v tomto počítači neumí {} v rozlišení {w} × {h}.",
                            "This PC can’t encode {} at {w} × {h}.",
                            nazev_formatu(e.format)
                        )
                    } else {
                        jadro::tf!(
                            "Kodér v tomto Macu neumí {} v rozlišení {w} × {h}.",
                            "This Mac can’t encode {} at {w} × {h}.",
                            nazev_formatu(e.format)
                        )
                    };
                    ui.add_space(4.);
                    zprava(ui, Ikona::Varovani, CHYBA, &d);
                    ui.add_space(4.);
                    if cfg!(windows) {
                        if let Some((n, popis)) = oprava_windows(&ucinne, (w, h), rozmery, |f, w, h| self.podpora_exportu(f, w, h))
                            && Tl::nove(&popis).sirka(ui.available_width()).ukaz(ui).clicked()
                        {
                            e = n;
                            ucinne = e.clone();
                        }
                    } else {
                        let oprava = match e.format {
                            Format::H264 if e.cil.pevne_rozmery().is_none() && w.max(h) <= 8192
                                && self.podpora_exportu(Format::Hevc10, w, h) != Some(false) =>
                            {
                                Some((Format::Hevc10, jadro::t!("Přepnout na HEVC", "Switch to HEVC")))
                            }
                            Format::H264 | Format::Hevc10 if e.cil == Vlastni => Some((
                                Format::ProRes422Hq,
                                jadro::t!("Přepnout na ProRes", "Switch to ProRes"),
                            )),
                            _ => None,
                        };
                        if let Some((f, popis)) = oprava
                            && Tl::nove(popis).sirka(ui.available_width()).ukaz(ui).clicked()
                        {
                            e.format = f;
                            ucinne.format = f;
                        }
                    }
                    ui.add_space(4.);
                } else if podpora.is_none() {
                    ui.label(jadro::t!("Ověřuje se podpora kodéru…", "Checking encoder support…"));
                }
            }
            if ucinne.rozliseni == Rozliseni::K16 && stroj::ram() < 16 << 30 {
                zprava(ui, Ikona::Varovani, VAROVANI, jadro::t!(
                    "S méně než 16 GB paměti bude export ve 16K pomalý.",
                    "16K export will be slow with less than 16 GB of memory."
                ));
            }
            let fps: &[u32] = if e.cil.instagram() {
                &[24, 25, 30, 60]
            } else {
                &[24, 25, 30, 50, 60]
            };
            let video = pripona(e.format).is_some();
            let volby: Vec<_> = fps
                .iter()
                .map(|f| {
                    (
                        jadro::tf!("{f} snímků za sekundu", "{f} frames per second"),
                        None,
                    )
                })
                .collect();
            let rychlost = ui.add_enabled_ui(video, |ui| {
                radek_vyber(
                    ui,
                    jadro::t!("Rychlost", "Frame rate"),
                    &jadro::tf!("{} snímků za sekundu", "{} frames per second", e.fps),
                    &volby,
                )
            });
            if let Some(k) = rychlost.inner {
                e.fps = fps[k];
            }
            if e.cil == Vlastni {
                ui.add_enabled_ui(
                    !matches!(e.format, Format::ProRes422Hq | Format::Tiff16),
                    |ui| {
                        let mut q = e.kvalita as f32;
                        if posuvnik_id(
                            ui,
                            "Kvalita",
                            jadro::t!("Kvalita", "Quality"),
                            &mut q,
                            Rozsah {
                                od: 1.,
                                vychozi: 85.,
                                jednotka: jadro::t!("\u{a0}%", "%"),
                                ..Rozsah::KLADNY
                            },
                            None,
                        ) {
                            e.kvalita = q as u8;
                        }
                    },
                );
            }
            let mut r = e.rozmazani as f32;
            if posuvnik_id(
                ui,
                "Rozmazání",
                jadro::t!("Rozmazání", "Motion blur"),
                &mut r,
                Rozsah {
                    od: 1.,
                    do_: 9.,
                    vychozi: 1.,
                    jednotka: jadro::t!("\u{a0}sn.", "\u{a0}f"),
                    ..Rozsah::KLADNY
                },
                None,
            ) {
                e.rozmazani = r as u8;
            }
            let popis = formaty.iter().find(|x| x.0 == e.format).map_or("", |x| x.2);
            odstavec(
                ui,
                if e.rozmazani > 1 {
                    jadro::tf!(
                        "{popis} Každý snímek se prolne s okolními, pohyb bude měkčí.",
                        "{popis} Blends neighboring frames for smoother motion."
                    )
                } else {
                    popis.to_owned()
                },
            );
            ui.add_enabled_ui(!self.panel.export.jen_usek, |ui| {
                let mut zapnuto = e.prolnuti > 0;
                if vypinac(
                    ui,
                    jadro::t!("Prolnutí konce se začátkem", "Loop crossfade"),
                    &mut zapnuto,
                )
                .changed()
                {
                    e.prolnuti = if zapnuto { 3 } else { 0 };
                }
                if e.prolnuti > 0 {
                    let mut s = e.prolnuti as f32;
                    if posuvnik_id(
                        ui,
                        "Délka prolnutí",
                        jadro::t!("Délka prolnutí", "Fade length"),
                        &mut s,
                        Rozsah {
                            od: 1.,
                            do_: 30.,
                            vychozi: 3.,
                            jednotka: "\u{a0}s",
                            ..Rozsah::KLADNY
                        },
                        None,
                    ) {
                        e.prolnuti = s.round() as u8;
                    }
                    let popis = if self.panel.export.jen_usek {
                        jadro::t!(
                            "Ukázka úseku se neprolíná.",
                            "A segment is exported without the crossfade."
                        )
                        .to_owned()
                    } else {
                        let p = self.projekt().unwrap();
                        let snimku = p.snimky.iter().filter(|s| !s.vynechan).count();
                        popis_prolnuti(&e, snimku)
                    };
                    odstavec(ui, popis);
                }
            });

            delitko(ui);
            nadpis(ui, jadro::t!("Výsledek", "Output"));
            ui.push_id("jen_usek", |ui| {
                vypinac(
                    ui,
                    jadro::t!("Jen úsek", "Segment only"),
                    &mut self.panel.export.jen_usek,
                )
            });
            if self.panel.export.jen_usek {
                odstavec(
                    ui,
                    jadro::t!(
                        "Až 5 sekund od aktuálního snímku.",
                        "Up to 5 seconds from the current frame."
                    )
                    .to_owned(),
                );
            }
            let p = self.projekt().unwrap();
            let snimku = pocet_snimku(p, self.panel.export.jen_usek, self.pohled.snimek, &e);
            if let Some((w, h)) = self.stroj.rozmery_exportu(&ucinne) {
                let puvodni = NastaveniExportu {
                    rozliseni: Rozliseni::Puvodni,
                    format: Format::Tiff16,
                    ..e.clone()
                };
                if matches!(ucinne.rozliseni, Rozliseni::K8 | Rozliseni::K16)
                    && let Some((a, b)) = self.stroj.rozmery_exportu(&puvodni)
                    && w.max(h) > a.max(b)
                {
                    odstavec(ui, jadro::tf!(
                        "Fotky mají {a}\u{a0}×\u{a0}{b}, obraz se zvětší na {w}\u{a0}×\u{a0}{h}. Detaily nepřibudou.",
                        "Photos are {a}\u{a0}×\u{a0}{b}. The picture will be enlarged to {w}\u{a0}×\u{a0}{h}. This adds no detail."
                    ));
                    ui.add_space(6.);
                }
                if e.cil != Vlastni {
                    let delka = trvani(snimku as f64 / e.fps.max(1) as f64);
                    odstavec(ui, jadro::tf!("Video bude mít {w} × {h} px a potrvá {delka}.",
                        "The video will be {w} × {h} px and last {delka}."));
                    if let Some(varovani) = varovani_delky(&e, snimku) {
                        zprava(ui, Ikona::Varovani, VAROVANI, varovani);
                    }
                    if let Some(varovani) = varovani_velikosti(&e, w, h, snimku) {
                        zprava(ui, Ikona::Varovani, VAROVANI, &varovani);
                    }
                } else {
                    udaj(
                        ui,
                        jadro::t!("Rozměry", "Dimensions"),
                        &format!("{w} × {h}"),
                    );
                    if video {
                        udaj(
                            ui,
                            jadro::t!("Délka", "Duration"),
                            &trvani(snimku as f64 / e.fps.max(1) as f64),
                        );
                    }
                }
                udaj(ui, jadro::t!("Snímků", "Frames"), &cislo(snimku as f64, 0));
                udaj(
                    ui,
                    jadro::t!("Velikost asi", "Est. size"),
                    &velikost(odhad(&e, w, h, snimku)),
                );
            }

            delitko(ui);
            nadpis(ui, jadro::t!("Umístění", "Location"));
            let mut nazev = self
                .panel
                .export
                .nazev
                .clone()
                .or_else(|| self.projekt().map(|p| p.nazev.clone()))
                .unwrap_or_default();
            if pole(
                ui,
                jadro::t!("Název výsledku", "Output name"),
                &mut nazev,
                jadro::t!("Název", "Name"),
                1,
            )
            .changed()
            {
                self.panel.export.nazev = Some(nazev);
            }
            ui.add_space(8.);
            let slozka = self.slozka_exportu();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), RADEK), Sense::hover());
            let q = ui.painter();
            ikony::kresli(
                q,
                ikony::stred(Rect::from_center_size(
                    pos2(r.left() + 10., r.center().y),
                    vec2(20., 20.),
                )),
                Ikona::Slozka,
                TEXT2,
            );
            text_do(
                q,
                pos2(r.left() + 28., r.center().y),
                Align2::LEFT_CENTER,
                &if cfg!(windows) {
                    slozka.file_name().unwrap_or(slozka.as_os_str()).to_string_lossy().into_owned()
                } else {
                    nazev_souboru(&slozka).replace("Movies", jadro::t!("Filmy", "Movies"))
                },
                zaklad(),
                TEXT,
                r.width() - 120.,
            );
            let mut u = ui.new_child(
                eframe::egui::UiBuilder::new()
                    .id_salt("zmenit")
                    .max_rect(Rect::from_min_max(pos2(r.right() - 84., r.top()), r.max)),
            );
            if Tl::nove(jadro::t!("Změnit…", "Change…"))
                .sirka(84.)
                .ukaz(&mut u)
                .clicked()
                && let Some(d) = rfd::FileDialog::new()
                    .set_title(jadro::t!("Kam uložit výsledek", "Choose export location"))
                    .set_directory(&slozka)
                    .pick_folder()
            {
                self.nastaveni.slozka_exportu = Some(d);
                self.nastaveni.uloz(&self.prostredi);
            }
            if let Some(c) = self.cil_exportu() {
                ui.add_space(4.);
                odstavec(
                    ui,
                    jadro::tf!(
                        "Vznikne {} „{}“. Existující soubor se nikdy nepřepíše.",
                        "Creates a {} named “{}”. Existing files are never overwritten.",
                        if video {
                            jadro::t!("soubor", "file")
                        } else {
                            jadro::t!("složka", "folder")
                        },
                        nazev_souboru(&c)
                    ),
                );
            }
        });
        delitko(ui);
        nadpis(ui, jadro::t!("Jediný snímek", "Single frame"));
        let w = ui.available_width();
        if Tl::nove(jadro::t!("Uložit tento snímek…", "Save this frame…"))
            .povoleno(!bezi)
            .ikona(Ikona::Stahnout)
            .sirka(w)
            .ukaz(ui)
            .on_disabled_hover_text(ceka_na_export())
            .clicked()
        {
            self.uloz_tento_snimek();
        }
        ui.add_space(8.);
        odstavec(
            ui,
            jadro::t!(
                "V plném rozlišení jako JPG nebo TIFF, podle zvolené přípony.",
                "Saves at full resolution as JPG or TIFF, based on the file extension."
            ),
        );
        if e != pred {
            self.uprav(|p| p.export = e);
        }
    }

    fn ucinne_nastaveni(&self, e: &NastaveniExportu) -> (NastaveniExportu, Option<bool>) {
        let rozmery = |n: &NastaveniExportu| self.stroj.rozmery_exportu(n);
        let umi = |f, w, h| self.podpora_exportu(f, w, h);
        let Some((w, h)) = rozmery(e) else {
            return (e.clone(), None);
        };
        if cfg!(windows) {
            automaticke_rozliseni(e, (w, h), rozmery, umi)
        } else {
            (e.clone(), umi(e.format_cile(), w, h))
        }
    }

    fn podpora_exportu(&self, f: Format, w: u32, h: u32) -> Option<bool> {
        match f {
            Format::H264 if w.min(h) > 4320 || u64::from(w) * u64::from(h) > 7680 * 4320 => {
                Some(false)
            }
            Format::Hevc10 if w.max(h) > 8192 => Some(false),
            _ => self.umi.umi(&self.ctx, f, w, h),
        }
    }

    pub(super) fn nabidnout_blikani(&self) -> bool {
        self.panel.export.ceka.is_none()
            && self.uloha(Uloha::Export).is_none()
            && self.chybi_deflicker()
    }

    pub(super) fn pata_exportu(&mut self, ui: &mut Ui, oba: bool) {
        let Some(p) = self.projekt() else { return };
        let (e, podpora) = self.ucinne_nastaveni(&p.export);
        let snimku = pocet_snimku(p, self.panel.export.jen_usek, self.pohled.snimek, &e);
        let umi = snimku > 0 && podpora == Some(true);
        let bezi = self.uloha(Uloha::Export);
        let povoleno = umi && bezi.is_none() && self.panel.export.ceka.is_none();
        let popis = match &bezi {
            None if oba => jadro::t!(
                "Odstranit blikání a exportovat",
                "Remove flicker and export"
            )
            .into(),
            Some(q) => jadro::tf!(
                "Exportuje se… {}\u{a0}%",
                "Exporting… {}%",
                (q.podil() * 100.).floor()
            ),
            None if p.chybi_mereni_pohybu() => {
                jadro::t!("Změřit pohyb a exportovat", "Measure motion and export").into()
            }
            None if pripona(e.format_cile()).is_some() => {
                jadro::t!("Exportovat video", "Export video").into()
            }
            None => jadro::t!("Exportovat snímky", "Export frames").into(),
        };
        let w = ui.available_width();
        let o = Tl::hlavni(&popis)
            .ikona(Ikona::Export)
            .vyska(36.)
            .sirka(w)
            .povoleno(povoleno && (!oba || self.uloha(Uloha::Deflicker).is_none()))
            .ukaz(ui);
        o.widget_info(|| WidgetInfo::labeled(Role::Button, o.enabled(), &popis));
        if o.clicked() {
            if oba {
                self.blikani_pred_exportem(self.pohled.snimek);
            } else {
                self.exportuj();
            }
        }
        if oba
            && Tl::nove(jadro::t!(
                "Exportovat bez odstranění blikání",
                "Export without removing flicker"
            ))
            .druh(Druh::Tiche)
            .sirka(w)
            .vyska(36.)
            .povoleno(povoleno)
            .ukaz(ui)
            .clicked()
        {
            self.exportuj();
        }
    }
}

#[test]
fn jmeno_bez_dvojite_pripony() {
    assert_eq!(nazev_exportu(r" ../Zá\pad.Mp4 ", Format::H264), "Západ");
    assert_eq!(nazev_exportu("A.mov", Format::ProRes422Hq), "A");
    assert_eq!(nazev_exportu("A.mov", Format::Hevc10), "A.mov");
    assert_eq!(nazev_exportu(".../", Format::Jpg), "Časosběr");
}

#[test]
fn cile_a_varovani_exportu() {
    let mut e = NastaveniExportu {
        format: Format::Tiff16,
        otoceni: 1,
        ..Default::default()
    };
    nastav_cil(&mut e, CilExportu::YouTube);
    assert_eq!(
        (e.format, e.rozliseni, e.fps, e.otoceni),
        (Format::H264, Rozliseni::K4, 30, 1)
    );
    e.format = Format::Hevc10;
    assert_eq!(e.format_cile(), Format::Hevc10);
    nastav_cil(&mut e, CilExportu::Shorts);
    assert_eq!(
        (e.format, e.rozliseni, e.fps),
        (Format::H264, Rozliseni::FullHd, 30)
    );
    assert!(varovani_delky(&e, 5400).is_none());
    assert_eq!(
        varovani_delky(&e, 5401),
        Some(jadro::t!(
            "YouTube ho vezme jako běžné video.",
            "YouTube will treat it as a regular video."
        ))
    );
    assert!(varovani_velikosti(&e, 1080, 1920, 9000).is_none());
    nastav_cil(&mut e, CilExportu::Reels);
    assert!(varovani_delky(&e, 89).is_some());
    assert!(varovani_delky(&e, 90).is_none());
    assert!(varovani_delky(&e, 27000).is_none());
    assert!(varovani_delky(&e, 27001).is_some());
    assert!(varovani_velikosti(&e, 1080, 1920, 6000).is_none());
    assert!(varovani_velikosti(&e, 1080, 1920, 6001).is_some());
}

#[test]
fn windows_volba_koderu() {
    use Rozliseni::*;
    let rozmery = |e: &NastaveniExportu| match e.rozliseni {
        K4 => Some((3840, 2554)),
        Qhd => Some((2560, 1702)),
        FullHd => Some((1920, 1276)),
        _ => None,
    };
    let e = NastaveniExportu::default();
    let w4k = (3840, 2554);
    let umi: fn(Format, u32, u32) -> Option<bool> = |_, w, _| Some(w <= 2560);
    let (n, podpora) = automaticke_rozliseni(&e, w4k, rozmery, umi);
    assert_eq!((n.rozliseni, podpora), (Qhd, Some(true)));
    assert_eq!(e.rozliseni, K4);
    let rucni = NastaveniExportu {
        rucni_rozliseni: true,
        ..e.clone()
    };
    assert_eq!(
        automaticke_rozliseni(&rucni, w4k, rozmery, umi),
        (rucni, Some(false))
    );
    let (n, popis) = oprava_windows(&e, w4k, rozmery, umi).unwrap();
    assert_eq!(n.rozliseni, Qhd);
    assert!(popis.ends_with("1440p"));
    let hevc = |f, w, h| Some(f == Format::Hevc10 || umi(f, w, h) == Some(true));
    let n = oprava_windows(&e, w4k, rozmery, hevc).unwrap().0;
    assert_eq!((n.format, n.rozliseni), (Format::Hevc10, K4));
    let ceka = |_, w, _| if w == 2560 { None } else { Some(w == 1920) };
    assert_eq!(
        automaticke_rozliseni(&e, w4k, rozmery, ceka),
        (e.clone(), None)
    );
    assert!(oprava_windows(&e, w4k, rozmery, |_, _, _| None).is_none());
    for cil in [CilExportu::YouTube, CilExportu::Shorts, CilExportu::Reels] {
        let mut n = e.clone();
        nastav_cil(&mut n, cil);
        let rozmery_cile = |n: &NastaveniExportu| {
            if n.cil == CilExportu::YouTube {
                rozmery(n)
            } else {
                match n.rozliseni {
                    FullHd => Some((1080, 1920)),
                    Hd => Some((720, 1280)),
                    Sd => Some((468, 832)),
                    _ => None,
                }
            }
        };
        let limit = |_, w: u32, h| Some(w.max(h) <= 1280);
        let (nizsi, stav) = automaticke_rozliseni(
            &n,
            rozmery_cile(&n).unwrap(),
            rozmery_cile,
            if cil == CilExportu::YouTube {
                umi
            } else {
                limit
            },
        );
        assert_eq!(stav, Some(true));
        assert_eq!(
            nizsi.rozliseni,
            if cil == CilExportu::YouTube { Qhd } else { Hd }
        );
    }
}

#[test]
fn export_ceka_na_vlastni_vysledek() {
    let mut stav = Stav::default();
    for plati in [None, Some(false), Some(true)] {
        stav.ceka = Some(Ceka::Blikani(17));
        assert_eq!(stav.vezmi_export(), None);
        let od = stav.vezmi_blikani();
        stav.po_blikani(od, plati);
        assert_eq!(stav.vezmi_export(), (plati == Some(true)).then_some(17));
        assert_eq!(stav.vezmi_export(), None);
    }
}

#[test]
fn zruseny_export_neobnovi_ani_platny_vysledek() {
    let mut stav = Stav::default();
    for faze in [Ceka::Blikani(5), Ceka::Koder(5)] {
        stav.ceka = Some(faze);
        stav.zrus_cekani();
        assert_eq!(stav.vezmi_export(), None);
        let od = stav.vezmi_blikani();
        stav.po_blikani(od, Some(true));
        assert_eq!(stav.vezmi_export(), None);
    }
}
