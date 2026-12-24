mod spolecne;

use eframe::egui::{Vec2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::{MereniPohybu, Metadata, Poza, Projekt, RezimStabilizace, Stabilizace};
use spolecne::*;
use timelapse::{aplikace::Aplikace, dialogy::je_dron, panely::Nastroj};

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
fn dron_otisk_jen_zapnuteho_mereni() {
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
    assert_ne!(Aplikace::otisk(&p), pred);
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
    assert!(h.query_by_label("Vyrovnat záběr z dronu").is_none());
    klepni(&mut h, "Dron");
    h.get_by_label("Vyrovnat záběr z dronu");
    klepni(&mut h, "Let dronu: Dron letí");
    assert!(p(&h).stabilizace.is_none());

    h.state_mut()
        .uprav(|p| p.korekce = vec![Default::default(); 6]);
    let otisk = Aplikace::otisk(p(&h));
    h.state_mut().otevreny.as_mut().unwrap().bok.otisk = Some(otisk);
    assert_eq!(h.state().deflicker_plati(), Some(true));
    h.state_mut().uprav(|p| zmereno(p, 1, 1.));
    h.run_steps(2);
    assert_eq!(h.state().deflicker_plati(), Some(false));
    h.get_by_label("Úpravy se změnily. Spusťte dopočet znovu.");
    h.get_by_label("Změřit znovu");
    h.get_by_label("Vyrovnání zapnuté");
    h.get_by_label("Povolené přiblížení stačí jen na 0 % síly. Zvyšte ho, nebo sílu snižte.");
    for (n, text) in [
        (
            1,
            "1\u{a0}snímek nešel změřit, pohyb se dopočítal ze sousedů.",
        ),
        (
            3,
            "3\u{a0}snímky nešly změřit, pohyb se dopočítal ze sousedů.",
        ),
        (
            5,
            "5\u{a0}snímků nešlo změřit, pohyb se dopočítal ze sousedů.",
        ),
    ] {
        h.state_mut().uprav(|p| zmereno(p, n, 1.));
        h.run_steps(2);
        h.get_by_label(text);
    }
    let pred = p(&h).stabilizace.clone();
    klepni(&mut h, "Let dronu: Dron letí");
    assert_eq!(
        p(&h).stabilizace.as_ref().unwrap().rezim,
        RezimStabilizace::Plynule
    );
    h.get_by_label("Plynulost");
    h.state_mut().zpet(false);
    h.run_steps(2);
    assert_eq!(p(&h).stabilizace, pred);
    assert!(h.query_by_label("Plynulost").is_none());
    klepni(&mut h, "Vynulovat: Dron");
    assert!(p(&h).stabilizace.is_none());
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
