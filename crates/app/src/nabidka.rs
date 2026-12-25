//! Česká nabídka v horní liště macOS. Položky jen předají příkaz, provede ho okno.
use crate::aplikace::{Aplikace, Dalsi, Krok};
use crate::dialogy::Dialog;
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
}
impl Prikaz {
    fn popis(self) -> (&'static str, &'static str, bool) {
        match self {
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
    const VSE: [Self; 13] = [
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
    ];
}
#[cfg(unix)]
thread_local! {
    static CIL: std::cell::RefCell<Option<Retained<Cil>>> = const { std::cell::RefCell::new(None) };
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
            if p == Prikaz::Snimek {
                n.setAutoenablesItems(false);
                SNIMEK.replace(Some(i));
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
    cara(&s);
    polozka(&s, Prikaz::Zavrit);

    let u = nabidka(jadro::t!("Úpravy", "Edit"));
    polozka(&u, Prikaz::KopirovatUpravy);
    polozka(&u, Prikaz::VlozitUpravy);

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
        if self.dialog.is_some() && p != Prikaz::Ukoncit {
            return;
        }
        let ma = self.otevreny.is_some();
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
            Prikaz::Snimek if ma && self.uloha(stroj::Uloha::Export).is_none() => {
                self.nastav_krok(Krok::Export);
                self.uloz_tento_snimek();
            }
            Prikaz::Zavrit if ma => self.prejdi(Dalsi::Zavrit),
            Prikaz::Zavrit => self.prejdi(Dalsi::UkonceniAplikace),
            Prikaz::Zkratky => self.dialog = Some(Dialog::Zkratky),
            _ => {}
        }
    }
}

#[cfg(windows)]
pub fn vytvor(_: &eframe::egui::Context) {}

#[cfg(windows)]
pub(crate) fn lista(ui: &mut eframe::egui::Ui, export: bool) {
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
