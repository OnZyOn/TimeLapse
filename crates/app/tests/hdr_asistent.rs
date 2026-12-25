//! Regrese při změnách skupin HDR v aplikaci.
use eframe::egui::Vec2;
use egui_kittest::{Harness, kittest::Queryable};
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

#[test]
fn navrh_pro_oznacene_fotky_zachova_ostatni_klice_a_nabidne_deflicker() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut p = projekt(d.path(), 5, 1);
    let stary = Upravy {
        expozice: -0.5,
        ..Default::default()
    };
    p.klice.insert(2, Default::default());
    p.klice.insert(4, stary.clone());
    let mut h = aplikace(d.path(), p, Bok::default());
    let a = h.state_mut();
    let novy = Upravy {
        expozice: 0.75,
        ..Default::default()
    };
    a.prijmi_navrh(asistent::Navrh {
        vysvetleni: "Zesvětlit označenou fotku".into(),
        klice: Some([(2, novy)].into()),
        jen_klice: true,
        ..Default::default()
    });
    a.pouzij_navrh();
    let p = a.projekt().unwrap();
    assert_eq!(p.klice[&2].expozice, 0.75);
    assert_eq!(p.klice[&4], stary);
    assert!(matches!(
        a.dialog,
        Some(timelapse::dialogy::Dialog::SpustitDeflicker)
    ));
}

#[test]
fn prihlaseni_offline_nespusti_ulohu() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), projekt(d.path(), 1, 1), Bok::default());
    let a = h.state_mut();
    a.prihlas(asistent::Sluzba::Claude);
    a.obnov_ucty();
    assert_eq!(a.asist.prihlasuje(), None);
    assert!(!a.asist.overuje());
}

#[test]
fn prepinac_nabizi_tri_sluzby_v_obou_jazycich() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), projekt(d.path(), 1, 1), Bok::default());
    h.set_size(Vec2::new(1200., 945.));
    h.state_mut().nastav_krok(timelapse::aplikace::Krok::Upravy);
    h.state_mut().pohled.asistent = true;
    let puvodni = jazyk();
    for (jazyk, sluzba, lokalni) in [
        (Jazyk::Cestina, "Služba", "Lokální AI"),
        (Jazyk::Anglictina, "Service", "Local AI"),
    ] {
        nastav_jazyk(jazyk);
        h.run_steps(3);
        let prvni = h.get_by_label(&format!("{sluzba}: Claude")).rect();
        let druhy = h.get_by_label(&format!("{sluzba}: ChatGPT")).rect();
        let treti = h.get_by_label(&format!("{sluzba}: {lokalni}")).rect();
        assert!(prvni.right() <= druhy.left() + 0.1);
        assert!(druhy.right() <= treti.left() + 0.1);
        assert!(treti.right() - prvni.left() >= 280.);
        assert!(treti.right() <= 1200.);
    }
    nastav_jazyk(puvodni);
}

#[test]
fn preskupeni_zustane_na_stejnem_miste() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), projekt(d.path(), 90, 1), Bok::default());
    let a = h.state_mut();
    a.nastav_krok(timelapse::aplikace::Krok::Hdr);
    a.pohled.snimek = 87;
    assert!(a.preskup(3));
    assert_eq!((a.n(), a.pohled.snimek), (30, 29));
    a.pohled.snimek = 20;
    assert!(a.preskup(1));
    assert_eq!((a.n(), a.pohled.snimek), (90, 60));
}

#[test]
fn zpet_po_hdr_vrati_misto_osu_i_platnost_blikani() {
    let _cip = CIP.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let mut p = projekt(d.path(), 90, 1);
    p.korekce = vec![Korekce::default(); 90];
    let bok = Bok {
        otisk: Some(Aplikace::otisk(&p)),
        ..Default::default()
    };
    let mut h = aplikace(d.path(), p, bok);
    let a = h.state_mut();
    a.nastav_krok(timelapse::aplikace::Krok::Hdr);
    a.pohled.snimek = 87;
    assert_eq!(a.deflicker_plati(), Some(true));
    assert!(a.preskup(3));
    // Nové odstranění blikání ve sloučených snímcích.
    h.run_steps(2);
    let a = h.state_mut();
    a.uprav(|p| p.korekce = vec![Korekce::default(); 30]);
    let o = a.otevreny.as_mut().unwrap();
    o.bok.otisk = Some(Aplikace::otisk(&o.p));
    h.run_steps(2);
    let a = h.state_mut();
    assert_eq!(a.deflicker_plati(), Some(true));
    a.zpet(false);
    a.zpet(false);
    assert_eq!((a.n(), a.pohled.snimek), (90, 88));
    assert_eq!((a.pohled.osa_od, a.pohled.osa_n), (0., 90.));
    assert_eq!(a.deflicker_plati(), Some(true));
    a.zpet(true);
    a.zpet(true);
    assert_eq!((a.n(), a.pohled.snimek), (30, 29));
    assert_eq!((a.pohled.osa_od, a.pohled.osa_n), (0., 30.));
    assert_eq!(a.deflicker_plati(), Some(true));
}
