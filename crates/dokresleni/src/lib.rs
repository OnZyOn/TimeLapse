//! Dokreslení chybějících okrajů po vyrovnání: nejdřív ze sousedních snímků,
//! zbytek vlastní sítí naučenou na stejném záběru.
mod mezisnimek;
pub use mezisnimek::{Metoda, Mezisnimek, mezisnimek, zarovnany_prumer};
mod sit;
mod sousede;

use jadro::Obraz;
use jadro::stabilizace::Matice;
pub use sit::Sit;
pub use sousede::dopln;

/// Kolik bodů přibude kolem fotografie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Okraj {
    pub vlevo: u32,
    pub nahore: u32,
    pub vpravo: u32,
    pub dole: u32,
}

/// Sousední snímek, ze kterého lze okraj vzít.
pub struct Zdroj<'a> {
    pub obraz: &'a Obraz,
    /// Převod narovnaného bodu cílové fotografie na narovnaný bod této fotografie.
    /// Souřadnice jako v `jadro::stabilizace`.
    pub matice: Matice,
}

/// Fotografie zvětšená o okraj.
pub struct Doplneny {
    pub obraz: Obraz,
    pub okraj: Okraj,
    /// Jistota každého bodu: 255 původní nebo spolehlivě doplněný, 0 prázdný.
    pub jistota: Vec<u8>,
}
