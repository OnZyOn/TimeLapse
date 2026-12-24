//! Česká nabídka v horní liště macOS. Položky jen předají příkaz, provede ho okno.
use crate::aplikace::{Aplikace, Dalsi, Krok};
use crate::dialogy::Dialog;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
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
}
impl Prikaz {
    const VSE: [Self; 11] = [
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
    ];
}
thread_local! {
    static CIL: std::cell::RefCell<Option<Retained<Cil>>> = const { std::cell::RefCell::new(None) };
    static SNIMEK: std::cell::RefCell<Option<Retained<NSMenuItem>>> = const { std::cell::RefCell::new(None) };
}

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
static OKNO: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

pub fn prikazy() -> Vec<Prikaz> {
    FRONTA
        .lock()
        .map(|mut f| std::mem::take(&mut *f))
        .unwrap_or_default()
}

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
    let polozka = |n: &NSMenu, s: &str, k: &str, shift: bool, p: Prikaz| {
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
    polozka(
        &a,
        jadro::t!("O aplikaci TimeLapse", "About TimeLapse"),
        "",
        false,
        Prikaz::OAplikaci,
    );
    polozka(
        &a,
        jadro::t!("Zkontrolovat aktualizace…", "Check for Updates…"),
        "",
        false,
        Prikaz::Aktualizace,
    );
    cara(&a);
    polozka(
        &a,
        jadro::t!("Nastavení…", "Settings…"),
        ",",
        false,
        Prikaz::Nastaveni,
    );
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
    polozka(
        &a,
        jadro::t!("Ukončit TimeLapse", "Quit TimeLapse"),
        "q",
        false,
        Prikaz::Ukoncit,
    );

    let s = nabidka(jadro::t!("Soubor", "File"));
    polozka(
        &s,
        jadro::t!("Nový projekt z fotografií…", "New Project from Photos…"),
        "n",
        false,
        Prikaz::Novy,
    );
    polozka(
        &s,
        jadro::t!("Otevřít projekt…", "Open Project…"),
        "o",
        false,
        Prikaz::Otevrit,
    );
    cara(&s);
    polozka(&s, jadro::t!("Uložit", "Save"), "s", false, Prikaz::Ulozit);
    polozka(
        &s,
        jadro::t!("Uložit jako…", "Save As…"),
        "s",
        true,
        Prikaz::UlozitJako,
    );
    polozka(
        &s,
        jadro::t!("Uložit tento snímek…", "Save This Frame…"),
        "",
        false,
        Prikaz::Snimek,
    );
    cara(&s);
    polozka(
        &s,
        jadro::t!("Zavřít projekt", "Close Project"),
        "w",
        false,
        Prikaz::Zavrit,
    );

    let o = nabidka(jadro::t!("Okno", "Window"));
    systemova(
        &o,
        jadro::t!("Minimalizovat", "Minimize"),
        "m",
        sel!(performMiniaturize:),
    );
    systemova(&o, jadro::t!("Zvětšit", "Zoom"), "", sel!(performZoom:));
    let n = nabidka(jadro::t!("Nápověda", "Help"));
    polozka(
        &n,
        jadro::t!("Klávesové zkratky", "Keyboard Shortcuts"),
        "",
        false,
        Prikaz::Zkratky,
    );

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
