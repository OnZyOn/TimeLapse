//! Společné datové typy. Nezávisí na macOS ani na rozhraní.
mod obraz;
pub mod projekt;
pub mod sekvence;
pub mod upravy;

pub use obraz::{JAS, Obraz};
pub use projekt::*;
pub use sekvence::*;
pub use upravy::*;

#[derive(Debug, thiserror::Error)]
pub enum Chyba {
    #[error("{0}")]
    Zprava(String),
    #[error("Soubor {cesta} nejde načíst: {duvod}")]
    Soubor { cesta: String, duvod: String },
    #[error("Akce byla zrušena.")]
    Zruseno,
    #[error("Chyba při práci se souborem: {0}")]
    Io(#[from] std::io::Error),
    #[error("Neplatný zápis projektu: {0}")]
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
