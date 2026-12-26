//! Fotky, které při měření vypadají poškozené: nabídka, náhrada, ponechání a FullAuto.
mod spolecne;
use eframe::egui::Modifiers;
use egui_kittest::kittest::Queryable;
use jadro::*;
use spolecne::*;
use std::path::Path;
use timelapse::aplikace::{Dalsi, Krok};
use timelapse::panely::auto::Faze;
use timelapse::soubory::Bok;

/// Desátá fotka je posunutá a s purpurovým nádechem, jako po obnově z karty.
fn s_vadnou(d: &Path) -> Projekt {
    s_vadnou_na(d, 9)
}
fn s_vadnou_na(d: &Path, vadna: u32) -> Projekt {
    let f = (0..16)
        .map(|i| {
            let cesta = d.join(format!("{i:02}.png"));
            image::RgbImage::from_fn(192, 144, |x, y| {
                let x = if i == vadna { x + 37 } else { x };
                let v = (60 + ((x / 16 * 73) ^ (y / 12 * 131)) % 160) as u8;
                image::Rgb([v, if i == vadna { v / 4 } else { v }, v])
            })
            .save(&cesta)
            .unwrap();
            Fotka {
                cesta,
                meta: Metadata {
                    cas: Some(1_760_000_000. + f64::from(i) * 8.),
                    fotoaparat: "DJI Mavic".into(),
                    sirka: 192,
                    vyska: 144,
                    ..Default::default()
                },
            }
        })
        .collect();
    Projekt::novy("Test", seskup(f, 1).0)
}
fn pockej(h: &mut H, hotovo: impl Fn(&H) -> bool) {
    for _ in 0..3000 {
        h.run_steps(2);
        if hotovo(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Práce nedoběhla.");
}
fn zmereno(d: &Path) -> H {
    let mut h = aplikace(d, VELKE, 1.);
    h.state_mut()
        .otevri_projekt(s_vadnou(d), None, Bok::default());
    h.state_mut().nastav_krok(Krok::Deflicker);
    cekej(&mut h);
    assert!(h.state_mut().deflickeruj());
    pockej(&mut h, |h| h.state().deflicker_plati() == Some(true));
    cekej(&mut h);
    h
}
fn nabizi(h: &H) -> bool {
    h.query_by_label(t!(
        "Vytvořit nové ze sousedních",
        "Create new ones from neighbours"
    ))
    .is_some()
}

#[test]
fn nabidka_ponechani_nahrada_a_zpet() {
    let _c = cip();
    let puvodni = jazyk();
    for j in [Jazyk::Cestina, Jazyk::Anglictina] {
        nastav_jazyk(j);
        let d = tempfile::tempdir().unwrap();
        let mut h = zmereno(d.path());
        assert_eq!(p(&h).podezrele(), [9]);
        h.get_by_label(t!(
            "1\u{a0}snímek vypadá poškozeně",
            "1\u{a0}frame looks damaged"
        ));
        assert!(nabizi(&h));
        uloz(&mut h, "poskozene-blikani");
        h.state_mut().nastav_krok(Krok::Vyrovnani);
        cekej(&mut h);
        assert!(nabizi(&h));
        uloz(&mut h, "poskozene-vyrovnani");
        h.state_mut().nastav_krok(Krok::Import);
        cekej(&mut h);
        klepni(&mut h, t!("Ukázat první", "Show first"));
        assert_eq!(h.state().pohled.snimek, 9);
        cekej(&mut h);
        uloz(&mut h, "poskozene-osa");

        klepni(&mut h, t!("Ponechat", "Keep"));
        assert!(p(&h).podezrele().is_empty() && !nabizi(&h));
        h.state_mut().zpet(false);
        h.run_steps(3);
        assert_eq!(p(&h).podezrele(), [9]);

        h.state_mut().nastav_krok(Krok::Deflicker);
        h.run_steps(3);
        klepni(
            &mut h,
            t!(
                "Vytvořit nové ze sousedních",
                "Create new ones from neighbours"
            ),
        );
        assert_eq!(p(&h).snimky[9].dopocet, Some(Dopocet::Nahrada));
        // Platné blikání se změří znovu a patří ke stejnému kroku zpět.
        pockej(&mut h, |h| h.state().deflicker_plati() == Some(true));
        assert!(p(&h).podezrele().is_empty() && !nabizi(&h));
        klavesa(&mut h, Modifiers::COMMAND, eframe::egui::Key::Z);
        h.run_steps(3);
        assert!(!p(&h).ma_dopocet());
        assert_eq!(p(&h).podezrele(), [9]);
        assert!(nabizi(&h));
    }
    nastav_jazyk(puvodni);
}

#[test]
fn otocka_se_nabidne_az_po_rozhodnuti() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), eframe::egui::vec2(1512., 2250.), 1., 60);
    h.state_mut().nastav_krok(Krok::Vyrovnani);
    h.run_steps(3);
    h.state_mut().uprav(|p| {
        let poza = |i: i32| {
            let x = 0.01 * f64::from(i) + 0.6 * f64::from((i - 29).clamp(0, 4));
            Poza::ze_slozek([x, 0., 0., 0.])
        };
        let pozy: Vec<_> = (0..60).map(poza).collect();
        let kroky = std::iter::once(None)
            .chain((1..60).map(|i| {
                let krok = if (30..34).contains(&i) { 0.61 } else { 0.01 };
                Some(Poza::ze_slozek([krok, 0., 0., 0.]))
            }))
            .collect();
        let mut s = Stabilizace {
            mereni: Some(MereniPohybu {
                pozy,
                kroky,
                ..Default::default()
            }),
            ..Default::default()
        };
        s.nastav_profil(ProfilZaberu::Dron);
        p.stabilizace = Some(s);
        p.nastav_podezrele(&[5]);
    });
    h.run_steps(3);
    assert!(h.query_by_label("Vystřihnout otočku").is_none());
    klepni(&mut h, "Ponechat");
    h.get_by_label("Vystřihnout otočku");
}

#[test]
fn fullauto_poskozene_nahradi_a_nic_nevystrihne() {
    fullauto(9);
}

/// Vadná první fotka je vždy záchytná.
#[test]
fn fullauto_nahradi_vadnou_zachytnou_jeste_pred_ai() {
    fullauto(0);
}

fn fullauto(vadna: usize) {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    h.state_mut().proved(Dalsi::DokoncitImport(
        Box::new(s_vadnou_na(d.path(), vadna as u32)),
        vec![],
        false,
        true,
    ));
    let zacatek = std::time::Instant::now();
    while h.state().panel.auto.faze().is_some() {
        h.run_steps(2);
        // Jakmile fáze načtení skončí, je vadná nahrazená, takže AI dostane už nový obraz.
        if h.state().panel.auto.faze() != Some(Faze::Nacteni) {
            assert_eq!(p(&h).snimky[vadna].dopocet, Some(Dopocet::Nahrada));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        // Bez sítě kroky s AI přeskočíme.
        let dal = "Pokračovat bez tohoto kroku";
        if h.query_by_label(dal).is_some() {
            klepni(&mut h, dal);
        }
        assert!(
            zacatek.elapsed().as_secs() < 90,
            "uvízlo v {:?}",
            h.state().panel.auto.faze()
        );
    }
    let p = p(&h);
    assert_eq!(p.snimky[vadna].dopocet, Some(Dopocet::Nahrada));
    assert!(p.podezrele().is_empty() && p.snimky.iter().all(|s| !s.vynechan));
    assert_eq!(p.korekce.len(), 16);
    h.state_mut().nastav_krok(Krok::Upravy);
    cekej(&mut h);
    klepni(&mut h, "FullAuto hotovo");
    cekej(&mut h);
    h.get_by_label_contains("Poškozenou fotku (1) jsem nahradil");
}

#[test]
fn nabidka_hned_po_nahledech_a_ponechani_plati() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), VELKE, 1.);
    h.state_mut()
        .otevri_projekt(s_vadnou(d.path()), None, Bok::default());
    h.state_mut().nastav_krok(Krok::Import);
    pockej(&mut h, |h| !p(h).podezrele().is_empty());
    h.run_steps(3);
    assert_eq!(p(&h).podezrele(), [9]);
    assert!(nabizi(&h));
    // Nález sám krok zpět nepřidá.
    h.state_mut().zpet(false);
    assert_eq!(p(&h).podezrele(), [9]);

    klepni(&mut h, "Ponechat");
    let cil = d.path().join("Uložený.timelapse");
    assert!(h.state_mut().uloz_do(&cil));
    h.state_mut().otevri_slozku_projektu(&cil);
    cekej(&mut h);
    assert!(p(&h).podezrele().is_empty() && !nabizi(&h));
    assert_eq!(p(&h).snimky[9].podezrely, Some(false));
}

#[test]
fn ulozeny_projekt_bez_poskozenych_zustane_beze_zmeny() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 8);
    let cil = d.path().join("Zdravý.timelapse");
    assert!(h.state_mut().uloz_do(&cil));
    h.state_mut().otevri_slozku_projektu(&cil);
    for _ in 0..3 {
        cekej(&mut h);
    }
    assert!(h.state().uloha(stroj::Uloha::Nahledy).is_none());
    let o = h.state().otevreny.as_ref().unwrap();
    assert_eq!(o.revize, o.ulozena_revize);
}
