//! Společné datové typy. Nezávisí na macOS ani na rozhraní.
mod dopocet;
pub mod jazyk;
pub use dopocet::*;
mod obraz;
pub mod pokrocile;
mod poskozeni;
pub mod projekt;
pub mod sekvence;
pub mod stabilizace;
pub mod upravy;

pub use jazyk::{Jazyk, anglicky, jazyk, nastav_jazyk};
pub use obraz::{JAS, Obraz};
pub use pokrocile::*;
pub use poskozeni::{otisk, poskozene};
pub use projekt::*;
pub use sekvence::*;
pub use stabilizace::{
    MereniPohybu, Plan, Poza, ProfilZaberu, RezimStabilizace, Stabilizace, Zobrazeni,
};
pub use upravy::*;

#[derive(Debug, thiserror::Error)]
pub enum Chyba {
    #[error("{0}")]
    Zprava(String),
    #[error("{}", crate::tf!("Soubor {} nejde načíst: {}", "Couldn’t load {}: {}", cesta, duvod))]
    Soubor { cesta: String, duvod: String },
    #[error("{}", crate::t!("Akce byla zrušena.", "The operation was canceled."))]
    Zruseno,
    #[error("{}", crate::tf!("Chyba při práci se souborem: {}", "File operation failed: {}", .0))]
    Io(#[from] std::io::Error),
    #[error("{}", crate::tf!("Neplatný zápis projektu: {}", "Invalid project data: {}", .0))]
    Json(#[from] serde_json::Error),
}
pub type Vysledek<T> = Result<T, Chyba>;

impl From<String> for Chyba {
    fn from(s: String) -> Self {
        Self::Zprava(s)
    }
}
impl From<&str> for Chyba {
    fn from(s: &str) -> Self {
        Self::Zprava(s.into())
    }
}
