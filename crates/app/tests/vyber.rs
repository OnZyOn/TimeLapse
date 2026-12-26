//! Dialogy souborů běží vedle smyčky událostí. Výsledek zkoušky dodávají samy.
mod spolecne;
use eframe::egui::{DroppedFile, Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use spolecne::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use timelapse::aplikace::*;
use timelapse::dialogy::Dialog;
use timelapse::soubory::Bok;
use timelapse::vyber::Vyber;

#[derive(Debug)]
struct Pusteny(PathBuf);
impl DroppedFile for Pusteny {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("zkouška".into())
    }
}
fn pust(h: &mut H, c: &Path) {
    h.input_mut()
        .dropped_files
        .push(Arc::new(Pusteny(c.into())));
    h.run_steps(2);
}
fn zavri_okno(h: &mut H) {
    h.input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    h.step();
}
/// Ukončení s neuloženým projektem až k otevřenému dialogu pro uložení.
fn ukonci_a_uloz(h: &mut H) {
    h.state_mut().prejdi(Dalsi::UkonceniAplikace);
    h.run_steps(3);
    klepni(h, "Uložit…");
    assert_eq!(
        h.state().ceka_na_vyber(),
        Some(&Vyber::Ulozit(Dalsi::UkonceniAplikace))
    );
}

#[test]
fn pozdni_vyber_slozky_spusti_import_az_po_vysledku() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    let f = fotky(d.path(), 3);
    klavesa(&mut h, Modifiers::COMMAND, Key::N);
    assert_eq!(h.state().ceka_na_vyber(), Some(&Vyber::Fotografie));
    // Další žádost, klávesa ani puštěný soubor během dialogu nic neudělají.
    h.state_mut().vyber_projekt();
    klavesa(&mut h, Modifiers::COMMAND, Key::Comma);
    pust(&mut h, f[0].cesta.parent().unwrap());
    zavri_okno(&mut h);
    assert!(
        h.output().viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    assert_eq!(h.state().ceka_na_vyber(), Some(&Vyber::Fotografie));
    assert!(h.state().dialog.is_none() && !h.state().importuje && !h.state().smi_zavrit);
    h.state_mut()
        .dokonci_vyber(Some(f[0].cesta.parent().unwrap().into()));
    assert!(h.state().importuje);
    cekej(&mut h);
    assert!(matches!(h.state().dialog, Some(Dialog::Import { .. })));
}

#[test]
fn zruseny_dialog_nic_nezmeni() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    h.state_mut().vyber_fotografie();
    h.run_steps(2);
    h.state_mut().dokonci_vyber(None);
    h.run_steps(2);
    let a = h.state();
    assert!(a.ceka_na_vyber().is_none() && a.dialog.is_none() && !a.importuje);
}

#[test]
fn ukonceni_pocka_na_misto_ulozeni() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    ukonci_a_uloz(&mut h);
    // Nabídka ani zavření okna nesmí projekt během dialogu opustit.
    h.run_steps(3);
    zavri_okno(&mut h);
    assert!(!h.state().smi_zavrit);
    let cil = d.path().join("Uložený");
    h.state_mut().dokonci_vyber(Some(cil.clone()));
    assert!(h.state().smi_zavrit);
    assert!(h.state().dialog.is_none());
    assert!(cil.with_extension("timelapse").exists());
}

#[test]
fn zruseni_mista_necha_projekt_otevreny() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    ukonci_a_uloz(&mut h);
    h.state_mut().dokonci_vyber(None);
    h.run_steps(3);
    let a = h.state();
    assert!(!a.smi_zavrit && a.neulozeny() && a.otevreny.is_some());
    assert!(matches!(
        a.dialog,
        Some(Dialog::Neulozeno(Dalsi::UkonceniAplikace))
    ));
}

#[test]
fn pozdni_vysledek_neplati_pro_jiny_projekt() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    h.state_mut().uloz(false);
    let p = projekt(d.path(), 2);
    h.state_mut().otevri_projekt(p, None, Bok::default());
    let cil = d.path().join("Cizí.timelapse");
    h.state_mut().dokonci_vyber(Some(cil.clone()));
    assert!(!cil.exists());
    assert!(h.state().neulozeny());
}
