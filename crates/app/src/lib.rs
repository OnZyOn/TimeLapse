//! Rozhraní aplikace TimeLapse. Program jen otevře okno, vše ostatní je tady, aby to šlo zkoušet.
pub mod aplikace;
pub mod dialogy;
pub mod ikony;
pub mod nabidka;
pub mod nahled;
pub mod osa;
pub mod panely;
mod prace;
mod prepaly;
pub mod prvky;
pub mod soubory;
mod uvod;
pub mod vyber;
pub mod vzhled;
#[cfg(windows)]
mod windows;

const fn platforma(mac: &'static str, windows: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { mac }
}
