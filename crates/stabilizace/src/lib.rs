//! Měření pohybu kamery ze shodných bodů v sekvenci.
mod parovani;
mod rysy;
mod vitr;
mod vypocet;

use jadro::stabilizace::{inverze, koeficient, krat};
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
    /// Pevný stativ vystavený větru.
    pub vitr: bool,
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
    let mut male = Vec::new();
    let mut drzaky = Vec::new();
    let mut indexy = Vec::new();
    let mut rady_indexu = vec![0..0; n];
    for m in meze.windows(2) {
        let rozsah = m[0]..m[1];
        match parovani::mala_vrstva(&snimky[rozsah.clone()], &over)? {
            Some(parovani::Vrstva::Stativ(p)) => {
                male.push((rozsah, p));
                continue;
            }
            Some(parovani::Vrstva::Drzak(b)) => drzaky.push((m[0], b)),
            None => {}
        }
        let zac = indexy.len();
        for i in m[0]..m[1] {
            if snimky[i]
                .as_ref()
                .is_some_and(|r| r.body.len() >= parovani::MIN_BODU)
            {
                indexy.push(i);
                rady_indexu[i] = zac..indexy.len();
            }
        }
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
            let rada = parovani::spoj(snimky, &indexy[rady_indexu[i].clone()], k, &over)?;
            let mut h = hotovo.lock().unwrap();
            *h += 1;
            postup(*h, celkem);
            Ok(rada)
        })
        .collect::<Vysledek<_>>()?;
    over()?;
    let mut pary: Vec<_> = rady.into_iter().flatten().collect();
    parovani::premosti(snimky, &mut pary, &rady_indexu, k, &over)?;
    let slabe = if z.vitr {
        Default::default()
    } else {
        parovani::dopln(snimky, &mut pary, &meze, &rady_indexu, k, &over)?
    };
    let chyba = || {
        jadro::Chyba::from(jadro::t!(
            "Fotografie mají příliš málo společných detailů. Zkuste jiný výběr.",
            "The photos share too little detail. Try a different selection."
        ))
    };
    let mut zmeny = vec![None; n];
    if !z.vitr {
        let mut minuly: Option<&parovani::Par> = None;
        for p in pary.iter().filter(|p| p.i == p.j + 1) {
            over()?;
            if let Some(a) = minuly.filter(|a| a.i == p.j) {
                zmeny[p.i] = vypocet::zrychleni(a, p);
            }
            minuly = Some(p);
        }
    }
    let mut vitr = Vec::new();
    let mut mistni = Vec::new();
    for m in meze.windows(2) {
        let rozsah = pary.partition_point(|p| p.i < m[0])..pary.partition_point(|p| p.i < m[1]);
        let cast = &mut pary[rozsah];
        if z.vitr
            && let Some(p) = vitr::zmer(cast, m[0], m[1] - m[0], &over)?
        {
            vitr.push((m[0]..m[1], p));
            continue;
        }
        if let Some((_, bunky)) = drzaky.iter().find(|(i, _)| *i == m[0]) {
            parovani::bez_drzaku(cast, bunky, k);
        }
        parovani::pevne_body(cast, k, &over)?;
        // Pro kontrolu ponecháme místní volbu před hlasováním kotev.
        mistni.extend(
            cast.iter()
                .filter(|p| p.i - p.j <= 3 && p.druha.is_some())
                .cloned(),
        );
        parovani::vyber_pohyb(cast, k, &over)?;
    }
    if !vitr.is_empty() {
        pary.retain(|p| !vitr.iter().any(|(r, _)| r.contains(&p.i)));
    } else if pary.is_empty() && male.is_empty() {
        return Err(chyba());
    }
    postup(n + 1, celkem);
    let (g, zkresleni) = if !vitr.is_empty() {
        // Všechny části sdílejí jedinou kalibraci.
        (0., 0.)
    } else if pary.is_empty() {
        (0., z.zkresleni)
    } else {
        vypocet::kalibrace(&pary, z, &over)?
    };
    postup(n + 2, celkem);
    let (mut pozy, mut kroky) = vypocet::vyres_s_doplnenim(
        &slabe,
        &mut pary,
        &mut mistni,
        &mut meze,
        g,
        koeficient(zkresleni),
        &over,
    )?;
    let mut priblizne = Vec::new();
    if vitr.is_empty() && male.is_empty() {
        let k = koeficient(zkresleni);
        let hrube: Vec<_> = (0..n)
            .into_par_iter()
            .map(|i| {
                over()?;
                Ok(i.checked_sub(1)
                    .and_then(|j| parovani::hruby_krok(snimky, i, j, g, k)))
            })
            .collect::<Vysledek<_>>()?;
        let krok = |i: usize| hrube[i].as_ref().map(|h| h.0);
        vypocet::dopln_hrube(&mut pozy, &mut kroky, &mut meze, z.strihy, g, krok);
        // O každém místě hlasují nejkratší páry, které přes něj vedou. Chybný může
        // být i samotný krok.
        let mut hlasy: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
        for p in pary.iter().filter(|p| p.i > p.j + 1) {
            let draha = krat(&inverze(&pozy[p.j].matice(g)), &pozy[p.i].matice(g));
            let hlas = (p.i - p.j, p.odporuje(&draha, k));
            for h in &mut hlasy[p.j + 1..=p.i] {
                let kam = h.partition_point(|v| *v <= hlas);
                if kam < 3 {
                    h.insert(kam, hlas);
                    h.truncate(3);
                }
            }
        }
        vypocet::podle_kroku(&mut pozy, &mut kroky, &meze, g, krok, |i, draha, krok| {
            hrube[i].as_ref().is_some_and(|h| {
                h.odporuje(draha, krok)
                    && (h.hojny() || 2 * hlasy[i].iter().filter(|h| h.1).count() >= hlasy[i].len())
            })
        });
        vypocet::zjemni(&mut pozy, &meze, g, |j| match (&hrube[j], &hrube[j + 1]) {
            (Some(a), Some(b)) => a.trojice(b),
            _ => Vec::new(),
        });
        priblizne = (1..n)
            .filter(|&i| {
                let draha = krat(&inverze(&pozy[i - 1].matice(g)), &pozy[i].matice(g));
                hrube[i].as_ref().is_some_and(|h| !h.navazuje(&draha))
            })
            .collect();
    }
    if g == 0. && zkresleni == 0. && !z.vitr {
        for m in meze.windows(2) {
            let r = m[0]..m[1];
            over()?;
            vypocet::vyrovnej(&mut pozy[r.clone()], &kroky[r.clone()], &zmeny[r]);
        }
    }
    for (r, (p, k)) in vitr {
        kroky[r.clone()].copy_from_slice(&k);
        pozy[r].copy_from_slice(&p);
    }
    let mut pocet = indexy.len();
    for (rozsah, p) in male {
        pocet += rozsah.len();
        pozy[rozsah].copy_from_slice(&p);
    }
    if pocet < 2 || pozy.iter().filter(|p| !p.odhad).count() * 2 < pocet {
        return Err(chyba());
    }
    postup(celkem, celkem);
    Ok(MereniPohybu {
        pozy,
        kroky,
        perspektiva: g,
        zkresleni,
        priblizne,
        strihy: meze
            .into_iter()
            .filter(|&i| i < n && (i > 0 || z.strihy.contains(&0)))
            .collect(),
    })
}
#[cfg(test)]
mod testy;
