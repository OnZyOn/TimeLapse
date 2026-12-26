//! Česká nabídka v horní liště macOS. Položky jen předají příkaz, provede ho okno.
use crate::aplikace::{Aplikace, Dalsi, Krok};
use crate::dialogy::Dialog;
use jadro::{Dopocet, Projekt};
#[cfg(unix)]
use objc2::rc::Retained;
#[cfg(unix)]
use objc2::runtime::{AnyObject, NSObject};
#[cfg(unix)]
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
#[cfg(unix)]
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
#[cfg(unix)]
use objc2_foundation::NSString;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub enum Prikaz {
    Porovnani = 0,
    OAplikaci = 1,
    Aktualizace,
    Nastaveni,
    Ukoncit,
    Novy,
    Otevrit,
    Ulozit,
    UlozitJako,
    Snimek,
    Zavrit,
    Zkratky,
    KopirovatUpravy,
    VlozitUpravy,
    Poskodit,
    Vratit,
    VlozitJeden,
    VlozitDva,
    VlozitTri,
    VlozitCtyri,
    VlozitPet,
    Odebrat,
    Krok1,
    Krok2,
    Krok3,
    Krok4,
    Krok5,
    Krok6,
    Krok7,
    Krok8,
    Krok9,
}
impl Prikaz {
    fn popis(self) -> (&'static str, &'static str, bool) {
        match self {
            Self::Poskodit | Self::Vratit | Self::Odebrat => {
                (self.akce().unwrap().popis(), "", false)
            }
            Self::VlozitJeden => ("1", "", false),
            Self::VlozitDva => ("2", "", false),
            Self::VlozitTri => ("3", "", false),
            Self::VlozitCtyri => ("4", "", false),
            Self::VlozitPet => ("5", "", false),
            Self::Krok1 => (Krok::VSE[0].nazev(), "1", false),
            Self::Krok2 => (Krok::VSE[1].nazev(), "2", false),
            Self::Krok3 => (Krok::VSE[2].nazev(), "3", false),
            Self::Krok4 => (Krok::VSE[3].nazev(), "4", false),
            Self::Krok5 => (Krok::VSE[4].nazev(), "5", false),
            Self::Krok6 => (Krok::VSE[5].nazev(), "6", false),
            Self::Krok7 => (Krok::VSE[6].nazev(), "7", false),
            Self::Krok8 => (Krok::VSE[7].nazev(), "8", false),
            Self::Krok9 => (Krok::VSE[8].nazev(), "9", false),
            Self::OAplikaci => (
                jadro::t!("O aplikaci TimeLapse", "About TimeLapse"),
                "",
                false,
            ),
            Self::Aktualizace => (
                jadro::t!("Zkontrolovat aktualizace…", "Check for Updates…"),
                "",
                false,
            ),
            Self::Nastaveni => (jadro::t!("Nastavení…", "Settings…"), ",", false),
            Self::Ukoncit => (jadro::t!("Ukončit TimeLapse", "Quit TimeLapse"), "q", false),
            Self::Novy => (
                jadro::t!("Nový projekt z fotografií…", "New Project from Photos…"),
                "n",
                false,
            ),
            Self::Otevrit => (jadro::t!("Otevřít projekt…", "Open Project…"), "o", false),
            Self::Ulozit => (jadro::t!("Uložit", "Save"), "s", false),
            Self::UlozitJako => (jadro::t!("Uložit jako…", "Save As…"), "s", true),
            Self::Porovnani => (
                jadro::t!("Porovnání před a po", "Before and after"),
                "",
                false,
            ),
            Self::Snimek => (
                jadro::t!("Uložit tento snímek…", "Save This Frame…"),
                "",
                false,
            ),
            Self::Zavrit => (jadro::t!("Zavřít projekt", "Close Project"), "w", false),
            Self::KopirovatUpravy => (jadro::t!("Kopírovat úpravy", "Copy edits"), "", false),
            Self::VlozitUpravy => (jadro::t!("Vložit úpravy", "Paste edits"), "", false),
            Self::Zkratky => (
                jadro::t!("Klávesové zkratky", "Keyboard Shortcuts"),
                "",
                false,
            ),
        }
    }
    fn akce(self) -> Option<AkceVytvoreneho> {
        use AkceVytvoreneho::*;
        Some(match self {
            Self::Poskodit => Poskodit,
            Self::Vratit => Vratit,
            Self::VlozitJeden => Vlozit(1),
            Self::VlozitDva => Vlozit(2),
            Self::VlozitTri => Vlozit(3),
            Self::VlozitCtyri => Vlozit(4),
            Self::VlozitPet => Vlozit(5),
            Self::Odebrat => Odebrat,
            _ => return None,
        })
    }

    const VSE: [Self; 31] = [
        Self::OAplikaci,
        Self::Aktualizace,
        Self::Nastaveni,
        Self::Ukoncit,
        Self::Novy,
        Self::Otevrit,
        Self::Ulozit,
        Self::UlozitJako,
        Self::Snimek,
        Self::Zavrit,
        Self::Zkratky,
        Self::KopirovatUpravy,
        Self::VlozitUpravy,
        Self::Poskodit,
        Self::Vratit,
        Self::Odebrat,
        Self::VlozitJeden,
        Self::VlozitDva,
        Self::VlozitTri,
        Self::VlozitCtyri,
        Self::VlozitPet,
        Self::Krok1,
        Self::Krok2,
        Self::Krok3,
        Self::Krok4,
        Self::Krok5,
        Self::Krok6,
        Self::Krok7,
        Self::Krok8,
        Self::Krok9,
        Self::Porovnani,
    ];
}
#[cfg(unix)]
thread_local! {
    static CIL: std::cell::RefCell<Option<Retained<Cil>>> = const { std::cell::RefCell::new(None) };
    static VYTVORENE: std::cell::RefCell<Vec<(AkceVytvoreneho, Retained<NSMenuItem>)>> = const { std::cell::RefCell::new(Vec::new()) };
static KROKY:std::cell::RefCell<Vec<Retained<NSMenuItem>>>=const{std::cell::RefCell::new(Vec::new())};
    static SNIMEK: std::cell::RefCell<Option<Retained<NSMenuItem>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(unix)]
pub(crate) fn nastav_snimek(bezi: bool) {
    SNIMEK.with_borrow(|p| {
        if let Some(i) = p
            && i.isEnabled() == bezi
        {
            i.setEnabled(!bezi);
            let text = bezi.then(|| NSString::from_str(crate::panely::export::ceka_na_export()));
            i.setToolTip(text.as_deref());
        }
    });
}

static FRONTA: Mutex<Vec<Prikaz>> = Mutex::new(vec![]);
#[cfg(unix)]
static OKNO: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

pub fn prikazy() -> Vec<Prikaz> {
    FRONTA
        .lock()
        .map(|mut f| std::mem::take(&mut *f))
        .unwrap_or_default()
}

#[cfg(unix)]
define_class!(
    // SAFETY: NSObject nemá zvláštní požadavky na podtřídy a třída nedrží data.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Cil;

    impl Cil {
        #[unsafe(method(prikaz:))]
        fn prikaz(&self, polozka: &NSMenuItem) {
            let t = polozka.tag();
            if let Some(p) = Prikaz::VSE.into_iter().find(|p| *p as isize == t)
                && let Ok(mut f) = FRONTA.lock()
            {
                f.push(p);
            }
            if let Ok(o) = OKNO.lock()
                && let Some(c) = &*o
            {
                c.request_repaint();
            }
        }
    }
);

/// Nahradí hlavní nabídku. Mimo hlavní vlákno (v testech) nic nedělá.
#[cfg(unix)]
pub fn vytvor(ctx: &eframe::egui::Context) {
    let Some(m) = MainThreadMarker::new() else {
        return;
    };
    if let Ok(mut o) = OKNO.lock() {
        *o = Some(ctx.clone());
    }
    let bezi = SNIMEK.with_borrow(|p| p.as_ref().is_some_and(|i| !i.isEnabled()));
    // SAFETY: init z NSObject.
    let cil: Retained<Cil> = unsafe { msg_send![Cil::alloc(m), init] };
    let hlavni = NSMenu::new(m);
    let nabidka = |nazev: &str| {
        let n = NSMenu::initWithTitle(NSMenu::alloc(m), &NSString::from_str(nazev));
        let p = NSMenuItem::new(m);
        p.setSubmenu(Some(&n));
        hlavni.addItem(&p);
        n
    };
    VYTVORENE.with_borrow_mut(Vec::clear);
    KROKY.with_borrow_mut(Vec::clear);
    let polozka = |n: &NSMenu, p: Prikaz| {
        let (s, k, shift) = p.popis();
        // SAFETY: selektor prikaz: třída Cil má a cíl žije po celou dobu běhu.
        unsafe {
            let i = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(m),
                &NSString::from_str(s),
                Some(sel!(prikaz:)),
                &NSString::from_str(k),
            );
            if shift {
                i.setKeyEquivalentModifierMask(
                    NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
                );
            }
            i.setTarget(Some(&*(Retained::as_ptr(&cil).cast::<AnyObject>())));
            i.setTag(p as isize);
            n.addItem(&i);
            if (p as isize) >= Prikaz::Krok1 as isize {
                KROKY.with_borrow_mut(|v| v.push(i));
            } else if p == Prikaz::Snimek {
                n.setAutoenablesItems(false);
                SNIMEK.replace(Some(i));
            } else if let Some(a) = p.akce() {
                n.setAutoenablesItems(false);
                i.setHidden(true);
                if !matches!(a, AkceVytvoreneho::Vlozit(_)) {
                    VYTVORENE.with_borrow_mut(|v| v.push((a, i)));
                } else {
                    i.setHidden(false);
                }
            }
        }
    };
    let systemova = |n: &NSMenu, s: &str, k: &str, a: objc2::runtime::Sel| {
        // SAFETY: standardní akce NSApplication a NSWindow, cíl najde řetězec odpovědí.
        unsafe {
            n.addItem(&NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(m),
                &NSString::from_str(s),
                Some(a),
                &NSString::from_str(k),
            ));
        }
    };
    let cara = |n: &NSMenu| n.addItem(&NSMenuItem::separatorItem(m));

    let a = nabidka("TimeLapse");
    polozka(&a, Prikaz::OAplikaci);
    polozka(&a, Prikaz::Aktualizace);
    cara(&a);
    polozka(&a, Prikaz::Nastaveni);
    cara(&a);
    systemova(
        &a,
        jadro::t!("Skrýt TimeLapse", "Hide TimeLapse"),
        "h",
        sel!(hide:),
    );
    systemova(
        &a,
        jadro::t!("Skrýt ostatní", "Hide Others"),
        "",
        sel!(hideOtherApplications:),
    );
    systemova(
        &a,
        jadro::t!("Zobrazit vše", "Show All"),
        "",
        sel!(unhideAllApplications:),
    );
    cara(&a);
    polozka(&a, Prikaz::Ukoncit);

    let s = nabidka(jadro::t!("Soubor", "File"));
    polozka(&s, Prikaz::Novy);
    polozka(&s, Prikaz::Otevrit);
    cara(&s);
    polozka(&s, Prikaz::Ulozit);
    polozka(&s, Prikaz::UlozitJako);
    polozka(&s, Prikaz::Snimek);
    for &p in &Prikaz::VSE[13..16] {
        polozka(&s, p);
    }
    let a = AkceVytvoreneho::Vlozit(1);
    let titulek = NSString::from_str(a.popis());
    let podnabidka = NSMenu::initWithTitle(NSMenu::alloc(m), &titulek);
    let rodic = NSMenuItem::new(m);
    rodic.setTitle(&titulek);
    rodic.setSubmenu(Some(&podnabidka));
    rodic.setHidden(true);
    s.addItem(&rodic);
    VYTVORENE.with_borrow_mut(|v| v.push((a, rodic)));
    for &p in &Prikaz::VSE[16..21] {
        polozka(&podnabidka, p);
    }
    cara(&s);
    polozka(&s, Prikaz::Zavrit);

    let snimek = nabidka(jadro::t!("Snímek", "Frame"));
    polozka(&snimek, Prikaz::Porovnani);

    let u = nabidka(jadro::t!("Úpravy", "Edit"));
    polozka(&u, Prikaz::KopirovatUpravy);
    polozka(&u, Prikaz::VlozitUpravy);

    let kroky = nabidka(jadro::t!("Kroky", "Steps"));
    for &p in &Prikaz::VSE[21..30] {
        polozka(&kroky, p);
    }
    let o = nabidka(jadro::t!("Okno", "Window"));
    systemova(
        &o,
        jadro::t!("Minimalizovat", "Minimize"),
        "m",
        sel!(performMiniaturize:),
    );
    systemova(&o, jadro::t!("Zvětšit", "Zoom"), "", sel!(performZoom:));
    let n = nabidka(jadro::t!("Nápověda", "Help"));
    polozka(&n, Prikaz::Zkratky);

    NSApplication::sharedApplication(m).setMainMenu(Some(&hlavni));
    nastav_snimek(bezi);
    // Nabídka drží cíl jen slabě.
    CIL.replace(Some(cil));
}

impl Aplikace {
    pub fn prikaz(&mut self, p: Prikaz) {
        // Otevřený dialog se nejdřív musí vyřešit. Ukončení projde vždy.
        if self.ceka_na_vyber().is_some() || self.dialog.is_some() && p != Prikaz::Ukoncit {
            return;
        }
        let ma = self.otevreny.is_some();
        if ma && (p as isize) >= Prikaz::Krok1 as isize {
            if let Some(&k) = self
                .viditelne_kroky()
                .get(p as usize - Prikaz::Krok1 as usize)
            {
                self.nastav_krok(k);
            }
            return;
        }
        match p {
            Prikaz::OAplikaci => self.dialog = Some(Dialog::OAplikaci),
            Prikaz::Aktualizace => {
                self.zkontroluj_aktualizace(true);
                self.dialog = Some(Dialog::Aktualizace);
            }
            Prikaz::Nastaveni => self.dialog = Some(Dialog::Nastaveni),
            Prikaz::Ukoncit => self.prejdi(Dalsi::UkonceniAplikace),
            Prikaz::KopirovatUpravy if ma => self.kopiruj_upravy(),
            Prikaz::VlozitUpravy if ma => self.vloz_upravy(None),
            Prikaz::Novy => self.vyber_fotografie(),
            Prikaz::Otevrit => self.vyber_projekt(),
            Prikaz::Ulozit if ma => {
                self.uloz(false);
            }
            Prikaz::UlozitJako if ma => {
                self.uloz(true);
            }
            Prikaz::Porovnani if ma => self.otevri_porovnani(),
            Prikaz::Snimek if ma && self.uloha(stroj::Uloha::Export).is_none() => {
                self.nastav_krok(Krok::Export);
                self.uloz_tento_snimek();
            }
            Prikaz::Zavrit if ma => self.prejdi(Dalsi::Zavrit),
            Prikaz::Zavrit => self.prejdi(Dalsi::UkonceniAplikace),
            Prikaz::Zkratky => self.dialog = Some(Dialog::Zkratky),
            _ => {
                if let Some(a) = p.akce() {
                    self.proved_vytvoreny(a, self.pohled.snimek);
                }
            }
        }
    }

    #[cfg(unix)]
    pub(crate) fn nastav_nabidku_vytvorenych(&self) {
        let i = self.pohled.snimek;
        let kroky = self.viditelne_kroky();
        KROKY.with_borrow(|v| {
            for (j, item) in v.iter().enumerate() {
                item.setHidden(self.otevreny.is_none() || j >= kroky.len());
                if let Some(k) = kroky.get(j) {
                    item.setTitle(&NSString::from_str(k.nazev()));
                }
            }
        });
        VYTVORENE.with_borrow(|polozky| {
            for (akce, polozka) in polozky {
                let (videt, lze) = self
                    .projekt()
                    .map_or((false, false), |p| akce.stav(p, i, &[i]));
                polozka.setHidden(!videt);
                polozka.setEnabled(lze);
                let duvod = (!lze).then(|| {
                    let snimek = self.projekt().and_then(|p| p.snimky.get(i));
                    NSString::from_str(duvod_vytvoreneho(snimek.is_some_and(|s| s.vynechan)))
                });
                polozka.setToolTip(duvod.as_deref());
            }
        });
    }
}

#[cfg(windows)]
pub fn vytvor(_: &eframe::egui::Context) {}

#[cfg(windows)]
pub(crate) fn lista(ui: &mut eframe::egui::Ui, aplikace: &mut Aplikace, export: bool) {
    use eframe::egui;
    let vse = &Prikaz::VSE;
    egui::Panel::top("nabidka").resizable(false).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            let mut menu = |nazev: &str, polozky: &[Prikaz]| {
                ui.menu_button(nazev, |ui| {
                    for &p in polozky {
                        let (text, k, shift) = p.popis();
                        let mut b = egui::Button::new(text);
                        if !k.is_empty() {
                            b = b.shortcut_text(format!(
                                "Ctrl+{}{}",
                                if shift { "Shift+" } else { "" },
                                k.to_uppercase()
                            ));
                        }
                        let r = ui.add_enabled(!(export && p == Prikaz::Snimek), b);
                        if !r.enabled() {
                            r.on_disabled_hover_text(crate::panely::export::ceka_na_export());
                        } else if r.clicked() {
                            if let Ok(mut f) = FRONTA.lock() {
                                f.push(p);
                            }
                            ui.close();
                        }
                    }
                });
            };
            menu("TimeLapse", &vse[..4]);
            menu(jadro::t!("Soubor", "File"), &vse[4..10]);
            ui.menu_button(jadro::t!("Kroky", "Steps"), |ui| {
                if aplikace.projekt().is_some() {
                    for (j, k) in aplikace.viditelne_kroky().into_iter().enumerate() {
                        if ui
                            .add(
                                egui::Button::new(k.nazev())
                                    .shortcut_text(format!("Ctrl+{}", j + 1)),
                            )
                            .clicked()
                        {
                            aplikace.nastav_krok(k);
                            ui.close();
                        }
                    }
                }
            });
            ui.menu_button(jadro::t!("Snímek", "Frame"), |ui| {
                if ui
                    .add_enabled(
                        aplikace.n() > 0,
                        eframe::egui::Button::new(Prikaz::Porovnani.popis().0),
                    )
                    .clicked()
                {
                    aplikace.otevri_porovnani();
                    ui.close();
                }
                let i = aplikace.pohled.snimek;
                if let Some(p) = aplikace.projekt()
                    && let Some(a) = nabidka_vytvoreneho(ui, p, i, &[i])
                {
                    aplikace.proved_vytvoreny(a, i);
                }
            });
            ui.menu_button(jadro::t!("Okno", "Window"), |ui| {
                if ui.button(jadro::t!("Minimalizovat", "Minimize")).clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    ui.close();
                }
                if ui.button(jadro::t!("Zvětšit", "Zoom")).clicked() {
                    let m = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                    ui.close();
                }
            });
            ui.menu_button(jadro::t!("Nápověda", "Help"), |ui| {
                if ui.button(Prikaz::Zkratky.popis().0).clicked() {
                    if let Ok(mut f) = FRONTA.lock() {
                        f.push(Prikaz::Zkratky);
                    }
                    ui.close();
                }
            });
        });
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AkceVytvoreneho {
    Poskodit,
    Vratit,
    Vlozit(usize),
    Odebrat,
}

impl AkceVytvoreneho {
    fn popis(self) -> &'static str {
        match self {
            Self::Poskodit => jadro::t!(
                "Označit jako poškozený a vytvořit nový",
                "Mark as damaged and create a new one"
            ),
            Self::Vratit => jadro::t!("Vrátit původní snímek", "Restore the original"),
            Self::Vlozit(_) => jadro::t!(
                "Vložit chybějící snímek za tento…",
                "Insert missing frame after this…"
            ),
            Self::Odebrat => jadro::t!("Odebrat vytvořený snímek", "Remove created frame"),
        }
    }

    fn stav(self, p: &Projekt, i: usize, cile: &[usize]) -> (bool, bool) {
        let Some(s) = p.snimky.get(i) else {
            return (false, false);
        };
        if s.vynechan && matches!(self, Self::Poskodit | Self::Vlozit(_)) {
            return (s.dopocet.is_none(), false);
        }
        match self {
            Self::Poskodit if s.dopocet.is_none() => (true, lze_vytvorit_nahrady(p, cile)),
            Self::Poskodit => (false, false),
            Self::Vratit => (s.dopocet == Some(Dopocet::Nahrada), true),
            Self::Vlozit(_) => (
                s.dopocet.is_none(),
                (0..=i)
                    .rev()
                    .take_while(|&j| j == i || !p.deflicker.strihy.contains(&(j + 1)))
                    .any(|j| !p.snimky[j].vynechan && p.snimky[j].dopocet.is_none()),
            ),
            Self::Odebrat => (s.dopocet == Some(Dopocet::Vlozeny), true),
        }
    }
}

pub(crate) fn bez_zdroje() -> &'static str {
    jadro::t!(
        "V úseku není dostupný původní snímek.",
        "No original frame is available in this segment."
    )
}

fn duvod_vytvoreneho(vynechan: bool) -> &'static str {
    if vynechan {
        jadro::t!(
            "Snímek je vynechaný. Nejdřív ho vraťte.",
            "This frame is skipped. Include it first."
        )
    } else {
        bez_zdroje()
    }
}

pub(crate) fn lze_vytvorit_nahrady(p: &Projekt, cile: &[usize]) -> bool {
    let cile: std::collections::BTreeSet<_> = cile
        .iter()
        .copied()
        .filter(|&i| {
            p.snimky
                .get(i)
                .is_some_and(|s| s.dopocet.is_none() && !s.vynechan)
        })
        .collect();
    if cile.is_empty() {
        return false;
    }
    let strihy = &p.deflicker.strihy;
    let n = p.snimky.len();
    let mut zacatek = 0;
    let mut konce: Vec<_> = strihy.iter().copied().filter(|&i| i > 0 && i < n).collect();
    konce.sort_unstable();
    konce.dedup();
    for konec in konce.into_iter().chain([n]) {
        let usek = zacatek..konec;
        if cile.range(usek.clone()).next().is_some()
            && !usek.clone().any(|i| {
                let s = &p.snimky[i];
                !s.vynechan && s.dopocet.is_none() && !cile.contains(&i)
            })
        {
            return false;
        }
        zacatek = konec;
    }
    true
}

pub(crate) fn nabidka_vytvoreneho(
    ui: &mut eframe::egui::Ui,
    p: &Projekt,
    i: usize,
    cile: &[usize],
) -> Option<AkceVytvoreneho> {
    use AkceVytvoreneho::*;
    ui.set_min_width(285.);
    let mut akce = None;
    for a in [Poskodit, Vratit, Vlozit(1), Odebrat] {
        let (videt, lze) = a.stav(p, i, cile);
        if !videt {
            continue;
        }
        let r = ui
            .add_enabled_ui(lze, |ui| crate::osa::radek_nabidky(ui, a.popis()))
            .inner
            .on_disabled_hover_text(duvod_vytvoreneho(p.snimky[i].vynechan));
        if matches!(a, Vlozit(_)) {
            use eframe::egui::{
                Rect,
                menu::{SubMenu, SubMenuButton},
                pos2, vec2,
            };
            let barva = if lze {
                crate::vzhled::TEXT
            } else {
                crate::vzhled::TEXT2
            };
            let sipka = Rect::from_center_size(
                pos2(r.rect.right() - 13., r.rect.center().y),
                vec2(12., 12.),
            );
            ui.painter().add(SubMenuButton::arrow_shape(sipka, barva));
            if lze {
                SubMenu::new().show(ui, &r, |ui| {
                    ui.set_min_width(64.);
                    for n in 1..=5 {
                        if crate::osa::polozka(ui, &n.to_string()) {
                            akce = Some(Vlozit(n));
                            ui.close();
                        }
                    }
                });
            }
        } else if r.clicked() {
            akce = Some(a);
        }
        if akce.is_some() {
            ui.close();
        }
    }
    akce
}

impl Aplikace {
    pub fn vytvor_nahrady(&mut self, cile: &[usize]) -> bool {
        if !self
            .projekt()
            .is_some_and(|p| lze_vytvorit_nahrady(p, cile))
        {
            return false;
        }
        self.uprav(|p| {
            for &i in cile {
                if p.snimky.get(i).is_some_and(|s| !s.vynechan) {
                    p.oznac_poskozeny(i, true);
                }
            }
        });
        true
    }

    pub(crate) fn proved_vytvoreny(&mut self, a: AkceVytvoreneho, i: usize) {
        let Some(p) = self.projekt() else { return };
        if a.stav(p, i, &[i]) != (true, true) {
            return;
        }
        match a {
            AkceVytvoreneho::Poskodit => {
                self.vytvor_nahrady(&[i]);
            }
            AkceVytvoreneho::Vratit => self.uprav(|p| {
                p.oznac_poskozeny(i, false);
            }),
            AkceVytvoreneho::Vlozit(n) => self.vloz_chybejici(&[(i, n)]),
            AkceVytvoreneho::Odebrat => {
                let aktualni = self.pohled.snimek;
                self.uprav(|p| {
                    p.odeber_dopoctene(i);
                });
                self.osa.zrus_vyber();
                self.jdi(aktualni - usize::from(i < aktualni));
            }
        }
    }

    pub fn vloz_chybejici(&mut self, mezery: &[(usize, usize)]) {
        let mut mezery: Vec<_> = mezery
            .iter()
            .copied()
            .filter(|&(i, n)| {
                (1..=5).contains(&n)
                    && self.projekt().is_some_and(|p| {
                        AkceVytvoreneho::Vlozit(n).stav(p, i, &[i]) == (true, true)
                    })
            })
            .collect();
        if mezery.is_empty() {
            return;
        }
        mezery.sort_unstable_by_key(|&(i, _)| std::cmp::Reverse(i));
        mezery.dedup_by_key(|m| m.0);
        let aktualni = self.pohled.snimek;
        self.uprav(|p| {
            for &(i, n) in &mezery {
                p.vloz_dopoctene(i, n);
            }
        });
        self.osa.zrus_vyber();
        self.jdi(
            aktualni
                + mezery
                    .iter()
                    .filter(|&&(i, _)| i < aktualni)
                    .map(|&(_, n)| n)
                    .sum::<usize>(),
        );
    }
}
