mod spolecne;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::kittest::Queryable;
use jadro::Jazyk;
use spolecne::*;
use timelapse::aplikace::Krok;

fn blikani(slozka: &std::path::Path) -> H {
    let mut h = s_projektem(slozka, MALE, 1., 12);
    h.state_mut().nastav_krok(Krok::Deflicker);
    cekej(&mut h);
    h
}

#[test]
fn zdroj_zachova_oblasti() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = blikani(d.path());
    klepni(&mut h, "Vybraná oblast");
    let oblasti = vec![[0.1, 0.1, 0.7, 0.4]];
    h.state_mut()
        .uprav(|p| p.deflicker.oblasti.clone_from(&oblasti));
    h.run_steps(2);
    klepni(&mut h, "Celá fotka");
    assert!(p(&h).deflicker.oblasti.is_empty());
    assert!(!p(&h).deflicker.nebe);
    klepni(&mut h, "Vybraná oblast");
    assert_eq!(p(&h).deflicker.oblasti, oblasti);
    klepni(&mut h, "Nebe");
    assert!(p(&h).deflicker.nebe);
    assert_eq!(p(&h).deflicker.oblasti, oblasti);
    klepni(&mut h, "Celá fotka");
    assert!(p(&h).deflicker.oblasti.is_empty());
    assert!(!p(&h).deflicker.nebe);
    klepni(&mut h, "Vybraná oblast");
    assert_eq!(p(&h).deflicker.oblasti, oblasti);
}

fn pockej_na_krivku(h: &mut H) {
    for _ in 0..15 {
        if h.state()
            .stroj
            .krivky()
            .cil
            .iter()
            .filter(|ev| ev.is_finite())
            .count()
            >= 2
        {
            h.run_steps(2);
            return;
        }
        cekej(h);
    }
    panic!("Měření jasu nedoběhlo");
}

fn graf(h: &H) -> Rect {
    h.get_by_label(jadro::t!("Křivka jasu", "Brightness curve"))
        .rect()
}

#[test]
fn graf_v_nejmensim_okne_v_obou_jazycich() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = blikani(d.path());
    pockej_na_krivku(&mut h);
    let jazyk = jadro::jazyk();
    for j in [Jazyk::Cestina, Jazyk::Anglictina] {
        jadro::nastav_jazyk(j);
        h.state_mut().nastav_krok(Krok::Deflicker);
        h.run_steps(2);
        let velky = graf(&h);
        let pas = h.get_by_label(jadro::t!("Filmový pás", "Filmstrip")).rect();
        assert!(Rect::from_min_size(Pos2::ZERO, MALE).contains_rect(velky.union(pas)));
        assert!(velky.bottom() <= pas.top());
        assert!(velky.top() > MALE.y / 3.);
        h.state_mut().nastav_krok(Krok::Export);
        h.run_steps(2);
        assert!(velky.height() >= 2. * graf(&h).height());
    }
    jadro::nastav_jazyk(jazyk);
}

fn cilove_body(tvar: &Shape) -> Option<&[Pos2]> {
    match tvar {
        Shape::Path(p) if p.stroke.width == 2.75 => Some(&p.points),
        Shape::Vec(tvary) => tvary.iter().find_map(cilove_body),
        _ => None,
    }
}

fn bod_cile(h: &H, x: Option<f32>) -> Pos2 {
    let body = h
        .output()
        .shapes
        .iter()
        .find_map(|s| cilove_body(&s.shape))
        .expect("cílová křivka se vykreslila");
    x.map_or(body[body.len() / 2], |x| {
        *body
            .iter()
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .unwrap()
    })
}

#[test]
fn tah_bodu_a_smazani_dvojklikem_nebo_delete() {
    let _cip = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = blikani(d.path());
    pockej_na_krivku(&mut h);
    let od = bod_cile(&h, None);
    let kam = pos2(od.x, od.y - 20.);
    mys(&mut h, od, true);
    for dy in [8., 14., 20.] {
        h.event(Event::PointerMoved(od - vec2(0., dy)));
        h.run_steps(1);
    }
    assert!(h.output().shapes.iter().any(|s| {
        matches!(&s.shape, Shape::Circle(c) if c.radius == 4.5 && c.center.distance(kam) < 1.)
    }));
    mys(&mut h, kam, false);
    assert_eq!(p(&h).deflicker.dlouhodoba.len(), 1);
    assert!(
        p(&h)
            .deflicker
            .dlouhodoba
            .values()
            .all(|v| *v > 0. && *v <= 3.)
    );
    h.state_mut().zpet(false);
    assert!(p(&h).deflicker.dlouhodoba.is_empty());
    h.state_mut().zpet(true);
    h.run_steps(3);
    let bod = bod_cile(&h, Some(od.x));
    // Krok testu trvá čtvrt sekundy, oba stisky proto musí přijít najednou.
    for dole in [true, false, true, false] {
        h.input_mut().events.push(Event::PointerButton {
            pos: bod,
            button: PointerButton::Primary,
            pressed: dole,
            modifiers: Modifiers::NONE,
        });
    }
    h.run_steps(2);
    assert!(p(&h).deflicker.dlouhodoba.is_empty());
    h.state_mut().zpet(false);
    h.run_steps(3);
    assert_eq!(p(&h).deflicker.dlouhodoba.len(), 1);
    let bod = h
        .output()
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Circle(c) if c.radius == 4.5 => Some(c.center),
            _ => None,
        })
        .expect("obnovený bod jasu se vykreslil");
    mys(&mut h, bod, true);
    mys(&mut h, bod, false);
    assert_eq!(p(&h).deflicker.dlouhodoba.len(), 1);
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert!(p(&h).deflicker.dlouhodoba.is_empty());
}

#[test]
fn nebe_hledani_a_vysledek() {
    let _cip = cip();
    for s_oblohou in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let projekt = projekt(d.path(), 5);
        for s in &projekt.snimky {
            image::RgbImage::from_fn(320, 192, |x, y| {
                if s_oblohou && y < 96 {
                    image::Rgb([101, 151, 194])
                } else if (x / 8 + y / 8) % 2 == 0 {
                    image::Rgb([48; 3])
                } else {
                    image::Rgb([170; 3])
                }
            })
            .save(&s.hlavni().cesta)
            .unwrap();
        }
        let mut h = aplikace(d.path(), MALE, 1.);
        h.state_mut()
            .otevri_projekt(projekt, None, Default::default());
        h.state_mut().nastav_krok(Krok::Deflicker);
        h.run_steps(3);
        assert!(h.state().stroj.stav_nebe().is_none());
        klepni(&mut h, "Nebe");
        assert!(p(&h).deflicker.nebe);
        for _ in 0..10 {
            if !matches!(h.state().stroj.stav_nebe(), Some(stroj::StavNebe::HledaSe)) {
                break;
            }
            cekej(&mut h);
        }
        match h.state().stroj.stav_nebe() {
            Some(stroj::StavNebe::Nalezena(m)) if s_oblohou => {
                assert_eq!(m.vahy.len(), (m.sirka * m.vyska) as usize);
            }
            Some(stroj::StavNebe::Nenalezena) if !s_oblohou => {}
            stav => panic!("Neočekávaný stav pro oblohu={s_oblohou}: {stav:?}"),
        }
    }
}
