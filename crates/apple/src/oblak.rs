//! Soubory, které jsou zatím jen v cloudu (iCloud Drive, OneDrive). Jejich čtení může
//! bez připojení blokovat donekonečna, proto se na ně čeká jen omezenou dobu.
use jadro::{Chyba, Vysledek};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// Data souboru nejsou na disku. Zjistí to bez čtení obsahu.
pub fn jen_v_cloudu(c: &Path) -> bool {
    std::fs::metadata(c).is_ok_and(|m| bez_dat(&m))
}

#[cfg(target_os = "macos")]
fn bez_dat(m: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    m.st_flags() & SF_DATALESS != 0
}

#[cfg(windows)]
fn bez_dat(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // RECALL_ON_DATA_ACCESS, RECALL_ON_OPEN a OFFLINE.
    m.file_attributes() & (0x40_0000 | 0x4_0000 | 0x1000) != 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn bez_dat(_: &std::fs::Metadata) -> bool {
    false
}

/// Požádá o stažení a hned se vrátí. `false` znamená, že to zatím nejde a je třeba to zkusit znovu.
pub fn stahni_z_cloudu(c: &Path) -> bool {
    #[cfg(target_os = "macos")]
    if crate::stahni_z_icloudu(c) {
        return true;
    }
    precti_soubor(c)
}

// Přečtení celého souboru vyvolá jeho stažení, i tam, kde se stahuje po částech. Vlákno může uvíznout, proto jich běží nejvýš několik.
fn precti_soubor(c: &Path) -> bool {
    static BEZI: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let zamkni = || BEZI.lock().unwrap_or_else(PoisonError::into_inner);
    let mut bezi = zamkni();
    if bezi.iter().any(|x| x == c) {
        return true;
    }
    if bezi.len() >= 4 {
        return false;
    }
    let cesta = c.to_owned();
    let spusteno = thread::Builder::new()
        .spawn(move || {
            let _ = File::open(&cesta).and_then(|mut f| io::copy(&mut f, &mut io::sink()));
            zamkni().retain(|x| *x != cesta);
        })
        .is_ok();
    if spusteno {
        bezi.push(c.to_owned());
    }
    spusteno
}

/// Důvod u fotky, která se z cloudu nestáhla.
pub fn nestazeno() -> &'static str {
    jadro::t!(
        "Fotka je jen v iCloudu a nestáhla se. Zkontrolujte připojení a volné místo na disku.",
        "This photo is only in iCloud and didn’t download. Check your connection and free disk space."
    )
}

/// Před čtením obsahu: soubor jen v cloudu nechá stáhnout a chvíli na něj počká.
pub(crate) fn pockej_na_soubor(c: &Path) -> Vysledek<()> {
    pockej(c, Duration::from_secs(60), jen_v_cloudu, stahni_z_cloudu)
}

fn pockej(
    c: &Path,
    limit: Duration,
    chybi: impl Fn(&Path) -> bool,
    stahni: impl Fn(&Path) -> bool,
) -> Vysledek<()> {
    let zacatek = Instant::now();
    let mut zadano = false;
    while chybi(c) {
        if zacatek.elapsed() >= limit {
            return Err(Chyba::Soubor {
                cesta: c.display().to_string(),
                duvod: nestazeno().into(),
            });
        }
        zadano = zadano || stahni(c);
        thread::sleep(limit.min(Duration::from_millis(250)));
    }
    Ok(())
}

#[test]
fn cekani_na_cloud() {
    use std::cell::Cell;
    let c = Path::new("fotka.jpg");
    let zbyva = Cell::new(2);
    let chybi = |_: &Path| zbyva.replace(zbyva.get() - 1) > 0;
    let zadosti = Cell::new(0);
    let stahni = |_: &Path| {
        zadosti.set(zadosti.get() + 1);
        true
    };
    assert!(pockej(c, Duration::from_secs(5), chybi, stahni).is_ok());
    assert_eq!(zadosti.get(), 1);
    let e = pockej(c, Duration::from_millis(1), |_| true, |_| true).unwrap_err();
    assert!(e.to_string().contains(nestazeno()));
    // Místní soubor není v cloudu a o nic se nežádá.
    let f = tempfile::NamedTempFile::new().unwrap();
    assert!(!jen_v_cloudu(f.path()) && pockej_na_soubor(f.path()).is_ok());
}
