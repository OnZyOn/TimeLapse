//! Fotografie, video a služby systému. Obě větve mají stejné veřejné rozhraní.
mod oblak;
pub use oblak::*;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

// Čtení fotek pro Windows nezávisí na systému, na Macu ho porovnáváme s Core Image.
#[cfg(all(test, target_os = "macos"))]
#[path = "win/fotky.rs"]
mod fotky;

#[cfg(all(test, target_os = "macos"))]
#[path = "win/barvy.rs"]
mod barvy;

#[cfg(any(windows, test))]
mod mp4;
