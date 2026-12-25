#[cfg(unix)]
use std::{
    ffi::OsStr,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    time::{Instant, SystemTime},
};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "macOS" };
const BALICEK: &str = if cfg!(windows) {
    "TimeLapse"
} else {
    "TimeLapse.app"
};
use jadro::{Chyba, Vysledek};
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};
use tempfile::TempDir;

const MAX_ZIP: u64 = 512 * 1024 * 1024;
const MAX_ROZBALENO: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Nova {
    pub verze: String,
    pub poznamky: String,
    pub stranka: String,
    soubor: Option<Soubor>,
}

#[derive(Debug, Clone)]
struct Soubor {
    url: String,
    velikost: u64,
    sha: String,
}

impl Nova {
    pub fn lze_nainstalovat(&self) -> bool {
        self.soubor.is_some()
    }
}

fn verze(s: &str) -> Vysledek<Version> {
    Version::parse(s.strip_prefix('v').unwrap_or(s))
        .map_err(|_| jadro::t!("Neplatné číslo verze.", "Invalid version number.").into())
}

fn github(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|z| z.split_once('/'))
        .is_some_and(|(host, cesta)| {
            matches!(
                host,
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            ) && !cesta.contains(['\\', '\r', '\n'])
        })
}

fn vydani(data: &[u8], stavajici: &str) -> Vysledek<Option<Nova>> {
    let v: Value = serde_json::from_slice(data).map_err(|_| {
        Chyba::from(jadro::t!(
            "Vydání se nepodařilo načíst.",
            "Couldn’t load the release."
        ))
    })?;
    if v["draft"] == true || v["prerelease"] == true {
        return Ok(None);
    }
    let nova = verze(v["tag_name"].as_str().unwrap_or_default())?;
    if !nova.pre.is_empty() || nova.cmp_precedence(&verze(stavajici)?).is_le() {
        return Ok(None);
    }
    let nazev = format!("TimeLapse-{nova}-{SYSTEM}.zip");
    let soubor = v["assets"].as_array().into_iter().flatten().find_map(|a| {
        let url = a["browser_download_url"].as_str()?;
        let velikost = a["size"].as_u64()?;
        let sha = a["digest"].as_str()?.strip_prefix("sha256:")?;
        (a["name"] == nazev
            && (!cfg!(windows) || url.rsplit('/').next() == Some(nazev.as_str()))
            && github(url)
            && (1..=MAX_ZIP).contains(&velikost)
            && sha.len() == 64
            && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| Soubor {
            url: url.into(),
            velikost,
            sha: sha.to_ascii_lowercase(),
        })
    });
    let stranka = v["html_url"]
        .as_str()
        .filter(|s| s.starts_with("https://github.com/") && github(s))
        .ok_or(jadro::t!(
            "Vydání nemá platný odkaz.",
            "The release has no valid link."
        ))?;
    Ok(Some(Nova {
        verze: nova.to_string(),
        // Okno ukazuje prostý text, značky tučného písma z GitHubu do něj nepatří.
        poznamky: v["body"].as_str().unwrap_or_default().replace("**", ""),
        stranka: stranka.into(),
        soubor,
    }))
}

fn curl(url: &str, verze: &str, cil: &Path, max: u64, sekund: &str) -> Command {
    #[cfg(unix)]
    let mut c = Command::new("/usr/bin/curl");
    #[cfg(windows)]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(r"C:\Windows\System32\curl.exe");
        c.creation_flags(0x08000000);
        c
    };
    c.args([
        "-q",
        "--silent",
        "--show-error",
        "--globoff",
        "--proto",
        "=https",
        "--connect-timeout",
        "10",
        "--max-time",
        sekund,
        // Krátký výpadek spojení nebo GitHubu.
        "--retry",
        "2",
        "--max-filesize",
        &max.to_string(),
        "--user-agent",
        &format!("TimeLapse/{verze}"),
        "--output",
    ])
    .arg(cil)
    .args(["--url", url])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    c
}

pub fn zkontroluj(repozitar: &str, stavajici: &str) -> Vysledek<Option<Nova>> {
    let platna = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    };
    if !repozitar
        .split_once('/')
        .is_some_and(|(a, b)| platna(a) && platna(b))
    {
        return Err(jadro::t!("Neplatný repozitář GitHub.", "Invalid GitHub repository.").into());
    }
    let cislo = verze(stavajici)?;
    let t = tempfile::NamedTempFile::new()?;
    let vystup = curl(
        &format!("https://api.github.com/repos/{repozitar}/releases/latest"),
        &cislo.to_string(),
        t.path(),
        2_000_000,
        "30",
    )
    .args(["--write-out", "%{http_code}"])
    .output()?;
    match vystup.stdout.as_slice() {
        b"404" => Err(jadro::t!(
            "Vydání zatím není veřejně dostupné.",
            "The release isn’t public yet."
        )
        .into()),
        b"403" | b"429" => Err(jadro::t!(
            "GitHub omezil počet požadavků. Zkuste to později.",
            "GitHub rate limit reached. Try again later."
        )
        .into()),
        b"200" if vystup.status.success() && fs::metadata(t.path())?.len() <= 2_000_000 => {
            vydani(&fs::read(t.path())?, stavajici)
        }
        [b'5', ..] => Err(jadro::t!(
            "GitHub má teď výpadek. Zkuste to později.",
            "GitHub is having an outage. Try again later."
        )
        .into()),
        b"000" => Err(jadro::t!(
            "GitHub neodpovídá. Zkontrolujte připojení k internetu.",
            "GitHub isn’t responding. Check your internet connection."
        )
        .into()),
        _ => Err(jadro::t!("Vydání se nepodařilo načíst.", "Couldn’t load the release.").into()),
    }
}

#[derive(Clone, Default)]
pub struct Prubeh(Arc<PrubehData>);

#[derive(Default)]
struct PrubehData {
    podil: AtomicU32,
    faze: AtomicU32,
}

impl Prubeh {
    pub fn podil(&self) -> f32 {
        f32::from_bits(self.0.podil.load(Relaxed))
    }
    pub fn faze(&self) -> &'static str {
        match self.0.faze.load(Relaxed) {
            1 => jadro::t!("Stahování", "Downloading"),
            2 => jadro::t!("Ověřování", "Verifying"),
            3 => jadro::t!("Rozbalování", "Extracting"),
            4 => jadro::t!("Připraveno", "Ready"),
            _ => jadro::t!("Čekání", "Waiting"),
        }
    }
}

fn zruseni(stop: &AtomicBool) -> Vysledek<()> {
    if stop.load(Relaxed) {
        Err(Chyba::Zruseno)
    } else {
        Ok(())
    }
}

fn stahni(s: &Soubor, verze: &str, cil: &Path, p: &Prubeh, stop: &AtomicBool) -> Vysledek<()> {
    let mut url = s.url.clone();
    for _ in 0..5 {
        zruseni(stop)?;
        if !github(&url) {
            return Err(jadro::t!(
                "Nepovolená adresa aktualizace.",
                "The update URL isn’t allowed."
            )
            .into());
        }
        let odpoved = tempfile::NamedTempFile::new()?;
        let mut proces = curl(&url, verze, cil, s.velikost, "180")
            // Konec řádku by curl ve Windows zapsal jako \r\n.
            .args(["--write-out", "%{http_code} %{redirect_url}"])
            .stdout(File::create(odpoved.path())?)
            .spawn()?;
        let stav = loop {
            let velikost = fs::metadata(cil).map_or(0, |m| m.len());
            if stop.load(Relaxed) || velikost > s.velikost {
                let _ = proces.kill();
                let _ = proces.wait();
                zruseni(stop)?;
                return Err(jadro::t!(
                    "Aktualizace překročila očekávanou velikost.",
                    "The update exceeded its expected size."
                )
                .into());
            }
            p.0.podil
                .store((velikost as f32 / s.velikost as f32).to_bits(), Relaxed);
            if let Some(stav) = proces.try_wait()? {
                break stav;
            }
            thread::sleep(Duration::from_millis(100));
        };
        let odpoved = fs::read_to_string(odpoved.path())?;
        match odpoved.split_once(' ') {
            Some(("200", _)) if stav.success() => return Ok(()),
            Some(("301" | "302" | "303" | "307" | "308", dalsi)) if stav.success() => {
                url = dalsi.to_owned()
            }
            _ => break,
        }
    }
    Err(jadro::t!(
        "Aktualizaci se nepodařilo stáhnout.",
        "Couldn’t download the update."
    )
    .into())
}

fn over_zip(cesta: &Path, cisty: &Path, stop: &AtomicBool) -> Vysledek<()> {
    use std::io::Read;
    let chyba = || {
        Chyba::from(jadro::t!(
            "Aktualizace obsahuje neplatný nebo nepovolený ZIP.",
            "The update contains an invalid or unsupported ZIP archive."
        ))
    };
    // Plný disk při přepisu není vada staženého archivu.
    let zapis = |e: io::Error| {
        if e.kind() == io::ErrorKind::StorageFull {
            jadro::t!(
                "Na aktualizaci není na disku dost místa.",
                "There isn’t enough disk space for the update."
            )
            .into()
        } else {
            chyba()
        }
    };
    let zapis_zip = |e: zip::result::ZipError| match e {
        zip::result::ZipError::Io(e) => zapis(e),
        _ => chyba(),
    };
    let mut archiv = zip::ZipArchive::new(File::open(cesta)?).map_err(|_| chyba())?;
    if archiv.is_empty() || archiv.len() > 10_000 {
        return Err(chyba());
    }
    // Ditto dostane pouze ověřené názvy a data, bez původních hlaviček a metadat ZIP.
    let mut vystup = zip::ZipWriter::new(File::create(cisty)?);
    let mut velikost = 0u64;
    let mut jmena = HashSet::new();
    for i in 0..archiv.len() {
        zruseni(stop)?;
        let mut polozka = archiv.by_index(i).map_err(|_| chyba())?;
        let jmeno = std::str::from_utf8(polozka.name_raw()).map_err(|_| chyba())?;
        let cesta = jmeno.strip_suffix('/').unwrap_or(jmeno);
        let slozka = polozka.is_dir();
        if (!(cesta.split_once('/').is_some_and(|(k, _)| k == BALICEK)
            || cesta == BALICEK && slozka))
            || cesta.contains('\\')
            || cesta.chars().any(char::is_control)
            || cesta
                .split('/')
                .any(|s| s.is_empty() || s == "." || s == "..")
            || !jmena.insert(cesta.to_lowercase())
            || polozka
                .unix_mode()
                .is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000 | 0o040000))
        {
            return Err(chyba());
        }
        let deklarovano = polozka.size();
        velikost = velikost.saturating_add(deklarovano);
        if velikost > MAX_ROZBALENO {
            return Err(chyba());
        }
        let prava = polozka
            .unix_mode()
            .unwrap_or(if slozka { 0o755 } else { 0o644 });
        let volby = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(prava & 0o777);
        if slozka {
            if deklarovano != 0 {
                return Err(chyba());
            }
            vystup.add_directory(jmeno, volby).map_err(zapis_zip)?;
        } else {
            vystup.start_file(jmeno, volby).map_err(zapis_zip)?;
            let n =
                io::copy(&mut (&mut polozka).take(deklarovano + 1), &mut vystup).map_err(zapis)?;
            if n != deklarovano {
                return Err(chyba());
            }
        }
    }
    vystup.finish().map_err(zapis_zip)?;
    Ok(())
}

fn over_stazeni(
    docasna: &TempDir,
    s: &Soubor,
    p: &Prubeh,
    stop: &AtomicBool,
    stahni: impl FnOnce(&Soubor, &Path) -> Vysledek<()>,
) -> Vysledek<PathBuf> {
    let zip = docasna.path().join("aktualizace.zip");
    p.0.podil.store(0, Relaxed);
    p.0.faze.store(1, Relaxed);
    stahni(s, &zip)?;
    zruseni(stop)?;
    p.0.faze.store(2, Relaxed);
    let mut soubor = File::open(&zip)?;
    if soubor.metadata()?.len() != s.velikost {
        return Err(jadro::t!(
            "Stažený soubor má nesprávnou velikost.",
            "The downloaded file has the wrong size."
        )
        .into());
    }
    let mut sha = Sha256::new();
    io::copy(&mut soubor, &mut sha)?;
    if format!("{:x}", sha.finalize()) != s.sha {
        return Err(jadro::t!(
            "Kontrolní součet aktualizace nesouhlasí.",
            "The update checksum doesn’t match."
        )
        .into());
    }
    let cisty = docasna.path().join("overeno.zip");
    over_zip(&zip, &cisty, stop)?;
    zruseni(stop)?;
    p.0.faze.store(3, Relaxed);
    Ok(cisty)
}

#[cfg(unix)]
fn over_balicek(app: &Path, cislo: &str) -> Vysledek<()> {
    let plist = app.join("Contents/Info.plist");
    for (klic, hodnota) in [
        ("CFBundleIdentifier", "cz.onzy.timelapse"),
        ("CFBundleExecutable", "TimeLapse"),
        ("CFBundleShortVersionString", cislo),
    ] {
        let vystup = Command::new("/usr/bin/plutil")
            .args(["-extract", klic, "raw", "-o", "-", "--"])
            .arg(&plist)
            .output()?;
        if !vystup.status.success()
            || vystup.stdout.strip_suffix(b"\n").unwrap_or(&vystup.stdout) != hodnota.as_bytes()
        {
            return Err(jadro::t!(
                "Aplikace má neplatný identifikátor, spustitelný soubor nebo verzi.",
                "The app has an invalid identifier, executable, or version."
            )
            .into());
        }
    }
    if !app.join("Contents/MacOS/TimeLapse").is_file()
        || !Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
            .success()
    {
        return Err(jadro::t!(
            "Podpis aktualizace se nepodařilo ověřit.",
            "Couldn’t verify the update signature."
        )
        .into());
    }
    Ok(())
}

#[cfg(unix)]
fn identita(app: &Path) -> Vysledek<(u64, u64)> {
    let m = fs::symlink_metadata(app)?;
    if !m.is_dir() {
        return Err(jadro::t!(
            "Cílový balíček aplikace není složka.",
            "The destination app bundle isn’t a folder."
        )
        .into());
    }
    Ok((m.dev(), m.ino()))
}

#[cfg(unix)]
const PREDPONA_SLOZKY: &str = ".timelapse-";
#[cfg(unix)]
const PREDPONA_POTVRZENI: &str = "spusteno-";
#[cfg(unix)]
const DELKA_PRIPONY: usize = 6;
#[cfg(unix)]
const ZALOHA: &str = "puvodni-verze";

#[cfg(unix)]
fn pripona<'a>(nazev: &'a OsStr, predpona: &str) -> Option<&'a str> {
    let cast = nazev.to_str()?.strip_prefix(predpona)?;
    (cast.len() == DELKA_PRIPONY && cast.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(cast)
}

#[cfg(unix)]
fn vlastni_slozka(cesta: &Path) -> Option<fs::Metadata> {
    pripona(cesta.file_name()?, PREDPONA_SLOZKY)?;
    let m = fs::symlink_metadata(cesta).ok()?;
    // Zjištění efektivního uživatele nevyžaduje žádný vstup.
    (m.is_dir() && m.uid() == unsafe { libc::geteuid() }).then_some(m)
}

#[cfg(unix)]
fn uklid(rodic: &Path, ted: SystemTime) {
    let Ok(slozky) = fs::read_dir(rodic) else {
        return;
    };
    for slozka in slozky.flatten() {
        let cesta = slozka.path();
        let Some(m) = vlastni_slozka(&cesta) else {
            continue;
        };
        if !m
            .modified()
            .ok()
            .and_then(|cas| ted.duration_since(cas).ok())
            .is_some_and(|vek| vek > Duration::from_secs(86_400))
        {
            continue;
        }
        // Starší aktualizátor mohl ponechat zálohu přímo v rozbaleném balíčku.
        if [cesta.join(ZALOHA), cesta.join("rozbaleno/TimeLapse.app")]
            .iter()
            .all(|p| fs::symlink_metadata(p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound))
        {
            let _ = fs::remove_dir_all(cesta);
        }
    }
}

/// Potvrdí spuštění aktualizace po vykreslení okna.
#[cfg(unix)]
pub fn potvrd_spusteni(mut args: impl Iterator<Item = OsString>) {
    if args.find(|a| a == "--po-aktualizaci").is_none() {
        return;
    }
    let Some(cesta) = args.next().map(PathBuf::from) else {
        return;
    };
    if cesta.is_absolute()
        && cesta.parent().and_then(vlastni_slozka).is_some()
        && cesta
            .file_name()
            .and_then(|n| pripona(n, PREDPONA_POTVRZENI))
            .is_some()
    {
        let _ = File::create_new(cesta);
    }
}

#[cfg(unix)]
pub struct Pripravena {
    docasna: TempDir,
    cil: PathBuf,
    zdroj: PathBuf,
    puvodni: (u64, u64),
    verze: String,
}

#[cfg(unix)]
pub fn priprav(n: &Nova, p: &Prubeh, stop: &AtomicBool) -> Vysledek<Pripravena> {
    let exe = std::env::current_exe()?;
    let app = exe
        .parent()
        .filter(|x| x.ends_with("Contents/MacOS"))
        .and_then(Path::parent)
        .and_then(Path::parent)
        .filter(|x| x.extension().is_some_and(|e| e == "app"))
        .ok_or(jadro::t!(
            "Aktualizaci lze nainstalovat pouze z balíčku .app.",
            "The update must be installed from an .app bundle."
        ))?;
    priprav_v(app, n, p, stop, |s, cil| stahni(s, &n.verze, cil, p, stop))
}

#[cfg(unix)]
fn priprav_v(
    app: &Path,
    n: &Nova,
    p: &Prubeh,
    stop: &AtomicBool,
    stahni: impl FnOnce(&Soubor, &Path) -> Vysledek<()>,
) -> Vysledek<Pripravena> {
    zruseni(stop)?;
    let s = n.soubor.as_ref().ok_or(jadro::t!(
        "Vydání nemá ověřitelný instalační soubor.",
        "The release has no verifiable installer."
    ))?;
    let puvodni = identita(app)?;
    let rodic = app.parent().ok_or(jadro::t!(
        "Nelze najít složku aplikace.",
        "Couldn’t find the app folder."
    ))?;
    let rodic = rodic.canonicalize()?;
    uklid(&rodic, SystemTime::now());
    let docasna = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .prefix(PREDPONA_SLOZKY)
        .rand_bytes(DELKA_PRIPONY)
        .tempdir_in(&rodic)
        .map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                Chyba::from(jadro::t!(
                    "Do složky aplikace nelze zapisovat. Přesuňte TimeLapse jinam nebo aktualizaci stáhněte ze stránky vydání.",
                    "Cannot write to the application folder. Move TimeLapse elsewhere or download the update from the release page."
                ))
            }
            _ => e.into(),
        })?;
    let cisty = over_stazeni(&docasna, s, p, stop, stahni)?;
    let slozka = docasna.path().join("nove");
    if !Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(&cisty)
        .arg(&slozka)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success()
    {
        return Err(jadro::t!(
            "Aktualizaci se nepodařilo rozbalit.",
            "Couldn’t extract the update."
        )
        .into());
    }
    let zdroj = slozka.join("TimeLapse.app");
    over_balicek(&zdroj, &n.verze)?;
    zruseni(stop)?;
    p.0.podil.store(1f32.to_bits(), Relaxed);
    p.0.faze.store(4, Relaxed);
    Ok(Pripravena {
        docasna,
        cil: app.into(),
        zdroj,
        puvodni,
        verze: n.verze.clone(),
    })
}

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[cfg(target_os = "macos")]
fn vymen(a: &Path, b: &Path) -> Vysledek<()> {
    let a = std::ffi::CString::new(a.as_os_str().as_bytes())
        .map_err(|_| jadro::t!("Neplatná cesta aplikace.", "Invalid app path."))?;
    let b = std::ffi::CString::new(b.as_os_str().as_bytes())
        .map_err(|_| jadro::t!("Neplatná cesta aktualizace.", "Invalid update path."))?;
    // Obě cesty jsou ukončené nulou a platí po dobu volání.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(jadro::tf!(
            "Aplikaci se nepodařilo vyměnit. {}",
            "Couldn’t replace the app. {}",
            io::Error::last_os_error()
        )
        .into());
    }
    Ok(())
}

#[cfg(unix)]
fn bezi(app: &Path) -> Vysledek<bool> {
    let exe = app.join("Contents/MacOS/TimeLapse").canonicalize()?;
    let vystup = Command::new("/usr/bin/pgrep")
        .args(["-x", "TimeLapse"])
        .output()?;
    if vystup.status.code() == Some(1) {
        return Ok(false);
    }
    if !vystup.status.success() {
        return Err(jadro::t!(
            "Nepodařilo se zjistit stav nové aplikace.",
            "Couldn’t determine the state of the new app."
        )
        .into());
    }
    for pid in String::from_utf8_lossy(&vystup.stdout)
        .lines()
        .filter_map(|s| s.parse::<libc::pid_t>().ok())
        .filter(|&pid| pid as u32 != std::process::id())
    {
        let mut cesta = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // Systém zapíše cestu nejvýše do délky předaného bufferu.
        let delka =
            unsafe { libc::proc_pidpath(pid, cesta.as_mut_ptr().cast(), cesta.len() as u32) };
        if delka > 0 && cesta.split(|&b| b == 0).next() == Some(exe.as_os_str().as_bytes()) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(unix)]
fn pockej(potvrzeni: &Path, cas: Duration) -> bool {
    let konec = Instant::now() + cas;
    loop {
        if fs::symlink_metadata(potvrzeni).is_ok_and(|m| m.is_file()) {
            return true;
        }
        let zbyva = konec.saturating_duration_since(Instant::now());
        if zbyva.is_zero() {
            return false;
        }
        thread::sleep(zbyva.min(Duration::from_millis(100)));
    }
}

#[cfg(unix)]
impl Pripravena {
    pub fn vymen_a_spust(self) -> Vysledek<()> {
        self.spust(
            |app, potvrzeni| {
                Ok(Command::new("/usr/bin/open")
                    .arg("-n")
                    .arg(app)
                    .args(["--args", "--po-aktualizaci"])
                    .arg(potvrzeni)
                    .status()?
                    .success())
            },
            bezi,
            Duration::from_secs(30),
        )
    }

    fn spust(
        self,
        spust: impl FnOnce(&Path, &Path) -> Vysledek<bool>,
        bezi: impl FnOnce(&Path) -> Vysledek<bool>,
        cas: Duration,
    ) -> Vysledek<()> {
        over_balicek(&self.zdroj, &self.verze)?;
        if identita(&self.cil)? != self.puvodni {
            return Err(jadro::t!(
                "Původní aplikace se mezitím změnila.",
                "The original app changed during the update."
            )
            .into());
        }
        let slozka = self.docasna.path();
        let nahoda = slozka
            .file_name()
            .and_then(|n| pripona(n, PREDPONA_SLOZKY))
            .ok_or(jadro::t!(
                "Neplatná dočasná složka aktualizace.",
                "Invalid temporary update folder."
            ))?;
        let potvrzeni = slozka.join(format!("{PREDPONA_POTVRZENI}{nahoda}"));
        // Příznak musí existovat už při výměně, kdyby se proces nečekaně ukončil.
        File::create_new(slozka.join(ZALOHA))?;
        vymen(&self.zdroj, &self.cil)?;
        if matches!(spust(&self.cil, &potvrzeni), Ok(true)) && pockej(&potvrzeni, cas) {
            return Ok(());
        }
        match bezi(&self.cil) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) => {
                let _ = self.docasna.keep();
                return Err(jadro::tf!(
                    "{e} Původní verze zůstala v {}.",
                    "{e} The original version remains in {}.",
                    self.zdroj.display()
                )
                .into());
            }
        }
        if vymen(&self.zdroj, &self.cil).is_err() {
            let puvodni = self.zdroj;
            let _ = self.docasna.keep();
            return Err(jadro::tf!(
                "Původní verzi se nepodařilo obnovit. Zůstala v {}.",
                "Couldn’t restore the original version. It remains in {}.",
                puvodni.display()
            )
            .into());
        }
        Err(jadro::t!(
            "Novou verzi se nepodařilo spustit. Původní aplikace byla obnovena.",
            "Couldn’t launch the new version. The original app was restored."
        )
        .into())
    }
}

#[cfg(test)]
mod tests;
