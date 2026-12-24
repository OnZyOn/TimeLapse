//! Regrese při změnách skupin HDR v aplikaci.
use eframe::egui::Vec2;
use egui_kittest::Harness;
use jadro::*;
use std::path::Path;
use std::sync::Mutex;
use timelapse::aplikace::Aplikace;
use timelapse::soubory::{Bok, Prostredi};

type H = Harness<'static, Aplikace>;
static CIP: Mutex<()> = Mutex::new(());

fn projekt(slozka: &Path, n: usize, delka: usize) -> Projekt {
    let fotky = (0..n)
        .map(|i| {
            let cesta = slozka.join(format!("DSC_{i:04}.jpg"));
            image::RgbImage::new(96, 64).save(&cesta).unwrap();
            Fotka {
                cesta,
                meta: Metadata {
                    cas: Some(i as f64),
                    ..Default::default()
                },
            }
        })
        .collect();
    Projekt::novy("Západ nad jezerem", seskup(fotky, delka).0)
}

fn aplikace(slozka: &Path, p: Projekt, bok: Bok) -> H {
    let prostredi = Prostredi {
        data: slozka.join("data"),
        mezipamet: slozka.join("mezipamet"),
        offline: true,
    };
    let mut h = Harness::builder()
        .with_size(Vec2::new(1512., 945.))
        .with_context_setup(timelapse::vzhled::nastav)
        .wgpu()
        .build_eframe(move |cc| Aplikace::nova(cc, prostredi, Default::default()));
    h.state_mut().otevri_projekt(p, None, bok);
    h.run_steps(3);
    h
}

fn cesty(a: &Aplikace) -> Vec<&Path> {
    let o = a.otevreny.as_ref().unwrap();
    o.p.snimky
        .iter()
        .flat_map(|s| &s.fotky)
        .chain(&o.bok.zbytek)
        .map(|f| f.cesta.as_path())
        .collect()
}

#[test]
fn historie_vraci_zbytek_hdr() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let p = projekt(d.path(), 7, 1);
    let puvodni: Vec<_> = p
        .snimky
        .iter()
        .map(|s| s.fotky[0].cesta.as_path())
        .collect();
    let mut h = aplikace(d.path(), p.clone(), Bok::default());
    let a = h.state_mut();
    assert!(a.preskup(3));
    assert_eq!(a.n(), 2);
    a.zpet(false);
    assert_eq!(a.n(), 7);
    assert_eq!(cesty(a), puvodni);
    a.zpet(true);
    assert_eq!(a.n(), 2);
    assert_eq!(cesty(a), puvodni);
    a.zpet(false);
    assert!(a.preskup(2));
    assert_eq!(a.n(), 3);
    assert_eq!(a.otevreny.as_ref().unwrap().bok.zbytek.len(), 1);
    assert_eq!(cesty(a), puvodni);
}

#[test]
fn deflicker_zneplatni_zmenu_reference() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut p = projekt(d.path(), 6, 3);
    p.korekce = vec![Korekce::default(); 2];
    let bok = Bok {
        otisk: Some(Aplikace::otisk(&p)),
        ..Default::default()
    };
    let mut h = aplikace(d.path(), p, bok);
    let a = h.state_mut();
    assert_eq!(a.deflicker_plati(), Some(true));
    a.uprav(|p| p.snimky.iter_mut().for_each(|s| s.jen_reference = true));
    assert_eq!(a.deflicker_plati(), Some(false));
    a.zpet(false);
    assert_eq!(a.deflicker_plati(), Some(true));
    a.uprav(|p| p.snimky.iter_mut().for_each(|s| s.reference = 0));
    assert_eq!(a.deflicker_plati(), Some(false));
}

#[test]
fn zacatek_useku_se_pri_zmene_sekvence_zrusi() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let p = projekt(d.path(), 90, 1);
    let mut h = aplikace(d.path(), p.clone(), Bok::default());
    let a = h.state_mut();
    a.panel.usek_od = Some(89);
    assert!(a.preskup(3));
    assert_eq!(a.n(), 30);
    assert_eq!(a.panel.usek_od, None);
    a.panel.usek_od = Some(29);
    a.zpet(false);
    assert_eq!(a.panel.usek_od, None);
    a.panel.usek_od = Some(89);
    a.zpet(true);
    assert_eq!(a.panel.usek_od, None);
    a.panel.usek_od = Some(29);
    a.otevri_projekt(p, None, Bok::default());
    assert_eq!(a.panel.usek_od, None);
}
