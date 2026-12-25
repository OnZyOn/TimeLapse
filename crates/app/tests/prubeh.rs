//! Zjednodušený průchod aplikací: jedna další akce na každé obrazovce.
mod spolecne;

use egui_kittest::kittest::Queryable;
use jadro::{Format, Upravy};
use spolecne::*;
use std::time::{Duration, Instant};
use timelapse::aplikace::Krok;

/// Projekt v kroku Export, kterému chybí odstranění blikání.
fn pred_exportem(d: &std::path::Path, n: usize) -> H {
    let mut h = s_projektem(d, VELKE, 1., 6);
    let vystup = d.join("výstup");
    std::fs::create_dir(&vystup).unwrap();
    h.state_mut().nastaveni.slozka_exportu = Some(vystup);
    h.state_mut().uprav(|p| {
        p.export.format = Format::Jpg;
        let vzor = p.snimky.clone();
        p.snimky = vzor.iter().cycle().take(n).cloned().collect();
    });
    h.state_mut().nastav_krok(Krok::Export);
    cekej(&mut h);
    h
}

fn dokud(h: &mut H, co: &str, f: impl Fn(&H) -> bool) {
    let t = Instant::now();
    while !f(h) {
        assert!(t.elapsed() < Duration::from_secs(60), "{co} nedoběhlo");
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn nic_nebezi(h: &H) -> bool {
    h.state().uloha(stroj::Uloha::Deflicker).is_none()
        && h.state().uloha(stroj::Uloha::Export).is_none()
}

fn vyexportovane(d: &std::path::Path) -> usize {
    fn projdi(d: &std::path::Path) -> usize {
        std::fs::read_dir(d).map_or(0, |v| {
            v.flatten()
                .map(|e| {
                    let c = e.path();
                    if c.is_dir() {
                        projdi(&c)
                    } else {
                        usize::from(c.extension().is_some_and(|p| p == "jpg"))
                    }
                })
                .sum()
        })
    }
    projdi(&d.join("výstup"))
}

#[test]
fn export_nejdriv_odstrani_blikani_a_pak_sam_vyexportuje() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = pred_exportem(d.path(), 6);
    assert_eq!(h.state().deflicker_plati(), None);
    klepni(&mut h, "Odstranit blikání a exportovat");
    dokud(&mut h, "export", |h| h.state().krok_hotovy(Krok::Export));
    assert_eq!(h.state().deflicker_plati(), Some(true));
    assert_eq!(p(&h).korekce.len(), 6);
    assert_eq!(vyexportovane(d.path()), 6);
}

#[test]
fn zruseni_odstraneni_blikani_zrusi_i_cekajici_export() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    // Delší sekvence, aby šlo odstranění blikání zrušit dřív, než doběhne.
    let mut h = pred_exportem(d.path(), 3000);
    klepni(&mut h, "Odstranit blikání a exportovat");
    klepni(&mut h, "Zrušit odstranění blikání");
    dokud(&mut h, "zrušení", nic_nebezi);
    cekej(&mut h);
    assert!(nic_nebezi(&h));
    assert!(!h.state().krok_hotovy(Krok::Export));
    assert_eq!(h.state().deflicker_plati(), None);
    assert_eq!(vyexportovane(d.path()), 0);
    h.get_by_label("Odstranit blikání a exportovat");
}

#[test]
fn zmena_uprav_zrusi_cekajici_export() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = pred_exportem(d.path(), 6);
    klepni(&mut h, "Odstranit blikání a exportovat");
    h.state_mut().zapis_upravy(Upravy {
        expozice: 1.,
        ..Default::default()
    });
    dokud(&mut h, "odstranění blikání", nic_nebezi);
    cekej(&mut h);
    assert!(nic_nebezi(&h));
    assert!(!h.state().krok_hotovy(Krok::Export));
    assert_eq!(vyexportovane(d.path()), 0);
}

#[test]
fn export_bez_odstraneni_blikani_exportuje_rovnou() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = pred_exportem(d.path(), 6);
    klepni(&mut h, "Exportovat bez odstranění blikání");
    dokud(&mut h, "export", |h| h.state().krok_hotovy(Krok::Export));
    assert!(p(&h).korekce.is_empty());
    assert_eq!(vyexportovane(d.path()), 6);
}

#[test]
fn tlacitko_dal_vede_z_uprav_pres_blikani_k_exportu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 6);
    assert_eq!(h.state().pohled.krok, Krok::Upravy);
    klepni(&mut h, "Dál: Rozpočítání");
    klepni(&mut h, "Dál: Blikání");
    assert_eq!(h.state().pohled.krok, Krok::Deflicker);
    assert!(h.query_by_label("Dál: Export").is_none());
    klepni(&mut h, "Odstranit blikání");
    dokud(&mut h, "odstranění blikání", |h| {
        h.state().deflicker_plati() == Some(true)
    });
    cekej(&mut h);
    h.get_by_label("Spočítat znovu");
    klepni(&mut h, "Dál: Vyrovnání");
    klepni(&mut h, "Dál: Export");
    assert_eq!(h.state().pohled.krok, Krok::Export);
    assert!(h.query_by_label("Odstranit blikání a exportovat").is_none());
}

#[test]
fn krok_hdr_je_videt_jen_se_seriemi_a_jde_otevrit_z_fotek() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 6);
    assert!(h.query_by_label_contains("Krok HDR").is_none());
    h.state_mut().nastav_krok(Krok::Import);
    h.run_steps(3);
    klepni(&mut h, "Složit série…");
    assert_eq!(h.state().pohled.krok, Krok::Hdr);
    assert!(h.query_by_label_contains("Krok HDR").is_none());
    h.state_mut().nastav_krok(Krok::Upravy);
    h.run_steps(3);
    assert!(h.query_by_label_contains("Krok HDR").is_none());

    assert!(h.state_mut().preskup(3));
    h.state_mut().nastav_krok(Krok::Upravy);
    h.run_steps(3);
    h.get_by_label_contains("Krok HDR");
    h.state_mut().nastav_krok(Krok::Import);
    h.run_steps(3);
    assert!(h.query_by_label("Složit série…").is_none());
}

#[test]
fn stabilizace_je_rozbalena_ve_vyrovnani() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 6);
    h.get_by_label("Světlo");
    assert!(h.query_by_label("Stabilizace").is_none());
    h.state_mut().nastav_krok(Krok::Vyrovnani);
    h.run_steps(3);
    h.get_by_label("Stativ");
    h.get_by_label("Kolejnice");
    h.get_by_label("Stativ ve větru");
    h.get_by_label("Dron");
    h.get_by_label("Nevyrovnávat");
    h.get_by_label("Poznat pohyb automaticky");
}
