//! Práce na pozadí, která nesmí zdržet okno: asistent, přihlášení, aktualizace, ukládání.
use eframe::egui::Context;
use jadro::{Projekt, Vysledek};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// Jedna úloha ve vlastním vlákně. Zahozením se požádá o zastavení.
pub struct Prace<T> {
    rx: Receiver<T>,
    stop: Arc<AtomicBool>,
}
impl<T: Send + 'static> Prace<T> {
    pub fn spust(ctx: &Context, f: impl FnOnce(&AtomicBool) -> T + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, ctx) = (stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f(&s));
            ctx.request_repaint();
        });
        Self { rx, stop }
    }
    /// `None` dokud běží. `Some(None)` když vlákno skončilo bez výsledku.
    pub fn hotovo(&self) -> Option<Option<T>> {
        match self.rx.try_recv() {
            Ok(v) => Some(Some(v)),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        }
    }
    pub fn zastav(&self) {
        self.stop.store(true, Relaxed);
    }
}
impl<T> Drop for Prace<T> {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

pub struct Zapis {
    pub projekt: Projekt,
    pub slozka: PathBuf,
    /// Stav rozhraní vedle projektu, viz [`crate::soubory::Bok`].
    pub bok: Vec<u8>,
    pub revize: u64,
}
/// Odpověď patří jen jednomu zápisu, i při opětovném otevření téže cesty.
pub struct Potvrzeni {
    pub revize: u64,
    rx: Receiver<Result<(), String>>,
}
impl Potvrzeni {
    pub fn hotovo(&self) -> Option<Result<(), String>> {
        match self.rx.try_recv() {
            Ok(v) => Some(v),
            Err(TryRecvError::Disconnected) => Some(Err(jadro::t!(
                "Ukládání bylo přerušeno.",
                "Saving was interrupted."
            )
            .into())),
            Err(TryRecvError::Empty) => None,
        }
    }

    pub fn pockej(&self) -> Result<(), String> {
        self.do_limitu(std::time::Duration::from_secs(5))
    }

    fn do_limitu(&self, limit: std::time::Duration) -> Result<(), String> {
        use std::sync::mpsc::RecvTimeoutError;
        match self.rx.recv_timeout(limit) {
            Ok(v) => v,
            Err(RecvTimeoutError::Timeout) => Err(jadro::t!(
                "Disk do pěti sekund nepotvrdil zápis.",
                "The write didn’t finish within five seconds."
            )
            .into()),
            Err(RecvTimeoutError::Disconnected) => {
                Err(jadro::t!("Ukládání bylo přerušeno.", "Saving was interrupted.").into())
            }
        }
    }
}

struct Ukol {
    zapis: Zapis,
    odpoved: Sender<Result<(), String>>,
}
/// Zapisuje projekty v pořadí, v jakém přišly. Starší zápis tak nikdy nepřepíše novější.
pub struct Ukladac {
    tx: Sender<Ukol>,
}
impl Ukladac {
    pub fn novy(ctx: &Context) -> Self {
        let (tx, prichozi) = channel::<Ukol>();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for u in prichozi {
                let vysledek = zapis(&u.zapis).map_err(|e| e.to_string());
                let _ = u.odpoved.send(vysledek);
                ctx.request_repaint();
            }
        });
        Self { tx }
    }
    pub fn uloz(&self, zapis: Zapis) -> Potvrzeni {
        let (odpoved, rx) = channel();
        let revize = zapis.revize;
        let _ = self.tx.send(Ukol { zapis, odpoved });
        Potvrzeni { revize, rx }
    }
}
fn zapis(z: &Zapis) -> Vysledek<()> {
    z.projekt.uloz(&z.slozka)?;
    std::fs::write(z.slozka.join(crate::soubory::BOK), &z.bok)?;
    Ok(())
}

/// Které formáty zvládne kodér na tomto Macu. Dotaz trvá desítky milisekund, proto běží stranou.
#[derive(Clone, Default)]
pub struct Umi(Arc<Mutex<Vysledky>>);
type Vysledky = std::collections::HashMap<(u8, u32, u32), Option<bool>>;
impl Umi {
    pub fn umi(&self, ctx: &Context, f: jadro::Format, w: u32, h: u32) -> Option<bool> {
        use jadro::Format::*;
        if matches!(f, Jpg | Tiff16) {
            return Some(true);
        }
        let k = (f as u8, w, h);
        let mut m = self.0.lock().ok()?;
        if let Some(v) = m.get(&k) {
            return *v;
        }
        m.insert(k, None);
        let (s, ctx) = (self.clone(), ctx.clone());
        std::thread::spawn(move || {
            let v = apple::umi(f, w, h);
            if let Ok(mut m) = s.0.lock() {
                m.insert(k, Some(v));
            }
            ctx.request_repaint();
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cekani_bez_odpovedi_nepotvrdi_zapis() {
        let (tx, rx) = channel();
        let p = Potvrzeni { revize: 1, rx };
        assert!(p.hotovo().is_none());
        assert!(p.do_limitu(std::time::Duration::ZERO).is_err());
        drop(tx);
        assert!(p.pockej().is_err());
    }

    #[test]
    fn vysledek_patri_k_zadane_revizi() {
        let d = tempfile::tempdir().unwrap();
        let soubor = d.path().join("soubor");
        std::fs::write(&soubor, "původní").unwrap();
        let u = Ukladac::novy(&Context::default());
        let zapis = |slozka, revize| Zapis {
            projekt: Projekt::novy("Západ", vec![]),
            slozka,
            bok: vec![],
            revize,
        };
        let prvni = u.uloz(zapis(d.path().join("projekt"), 1));
        let druhy = u.uloz(zapis(soubor, 2));
        assert!(druhy.pockej().is_err());
        assert_eq!(druhy.revize, 2);
        assert!(prvni.pockej().is_ok());
    }
}
