use super::*;
use std::fs;

fn foto(c: &Path, jmeno: &str, w: u32, h: u32) -> Fotka {
    let cesta = c.join(jmeno);
    // Šum, aby se kodér nevešel do nepatrného místa na disku.
    let data: Vec<_> = (0..u64::from(w) * u64::from(h))
        .map(|j| {
            let a = (j.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as u16;
            [a, a.wrapping_mul(7), a.wrapping_mul(13), 65535]
        })
        .collect();
    apple::uloz_jpg(&cesta, w, h, &data, 100).unwrap();
    Fotka {
        meta: apple::metadata(&cesta).unwrap(),
        cesta,
    }
}
fn stroj(c: &Path, p: &Projekt) -> Option<Stroj> {
    let Ok(m) = Motor::samostatny() else {
        eprintln!("Přeskakuji zkoušku GPU.");
        return None;
    };
    let s = Stroj::novy(m, c.join("mezipaměť"), Box::new(|| {}));
    s.nastav(p);
    Some(s)
}
fn cekej(s: &Stroj) -> Udalost {
    let t = Instant::now();
    loop {
        if let Some(u) = s.udalosti().into_iter().find(|u| {
            matches!(
                u,
                Udalost::Exportovano(..)
                    | Udalost::Zruseno(Uloha::Export)
                    | Udalost::Chyba {
                        uloha: Uloha::Export,
                        ..
                    }
            )
        }) {
            return u;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "export se zasekl");
        thread::sleep(Duration::from_millis(2));
    }
}
#[cfg(unix)]
fn chyba(s: &Stroj) -> String {
    match cekej(s) {
        Udalost::Chyba { text, .. } => text,
        u => panic!("{u:?}"),
    }
}
fn jmena(c: &Path) -> Vec<String> {
    fs::read_dir(c)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
#[cfg(unix)]
fn nepouzitelny_cil_ma_srozumitelnou_chybu() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let c = d.path();
    let f = foto(c, "a.jpg", 64, 48);
    let mut p = Projekt::novy("t", seskup(vec![f], 1).0);
    p.export.format = Format::Jpg;
    let Some(s) = stroj(c, &p) else { return };
    let ro = c.join("jen ke čtení");
    fs::create_dir(&ro).unwrap();
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o500)).unwrap();
    for (cil, text) in [
        (
            c.join("není/výstup"),
            jadro::t!("není dostupná", "unavailable"),
        ),
        (
            ro.join("výstup"),
            jadro::t!("nelze zapisovat", "Can’t write"),
        ),
    ] {
        s.exportuj(cil, None);
        let e = chyba(&s);
        assert!(e.contains(text) && !e.contains(PREDPONA), "{e}");
    }
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o700)).unwrap();

    let slozka = c.join("složka.jpg");
    fs::create_dir(&slozka).unwrap();
    s.uloz_snimek(0, slozka);
    assert!(chyba(&s).contains(jadro::t!("Cíl je složka", "is a folder")));

    let odkaz = c.join("visí");
    std::os::unix::fs::symlink(c.join("nic"), &odkaz).unwrap();
    s.exportuj(odkaz, None);
    assert!(chyba(&s).contains(jadro::t!("už existuje", "already exists")));
    assert!(!jmena(c).iter().any(|j| j.starts_with(PREDPONA)));

    p.geometrie.orez = [0.5, 0., 0.5, 1.];
    s.nastav(&p);
    s.exportuj(c.join("prázdný"), None);
    assert!(chyba(&s).contains(jadro::t!("příliš malý", "too small")));
}

#[test]
fn zruseni_nenecha_nic_a_nesmaze_drivejsi_soubor() {
    let d = tempfile::tempdir().unwrap();
    let c = d.path();
    let f = foto(c, "a.jpg", 640, 480);
    let mut p = Projekt::novy("t", seskup(vec![f; 8], 1).0);
    p.export.format = Format::H264;
    let Some(s) = stroj(c, &p) else { return };
    let stary = c.join("starý.jpg");
    fs::write(&stary, "starý").unwrap();
    for ms in [0, 2, 10] {
        s.uloz_snimek(0, stary.clone());
        thread::sleep(Duration::from_millis(ms));
        s.zrus(Uloha::Export);
        if matches!(cekej(&s), Udalost::Zruseno(_)) {
            assert_eq!(fs::read(&stary).unwrap(), "starý".as_bytes());
        }
        fs::write(&stary, "starý").unwrap();
        let video = c.join(format!("{ms}.mp4"));
        s.exportuj(video.clone(), None);
        thread::sleep(Duration::from_millis(ms * 10));
        s.zrus(Uloha::Export);
        if matches!(cekej(&s), Udalost::Zruseno(_)) {
            assert!(!video.exists());
        }
        assert!(!jmena(c).iter().any(|j| j.starts_with(PREDPONA)));
    }
}

#[test]
fn chyba_zapisu_pozna_zmizely_cil() {
    let d = tempfile::tempdir().unwrap();
    let pryc = d.path().join("pryč");
    let e = chyba_zapisu(&pryc.join("tmp"), &pryc, 1, "Cannot create file".into());
    assert!(e.to_string().contains(&pryc.display().to_string()));
    assert!(matches!(
        chyba_zapisu(&pryc, &pryc, 1, Chyba::Zruseno),
        Chyba::Zruseno
    ));
    let e = chyba_zapisu(d.path(), d.path(), 1, "jiná".into());
    assert_eq!(e.to_string(), "jiná");
}

/// Dočasný obraz disku, po zkoušce se sám odpojí.
#[cfg(target_os = "macos")]
struct Disk(tempfile::TempDir);
#[cfg(target_os = "macos")]
impl Disk {
    fn novy(format: &str, mb: u32) -> Self {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("bod")).unwrap();
        let spust = |c: &mut std::process::Command| assert!(c.status().unwrap().success());
        let obraz = d.path().join("disk.dmg");
        spust(
            std::process::Command::new("/usr/bin/hdiutil")
                .args(["create", "-quiet", "-volname", "ZKOUSKA", "-fs", format])
                .args(["-size", &format!("{mb}m")])
                .arg(&obraz),
        );
        let disk = Self(d);
        disk.pripoj();
        disk
    }
    fn pripoj(&self) {
        let stav = std::process::Command::new("/usr/bin/hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(self.bod())
            .arg(self.0.path().join("disk.dmg"))
            .status();
        assert!(stav.unwrap().success());
    }
    fn odpoj(&self) {
        let _ = std::process::Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(self.bod())
            .status();
    }
    fn bod(&self) -> PathBuf {
        self.0.path().join("bod")
    }
}
#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        self.odpoj();
    }
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Vytvoří a připojí obraz disku"]
fn plny_disk_behem_exportu() {
    let d = tempfile::tempdir().unwrap();
    let f = foto(d.path(), "a.jpg", 1600, 1200);
    let mut p = Projekt::novy("t", seskup(vec![f; 24], 1).0);
    let s = stroj(d.path(), &p).expect("GPU");
    let disk = Disk::novy("ExFAT", 400);
    for format in [Format::H264, Format::ProRes422Hq, Format::Jpg] {
        p.export.format = format;
        p.export.kvalita = 100;
        s.nastav(&p);
        let cil = disk.bod().join("výstup");
        s.exportuj(cil.clone(), None);
        // Zaplnit až po úvodní kontrole místa.
        while !s.prubeh().iter().any(|p| p.hotovo >= 1) {
            thread::sleep(Duration::from_millis(1));
        }
        let volno = crate::mezipamet::volne_misto(&disk.bod()).unwrap();
        let vata = disk.bod().join("vata");
        let _ = fs::write(&vata, vec![1; volno.saturating_sub(1_000_000) as usize]);
        let e = chyba(&s);
        assert!(e.contains(jadro::t!("došlo místo", "ran out")), "{e}");
        assert!(!cil.exists());
        fs::remove_file(vata).unwrap();
    }
    // Složku, kterou ovladač exFAT odmítl smazat, uklidí spuštění po novém připojení.
    let zbyva = || jmena(&disk.bod()).iter().any(|j| j.starts_with(PREDPONA));
    println!("Zbyla pracovní složka: {}", zbyva());
    disk.odpoj();
    disk.pripoj();
    uklid(&s.0.exporty);
    assert!(!zbyva());
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Zapíše přes 4 GB na dočasný obraz disku FAT32"]
fn limit_fat32() {
    let disk = Disk::novy("MS-DOS FAT32", 4800);
    let tmp = disk.bod().join("tmp");
    fs::create_dir(&tmp).unwrap();
    let (w, h) = (7680, 4320);
    let data: Vec<_> = (0..u64::from(w) * u64::from(h))
        .map(|j| {
            let a = (j.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as u16;
            [a, a.wrapping_mul(7), a.wrapping_mul(13), 65535]
        })
        .collect();
    let mut v = apple::Video::novy(&tmp.join("v.mov"), Format::ProRes422Hq, w, h, 25, 100).unwrap();
    let e = (0..600)
        .find_map(|_| v.pridej(&data).err())
        .expect("Zápis měl narazit na limit");
    let e = chyba_zapisu(&tmp, &disk.bod(), u64::from(w * h) * 8, e);
    assert!(e.to_string().contains("FAT32"), "{e}");
}
