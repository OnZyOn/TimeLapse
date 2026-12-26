mod spolecne;

use eframe::egui::{Vec2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::{MereniPohybu, Metadata, Poza, ProfilZaberu, Projekt, RezimStabilizace, Stabilizace};
use spolecne::*;
use timelapse::{
    aplikace::Aplikace,
    dialogy::{Dialog, je_dron},
    panely::Nastroj,
};

#[test]
fn dron_rozpoznani_metadat() {
    for model in [
        "DJI",
        "Camera by dJi",
        "FC3411",
        "fC7",
        "L1D-20c",
        "L2D-20c",
        "L3D-100c",
        "L4D-28",
        "Hasselblad L2",
        "Mavic 3",
        "Autel EVO",
        "XT7",
        "Anafi",
        "Skydio",
        "HG02",
    ] {
        for v_objektivu in [false, true] {
            let mut m = Metadata::default();
            if v_objektivu {
                m.objektiv = model.into();
            } else {
                m.fotoaparat = model.into();
            }
            assert!(je_dron(&m), "{model}");
        }
    }
    for model in [
        "",
        "FUJIFILM X-T5",
        "ILCE-7M4",
        "NIKON",
        "Canon EOS",
        "FC",
        "FCamera",
        "DJI Osmo",
        "DJI Pocket 3",
        "DJI Action 5",
        "DJI Ronin",
        "Hasselblad Lunar",
    ] {
        assert!(
            !je_dron(&Metadata {
                fotoaparat: model.into(),
                ..Default::default()
            }),
            "{model}"
        );
    }
}

#[test]
fn dron_import_vyzaduje_vetsinu() {
    for (modely, dron) in [
        (&["DJI", "Canon"][..], false),
        (&["DJI", "Canon", "Nikon"][..], false),
        (&["DJI", "Canon", "FC3411"][..], true),
    ] {
        let import = stroj::Import {
            nazev: "Test".into(),
            fotky: modely
                .iter()
                .map(|&model| jadro::Fotka {
                    cesta: model.into(),
                    meta: Metadata {
                        fotoaparat: model.into(),
                        ..Default::default()
                    },
                })
                .collect(),
            serie: None,
            raw: None,
            vadne: vec![],
            upozorneni: vec![],
        };
        assert!(
            matches!(Dialog::novy_import(import), Dialog::Import { dron: volba, .. } if volba == dron)
        );
    }
}

#[test]
fn dron_vynechany_odhad_a_preskupeni() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 6);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    h.state_mut().uprav(|p| {
        zmereno(p, 2, 1.25);
        p.snimky[0].vynechan = true;
    });
    h.run_steps(2);
    h.get_by_label("1\u{a0}snímek nešel změřit. Pohyb se dopočítal ze sousedů.");
    h.state_mut().uprav(|p| {
        p.stabilizace
            .as_mut()
            .unwrap()
            .mereni
            .as_mut()
            .unwrap()
            .pozy
            .pop();
    });
    h.run_steps(2);
    h.get_by_label("Snímky se změnily, změřte pohyb znovu.");
    h.get_by_label("Vyrovnat roztřesený záběr");
    h.get_by_label("Dron");
    h.state_mut().zpet(false);
    h.run_steps(2);
    let pred = p(&h).stabilizace.clone();
    assert!(h.state_mut().preskup(3));
    h.run_steps(2);
    let s = p(&h).stabilizace.as_ref().unwrap();
    assert!(s.mereni.is_none());
    assert_eq!(s.max_priblizeni, pred.as_ref().unwrap().max_priblizeni);
    h.get_by_label("Pohyb ještě není změřený.");
    h.get_by_label("Dron");
    h.state_mut().zpet(false);
    assert_eq!(p(&h).stabilizace, pred);
}

#[test]
fn dron_dokresleni_okraju_a_zpet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 6);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    assert!(h.query_by_label("Dokreslit okraje pomocí AI").is_none());

    h.state_mut().uprav(|p| zmereno(p, 0, 1.));
    h.run_steps(2);
    let plan = p(&h).plan_stabilizace().unwrap();
    let n = plan.okraje.iter().filter(|o| **o != [0.; 4]).count();
    let nejvic = plan.okraje.iter().flatten().copied().fold(0., f32::max);
    assert!(n > 1);
    let nejvic = (nejvic * 100.).round() as u32;
    h.get_by_label(&format!(
        "Dokresluje se: na {n}\u{a0}snímcích, nejvíc {nejvic} % strany"
    ));

    klepni(&mut h, "Dokreslit okraje pomocí AI");
    h.run_steps(2);
    assert!(!p(&h).stabilizace.as_ref().unwrap().dokresleni);
    let zoom = (p(&h).plan_stabilizace().unwrap().priblizeni * 100.).round() as u32;
    h.get_by_label(&format!("Obraz je přiblížený na {zoom} %."));
    h.state_mut().zpet(false);
    h.run_steps(2);
    assert!(p(&h).stabilizace.as_ref().unwrap().dokresleni);

    h.state_mut()
        .uprav(|p| p.stabilizace.as_mut().unwrap().sila = 0.);
    h.run_steps(2);
    h.get_by_label("Nic nechybí, dokreslovat není třeba.");
}

#[test]
fn dron_mereni_nemeni_otisk_blikani() {
    let mut p = Projekt::novy("Test", vec![]);
    let pred = Aplikace::otisk(&p);
    p.stabilizace = Some(Stabilizace::default());
    assert_eq!(Aplikace::otisk(&p), pred);
    p.stabilizace = Some(Stabilizace {
        zapnuto: false,
        mereni: Some(MereniPohybu {
            pozy: vec![Poza::default()],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(Aplikace::otisk(&p), pred);
    p.stabilizace.as_mut().unwrap().zapnuto = true;
    assert_eq!(Aplikace::otisk(&p), pred);
}

fn zmereno(p: &mut Projekt, odhady: usize, max_priblizeni: f32) {
    p.stabilizace = Some(Stabilizace {
        max_priblizeni,
        mereni: Some(MereniPohybu {
            pozy: (0..p.snimky.len())
                .map(|i| Poza {
                    x: if i % 2 == 0 { 0.06 } else { -0.06 },
                    odhad: i < odhady,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    });
}

#[test]
fn dron_sekce_rezim_varovani_a_reset() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 6);
    assert!(h.query_by_label("Stativ").is_none());
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    h.get_by_label("Stativ");
    // Před prvním měřením se režim nevolí, aplikace ho pozná sama.
    assert!(h.query_by_label("Pohyb kamery: Kamera jede").is_none());

    h.state_mut()
        .uprav(|p| p.korekce = vec![Default::default(); 6]);
    let otisk = Aplikace::otisk(p(&h));
    h.state_mut().otevreny.as_mut().unwrap().bok.otisk = Some(otisk);
    assert_eq!(h.state().deflicker_plati(), Some(true));
    h.state_mut().uprav(|p| {
        zmereno(p, 1, 1.);
        p.stabilizace.as_mut().unwrap().dokresleni = false;
    });
    h.run_steps(2);
    assert_eq!(h.state().deflicker_plati(), Some(true));
    h.get_by_label("Změřit znovu");
    h.get_by_label("Dron");
    h.get_by_label("Povolené přiblížení stačí jen na 0 % síly. Zvyšte ho, nebo sílu snižte.");
    for (n, text) in [
        (
            1,
            "1\u{a0}snímek nešel změřit. Pohyb se dopočítal ze sousedů.",
        ),
        (
            3,
            "3\u{a0}snímky nešly změřit. Pohyb se dopočítal ze sousedů.",
        ),
        (
            5,
            "5\u{a0}snímků nešlo změřit. Pohyb se dopočítal ze sousedů.",
        ),
    ] {
        h.state_mut().uprav(|p| zmereno(p, n, 1.));
        h.run_steps(2);
        h.get_by_label(text);
    }
    let pred = p(&h).stabilizace.clone();
    klepni(&mut h, "Kolejnice");
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        RezimStabilizace::Plynule
    );
    klepni(&mut h, "Upřesnit");
    h.get_by_label("Plynulost");
    h.state_mut().zpet(false);
    h.run_steps(2);
    assert_eq!(p(&h).stabilizace, pred);
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        pred.as_ref().unwrap().rezim
    );
    // Kontrola klidu se počítá na pozadí a pak přidá řádek nad tlačítko.
    cekej(&mut h);
    klepni(&mut h, "Vynulovat: Stabilizace");
    assert!(p(&h).stabilizace.is_none());
}

#[test]
fn dron_kontrola_ukazuje_neklid() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 6);
    h.state_mut().uprav(|p| {
        zmereno(p, 0, 1.25);
        let s = p.stabilizace.as_mut().unwrap();
        s.sila = 100. * 5. / 6.;
        let m = s.mereni.as_mut().unwrap();
        let meta = &p.snimky[0].hlavni().meta;
        let polomer = f64::from(meta.sirka).hypot(f64::from(meta.vyska)) / 2.;
        let posun = 2.4 * f64::from(meta.sirka) / (1920. * polomer * 2.);
        for (i, poza) in m.pozy.iter_mut().enumerate() {
            poza.x = if i % 2 == 0 { 0. } else { posun };
        }
        m.kroky = kroky_z_posunu(&m.pozy);
    });
    h.run_steps(2);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    h.get_by_label("Neklid obrazu klesl z 2,4 na 0,4 bodu.");
}

fn kroky_z_posunu(pozy: &[Poza]) -> Vec<Option<Poza>> {
    std::iter::once(None)
        .chain(pozy.windows(2).map(|w| {
            Some(Poza {
                x: w[1].x - w[0].x,
                ..Default::default()
            })
        }))
        .collect()
}

#[test]
fn dron_kontrola_mista_a_vynechani_snimku() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 15);
    h.state_mut().uprav(|p| {
        zmereno(p, 0, 1.25);
        let s = p.stabilizace.as_mut().unwrap();
        let m = s.mereni.as_mut().unwrap();
        m.pozy.fill(Poza::default());
        m.pozy[3].x = 0.04;
        m.pozy[10].x = 0.04;
        m.kroky = kroky_z_posunu(&[Poza::default(); 15]);
    });
    h.run_steps(2);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    h.get_by_label("S tímto nastavením je obraz neklidnější než původní záběr. Zkuste nižší sílu nebo vyšší plynulost.");
    h.get_by_label("Obraz ještě cukne na 2 místech.");
    for i in [3, 10, 3] {
        klepni(&mut h, "Ukázat další místo");
        assert_eq!(h.state().pohled.snimek, i);
    }

    h.state_mut().uprav(|p| p.snimky[3].vynechan = true);
    h.run_steps(2);
    h.get_by_label("Obraz ještě cukne na 1 místě.");
    klepni(&mut h, "Ukázat další místo");
    assert_eq!(h.state().pohled.snimek, 10);

    h.state_mut().uprav(|p| {
        assert!(p.nastav_stabilizaci().unwrap().zhorsuje());
        assert!(!p.stabilizace.as_ref().unwrap().zapnuto);
    });
    h.run_steps(2);
    assert!(h.query_by_label("Ukázat další místo").is_none());
}

#[test]
fn dron_skvrna_pouziva_souradnice_fotografie() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 1700.), 1., 6);
    h.state_mut().uprav(|p| zmereno(p, 0, 1.25));
    h.state_mut().pohled.nastroj = Nastroj::Skvrny;
    h.run_steps(2);
    let r = h.state().nahled.obraz.unwrap();
    let projekt = p(&h);
    let plan = projekt.plan_stabilizace().unwrap();
    let i = h.state().pohled.snimek;
    let m = &projekt.snimky[i].hlavni().meta;
    let rozmer = [m.sirka as f32, m.vyska as f32];
    let z = plan.zobrazeni[i];
    let od = r.center();
    let kam = od + vec2(35., 23.);
    mys(&mut h, od, true);
    mys(&mut h, od, false);
    h.run_steps(2);
    let cil = p(&h).skvrny[0].cil;
    let poloha = r.min + r.size() * Vec2::from(z.z_podilu(rozmer, cil));
    assert!(poloha.distance(od) < 0.1);
    tahni(&mut h, poloha, kam);
    let cil = Vec2::from(p(&h).skvrny[0].cil);
    let ocekavano = Vec2::from(z.na_podil(rozmer, ((kam - r.min) / r.size()).into()));
    assert!((cil - ocekavano).length() < 0.001);
}

fn pockej_na_mereni(h: &mut H) {
    for _ in 0..4000 {
        h.run_steps(1);
        if h.state().uloha(stroj::Uloha::Stabilizace).is_none() {
            h.run_steps(2);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Měření pohybu nedoběhlo.");
}

#[test]
fn dron_neuspesne_prvni_mereni_neprida_krok_zpet() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 1);
    let nazev = p(&h).nazev.clone();
    h.state_mut().uprav(|p| p.nazev = "Změna".into());
    h.run_steps(2);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    klepni(&mut h, "Poznat pohyb automaticky");
    assert!(p(&h).stabilizace.is_none());
    pockej_na_mereni(&mut h);
    assert!(h.state().hlasky.iter().any(|z| z.chyba));
    assert!(p(&h).stabilizace.is_none());
    h.state_mut().zpet(false);
    assert_eq!(p(&h).nazev, nazev);
}

fn zmereny_let<const N: usize>(d: &std::path::Path, posun: [u32; N]) -> H {
    let mut h = aplikace(d, vec2(1512., 2250.), 1.);
    let mut fotky = fotky(d, N);
    for (f, posun) in fotky.iter_mut().zip(posun) {
        let o = image::RgbImage::from_fn(512, 384, |x, y| {
            let mut k = (x + posun).wrapping_mul(376_047_383) ^ y.wrapping_mul(1_103_515_245);
            k ^= k >> 13;
            k = k.wrapping_mul(1_274_126_177);
            image::Rgb([(k >> 24) as u8; 3])
        });
        o.save(&f.cesta).unwrap();
        (f.meta.sirka, f.meta.vyska) = o.dimensions();
    }
    let projekt = Projekt::novy("Test", jadro::seskup(fotky, 1).0);
    h.state_mut()
        .otevri_projekt(projekt, None, timelapse::soubory::Bok::default());
    cekej(&mut h);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    klepni(&mut h, "Dron");
    pockej_na_mereni(&mut h);
    h
}

#[test]
fn dron_sam_pozna_let() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = zmereny_let(d.path(), [0, 60, 120, 180, 240, 300]);
    assert!(p(&h).pohyb_zmeren());
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        RezimStabilizace::Plynule
    );
    // Volba uživatele platí i po novém měření.
    klepni(&mut h, "Stativ");
    klepni(&mut h, "Změřit znovu");
    pockej_na_mereni(&mut h);
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        RezimStabilizace::Zamknout
    );
}

#[test]
fn dron_prvni_mereni_a_omezena_sila() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = zmereny_let(d.path(), [0, 16, 0, 24, 8, 16]);
    assert!(p(&h).pohyb_zmeren());
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        RezimStabilizace::Zamknout
    );
    let projekt = p(&h);
    let k = projekt
        .kontrola_stabilizace(&projekt.plan_stabilizace().unwrap())
        .unwrap();
    assert!(k.po < k.pred, "{k:?}");
    let cisla = format!("{:.1} na {:.1}", k.pred, k.po).replace('.', ",");
    let zprava = format!("Roztřesený záběr je vyrovnaný. Neklid obrazu klesl z {cisla} bodu.");
    assert!(h.state().hlasky.iter().any(|z| z.text == zprava));
    h.state_mut().zpet(false);
    assert!(
        p(&h)
            .stabilizace
            .as_ref()
            .is_some_and(|s| s.mereni.is_none())
    );
    h.state_mut().zpet(true);

    for (rezim, text) in [
        (
            RezimStabilizace::Zamknout,
            "Záběr je vyrovnaný jen zčásti, kamera se hodně posouvá. Zkuste volbu Kamera jede.",
        ),
        (
            RezimStabilizace::Plynule,
            "Záběr je vyrovnaný jen zčásti. Pomůže vyšší přiblížení.",
        ),
    ] {
        h.state_mut().uprav(|p| {
            let s = p.stabilizace.as_mut().unwrap();
            s.rezim = rezim;
            s.profil = Some(match rezim {
                RezimStabilizace::Zamknout => ProfilZaberu::Stativ,
                RezimStabilizace::Plynule => ProfilZaberu::Kolejnice,
            });
            s.max_priblizeni = 1.;
            s.dokresleni = false;
            s.zkresleni = 0.;
            s.zkresleni_auto = false;
        });
        h.run_steps(2);
        klepni(&mut h, "Změřit znovu");
        pockej_na_mereni(&mut h);
        assert!(h.state().hlasky.iter().any(|z| z.text == text));
    }

    let tlacitko = h.get_by_label("Změřit znovu").rect().center();
    mys(&mut h, tlacitko, true);
    mys(&mut h, tlacitko, false);
    let mut dalsi = p(&h).clone();
    dalsi.nazev = "Jiný projekt".into();
    dalsi.stabilizace = None;
    h.state_mut()
        .otevri_projekt(dalsi, None, timelapse::soubory::Bok::default());
    cekej(&mut h);
    assert!(p(&h).stabilizace.is_none());
}

#[test]
fn dron_dopocita_prudkou_otocku_a_zmeri_znovu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    // Klidný let a mezi osmým a devátým snímkem skok přes 30 % obrazu.
    let posun = std::array::from_fn::<_, 15, _>(|i| 6 * i as u32 + if i > 7 { 150 } else { 0 });
    let mut h = zmereny_let(d.path(), posun);
    assert!(p(&h).pohyb_zmeren());
    let otocky = p(&h).rychle_otocky();
    assert!(matches!(otocky[..], [(7, 1..=5)]), "{otocky:?}");
    let n = otocky[0].1;
    h.get_by_label_contains("Dron se na 1\u{a0}místě prudce otočí.");
    klepni(&mut h, "Dopočítat otočky");
    assert_eq!(p(&h).snimky.len(), 15 + n);
    for (i, s) in p(&h).snimky.iter().enumerate() {
        assert_eq!(s.dopocet.is_some(), (8..8 + n).contains(&i), "{i}");
    }
    // Měření starého počtu snímků neplatí, aplikace hned změří nové.
    pockej_na_mereni(&mut h);
    assert!(p(&h).pohyb_zmeren());
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().profil_zaberu(),
        ProfilZaberu::Dron
    );
    h.run_steps(2);
    assert!(h.query_by_label("Dopočítat otočky").is_none());
    h.state_mut().zpet(false);
    h.state_mut().zpet(false);
    assert_eq!(p(&h).snimky.len(), 15);
}

#[test]
fn dron_vystrihne_otocku_a_vrati_ji() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 60);
    h.state_mut()
        .nastav_krok(timelapse::aplikace::Krok::Vyrovnani);
    h.run_steps(3);
    h.state_mut().uprav(|p| {
        zmereno(p, 0, 1.25);
        let s = p.stabilizace.as_mut().unwrap();
        s.nastav_profil(ProfilZaberu::Dron);
        let m = s.mereni.as_mut().unwrap();
        for (i, q) in (0..).zip(&mut m.pozy) {
            *q = Poza::ze_slozek([
                0.01 * f64::from(i) + 0.6 * f64::from((i - 29).clamp(0, 4)),
                0.,
                0.,
                0.,
            ]);
        }
        m.kroky = kroky_z_posunu(&m.pozy);
    });
    h.run_steps(3);
    let vynechane = |h: &H| p(h).snimky.iter().filter(|s| s.vynechan).count();
    h.get_by_label(
        "Dron se na 1\u{a0}místě prudce otočí jinam. Tato část (3\u{a0}snímky) by ve videu rušila.",
    );
    klepni(&mut h, "Vystřihnout otočku");
    assert_eq!(vynechane(&h), 3);
    assert!(p(&h).pohyb_zmeren());
    assert!(h.query_by_label("Vystřihnout otočku").is_none());
    h.state_mut().zpet(false);
    h.run_steps(2);
    assert_eq!(vynechane(&h), 0);
    klepni(&mut h, "Vystřihnout otočku");
    h.state_mut().jdi(31);
    h.run_steps(3);
    uloz(&mut h, "dron-vystrizeno");
    klepni(&mut h, "Vrátit do videa");
    assert_eq!(vynechane(&h), 0);
    h.get_by_label("Vystřihnout otočku");
}
