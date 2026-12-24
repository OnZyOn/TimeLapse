use super::*;
const STARA: &str = "TimeLapse.old.exe";
pub struct Pripravena {
    _docasna: TempDir,
    cil: PathBuf,
    zdroj: PathBuf,
    otisk: [u8; 32],
}

fn otisk(cesta: &Path) -> io::Result<[u8; 32]> {
    let mut sha = Sha256::new();
    io::copy(&mut File::open(cesta)?, &mut sha)?;
    Ok(sha.finalize().into())
}

pub fn uklid_starou() {
    if let Ok(exe) = std::env::current_exe()
        && exe.ends_with("TimeLapse.exe")
    {
        let stara = exe.with_file_name(STARA);
        thread::spawn(move || {
            for _ in 0..30 {
                match fs::remove_file(&stara) {
                    Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                        thread::sleep(Duration::from_secs(1))
                    }
                    _ => break,
                }
            }
        });
    }
}
pub fn potvrd_spusteni(_: impl Iterator<Item = OsString>) {}

pub fn priprav(n: &Nova, p: &Prubeh, stop: &AtomicBool) -> Vysledek<Pripravena> {
    let cil = std::env::current_exe()?;
    let s = n
        .soubor
        .as_ref()
        .ok_or(jadro::t!("Chybí instalační soubor.", "Missing installer."))?;
    if !cil.ends_with("TimeLapse.exe")
        || !s
            .url
            .ends_with(&format!("/TimeLapse-{}-Windows.zip", verze(&n.verze)?))
    {
        return Err(jadro::t!(
            "Nesouhlasí název aplikace nebo verze archivu.",
            "Application name or archive version mismatch."
        )
        .into());
    }
    let rodic = cil.parent().ok_or(jadro::t!(
        "Chybí složka aplikace.",
        "Missing application folder."
    ))?;
    let d = tempfile::tempdir_in(rodic).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => Chyba::from(jadro::t!(
            "Do složky aplikace nelze zapisovat. Otevřete stránku vydání a rozbalte aktualizaci do vlastní složky.",
            "Cannot write to the application folder. Open the release page and extract the update into a writable folder."
        )),
        _ => Chyba::from(e),
    })?;
    let zip = over_stazeni(&d, s, p, stop, |s, c| stahni(s, &n.verze, c, p, stop))?;
    let zdroj = d.path().join("TimeLapse.exe");
    let mut archiv = zip::ZipArchive::new(File::open(zip)?).map_err(io::Error::other)?;
    // Z archivu přebíráme jen program pod pevným jménem.
    let mut exe = archiv
        .by_name("TimeLapse/TimeLapse.exe")
        .map_err(io::Error::other)?;
    io::copy(&mut exe, &mut File::create_new(&zdroj)?)?;
    drop(exe);
    drop(archiv);
    let otisk = otisk(&zdroj)?;
    zruseni(stop)?;
    p.0.faze.store(4, Relaxed);
    Ok(Pripravena {
        _docasna: d,
        cil,
        zdroj,
        otisk,
    })
}
impl Pripravena {
    pub fn vymen_a_spust(self) -> Vysledek<()> {
        if otisk(&self.zdroj)? != self.otisk {
            return Err(jadro::t!(
                "Připravená aktualizace se změnila.",
                "The staged update has changed."
            )
            .into());
        }
        let stara = self.cil.with_file_name(STARA);
        fs::rename(&self.cil, &stara)?;
        if let Err(e) =
            fs::rename(&self.zdroj, &self.cil).and_then(|_| Command::new(&self.cil).spawn())
        {
            fs::rename(stara, &self.cil)?;
            return Err(e.into());
        }
        Ok(())
    }
}
