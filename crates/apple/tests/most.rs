#![cfg(target_os = "macos")]
use apple::*;
use jadro::Format;
use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

fn linearni(v: u8) -> f32 {
    let v = f32::from(v) / 255.;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn pixel(r: u8, g: u8, b: u8) -> [u16; 4] {
    [r, g, b, 255].map(|v| u16::from(v) * 257)
}

#[test]
fn fotografie() {
    let d = tempfile::tempdir().unwrap();
    let jpg = d.path().join("Česká cesta.jpg");
    let barva = pixel(156, 100, 54);
    uloz_jpg(&jpg, 40, 20, &[barva; 800], 100).unwrap();
    assert!(uloz_jpg(&jpg, 40, 20, &[barva; 800], 100).is_err());
    let o = nacti(&jpg, Some(13), None).unwrap();
    assert_eq!((o.sirka, o.vyska), (13, 6));
    let [r, g, b] = [156, 100, 54].map(linearni);
    let [r2, g2, b2] = o.rgb(4, 4);
    let srgb = [
        1.660491 * r2 - 0.587641 * g2 - 0.072850 * b2,
        -0.124550 * r2 + 1.1329 * g2 - 0.008349 * b2,
        -0.018151 * r2 - 0.100579 * g2 + 1.11873 * b2,
    ];
    for (((a, _), v), puvodni) in srgb
        .into_iter()
        .zip([r, g, b])
        .zip([156, 100, 54])
        .zip(barva)
    {
        assert!(
            (linearni(v - 3)..=linearni(v + 3)).contains(&a),
            "{a} {puvodni}"
        );
    }
    let tif = d.path().join("Přesný obraz.tiff");
    uloz_tiff(
        &tif,
        2,
        1,
        &[[10000, 10000, 10000, 65535], [10032, 10032, 10032, 65535]],
    )
    .unwrap();
    let o = nacti(&tif, Some(500), None).unwrap();
    assert_eq!((o.sirka, o.vyska), (2, 1));
    assert_ne!(o.rgb(0, 0), o.rgb(1, 0));
    let o = nacti(&tif, Some(1), None).unwrap();
    assert_eq!((o.sirka, o.vyska), (1, 1));
    let vadny = d.path().join("vadný.jpg");
    assert!(
        metadata(&vadny)
            .unwrap_err()
            .to_string()
            .contains("neexistuje")
    );
    std::fs::write(&vadny, b"fotografie").unwrap();
    assert!(
        metadata(&vadny)
            .unwrap_err()
            .to_string()
            .contains("poškozený")
    );
    let data = std::fs::read(jpg).unwrap();
    std::fs::write(&vadny, &data[..data.len() - 10]).unwrap();
    assert!(nacti(&vadny, None, None).is_err());
}

unsafe extern "C" {
    fn tl_test_fotka(
        cesta: *const std::ffi::c_char,
        pixely: *const u16,
        p3: bool,
    ) -> *mut std::ffi::c_char;
}

fn test_fotka(cesta: &Path) {
    let c = CString::new(cesta.as_os_str().as_bytes()).unwrap();
    let mut pixely = [pixel(255, 0, 0); 32 * 16];
    for radek in pixely.as_chunks_mut::<32>().0 {
        radek[16..].fill(pixel(0, 255, 0));
    }
    let chyba = unsafe { tl_test_fotka(c.as_ptr(), pixely.as_ptr().cast(), true) };
    if !chyba.is_null() {
        let zprava = unsafe {
            std::ffi::CStr::from_ptr(chyba)
                .to_string_lossy()
                .into_owned()
        };
        unsafe { libc::free(chyba.cast()) };
        panic!("{zprava}");
    }
}

#[test]
fn exif_orientace_a_profil() {
    let d = tempfile::tempdir().unwrap();
    let c = d.path().join("profil.jpg");
    test_fotka(&c);
    let m = metadata(&c).unwrap();
    assert_eq!((m.sirka, m.vyska), (16, 32));
    assert_eq!(m.zaverka, Some(0.125));
    assert_eq!(m.clona, Some(4.));
    assert_eq!(m.iso, Some(200.));
    assert_eq!(m.korekce, Some(-0.5));
    assert_eq!(m.cas, Some(1_798_070_400.125));
    assert_eq!(m.fotoaparat, "Zkušební fotoaparát");
    assert_eq!(m.objektiv, "Zkušební objektiv");
    let o = nacti(&c, None, None).unwrap();
    assert_eq!((o.sirka, o.vyska), (16, 32));
    for (a, b) in o.rgb(8, 4).into_iter().zip([0.7538, 0.0457, -0.0012]) {
        assert!((a - b).abs() < 0.008, "{a} {b}");
    }
    assert!(o.rgb(8, 27)[1] > 0.9);
}

fn video(format: Format, pripona: &str, kodek: &str) {
    let d = tempfile::tempdir().unwrap();
    let c = d.path().join(format!("Zkušební video.{pripona}"));
    let (w, h) = (128, 96);
    assert!(umi(format, w, h), "Kodér {kodek} není dostupný");
    let mut v = Video::novy(&c, format, w, h, 25, 85).unwrap();
    for i in 0..30 {
        v.pridej(&vec![pixel(65 + i * 4, 135, 205 - i * 3); (w * h) as usize])
            .unwrap();
    }
    v.dokonci().unwrap();
    assert!(Video::novy(&c, format, w, h, 25, 85).is_err());
    let info = info_videa(&c).unwrap();
    assert_eq!(
        (info.sirka, info.vyska, info.snimku, info.fps),
        (w, h, 30, 25.)
    );
    assert_eq!(info.kodek, kodek);
    for i in [0, 29] {
        let (sw, sh, pixely) = snimek_videa(&c, i).unwrap();
        assert_eq!((sw, sh), (w, h));
        let ocekavano = [65 + i as u8 * 4, 135, 205 - i as u8 * 3, 255];
        for (a, b) in pixely[(w * h / 2 + w / 2) as usize]
            .into_iter()
            .zip(ocekavano)
        {
            assert!(a.abs_diff(b) <= 5, "{kodek} {i}: {a} {b}");
        }
    }
    assert!(snimek_videa(&c, 30).is_err());
}

#[test]
fn h264() {
    video(Format::H264, "mp4", "avc1");
}
#[test]
fn hevc() {
    video(Format::Hevc10, "mp4", "hvc1");
}
#[test]
fn prores() {
    video(Format::ProRes422Hq, "mov", "apch");
}

/// Datový tok nesmí potichu klesnout: 0,35 bitu na bod při kvalitě 85.
#[test]
fn hevc_drzi_datovy_tok() {
    let d = tempfile::tempdir().unwrap();
    let c = d.path().join("sum.mp4");
    let (w, h, n) = (1280u32, 720u32, 50u32);
    let mut v = Video::novy(&c, Format::Hevc10, w, h, 25, 85).unwrap();
    let mut s = 1u32;
    for _ in 0..n {
        let snimek: Vec<[u16; 4]> = (0..w * h)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                [(s >> 16) as u16, (s >> 12) as u16, (s >> 8) as u16, 65535]
            })
            .collect();
        v.pridej(&snimek).unwrap();
    }
    v.dokonci().unwrap();
    let bity = std::fs::metadata(&c).unwrap().len() as f64 * 8.;
    let na_bod = bity / f64::from(w * h * n);
    assert!(na_bod > 0.3, "{na_bod}");
}

#[test]
fn zruseni_a_liche_rozmery() {
    let d = tempfile::tempdir().unwrap();
    let c = d.path().join("zrušeno.mp4");
    assert!(
        matches!(Video::novy(&c, Format::H264, 127, 96, 25, 85), Err(e) if e.to_string().contains("sudé"))
    );
    let mut v = Video::novy(&c, Format::H264, 128, 96, 25, 85).unwrap();
    v.pridej(&vec![pixel(120, 120, 120); 128 * 96]).unwrap();
    drop(v);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn presun_bez_vyhradniho_prejmenovani() {
    unsafe extern "C" {
        fn tl_test_presun(a: *const std::ffi::c_char, b: *const std::ffi::c_char) -> bool;
    }
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("zdroj");
    let b = d.path().join("cíl");
    let presun = || {
        let od = CString::new(a.as_os_str().as_bytes()).unwrap();
        let kam = CString::new(b.as_os_str().as_bytes()).unwrap();
        // Obě cesty platí po celou dobu volání.
        unsafe { tl_test_presun(od.as_ptr(), kam.as_ptr()) }
    };
    assert!(!presun());
    assert!(!b.exists());
    std::fs::write(&a, b"prvni").unwrap();
    assert!(presun());
    std::fs::write(&a, b"druhy").unwrap();
    assert!(!presun());
    assert_eq!(std::fs::read(a).unwrap(), b"druhy");
    assert_eq!(std::fs::read(b).unwrap(), b"prvni");
}
