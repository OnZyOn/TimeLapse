//! Lokální AI přes Ollamu na tomto Macu. Nic neposílá do internetu.
use jadro::Vysledek;
use std::sync::atomic::AtomicBool;

/// Model nabízený ke stažení, umí číst obrázky.
pub const DOPORUCENY: &str = "gemma4:e4b";

/// Spustí nainstalovanou Ollamu na pozadí a počká, až odpoví.
pub fn spust_lokalni(_stop: &AtomicBool) -> Vysledek<()> {
    todo!()
}

/// Stáhne model. `postup` dostává podíl 0 až 1.
pub fn stahni_model(_model: &str, _stop: &AtomicBool, _postup: &dyn Fn(f32)) -> Vysledek<()> {
    todo!()
}
