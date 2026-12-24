//! Měření pohybu kamery ze shodných bodů v sekvenci.
mod parovani;
mod rysy;
mod vypocet;

use jadro::stabilizace::koeficient;
use jadro::{MereniPohybu, Vysledek};
use rayon::prelude::*;
pub use rysy::{Rysy, rysy};

#[derive(Clone, Copy, Debug)]
pub struct Zadani<'a> {
    /// Začátky nezávislých částí sekvence.
    pub strihy: &'a [usize],
    /// Zkreslení objektivu, stupnice `jadro::Stabilizace::zkresleni`.
    pub zkresleni: f32,
    /// Zkreslení odhadnout, `zkresleni` je jen výchozí hodnota.
    pub zkresleni_auto: bool,
}

/// Spočítá pózu každého snímku. `None` je nečitelný snímek.
pub fn zmer(
    snimky: &[Option<Rysy>],
    z: Zadani,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize) + Sync,
) -> Vysledek<MereniPohybu> {
    over()?;
    let n = snimky.len();
    let mut meze: Vec<_> = z.strihy.iter().copied().filter(|&i| i < n).collect();
    meze.extend([0, n]);
    meze.sort_unstable();
    meze.dedup();
    let mut zac = vec![0; n];
    for m in meze.windows(2) {
        zac[m[0]..m[1]].fill(m[0])
    }
    let z = Zadani {
        zkresleni: if z.zkresleni.is_finite() {
            z.zkresleni.clamp(-100., 100.)
        } else {
            0.
        },
        ..z
    };
    let k = koeficient(z.zkresleni);
    let celkem = n + 3;
    postup(0, celkem);
    let hotovo = std::sync::Mutex::new(0);
    let rady: Vec<_> = (0..n)
        .into_par_iter()
        .map(|i| -> Vysledek<_> {
            over()?;
            let rada = parovani::spoj(snimky, i, zac[i], k, &over)?;
            let mut h = hotovo.lock().unwrap();
            *h += 1;
            postup(*h, celkem);
            Ok(rada)
        })
        .collect::<Vysledek<_>>()?;
    over()?;
    let mut pary: Vec<_> = rady.into_iter().flatten().collect();
    let chyba = || {
        jadro::Chyba::from(jadro::t!(
            "Fotografie mají příliš málo společných detailů. Zkuste jiný výběr.",
            "The photos share too little detail. Try a different selection."
        ))
    };
    for m in meze.windows(2) {
        // Dlouhé páry ukážou, ve kterých buňkách se pohyb opakuje.
        let mut ano = [1.; 192];
        let mut vse = [1.; 192];
        let rozsah = pary.partition_point(|p| p.i < m[0])..pary.partition_point(|p| p.i < m[1]);
        for p in &pary[rozsah.clone()] {
            over()?;
            if p.i - p.j >= 10 {
                let mat = p.poza.matice(0.);
                for b in &p.body {
                    vse[b.bunka] += 1.;
                    if b.oprav(k).chyba(&mat) < p.mez().powi(2) {
                        ano[b.bunka] += 1.
                    }
                }
            }
        }
        if ano == vse {
            continue;
        }
        let vahy = std::array::from_fn(|i| ano[i] / vse[i]);
        pary[rozsah].par_iter_mut().try_for_each(|p| {
            over()?;
            if p.i - p.j < 10 && !p.odhad(k, &vahy) {
                p.body.clear()
            }
            Ok::<_, jadro::Chyba>(())
        })?;
    }
    pary.retain(|p| !p.body.is_empty());
    if pary.is_empty() {
        return Err(chyba());
    }
    postup(n + 1, celkem);
    let (g, zkresleni) = vypocet::kalibrace(&pary, z, &over)?;
    postup(n + 2, celkem);
    let pozy = vypocet::vyres(&mut pary, n, &meze, g, koeficient(zkresleni), &over)?;
    if pozy.iter().filter(|p| !p.odhad).count() * 2 < n {
        return Err(chyba());
    }
    postup(celkem, celkem);
    Ok(MereniPohybu {
        pozy,
        perspektiva: g,
        zkresleni,
        strihy: z.strihy.to_vec(),
    })
}
#[cfg(test)]
mod testy;
