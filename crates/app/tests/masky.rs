mod spolecne;

use eframe::egui::{Key, Modifiers, vec2};
use spolecne::*;
use timelapse::{aplikace::Krok, panely::Nastroj};

#[test]
fn masky_mezi_klici_a_jeden_krok_zpet_za_tah() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 2250.), 1., 12);
    h.state_mut()
        .uprav(|p| p.klice = [(0, Default::default()), (8, Default::default())].into());
    h.run_steps(2);
    klepni(&mut h, "Masky");
    klepni(&mut h, "Přechod");
    let m = p(&h).klice[&0].masky[0];
    assert_eq!(m.upravy.expozice, -0.7);
    assert!(p(&h).klice[&8].masky.is_empty());
    let mut jina = m;
    jina.sila = 25.;
    h.state_mut()
        .uprav(|p| p.klice.entry(5).or_default().masky.push(jina));
    h.run_steps(2);
    klepni(&mut h, "Přidat do všech záchytných");
    assert_eq!(p(&h).klice[&5].masky, [jina]);
    assert_eq!(p(&h).klice[&8].masky, [m]);
    let r = h.state().nahled.obraz.unwrap();
    let od = r.min + r.size() * vec2(0.5, 0.4);
    tahni(&mut h, od, od + vec2(65., 35.));
    assert_ne!(p(&h).klice[&0].masky[0].tvar, m.tvar);
    assert_eq!(p(&h).klice[&8].masky, [m]);
    h.state_mut().zpet(false);
    h.run_steps(2);
    assert_eq!(p(&h).klice[&0].masky, [m]);
    klepni(&mut h, "Elipsa");
    assert_ne!(p(&h).klice[&0].masky[1].id, m.id);
    klavesa(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().pohled.nastroj, Nastroj::Zadny);
    klepni(&mut h, "Elipsa 2");
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(p(&h).klice[&0].masky, [m]);
    klepni(&mut h, "Přechod 1");
    h.state_mut().prepni_orez();
    assert_eq!(h.state().pohled.nastroj, Nastroj::Zadny);
    h.state_mut().nastav_krok(Krok::Upravy);
    h.run_steps(2);
    klepni(&mut h, "Přechod 1");
    klavesa(&mut h, Modifiers::NONE, Key::B);
    assert_eq!(h.state().pohled.nastroj, Nastroj::Zadny);
}

#[test]
fn skvrny_lze_presunout_a_smazat_bez_zmeny_klicu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), vec2(1512., 1700.), 1., 12);
    klepni(&mut h, "Skvrny na snímači");
    klepni(&mut h, "Odstranit skvrny");
    let r = h.state().nahled.obraz.unwrap();
    mys(&mut h, r.center(), true);
    mys(&mut h, r.center(), false);
    h.run_steps(2);
    let s = p(&h).skvrny[0];
    let od = r.min + r.size() * eframe::egui::Vec2::from(s.zdroj);
    tahni(&mut h, od, od + vec2(35., 23.));
    assert_ne!(p(&h).skvrny[0].zdroj, s.zdroj);
    assert_eq!(p(&h).skvrny[0].cil, s.cil);
    tahni(&mut h, r.center(), r.center() - vec2(42., 0.));
    assert_ne!(p(&h).skvrny[0].cil, s.cil);
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert!(p(&h).skvrny.is_empty());
    assert_eq!(p(&h).klice.len(), 1);
    assert_eq!(p(&h).klice[&0], jadro::Upravy::default());
    h.state_mut().nastav_krok(Krok::Deflicker);
    h.run_steps(2);
    assert_eq!(h.state().pohled.nastroj, Nastroj::Zadny);
}

#[test]
fn bez_vybrane_skvrny_delete_ponecha_posledni_klic() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 12);
    h.state_mut().prepni_klic();
    assert!(p(&h).klice.contains_key(&0));
    h.state_mut().pohled.nastroj = Nastroj::Skvrny;
    klavesa(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(p(&h).klice.len(), 1);
    assert_eq!(p(&h).klice[&0], jadro::Upravy::default());
}
