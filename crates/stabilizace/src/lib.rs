//! Měření pohybu kamery ze shodných bodů v sekvenci. Bez závislosti na macOS a grafické kartě.
use jadro::{MereniPohybu, Obraz, Vysledek};

/// Body a jejich popis v jedné zmenšené fotografii.
#[derive(Clone, Debug, Default)]
pub struct Rysy {}

#[derive(Clone, Copy, Debug)]
pub struct Zadani<'a> {
    /// Začátky nezávislých částí sekvence.
    pub strihy: &'a [usize],
    /// Zkreslení objektivu, stupnice `jadro::Stabilizace::zkresleni`.
    pub zkresleni: f32,
    /// Zkreslení odhadnout, `zkresleni` je jen výchozí hodnota.
    pub zkresleni_auto: bool,
}

/// Najde body v lineárním obraze s delší stranou kolem 1024 bodů.
pub fn rysy(_o: &Obraz) -> Rysy {
    Rysy {}
}

/// Spočítá pózu každého snímku. `None` je nečitelný snímek.
pub fn zmer(
    _snimky: &[Option<Rysy>],
    _z: Zadani,
    _over: impl Fn() -> Vysledek<()> + Sync,
    _postup: impl Fn(usize, usize) + Sync,
) -> Vysledek<MereniPohybu> {
    Err("Měření pohybu zatím chybí.".into())
}
