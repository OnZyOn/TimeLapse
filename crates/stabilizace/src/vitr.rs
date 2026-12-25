use crate::{
    parovani::{Par, Shoda, skupiny},
    vypocet,
};
use jadro::{Vysledek, stabilizace::*};
use rayon::prelude::*;

// Menší skupina snadno patří jedinému předmětu v popředí.
const MIN_PEVNYCH: usize = 24;
const BUNEK: usize = 192;
// Pózy a přímo změřené kroky mezi sousedními snímky.
type Zmereno = (Vec<Poza>, Vec<Option<Poza>>);

fn pevne(pary: &[Par], over: &impl Fn() -> Vysledek<()>) -> Vysledek<Option<[bool; BUNEK]>> {
    let n = pary.len().min(96);
    if n < 8 {
        return Ok(None);
    }
    let mut vazby = vec![[(0u16, 0u16); BUNEK]; BUNEK];
    let mut pohyb = [0.; BUNEK];
    let mut pocet = [0usize; BUNEK];
    for t in 0..n {
        over()?;
        let p = &pary[t * pary.len() / n];
        // První shoda z každé buňky má jeden hlas.
        let mut body: Vec<Shoda> = Vec::with_capacity(BUNEK);
        for &b in &p.body {
            let i = b.bunka;
            if body.last().is_some_and(|a| a.bunka == i) {
                continue;
            }
            pocet[i] += 1;
            pohyb[i] += (b.chyba(&JEDNOTKOVA).sqrt() / p.pixel).min(40.);
            for a in &body {
                // Posun ani otočení nemění vzdálenost bodů.
                let d = |x: [f64; 2], y: [f64; 2]| {
                    ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2)).sqrt()
                };
                let souhlas = (d(a.a, b.a) - d(a.b, b.b)).abs() < 1.25 * p.pixel;
                let v = &mut vazby[i][a.bunka];
                v.0 += 1;
                v.1 += u16::from(souhlas);
                vazby[a.bunka][i] = *v;
            }
            body.push(b);
        }
    }
    let sousedi: Vec<_> = vazby
        .iter()
        .map(|r| {
            r.map(|(celkem, dobre)| {
                celkem >= 4 && usize::from(celkem) * 4 >= n && dobre * 5 >= celkem * 4
            })
        })
        .collect();
    let mut nej = 0.;
    let mut vyber = None;
    for r in &sousedi {
        over()?;
        let velikost = r.iter().filter(|&&b| b).count();
        if velikost < MIN_PEVNYCH {
            continue;
        }
        // Člen musí držet vzdálenost i vůči většině ostatních členů.
        let maska = std::array::from_fn(|i| {
            sousedi[i].iter().zip(r).filter(|(a, b)| **a && **b).count() * 3 >= velikost * 2
        });
        let mut suma = 0.;
        let mut kolik = 0;
        for (i, &ano) in maska.iter().enumerate() {
            if ano {
                suma += pohyb[i] / pocet[i] as f64;
                kolik += 1;
            }
        }
        if kolik < MIN_PEVNYCH {
            continue;
        }
        // I koruna může být tuhá. U početných skupin rozhoduje menší pohyb.
        let skore = (kolik.min(40) as f64).sqrt() / (1. + suma / kolik as f64);
        if skore > nej {
            nej = skore;
            vyber = Some(maska);
        }
    }
    Ok(vyber)
}

pub(super) fn zmer(
    pary: &[Par],
    zac: usize,
    n: usize,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Option<Zmereno>> {
    let Some(maska) = pevne(pary, over)? else {
        return Ok(None);
    };
    let vybrane = pary
        .par_iter()
        .map(|p| -> Vysledek<_> {
            over()?;
            let mut body: Vec<_> = p.body.iter().copied().filter(|b| maska[b.bunka]).collect();
            // Rovnoměrný vzorek napříč mřížkou, podobně jako po kalibraci.
            if body.len() > 64 {
                body = (0..64).map(|i| body[i * body.len() / 64]).collect();
            }
            let poza = vypocet::dolad_model(Poza::default(), 0., &body, 2. * p.pixel, true);
            let m = poza.matice(0.);
            body.retain(|b| b.chyba(&m) < (2. * p.pixel).powi(2));
            if body.len() < 12 {
                return Ok(None);
            }

            Ok(Some(Par {
                i: p.i - zac,
                j: p.j - zac,
                body,
                poza,
                druha: None,
                sirka: p.sirka,
                pixel: p.pixel,
            }))
        })
        .collect::<Vysledek<Vec<_>>>()?;
    let hrany: Vec<_> = vybrane.into_iter().flatten().collect();
    let skupiny = skupiny(&hrany, n);
    if skupiny.len() != 1 || skupiny[0].len() != pocet_snimku(pary, zac, n) {
        return Ok(None);
    }
    let pozy = vypocet::optimalizuj(&hrany, &[0, n], 0., true, over)?;
    let limit = 0.035 * pary[0].sirka;
    if trvaly_pohyb(&pozy, pary[0].pixel)
        || pozy
            .iter()
            .any(|p| p.x.hypot(p.y) > limit || p.natoceni.abs() > 0.05)
    {
        return Ok(None);
    }
    let kroky = kroky(&hrany, &pozy);
    Ok(Some((pozy, kroky)))
}

// I pomalá jízda může zůstat uvnitř mezí chvění. Hledáme lineární trend.
fn trvaly_pohyb(pozy: &[Poza], pixel: f64) -> bool {
    let n = pozy.len() as f64;
    (0..3).any(|k| {
        let (mut suma, mut ctverce, mut trend) = (0., 0., 0.);
        for (i, p) in pozy.iter().enumerate() {
            let x = p.slozky()[k];
            suma += x;
            ctverce += x * x;
            trend += (i as f64 - (n - 1.) / 2.) * x;
        }
        let cas = n * (n * n - 1.) / 12.;
        // Trend přes čtyři pixely vysvětluje aspoň 80 % rozptylu.
        trend.abs() * (n - 1.) > 4. * pixel * cas
            && trend * trend > 0.8 * cas * (ctverce - suma * suma / n)
    })
}

fn pocet_snimku(pary: &[Par], zac: usize, n: usize) -> usize {
    let mut videt = vec![false; n];
    for p in pary {
        videt[p.i - zac] = true;
        videt[p.j - zac] = true;
    }
    videt.into_iter().filter(|&b| b).count()
}

// Kontrola výsledku musí vycházet z přímo změřených dvojic, ne z hotových póz.
fn kroky(hrany: &[Par], pozy: &[Poza]) -> Vec<Option<Poza>> {
    let mut ven = vec![None; pozy.len()];
    let mut minuly = None;
    for i in (0..pozy.len()).filter(|&i| !pozy[i].odhad) {
        if let Some(j) = minuly {
            ven[i] = hrany.iter().find(|p| (p.i, p.j) == (i, j)).map(|p| p.poza);
        }
        minuly = Some(i);
    }
    ven
}
