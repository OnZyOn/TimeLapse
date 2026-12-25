//! Měření, vyrovnání expozice a vizuální deflicker.
mod krivka;
mod mereni;
pub mod nebe;
pub use nebe::{MaskaNebe, najdi_nebe};
mod skoky;
pub mod synteza;
mod vyhlazeni;
mod zjemneni;
pub use krivka::*;
pub use mereni::*;
pub use skoky::*;
pub use vyhlazeni::cil;
pub use zjemneni::*;

fn useky(delka: usize, strihy: &[usize]) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut konec = vec![false; delka + 1];
    for &i in strihy {
        if i < delka {
            konec[i] = true
        }
    }
    konec[delka] = true;
    let mut od = 0;
    konec
        .into_iter()
        .enumerate()
        .skip(1)
        .filter(|&(_, k)| k)
        .map(move |(i, _)| std::mem::replace(&mut od, i)..i)
}
