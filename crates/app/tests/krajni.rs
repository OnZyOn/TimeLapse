//! Krajní situace okna: málo fotek, chybějící zdroje, práce na pozadí a FullAuto. Bez sítě.
mod spolecne;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use jadro::*;
use spolecne::*;
use timelapse::aplikace::*;
use timelapse::dialogy::Dialog;
use timelapse::panely::auto::Faze;
use timelapse::soubory::Bok;

const KLAVESY: [Key; 14] = [
    Key::Delete,
    Key::Backspace,
    Key::K,
    Key::C,
    Key::Space,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Home,
    Key::End,
    Key::B,
    Key::Z,
    Key::Escape,
];

fn vsechny_kroky(h: &mut H, popis: &str) {
    for k in Krok::VSE {
        h.state_mut().nastav_krok(k);
        h.run_steps(3);
        for klavesu in KLAVESY {
            klavesa(h, Modifiers::NONE, klavesu);
            klavesa(h, Modifiers::SHIFT, klavesu);
        }
        for _ in 0..3 {
            klavesa(h, Modifiers::COMMAND, Key::Z);
        }
        for _ in 0..3 {
            klavesa(h, Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
        }
        h.run_steps(2);
        assert!(
            h.state().projekt().is_none_or(|p| !p.klice.is_empty()),
            "{popis} {k:?}: zmizely záchytné"
        );
        h.render().unwrap_or_else(|e| panic!("{popis} {k:?}: {e}"));
    }
}

#[test]
fn vsechny_kroky_s_malem_fotek_i_bez_zdroju() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let jazyk = jadro::jazyk();
    for j in [Jazyk::Cestina, Jazyk::Anglictina] {
        jadro::nastav_jazyk(j);
        let mut h = aplikace(d.path(), MALE, 1.);
        vsechny_kroky(&mut h, "bez projektu");
        for n in [1, 2, 3] {
            let p = projekt(d.path(), n);
            h.state_mut().otevri_projekt(p, None, Bok::default());
            cekej(&mut h);
            vsechny_kroky(&mut h, &format!("{n} fotek"));
            let mut p = projekt(d.path(), n);
            p.snimky.iter_mut().for_each(|s| s.vynechan = true);
            p.dopln_zachytnou();
            h.state_mut().otevri_projekt(p, None, Bok::default());
            cekej(&mut h);
            vsechny_kroky(&mut h, &format!("{n} vynechaných"));
            let p = projekt(d.path(), n);
            for s in &p.snimky {
                std::fs::remove_file(&s.fotky[0].cesta).unwrap();
            }
            h.state_mut().otevri_projekt(p, None, Bok::default());
            cekej(&mut h);
            h.state_mut().dialog = None;
            vsechny_kroky(&mut h, &format!("{n} chybějících"));
        }
    }
    jadro::nastav_jazyk(jazyk);
}

/// Nechá FullAuto běžet; na chybě zvolí pokračování bez kroku.
fn projdi_auto(h: &mut H, popis: &str) {
    let zacatek = std::time::Instant::now();
    while h.state().panel.auto.faze().is_some() {
        h.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert!(
            h.state().uloha(stroj::Uloha::Export).is_none(),
            "{popis}: spustil export"
        );
        let dal = t!("Pokračovat bez tohoto kroku", "Continue without this step");
        if h.query_by_label(dal).is_some() {
            klepni(h, dal);
        }
        assert!(
            zacatek.elapsed().as_secs() < 60,
            "{popis}: uvízlo v {:?}",
            h.state().panel.auto.faze()
        );
    }
}

fn spust_auto(h: &mut H, p: Projekt) {
    h.state_mut()
        .proved(Dalsi::DokoncitImport(Box::new(p), vec![], false, true));
}

#[test]
fn fullauto_s_malem_fotek_a_vadnymi_neuvizne() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    for n in [1, 2, 3] {
        let p = projekt(d.path(), n);
        spust_auto(&mut h, p);
        projdi_auto(&mut h, &format!("{n} fotek"));
    }
    for vadne in [1, 3] {
        let p = projekt(d.path(), 3);
        for s in p.snimky.iter().take(vadne) {
            std::fs::write(&s.fotky[0].cesta, b"useknuto").unwrap();
        }
        spust_auto(&mut h, p);
        projdi_auto(&mut h, &format!("{vadne} vadných"));
    }
    let mut hdr = Projekt::novy("hdr", seskup(fotky(d.path(), 7), 3).0);
    hdr.snimky[0].fotky.truncate(1);
    hdr.snimky[0].reference = 0;
    spust_auto(&mut h, hdr);
    projdi_auto(&mut h, "smíšené HDR");
    assert!(h.state().panel.auto.faze() != Some(Faze::Porovnani));
}

#[test]
fn jiny_projekt_a_zavreni_behem_prace() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    for prodleva in [0, 1, 3, 12] {
        let p = projekt(d.path(), 12);
        spust_auto(&mut h, p);
        h.run_steps(prodleva);
        let p = projekt(d.path(), 3);
        h.state_mut().otevri_projekt(p, None, Bok::default());
        h.state_mut().nastav_krok(Krok::Deflicker);
        h.state_mut().deflickeruj();
        h.run_steps(prodleva);
        h.state_mut().zpet(false);
        h.state_mut().zpet(true);
        h.state_mut().zavri_projekt();
        h.state_mut().dialog = None;
        cekej(&mut h);
        assert!(h.state().panel.auto.faze().is_none());
        let p = projekt(d.path(), 2);
        h.state_mut().otevri_projekt(p, None, Bok::default());
        cekej(&mut h);
        assert!(h.state().projekt().unwrap().korekce.is_empty());
    }
}

#[test]
fn import_prerusenym_otevrenim_nezustane_viset() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    let f = fotky(d.path(), 40);
    h.state_mut()
        .prijmi(f.iter().map(|f| f.cesta.clone()).collect());
    assert!(h.state().importuje);
    let p = projekt(d.path(), 2);
    h.state_mut().otevri_projekt(p, None, Bok::default());
    cekej(&mut h);
    assert!(!h.state().importuje);
}

/// Podvržený nástroj Claude. Skutečná služba se nesmí nikdy spustit.
#[cfg(unix)]
struct PodvrzenaAi {
    slozka: tempfile::TempDir,
    path: std::ffi::OsString,
}
#[cfg(unix)]
impl PodvrzenaAi {
    fn nova(dotaz: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let slozka = tempfile::tempdir().unwrap();
        let volani = slozka.path().join("volani");
        let skript = format!(
            "#!/bin/sh\ncase \" $* \" in *\" status \"*) echo '{{\"loggedIn\":true,\"authMethod\":\"claude.ai\"}}'; exit;; esac\necho x >> '{}'\n/bin/cat >/dev/null\n{dotaz}\n",
            volani.display()
        );
        let cesta = slozka.path().join("claude");
        std::fs::write(&cesta, skript).unwrap();
        std::fs::set_permissions(&cesta, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let novy = std::env::join_paths(
            std::iter::once(slozka.path().to_owned()).chain(std::env::split_paths(&path)),
        )
        .unwrap();
        // SAFETY: zkoušky s čipem běží po jedné a proměnnou čtou až jimi spuštěná vlákna.
        unsafe { std::env::set_var("PATH", novy) };
        Self { slozka, path }
    }
    fn volani(&self) -> usize {
        std::fs::read_to_string(self.slozka.path().join("volani")).map_or(0, |s| s.lines().count())
    }
}
#[cfg(unix)]
impl Drop for PodvrzenaAi {
    fn drop(&mut self) {
        // SAFETY: viz `nova`.
        unsafe { std::env::set_var("PATH", &self.path) };
    }
}

fn cekej_na_stav(h: &mut H, co: &str, plati: impl Fn(&H) -> bool) {
    let zacatek = std::time::Instant::now();
    while !plati(h) {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(10));
        // Bez grafické karty trvá export stovek snímků i přes půl minuty.
        assert!(zacatek.elapsed().as_secs() < 180, "nedočkali jsme se: {co}");
    }
}

#[cfg(unix)]
fn aplikace_s_ai(d: &std::path::Path) -> H {
    let mut h = aplikace(d, eframe::egui::vec2(1512., 1500.), 1.);
    let a = h.state_mut();
    a.prostredi.offline = false;
    a.nastaveni.kontrolovat = false;
    a.nastaveni.sluzba = asistent::Sluzba::Claude;
    h
}

/// Projde FullAuto na AI rozpočítání se dvěma různými záchytnými.
#[cfg(unix)]
fn na_rozpocet(h: &mut H, p: Projekt) {
    spust_auto(h, p);
    let zkus = t!("Zkusit znovu", "Try again");
    cekej_na_stav(h, "chyba úprav", |h| h.query_by_label(zkus).is_some());
    h.state_mut().uprav(|p| {
        p.rozmisti_zachytne(2);
        p.klice.values_mut().last().unwrap().expozice = 1.;
    });
    klepni(
        h,
        t!("Pokračovat bez tohoto kroku", "Continue without this step"),
    );
}

#[test]
#[cfg(unix)]
fn zrusene_ai_rozpocitani_fullauto_neopakuje() {
    let _c = cip();
    let ai = PodvrzenaAi::nova("case \"$*\" in *'\"useky\"'*) exec /bin/sleep 20;; esac");
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace_s_ai(d.path());
    na_rozpocet(&mut h, projekt(d.path(), 6));
    cekej_na_stav(&mut h, "dotaz rozpočítání", |_| ai.volani() == 2);
    h.run_steps(3);
    klepni(&mut h, t!("Zrušit", "Cancel"));
    cekej(&mut h);
    cekej(&mut h);
    assert_eq!(ai.volani(), 2, "zrušený dotaz se poslal znovu");
    assert!(!h.state().asist.bezi());
    assert!(!h.state().panel.auto.bezi());
    assert_eq!(h.state().panel.auto.faze(), Some(Faze::Rozpocet));
}

#[test]
#[cfg(unix)]
fn bez_site_fullauto_nevola_ai_ani_pri_rozpocitani() {
    let _c = cip();
    let ai = PodvrzenaAi::nova("exit 1");
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace_s_ai(d.path());
    h.state_mut().prostredi.offline = true;
    na_rozpocet(&mut h, projekt(d.path(), 6));
    projdi_auto(&mut h, "bez sítě");
    assert_eq!(ai.volani(), 0);
}

#[test]
#[cfg(unix)]
fn fullauto_prezije_vadnou_i_zaseknutou_ai() {
    let _c = cip();
    for odpoved in [
        "",
        "printf '{\"type\":\"result\",\"structured_out'",
        "echo 'Tady je návrh: {}'",
        "echo '{\"type\":\"result\",\"is_error\":false,\"structured_output\":{\"vysvetleni\":\"ok\"}}'",
        "exit 7",
    ] {
        let ai = PodvrzenaAi::nova(odpoved);
        let d = tempfile::tempdir().unwrap();
        let mut h = aplikace_s_ai(d.path());
        spust_auto(&mut h, projekt(d.path(), 3));
        let zkus = t!("Zkusit znovu", "Try again");
        cekej_na_stav(&mut h, odpoved, |h| h.query_by_label(zkus).is_some());
        assert_eq!(ai.volani(), 1);
        assert!(h.state().asist.navrh.is_none());
        projdi_auto(&mut h, odpoved);
    }
    // Zaseknutý proces: zastavení, ruční zásah a změna služby, pokaždé bez uvíznutí.
    let ai = PodvrzenaAi::nova("exec /bin/sleep 20");
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace_s_ai(d.path());
    spust_auto(&mut h, projekt(d.path(), 3));
    cekej_na_stav(&mut h, "první dotaz", |_| ai.volani() == 1);
    for krok in Krok::VSE {
        h.state_mut().nastav_krok(krok);
        h.run_steps(2);
    }
    assert!(h.state().asist.bezi() && h.state().panel.auto.bezi());
    assert_eq!(ai.volani(), 1);
    klepni(&mut h, t!("Zastavit", "Stop"));
    assert!(!h.state().asist.bezi() && !h.state().panel.auto.bezi());
    klepni(&mut h, t!("Pokračovat ve FullAuto", "Resume FullAuto"));
    cekej_na_stav(&mut h, "druhý dotaz", |_| ai.volani() == 2);
    h.state_mut().uprav(|p| p.export.fps = 30);
    cekej(&mut h);
    assert!(!h.state().asist.bezi() && !h.state().panel.auto.bezi());
    assert!(h.state().asist.navrh.is_none());
    klepni(&mut h, t!("Pokračovat ve FullAuto", "Resume FullAuto"));
    cekej_na_stav(&mut h, "třetí dotaz", |_| ai.volani() == 3);
    let p = projekt(d.path(), 2);
    h.state_mut().otevri_projekt(p, None, Bok::default());
    cekej(&mut h);
    assert!(!h.state().asist.bezi() && h.state().panel.auto.faze().is_none());
}

#[test]
#[cfg(unix)]
fn zrusene_ai_upravy_fullauto_jen_pozastavi() {
    let _c = cip();
    let ai = PodvrzenaAi::nova("exec /bin/sleep 20");
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace_s_ai(d.path());
    spust_auto(&mut h, projekt(d.path(), 3));
    cekej_na_stav(&mut h, "dotaz na úpravy", |_| ai.volani() == 1);
    h.run_steps(3);
    h.state_mut().pohled.asistent = true;
    h.run_steps(2);
    klepni(&mut h, t!("Zrušit", "Cancel"));
    cekej(&mut h);
    assert!(!h.state().asist.bezi() && !h.state().panel.auto.bezi());
    assert!(
        h.query_by_label(t!("Zkusit znovu", "Try again")).is_none(),
        "zrušení se ohlásilo jako selhání AI"
    );
    assert!(
        h.query_by_label(t!("Pokračovat ve FullAuto", "Resume FullAuto"))
            .is_some()
    );
}

#[test]
fn zachytne_na_stejnem_snimku_vynechane_a_vic_nez_fotek() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    for n in [1, 3] {
        let p = projekt(d.path(), n);
        h.state_mut().otevri_projekt(p, None, Bok::default());
        h.state_mut().nastav_krok(Krok::Zachytne);
        cekej(&mut h);
        h.state_mut().uprav(|p| p.rozmisti_zachytne(50));
        assert!((1..=n).contains(&h.state().projekt().unwrap().klice.len()));
        for i in 0..n {
            klavesa(&mut h, Modifiers::NONE, Key::Home);
            for _ in 0..i {
                klavesa(&mut h, Modifiers::NONE, Key::ArrowRight);
            }
            // Dvakrát přidat, odebrat, vynechat a vrátit.
            for klavesu in [Key::K, Key::K, Key::Delete, Key::Delete, Key::K, Key::C] {
                klavesa(&mut h, Modifiers::NONE, klavesu);
                let p = h.state().projekt().unwrap();
                assert!(
                    !p.klice.is_empty() && p.klice.keys().all(|&k| k < n),
                    "{n} {i}"
                );
            }
            cekej(&mut h);
        }
        for krok in Krok::VSE {
            h.state_mut().nastav_krok(krok);
            h.run_steps(3);
            h.render().unwrap();
        }
    }
}

#[test]
fn export_zruseny_zmenou_zdroju_se_ohlasi() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 6);
    let vystup = d.path().join("výstup");
    std::fs::create_dir(&vystup).unwrap();
    h.state_mut().nastaveni.slozka_exportu = Some(vystup);
    h.state_mut().uprav(|p| {
        p.export.format = Format::Jpg;
        let vzor = p.snimky.clone();
        p.snimky = vzor.iter().cycle().take(2000).cloned().collect();
    });
    h.state_mut().nastav_krok(Krok::Export);
    cekej(&mut h);
    h.state_mut().exportuj();
    h.run_steps(2);
    assert!(h.state().uloha(stroj::Uloha::Export).is_some());
    h.state_mut().preskup(2);
    cekej_na_stav(&mut h, "konec exportu", |h| {
        h.state().uloha(stroj::Uloha::Export).is_none() && h.state().hlasky.iter().any(|z| z.chyba)
    });
}

#[test]
fn ciselne_pole_prazdne_obrovske_a_carka() {
    use timelapse::vzhled::precti_cislo;
    let obrovske = "9".repeat(400);
    for s in ["", " ", "-", ",", ".", "NaN", "inf", "1,2,3", &obrovske] {
        assert!(precti_cislo(s).is_none_or(f64::is_finite), "{s}");
    }
    assert_eq!(precti_cislo(""), None);
    assert_eq!(precti_cislo(&obrovske), None);
    assert_eq!(precti_cislo("1.5"), Some(1.5));
    assert_eq!(precti_cislo("1,5"), Some(1.5));
    assert_eq!(precti_cislo("99999999"), Some(99999999.));
}

fn text_do_pole(h: &mut H, hodnota: &str, potvrdit: Key) -> f32 {
    let r = h.get_by_label("Expozice").rect();
    let bod = eframe::egui::pos2(r.right() + 30., r.center().y);
    h.event(eframe::egui::Event::PointerMoved(bod));
    h.run_steps(1);
    mys(h, bod, true);
    mys(h, bod, false);
    h.run_steps(3);
    h.get_by_label(t!("Expozice, hodnota", "Exposure, value"));
    klavesa(h, Modifiers::COMMAND, Key::A);
    klavesa(h, Modifiers::NONE, Key::Backspace);
    if !hodnota.is_empty() {
        h.event(eframe::egui::Event::Text(hodnota.into()));
        h.run_steps(1);
    }
    klavesa(h, Modifiers::NONE, potvrdit);
    h.run_steps(3);
    assert!(
        h.query_by_label(t!("Expozice, hodnota", "Exposure, value"))
            .is_none(),
        "pole zůstalo otevřené po {hodnota}"
    );
    expozice(h)
}

fn expozice(h: &H) -> f32 {
    let s = h.state();
    s.projekt().unwrap().upravy(s.pohled.snimek).expozice
}

#[test]
fn psani_do_ciselneho_pole_a_dvojklik_behem_tahu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_projektem(d.path(), VELKE, 1., 3);
    h.state_mut().nastav_krok(Krok::Upravy);
    cekej(&mut h);
    let obrovske = "9".repeat(400);
    for (text, cekam) in [
        ("1,5", 1.5),
        ("", 1.5),
        ("abc", 1.5),
        ("-0.75", -0.75),
        ("−1,25", -1.25),
        (&obrovske, -1.25),
        ("99999999", 5.),
        ("-99999999", -5.),
        ("NaN", -5.),
        ("0.5", 0.5),
    ] {
        assert_eq!(text_do_pole(&mut h, text, Key::Enter), cekam, "{text}");
    }
    assert_eq!(text_do_pole(&mut h, "3", Key::Escape), 0.5, "Esc");

    let r = h.get_by_label("Expozice").rect();
    let (od, kam) = (r.center(), r.center() + eframe::egui::vec2(30., 0.));
    tahni(&mut h, od, kam);
    let po_tahu = expozice(&h);
    assert!(po_tahu != 0.);
    // Klepnutí a hned tah nesmí platit za dvojklik.
    mys(&mut h, kam, true);
    mys(&mut h, kam, false);
    tahni(&mut h, kam, od + eframe::egui::vec2(-30., 0.));
    assert!(expozice(&h) < 0., "{}", expozice(&h));
    // Dvojklik hned po tahu vrátí výchozí hodnotu.
    let bod = od + eframe::egui::vec2(-30., 0.);
    // Krok zkoušky trvá čtvrt sekundy, proto stisk i puštění v jednom snímku.
    for _ in 0..2 {
        h.input_mut().events.extend([true, false].map(|pressed| {
            eframe::egui::Event::PointerButton {
                pos: bod,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }
        }));
        h.step();
    }
    h.run_steps(2);
    assert_eq!(expozice(&h), 0.);
}

fn s_exportem(d: &std::path::Path, n: usize) -> H {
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

#[test]
fn kroky_zpet_upravy_a_jiny_projekt_behem_exportu() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_exportem(d.path(), 300);
    h.state_mut().exportuj();
    h.run_steps(2);
    let bezi = |h: &H| h.state().uloha(stroj::Uloha::Export).is_some();
    assert!(bezi(&h));
    for krok in Krok::VSE {
        h.state_mut().nastav_krok(krok);
        h.run_steps(1);
    }
    h.state_mut().uprav(|p| p.export.fps = 30);
    h.run_steps(1);
    h.state_mut().zpet(false);
    h.run_steps(1);
    h.state_mut().zpet(true);
    h.run_steps(1);
    let jiny = tempfile::tempdir().unwrap();
    let p = projekt(jiny.path(), 2);
    h.state_mut()
        .prejdi(Dalsi::DokoncitImport(Box::new(p), vec![], false, false));
    h.run_steps(2);
    assert!(bezi(&h), "export zmizel bez dotazu");
    assert!(matches!(h.state().dialog, Some(Dialog::Prerusit(_))));
    h.state_mut().dialog = None;
    cekej_na_stav(&mut h, "dokončení exportu", |h| {
        h.state().krok_hotovy(Krok::Export)
    });
    assert_eq!(h.state().projekt().unwrap().snimky.len(), 300);
}

#[test]
fn zasahy_behem_fullauto_s_exportem() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = s_exportem(d.path(), 60);
    let p = h.state().projekt().unwrap().clone();
    spust_auto(&mut h, p);
    h.state_mut().exportuj();
    h.run_steps(2);
    for krok in Krok::VSE {
        h.state_mut().nastav_krok(krok);
        h.state_mut().zpet(false);
        h.state_mut().zpet(true);
        h.state_mut().uprav(|p| p.export.fps = 30);
        h.run_steps(2);
    }
    assert!(
        !h.state().panel.auto.bezi(),
        "po ruční změně se má zastavit"
    );
    cekej_na_stav(&mut h, "klid", |h| {
        h.state().uloha(stroj::Uloha::Export).is_none()
    });
    if h.query_by_label(t!("Pokračovat ve FullAuto", "Resume FullAuto"))
        .is_some()
    {
        klepni(&mut h, t!("Pokračovat ve FullAuto", "Resume FullAuto"));
    }
    projdi_auto(&mut h, "po zásazích");
}

#[test]
fn fullauto_s_dronem_bez_detailu_dojde_na_konec() {
    let _c = cip();
    let d = tempfile::tempdir().unwrap();
    let mut h = aplikace(d.path(), MALE, 1.);
    for jednolite in [false, true] {
        let mut p = projekt(d.path(), 8);
        for s in &mut p.snimky {
            if jednolite {
                let o = vec![[30000, 30000, 30000, 65535]; 320 * 180];
                std::fs::remove_file(&s.fotky[0].cesta).unwrap();
                apple::uloz_jpg(&s.fotky[0].cesta, 320, 180, &o, 95).unwrap();
            }
            s.fotky[0].meta.fotoaparat = "DJI Mavic".into();
        }
        h.state_mut()
            .proved(Dalsi::DokoncitImport(Box::new(p), vec![], true, true));
        projdi_auto(&mut h, &format!("dron, jednolité {jednolite}"));
        let p = h.state().projekt().unwrap();
        let s = p.stabilizace.as_ref();
        eprintln!(
            "dron jednolité={jednolite}: profil {:?}, zapnuto {:?}, změřeno {}, hlášky {:?}",
            s.and_then(|s| s.profil),
            s.map(|s| s.zapnuto),
            p.pohyb_zmeren(),
            h.state().hlasky.iter().map(|z| &z.text).collect::<Vec<_>>()
        );
    }
}
