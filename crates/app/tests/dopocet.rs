//! Vytvořené snímky v nabídce, náhledu a kroku Fotky.
mod spolecne;

use eframe::egui::{Event, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;
use jadro::{Dopocet, Projekt};
use spolecne::*;
use timelapse::aplikace::Krok;
use timelapse::soubory::Bok;

fn radek(h: &mut H, popis: &str, button: PointerButton, modifiers: Modifiers) {
    let pos = h.get_by_label_contains(popis).rect().center();
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        });
        h.run_steps(1);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}

#[test]
fn nabidka_nahradi_vyber_a_nahled_vrati_jeden_original() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(3);
    for s in ["Snímek 2,", "Snímek 4,"] {
        radek(&mut h, s, PointerButton::Primary, Modifiers::COMMAND);
    }
    radek(
        &mut h,
        "Snímek 2,",
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    klepni(&mut h, "Označit jako poškozený a vytvořit nový");
    for i in [1, 3] {
        assert_eq!(p(&h).snimky[i].dopocet, Some(Dopocet::Nahrada));
    }
    h.state_mut().zpet(false);
    assert!(!p(&h).ma_dopocet());
    h.state_mut().zpet(true);
    h.state_mut().jdi(1);
    cekej(&mut h);
    klepni(&mut h, "Vrátit původní");
    assert_eq!(p(&h).snimky[1].dopocet, None);
    assert_eq!(p(&h).snimky[3].dopocet, Some(Dopocet::Nahrada));
}

fn s_mezerami(d: &std::path::Path) -> (H, Projekt) {
    let mut h = aplikace(d, VELKE, 1.);
    let mut projekt = projekt(d, 27);
    for i in [18, 8] {
        projekt.snimky.remove(i);
    }
    assert_eq!(projekt.mezery().len(), 2);
    projekt.dopln_zachytnou();
    h.state_mut()
        .otevri_projekt(projekt.clone(), None, Bok::default());
    h.state_mut().nastav_krok(Krok::Import);
    cekej(&mut h);
    (h, projekt)
}

#[test]
fn fotky_doplni_vsechny_mezery_jednim_krokem() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let (mut h, puvodni) = s_mezerami(d.path());
    klepni(&mut h, "1 mezi 8 a 9");
    assert_eq!(h.state().pohled.snimek, 7);
    klepni(&mut h, "Doplnit");
    assert_eq!(p(&h).snimky.len(), 27);
    for i in [8, 18] {
        assert_eq!(p(&h).snimky[i].dopocet, Some(Dopocet::Vlozeny));
        assert_eq!(p(&h).snimky[i].pocet_fotek(), 0);
    }
    h.state_mut().zpet(false);
    assert_eq!(*p(&h), puvodni);
    h.state_mut().zpet(true);
    h.state_mut().jdi(8);
    cekej(&mut h);
    klepni(&mut h, "Odebrat");
    assert_eq!(p(&h).snimky.len(), 26);
    assert_eq!(p(&h).snimky[17].dopocet, Some(Dopocet::Vlozeny));
}

#[test]
fn ignorovani_mezer_se_ulozi_do_boku() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let (mut h, puvodni) = s_mezerami(d.path());
    klepni(&mut h, "Nechat být");
    assert_eq!(*p(&h), puvodni);
    assert!(h.query_by_label("Doplnit").is_none());
    let aplikace = h.state_mut();
    aplikace.zapis_hned().unwrap();
    let cesta = aplikace.otevreny.as_ref().unwrap().slozka().to_owned();
    assert!(Bok::nacti(&cesta).ignoruje_mezery);
}

#[test]
fn necitelny_snimek_lze_vytvorit_z_nahledu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let projekt = projekt(d.path(), 3);
    std::fs::write(&projekt.snimky[1].hlavni().cesta, "nečitelná fotografie").unwrap();
    h.state_mut().otevri_projekt(projekt, None, Bok::default());
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().jdi(1);
    cekej(&mut h);
    klepni(&mut h, "Vytvořit ze sousedních");
    assert_eq!(p(&h).snimky[1].dopocet, Some(Dopocet::Nahrada));
    cekej(&mut h);
    h.get_by_label("Vrátit původní");
}

#[test]
fn posledni_puvodni_snimek_v_useku_nelze_nahradit() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    h.state_mut().uprav(|p| p.deflicker.strihy = vec![1]);
    h.state_mut().nastav_krok(Krok::Zachytne);
    h.state_mut().pohled.tabulka = true;
    h.run_steps(3);
    radek(
        &mut h,
        "Snímek 1,",
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    klepni(&mut h, "Označit jako poškozený a vytvořit nový");
    assert_eq!(p(&h).snimky[0].dopocet, None);
}

#[test]
fn starsi_bok_nabidku_mezer_nepotlaci() {
    let bok: Bok = serde_json::from_str(r#"{"snimek":2}"#).unwrap();
    assert!(!bok.ignoruje_mezery);
}

#[test]
fn zmena_dopoctu_zahodi_navrh() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 5);
    let a = h.state_mut();
    for vlozit in [false, true] {
        let mut navrh = navrh();
        navrh.klice.as_mut().unwrap().retain(|&i, _| i < a.n());
        a.prijmi_navrh(navrh);
        assert!(a.asist.navrh.is_some());
        a.uprav(|p| {
            assert!(if vlozit {
                p.vloz_dopoctene(1, 1)
            } else {
                p.oznac_poskozeny(1, true)
            });
        });
        assert!(a.asist.navrh.is_none());
    }
}

#[test]
fn zmena_dopoctu_znovu_spusti_mereni_pred_exportem() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let mut p = projekt(d.path(), 5);
    let textura = image::RgbImage::from_fn(320, 240, |x, y| {
        let v = (x.wrapping_mul(264_437) ^ y.wrapping_mul(65_537)).rotate_left((x + y) % 31) as u8;
        image::Rgb([v; 3])
    });
    for s in &p.snimky {
        textura.save(&s.hlavni().cesta).unwrap();
    }
    p.stabilizace = Some(jadro::Stabilizace {
        zapnuto: true,
        mereni: Some(jadro::MereniPohybu {
            pozy: vec![jadro::Poza::default(); 5],
            ..Default::default()
        }),
        ..Default::default()
    });
    h.state_mut().otevri_projekt(p, None, Bok::default());
    h.state_mut().uprav(|p| {
        assert!(p.vloz_dopoctene(1, 1));
    });
    h.run_steps(1);
    let a = h.state_mut();
    assert!(a.uloha(stroj::Uloha::Stabilizace).is_some() || a.projekt().unwrap().pohyb_zmeren());
    a.zpet(false);
    assert!(a.projekt().unwrap().pohyb_zmeren());
    a.zpet(true);
    a.exportuj();
    if a.projekt().unwrap().chybi_mereni_pohybu() {
        assert!(a.uloha(stroj::Uloha::Export).is_none());
    }
    // I přímo vyžádaný export musí počkat, když výsledek ještě nebyl převzat.
    a.uprav(|p| {
        assert!(p.oznac_poskozeny(3, true));
    });
    a.exportuj();
    assert!(a.projekt().unwrap().chybi_mereni_pohybu());
    assert!(a.uloha(stroj::Uloha::Export).is_none());
}

#[test]
fn blikani_po_dopoctu_zastara_a_zpet_je_platne() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let mut p = projekt(d.path(), 5);
    p.korekce = vec![jadro::Korekce::default(); 5];
    let bok = Bok {
        otisk: Some(timelapse::aplikace::Aplikace::otisk(&p)),
        ..Bok::default()
    };
    h.state_mut().otevri_projekt(p, None, bok);
    h.state_mut().uprav(|p| {
        assert!(p.oznac_poskozeny(1, true));
    });
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.run_steps(2);
    h.get_by_label("Úpravy se změnily");
    h.get_by_label("Odstranit blikání znovu");
    assert_eq!(h.state().deflicker_plati(), Some(false));
    h.state_mut().zapis_hned().unwrap();
    let slozka = h.state().otevreny.as_ref().unwrap().slozka();
    assert!(Bok::nacti(slozka).blikani_zastaralo);
    h.state_mut().zpet(false);
    assert_eq!(h.state().deflicker_plati(), Some(true));
}

#[test]
fn preskupeni_zachova_poskozeni_nebo_ceka_na_souhlas() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 6);
    h.state_mut().uprav(|p| {
        assert!(p.oznac_poskozeny(1, true));
    });
    assert!(h.state_mut().preskup(1));
    assert_eq!(p(&h).snimky[1].dopocet, Some(Dopocet::Nahrada));
    assert!(!h.state_mut().preskup(2));
    h.run_steps(2);
    h.get_by_label("Změna seskupení odebere vytvořené snímky.");
    assert!(p(&h).ma_dopocet());
    klepni(&mut h, "Změnit seskupení");
    assert!(!p(&h).ma_dopocet());
}

#[test]
fn interval_zahrnuje_vytvorene_snimky() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let (mut h, _) = s_mezerami(d.path());
    klepni(&mut h, "Doplnit");
    h.get_by_label("Interval: 8,0\u{a0}s");
}

#[test]
fn vlozeny_snimek_ma_vlastni_nazev() {
    let d = tempfile::tempdir().unwrap();
    let mut p = projekt(d.path(), 15);
    assert!(p.vloz_dopoctene(11, 1));
    assert_eq!(
        timelapse::panely::export::nazev_ukladaneho_snimku(&p, 12).as_deref(),
        Some("Vytvořený snímek 13.jpg")
    );
}
#[test]
fn premereni_po_zpet_zachova_obema_smery_historii() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    let p = projekt(d.path(), 5);
    let textura = image::RgbImage::from_fn(320, 240, |x, y| {
        let v = (x.wrapping_mul(264_437) ^ y.wrapping_mul(65_537)).rotate_left((x + y) % 31) as u8;
        image::Rgb([v; 3])
    });
    for s in &p.snimky {
        textura.save(&s.hlavni().cesta).unwrap();
    }
    h.state_mut().otevri_projekt(p, None, Bok::default());
    h.state_mut().uprav(|p| {
        p.stabilizace = Some(jadro::Stabilizace {
            zapnuto: true,
            ..Default::default()
        })
    });
    h.run_steps(2);
    let a = h.state_mut();
    a.uprav(|p| p.stabilizace = None);
    a.zpet(false);
    assert!(a.projekt().unwrap().chybi_mereni_pohybu());
    // Uložení může spustit čekající přeměření ještě v témže snímku UI.
    a.uloz_tento_snimek();
    for _ in 0..100 {
        h.run_steps(2);
        if spolecne::p(&h).pohyb_zmeren() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(spolecne::p(&h).pohyb_zmeren());
    assert!(h.state().otevreny.as_ref().unwrap().historie.lze_vpred());
    h.state_mut().zpet(false);
    assert!(spolecne::p(&h).stabilizace.is_none());
    h.state_mut().zpet(true);
    assert!(spolecne::p(&h).pohyb_zmeren());
    h.state_mut().zpet(true);
    assert!(spolecne::p(&h).stabilizace.is_none());
}
