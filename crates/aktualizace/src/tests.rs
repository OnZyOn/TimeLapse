use super::*;
use zip::{ZipWriter, write::SimpleFileOptions};

#[cfg(unix)]
fn balicek(cesta: &Path, id: &str, verze: &str) {
    fs::create_dir_all(cesta.join("Contents/MacOS")).unwrap();
    fs::copy("/usr/bin/true", cesta.join("Contents/MacOS/TimeLapse")).unwrap();
    fs::write(
        cesta.join("Contents/Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
        <plist version="1.0"><dict>
        <key>CFBundleIdentifier</key><string>{id}</string>
        <key>CFBundleExecutable</key><string>TimeLapse</string>
        <key>CFBundleShortVersionString</key><string>{verze}</string>
        <key>CFBundleVersion</key><string>{verze}</string>
        <key>CFBundlePackageType</key><string>APPL</string>
        </dict></plist>"#
        ),
    )
    .unwrap();
    assert!(
        Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(cesta)
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(unix)]
fn zip_balicek(d: &Path, id: &str, verze: &str) -> PathBuf {
    let app = d.join("TimeLapse.app");
    balicek(&app, id, verze);
    let zip = d.join("aktualizace.zip");
    assert!(
        Command::new("/usr/bin/zip")
            .args(["-q", "-r"])
            .arg(&zip)
            .arg("TimeLapse.app")
            .current_dir(d)
            .status()
            .unwrap()
            .success()
    );
    zip
}

#[cfg(unix)]
fn nabidka(zip: &Path) -> Nova {
    let data = fs::read(zip).unwrap();
    Nova {
        verze: "2.0.0".into(),
        poznamky: String::new(),
        stranka: String::new(),
        soubor: Some(Soubor {
            url: String::new(),
            velikost: data.len() as u64,
            sha: format!("{:x}", Sha256::digest(data)),
        }),
    }
}

#[cfg(unix)]
fn priprav_test(cil: &Path, n: &Nova, zip: &Path) -> Vysledek<Pripravena> {
    priprav_v(
        cil,
        n,
        &Prubeh::default(),
        &AtomicBool::new(false),
        |_, cesta| {
            fs::copy(zip, cesta)?;
            Ok(())
        },
    )
}

#[test]
#[cfg(unix)]
fn vymena_a_navrat() {
    let d = tempfile::tempdir().unwrap();
    let cil = d.path().join("Původní aplikace.app");
    balicek(&cil, "cz.onzy.timelapse", "1.0.0");
    let puvodni = identita(&cil).unwrap();
    let zip = zip_balicek(d.path(), "cz.onzy.timelapse", "2.0.0");
    let n = nabidka(&zip);
    let p = priprav_test(&cil, &n, &zip).unwrap();
    let nove = identita(&p.zdroj).unwrap();
    let e = p
        .spust(
            |cesta, potvrzeni| {
                assert_eq!(identita(cesta).unwrap(), nove);
                assert!(!potvrzeni.exists());
                Ok(true)
            },
            |_| Ok(false),
            Duration::ZERO,
        )
        .unwrap_err();
    assert!(e.to_string().contains("obnovena"));
    assert_eq!(identita(&cil).unwrap(), puvodni);
    priprav_test(&cil, &n, &zip)
        .unwrap()
        .spust(
            |cesta, potvrzeni| {
                over_balicek(cesta, "2.0.0")?;
                potvrd_spusteni(["--po-aktualizaci".into(), potvrzeni.into()].into_iter());
                assert!(potvrzeni.is_file());
                Ok(true)
            },
            |_| panic!("Potvrzenou aplikaci není nutné hledat."),
            Duration::ZERO,
        )
        .unwrap();
    assert_ne!(identita(&cil).unwrap(), puvodni);
}

#[test]
#[cfg(unix)]
fn odmitne_balicek() {
    for (id, cislo) in [("cz.onzy.cizi", "2.0.0"), ("cz.onzy.timelapse", "3.0.0")] {
        let d = tempfile::tempdir().unwrap();
        let cil = d.path().join("Stara.app");
        fs::create_dir(&cil).unwrap();
        let zip = zip_balicek(d.path(), id, cislo);
        let n = nabidka(&zip);
        assert!(priprav_test(&cil, &n, &zip).is_err());
    }
    let d = tempfile::tempdir().unwrap();
    let cil = d.path().join("Stara.app");
    fs::create_dir(&cil).unwrap();
    let zip = zip_balicek(d.path(), "cz.onzy.timelapse", "2.0.0");
    let mut n = nabidka(&zip);
    let p = priprav_test(&cil, &n, &zip).unwrap();
    fs::write(p.zdroj.join("Contents/MacOS/TimeLapse"), "změna").unwrap();
    assert!(
        p.spust(
            |_, _| panic!("Poškozený balíček se nesmí spustit."),
            |_| Ok(false),
            Duration::ZERO,
        )
        .is_err()
    );
    n.soubor.as_mut().unwrap().sha = "0".repeat(64);
    assert!(
        priprav_test(&cil, &n, &zip)
            .err()
            .unwrap()
            .to_string()
            .contains("součet")
    );
}

#[test]
fn odmitne_nebezpecny_zip() {
    for symlink in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("test.zip");
        let mut w = ZipWriter::new(File::create(&zip).unwrap());
        if symlink {
            w.add_symlink(
                format!("{BALICEK}/cesta"),
                "/tmp",
                SimpleFileOptions::default(),
            )
            .unwrap();
        } else {
            w.start_file(format!("{BALICEK}/../unik"), SimpleFileOptions::default())
                .unwrap();
        }
        w.finish().unwrap();
        assert!(over_zip(&zip, &d.path().join("overeno.zip"), &AtomicBool::new(false)).is_err());
    }
}

#[test]
fn cte_vydani() {
    let data = serde_json::json!({
        "tag_name":"v2.0.0","html_url":"https://github.com/OnZyOn/TimeLapse/releases/tag/v2.0.0",
        "body":"Nová verze","assets":[{
            "name":format!("TimeLapse-2.0.0-{SYSTEM}.zip"),"size":10,"digest": format!("sha256:{}", "a".repeat(64)),
            "browser_download_url":format!("https://github.com/OnZyOn/TimeLapse/releases/download/v2.0.0/TimeLapse-2.0.0-{SYSTEM}.zip")
        }]
    });
    let precti = |d: &Value, v| vydani(d.to_string().as_bytes(), v).unwrap();
    assert!(precti(&data, "1.0.0").unwrap().lze_nainstalovat());
    assert!(precti(&data, "2.0.0+local").is_none());
    assert!(precti(&data, "3.0.0").is_none());
    let mut jine = data.clone();
    jine["assets"][0]["name"] = Value::from("TimeLapse-2.1.0-Windows.zip");
    assert!(!precti(&jine, "1.0.0").unwrap().lze_nainstalovat());
    let mut zmena = data;
    zmena["assets"][0]["digest"] = Value::Null;
    assert!(!precti(&zmena, "1.0.0").unwrap().lze_nainstalovat());
    zmena["prerelease"] = Value::Bool(true);
    assert!(precti(&zmena, "1.0.0").is_none());
}

#[test]
#[cfg(unix)]
fn pomaly_start_a_zachovana_zaloha() {
    let d = tempfile::tempdir().unwrap();
    let cil = d.path().join("Stara.app");
    balicek(&cil, "cz.onzy.timelapse", "1.0.0");
    let zip = zip_balicek(d.path(), "cz.onzy.timelapse", "2.0.0");
    let n = nabidka(&zip);
    let p = priprav_test(&cil, &n, &zip).unwrap();
    let nove = identita(&p.zdroj).unwrap();
    p.spust(
        |_, _| Ok(true),
        |cesta| Ok(identita(cesta)? == nove),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(identita(&cil).unwrap(), nove);

    let p = priprav_test(&cil, &n, &zip).unwrap();
    let zaloha = p.zdroj.clone();
    let chyba = p
        .spust(
            |cesta, _| {
                fs::remove_dir_all(cesta)?;
                Ok(true)
            },
            |_| Ok(false),
            Duration::ZERO,
        )
        .unwrap_err();
    assert!(chyba.to_string().contains("nepodařilo obnovit"));
    uklid(d.path(), SystemTime::now() + Duration::from_secs(86_401));
    assert_eq!(identita(&zaloha).unwrap(), nove);
}

#[test]
#[cfg(unix)]
fn potvrzeni_jen_na_platne_ceste_a_bez_prepsani() {
    let d = tempfile::tempdir().unwrap();
    let slozka = d.path().join(".timelapse-Ab1234");
    fs::create_dir(&slozka).unwrap();
    let potvrzeni = slozka.join("spusteno-Ab1234");
    let potvrd = |cesta: &Path| {
        potvrd_spusteni(["--jiny".into(), "--po-aktualizaci".into(), cesta.into()].into_iter());
    };
    for neplatna in [
        PathBuf::from(".timelapse-Ab1234/spusteno-Ab1234"),
        d.path().join("spusteno-Ab1234"),
        slozka.join("cizi-Ab1234"),
        d.path().join(".timelapse-Ne1234/spusteno-Ab1234"),
    ] {
        potvrd(&neplatna);
        assert!(!neplatna.exists());
    }
    let odkaz = d.path().join(".timelapse-Sy1234");
    std::os::unix::fs::symlink(&slozka, &odkaz).unwrap();
    potvrd(&odkaz.join("spusteno-Ab1234"));
    assert!(!potvrzeni.exists());
    potvrd(&potvrzeni);
    assert!(potvrzeni.is_file());
    fs::write(&potvrzeni, b"obsah").unwrap();
    potvrd(&potvrzeni);
    assert_eq!(fs::read(&potvrzeni).unwrap(), b"obsah");
}

#[test]
#[cfg(unix)]
fn uklid_jen_stare_docasne_slozky_bez_zalohy() {
    let d = tempfile::tempdir().unwrap();
    let stara = d.path().join(".timelapse-St1234");
    let jina = d.path().join(".timelapse-dokument");
    let zaloha = d.path().join(".timelapse-Za1234");
    let drivejsi = d.path().join(".timelapse-Dr1234");
    let odkaz = d.path().join(".timelapse-Sy1234");
    for cesta in [&stara, &jina, &zaloha] {
        fs::create_dir(cesta).unwrap();
    }
    File::create(zaloha.join(ZALOHA)).unwrap();
    fs::create_dir_all(drivejsi.join("rozbaleno/TimeLapse.app")).unwrap();
    std::os::unix::fs::symlink(&jina, &odkaz).unwrap();
    let ted = SystemTime::now();
    uklid(d.path(), ted);
    assert!(stara.exists());
    uklid(d.path(), ted + Duration::from_secs(86_401));
    assert!(!stara.exists());
    for cesta in [jina, zaloha, drivejsi, odkaz] {
        assert!(cesta.exists());
    }
}

#[test]
fn overi_otisk_a_obsah_archivu() {
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let mut w = ZipWriter::new(io::Cursor::new(Vec::new()));
    let jmeno = format!("{BALICEK}/TimeLapse.exe");
    w.start_file(&jmeno, SimpleFileOptions::default()).unwrap();
    w.write_all(b"program").unwrap();
    let data = w.finish().unwrap().into_inner();
    let mut s = Soubor {
        url: String::new(),
        velikost: data.len() as u64,
        sha: format!("{:x}", Sha256::digest(&data)),
    };
    let over = |s: &Soubor| {
        over_stazeni(
            &d,
            s,
            &Prubeh::default(),
            &AtomicBool::new(false),
            |_, p| Ok(fs::write(p, &data)?),
        )
    };
    let mut zip = zip::ZipArchive::new(File::open(over(&s).unwrap()).unwrap()).unwrap();
    assert_eq!(zip.by_name(&jmeno).unwrap().size(), 7);
    s.sha = "0".repeat(64);
    assert!(over(&s).is_err());
}

/// Stáhne poslední vydání z GitHubu. Ve Windows jím navíc nahradí svoji kopii
/// jménem TimeLapse.exe, stejně jako to dělá aplikace.
#[test]
#[ignore = "potřebuje internet a ve Windows spustí staženou aplikaci"]
fn aktualizuje_skutecnym_vydanim() {
    let n = zkontroluj("OnZyOn/TimeLapse", "1.0.0").unwrap().unwrap();
    let (p, stop) = (Prubeh::default(), AtomicBool::new(false));
    let d = tempfile::tempdir().unwrap();
    over_stazeni(&d, n.soubor.as_ref().unwrap(), &p, &stop, |s, c| {
        stahni(s, "1.0.0", c, &p, &stop)
    })
    .unwrap();
    #[cfg(windows)]
    {
        let ja = std::env::current_exe().unwrap();
        if ja.ends_with("TimeLapse.exe") {
            return priprav(&n, &p, &stop).unwrap().vymen_a_spust().unwrap();
        }
        // Spuštěná aplikace drží svoji složku, proto se sama nemaže.
        let cil = d.keep().join("TimeLapse.exe");
        fs::copy(&ja, &cil).unwrap();
        let stav = Command::new(&cil)
            .args([
                "--ignored",
                "--exact",
                "tests::aktualizuje_skutecnym_vydanim",
            ])
            .status()
            .unwrap();
        assert!(stav.success());
        assert_eq!(
            fs::read(cil.with_file_name("TimeLapse.old.exe")).unwrap(),
            fs::read(&ja).unwrap()
        );
        assert_ne!(fs::read(&cil).unwrap(), fs::read(&ja).unwrap());
    }
}

#[test]
fn nesmyslna_odpoved() {
    let dlouha = vec![b'['; 100_000];
    for data in [
        &b""[..],
        b"{\"tag_name\":\"v2.0.0\",\"body",
        b"<html>Bad gateway</html>",
        b"\xff\xfe",
        &dlouha,
    ] {
        let e = vydani(data, "1.0.0").unwrap_err().to_string();
        assert_eq!(
            e,
            jadro::t!("Vydání se nepodařilo načíst.", "Couldn’t load the release.")
        );
    }
    for data in [&b"{}"[..], b"null", b"[]", b"{\"tag_name\":7}"] {
        assert!(vydani(data, "1.0.0").is_err());
    }
    for verze in ["0.9.0", "1.0.0", "2.0.0-beta.1"] {
        let data = format!(r#"{{"tag_name":"{verze}"}}"#);
        assert!(vydani(data.as_bytes(), "1.0.0").unwrap().is_none());
    }
}

#[test]
#[cfg(unix)]
fn zruseni_a_slozka_bez_zapisu() {
    let d = tempfile::tempdir().unwrap();
    let slozka = d.path().join("Aplikace");
    let cil = slozka.join("Stara.app");
    fs::create_dir_all(&cil).unwrap();
    let zip = d.path().join("a.zip");
    fs::write(&zip, b"cokoli").unwrap();
    let n = nabidka(&zip);
    let stop = AtomicBool::new(false);
    let r = priprav_v(&cil, &n, &Prubeh::default(), &stop, |_, c| {
        fs::write(c, b"cok")?;
        stop.store(true, Relaxed);
        Ok(())
    });
    assert!(matches!(r, Err(Chyba::Zruseno)));
    assert_eq!(fs::read_dir(&slozka).unwrap().count(), 1);

    fs::set_permissions(&slozka, fs::Permissions::from_mode(0o500)).unwrap();
    let e = priprav_test(&cil, &n, &zip).err().unwrap().to_string();
    fs::set_permissions(&slozka, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        e.contains(jadro::t!("nelze zapisovat", "Cannot write")),
        "{e}"
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Vytvoří a připojí obraz disku"]
fn plny_disk_neni_vadny_archiv() {
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let bod = d.path().join("bod");
    fs::create_dir(&bod).unwrap();
    let obraz = d.path().join("disk.dmg");
    let hdiutil = |a: &[&std::ffi::OsStr]| {
        assert!(
            Command::new("/usr/bin/hdiutil")
                .args(a)
                .status()
                .unwrap()
                .success()
        )
    };
    hdiutil(&[
        "create".as_ref(),
        "-quiet".as_ref(),
        "-size".as_ref(),
        "20m".as_ref(),
        "-fs".as_ref(),
        "APFS".as_ref(),
        obraz.as_os_str(),
    ]);
    hdiutil(&[
        "attach".as_ref(),
        "-quiet".as_ref(),
        "-nobrowse".as_ref(),
        "-mountpoint".as_ref(),
        bod.as_os_str(),
        obraz.as_os_str(),
    ]);
    // 30 MB po rozbalení se na 20MB disk nevejde.
    let zip = d.path().join("velky.zip");
    let mut w = ZipWriter::new(File::create(&zip).unwrap());
    w.start_file(format!("{BALICEK}/data"), SimpleFileOptions::default())
        .unwrap();
    w.write_all(&vec![0; 30 << 20]).unwrap();
    w.finish().unwrap();
    let r = over_zip(&zip, &bod.join("overeno.zip"), &AtomicBool::new(false));
    hdiutil(&[
        "detach".as_ref(),
        "-quiet".as_ref(),
        "-force".as_ref(),
        bod.as_os_str(),
    ]);
    let e = r.unwrap_err().to_string();
    assert!(
        e.contains(jadro::t!("dost místa", "enough disk space")),
        "{e}"
    );
}
