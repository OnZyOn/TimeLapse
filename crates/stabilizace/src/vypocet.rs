use crate::{
    Zadani,
    parovani::{Par, Shoda},
};
use jadro::{Vysledek, stabilizace::*};
use rayon::prelude::*;
use std::array::from_fn;

type V = [f64; 4];
type Blok = [V; 4];
const KROK: f64 = 1e-6;
fn zmena(p: Poza, i: usize) -> Poza {
    let mut v = p.slozky();
    v[i] += KROK;
    Poza::ze_slozek(v)
}
fn soucin(a: V, b: V) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn pridej(a: &mut Blok, u: V, v: V, w: f64) {
    for (r, x) in a.iter_mut().zip(u) {
        for (t, y) in r.iter_mut().zip(v) {
            *t += w * x * y
        }
    }
}
fn krok(p: Poza, d: V) -> Poza {
    let a = p.slozky();
    let t = 0.25 / d.iter().fold(0.25f64, |m, x| m.max(x.abs()));
    Poza::ze_slozek(from_fn(|i| a[i] + t * d[i]))
}
// Řešení malé kladně definitní soustavy eliminací.
fn res(mut a: Blok, mut b: V) -> V {
    for i in 0..4 {
        let d = 1. / (a[i][i] + 1e-10);
        for j in i + 1..4 {
            let c = a[j][i] * d;
            for k in i + 1..4 {
                a[j][k] -= c * a[i][k]
            }
            b[j] -= c * b[i];
        }
    }
    for i in (0..4).rev() {
        for j in i + 1..4 {
            b[i] -= a[i][j] * b[j]
        }
        b[i] /= a[i][i] + 1e-10;
    }
    b
}
fn derivace(mat: &[Matice; 4], b: Shoda, v: [f64; 2]) -> [V; 2] {
    let d = mat.map(|m| zobraz(&m, b.a));
    from_fn(|i| from_fn(|j| (d[j][i] - v[i]) / KROK))
}
pub fn dolad(mut p: Poza, g: f64, body: &[Shoda], mez: f64) -> Poza {
    for l in 0..6 {
        let m = p.matice(g);
        let dm = from_fn(|i| zmena(p, i).matice(g));
        let mut a = [[0.; 4]; 4];
        let mut r = [0.; 4];
        let s = mez * if l == 0 { 2. } else { 1. };
        for &b in body {
            let v = zobraz(&m, b.a);
            let e = [0, 1].map(|i| b.b[i] - v[i]);
            let w = b.vaha / (1. + (e[0] * e[0] + e[1] * e[1]) / (s * s));
            if w < 1e-5 {
                continue;
            }
            for (u, y) in derivace(&dm, b, v).into_iter().zip(e) {
                pridej(&mut a, u, u, w);
                for i in 0..4 {
                    r[i] += w * y * u[i]
                }
            }
        }
        let d = res(a, r);
        if !soucin(d, d).is_finite() {
            break;
        }
        p = krok(p, d);
        if soucin(d, d) < 1e-15 {
            break;
        }
    }
    p
}
fn vyber<T>(v: &[T], n: usize) -> impl Iterator<Item = &T> {
    (0..n.min(v.len())).map(move |i| &v[i * v.len() / n.min(v.len())])
}
pub fn kalibrace(
    pary: &[Par],
    z: Zadani,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<(f64, f32)> {
    // Každou čtvrtou shodu necháme jen pro kontrolu parametrů.
    let vzorek: Vec<_> = vyber(pary, 40).collect();
    let mut pohyb: Vec<_> = vzorek
        .iter()
        .flat_map(|p| {
            p.body
                .iter()
                .map(|b| (b.a[0] - b.b[0]).hypot(b.a[1] - b.b[1]) / p.sirka)
        })
        .collect();
    pohyb.sort_unstable_by(f64::total_cmp);
    let auto = z.zkresleni_auto && pohyb[pohyb.len() / 2] >= 0.015;
    let vychozi = z.zkresleni;
    let hodnot = |(g, z): (f64, f32)| -> Vysledek<_> {
        let mut chyba = 0.;
        for p in &vzorek {
            over()?;
            let k = koeficient(z);
            let mut trenink = Vec::new();
            let mut kontrola = Vec::new();
            for (i, b) in vyber(&p.body, 120).enumerate() {
                if i % 4 == 0 {
                    kontrola.push(b.oprav(k))
                } else {
                    trenink.push(b.oprav(k))
                }
            }
            let m = dolad(p.poza, g, &trenink, p.pixel * 1.5).matice(g);
            chyba += kontrola
                .iter()
                .map(|b| (b.chyba(&m).sqrt() / p.pixel).min(3.))
                .sum::<f64>()
                / kontrola.len() as f64;
        }
        Ok((chyba, g, z))
    };
    let hledej = |persp: bool, zk: bool| -> Vysledek<_> {
        let mut gs = vec![0.];
        let mut zs = vec![vychozi];
        if persp {
            gs.extend([0.3, 0.6, 0.9, 1.2, 1.5, 1.6])
        }
        if zk {
            zs.extend([-30., -15., 0., 15., 30., 45., 60.])
        }
        let mut nej = (f64::INFINITY, 0., vychozi);
        for (dg, dz) in [(0.15, 7.5), (0.05, 2.5), (0., 0.)] {
            let kombinace: Vec<_> = gs
                .iter()
                .flat_map(|&g| zs.iter().map(move |&z| (g, z)))
                .collect();
            let vysl: Vec<_> = kombinace
                .into_par_iter()
                .map(hodnot)
                .collect::<Vysledek<_>>()?;
            for v in vysl {
                if v.0 < nej.0 {
                    nej = v
                }
            }
            gs = vec![nej.1];
            zs = vec![nej.2];
            if persp {
                gs.extend([nej.1 - dg, nej.1 + dg].map(|g| g.clamp(0.3, 1.6)))
            }
            if zk {
                zs.extend([nej.2 - dz, nej.2 + dz].map(|z| z.clamp(-30., 60.)))
            }
        }
        Ok(nej)
    };
    let zaklad = hodnot((0., vychozi))?;
    let rovina = if auto { hledej(false, true)? } else { zaklad };
    let plny = hledej(true, auto)?;
    let pevny = if auto { hledej(true, false)? } else { plny };
    if plny.0 < 0.9 * rovina.0 && plny.0 < 0.9 * pevny.0 {
        return Ok((plny.1, plny.2));
    }
    if pevny.0 < 0.9 * zaklad.0 && pevny.0 <= rovina.0 {
        return Ok((pevny.1, vychozi));
    }
    if rovina.0 < 0.9 * zaklad.0 {
        return Ok((0., rovina.2));
    }
    Ok((0., vychozi))
}

fn rozvin(x: f64, v: f64) -> f64 {
    v + ((x - v) / std::f64::consts::TAU).round() * std::f64::consts::TAU
}

// Rozklad součinu rotací přímo z osy kamery, i za horizontem.
fn navaz(a: Poza, b: Poza, g: f64) -> Poza {
    let mut p = a;
    p.meritko += b.meritko;
    if g == 0. {
        [p.x, p.y] = zobraz(&a.matice(g), [b.x, b.y]);
        p.natoceni += b.natoceni;
    } else {
        let mut r = a;
        r.meritko = 0.;
        let mut s = b;
        s.meritko = 0.;
        let m = krat(&r.matice(g), &s.matice(g));

        p.x = rozvin(a.x * g, (g * m[0][2]).atan2(m[2][2])) / g;
        p.y = (g * m[1][2]).clamp(-1., 1.).asin() / g;
        p.natoceni = rozvin(a.natoceni, m[1][0].atan2(m[1][1]));
    }
    p
}
// Dva diagonální bloky a jeden mimodiagonální blok za hranu.
struct Rovnice {
    ii: Blok,
    jj: Blok,
    ij: Blok,
    u: V,
    v: V,
}
fn sestav(p: &Par, pozy: &[Poza], g: f64) -> Rovnice {
    let (a, b) = (pozy[p.i], pozy[p.j]);
    let l = inverze(&b.matice(g));
    let r = a.matice(g);
    let m = krat(&l, &r);
    let di = from_fn(|i| krat(&l, &zmena(a, i).matice(g)));
    let dj = from_fn(|i| krat(&inverze(&zmena(b, i).matice(g)), &r));
    let mut t = Rovnice {
        ii: [[0.; 4]; 4],
        jj: [[0.; 4]; 4],
        ij: [[0.; 4]; 4],
        u: [0.; 4],
        v: [0.; 4],
    };
    for &b in &p.body {
        let v = zobraz(&m, b.a);
        let e = [0, 1].map(|i| b.b[i] - v[i]);
        let w = b.vaha / (1. + (e[0] * e[0] + e[1] * e[1]) / (1.5 * p.pixel).powi(2));
        if w < 1e-7 {
            continue;
        }
        for ((u, v), y) in derivace(&di, b, v)
            .into_iter()
            .zip(derivace(&dj, b, v))
            .zip(e)
        {
            pridej(&mut t.ii, u, u, w);
            pridej(&mut t.jj, v, v, w);
            pridej(&mut t.ij, u, v, w);
            for i in 0..4 {
                t.u[i] += w * u[i] * y;
                t.v[i] += w * v[i] * y
            }
        }
    }
    t
}
fn skalar(a: &[V], b: &[V]) -> f64 {
    a.iter().zip(b).map(|(&x, &y)| soucin(x, y)).sum()
}
// Blokový Jacobiho předpodmiňovač. Pevné pózy mají nulový přírůstek.
fn pcg(
    pary: &[Par],
    rov: &[Rovnice],
    pevne: &[bool],
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<Vec<V>> {
    let n = pevne.len();
    let mut a = vec![[[0.; 4]; 4]; n];
    let mut r = vec![[0.; 4]; n];
    for (p, t) in pary.iter().zip(rov) {
        for (i, b, v) in [(p.i, t.ii, t.u), (p.j, t.jj, t.v)] {
            if pevne[i] {
                continue;
            }
            for j in 0..4 {
                r[i][j] += v[j];
                for k in 0..4 {
                    a[i][j][k] += b[j][k]
                }
            }
        }
    }
    for b in &mut a {
        for (i, row) in b.iter_mut().enumerate() {
            row[i] += 1e-7
        }
    }
    let mut x = vec![[0.; 4]; n];
    let mut d = x.clone();
    let mut minule = 1.;
    let mut mez = 1e-17;
    for l in 0..(2 * n).min(250) {
        over()?;
        let z: Vec<_> = a.iter().zip(&r).map(|(&b, &v)| res(b, v)).collect();
        let rho = skalar(&r, &z);
        if rho <= mez {
            break;
        }
        if l == 0 {
            mez = mez.max(rho * 1e-12)
        }
        for i in 0..n {
            d[i] = from_fn(|k| z[i][k] + rho / minule * d[i][k])
        }
        let mut q: Vec<_> = a
            .iter()
            .zip(&d)
            .map(|(b, &v)| b.map(|u| soucin(u, v)))
            .collect();
        for (p, t) in pary.iter().zip(rov) {
            if pevne[p.i] || pevne[p.j] {
                continue;
            }
            for k in 0..4 {
                q[p.i][k] += soucin(t.ij[k], d[p.j]);
                for j in 0..4 {
                    q[p.j][j] += t.ij[k][j] * d[p.i][k]
                }
            }
        }
        let alfa = rho / skalar(&d, &q);
        if !alfa.is_finite() {
            break;
        }
        for i in 0..n {
            for k in 0..4 {
                x[i][k] += alfa * d[i][k];
                r[i][k] -= alfa * q[i][k]
            }
        }
        minule = rho;
    }
    Ok(x)
}
pub fn vyres(
    pary: &mut Vec<Par>,
    n: usize,
    meze: &mut Vec<usize>,
    g: f64,
    k: f64,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Poza>> {
    pary.par_iter_mut().try_for_each(|p| {
        over()?;
        for b in &mut p.body {
            *b = b.oprav(k)
        }
        p.poza = dolad(p.poza, g, &p.body, 1.5 * p.pixel);
        let mat = p.poza.matice(g);
        let mez = p.mez().powi(2);
        if !crate::parovani::podpora(&p.body, &mat, mez) {
            p.body.clear();
            return Ok(());
        }
        p.body.retain(|b| b.chyba(&mat) <= mez);
        p.body = vyber(&p.body, 50).copied().collect();
        Ok::<_, jadro::Chyba>(())
    })?;
    pary.retain(|p| !p.body.is_empty());
    crate::parovani::over_dlouhe(pary, n, g, over)?;
    // Po kalibraci mohou některé hrany odpadnout.
    let mut skupina = vec![None; n];
    let mut konec_velke = 0;
    for cast in crate::parovani::skupiny(pary, n) {
        let zac = cast[0];
        let posledni = *cast.last().unwrap();
        if cast.len() >= 3 {
            konec_velke = konec_velke.max(posledni);
        } else if posledni < konec_velke {
            continue;
        }
        for i in cast {
            skupina[i] = Some(zac);
        }
    }
    pary.retain(|p| skupina[p.i].is_some());
    let mut nove = Vec::new();
    for m in meze.windows(2) {
        let mut minula = None;
        for (i, &cislo) in skupina.iter().enumerate().take(m[1]).skip(m[0]) {
            if let Some(cast) = cislo {
                if minula.is_some() && minula != Some(cast) {
                    nove.push(i);
                }
                minula = Some(cast);
            }
        }
    }
    meze.extend(nove);
    meze.sort_unstable();
    meze.dedup();
    let mut pozy = vec![Poza::default(); n];
    let mut pevne = vec![true; n];
    let mut sousedi = vec![Vec::new(); n];
    for p in pary.iter() {
        sousedi[p.i].push((p.j, p.poza, true));
        sousedi[p.j].push((p.i, p.poza, false));
    }
    // Každá souvislá část potřebuje vlastní pevnou pózu.
    let mut zname = vec![false; n];
    for i in 0..n {
        if zname[i] || sousedi[i].is_empty() {
            continue;
        }
        zname[i] = true;
        let mut fronta = std::collections::BinaryHeap::new();
        fronta.push(std::cmp::Reverse(i));
        while let Some(std::cmp::Reverse(j)) = fronta.pop() {
            for &(l, b, zpet) in &sousedi[j] {
                if zname[l] {
                    continue;
                }
                let rel = if zpet {
                    let obr: Vec<_> = [[0., 0.], [0.2, 0.], [0., 0.2], [-0.2, -0.2]]
                        .map(|v| Shoda {
                            a: zobraz(&b.matice(g), v),
                            b: v,
                            bunka: 0,
                            vaha: 1.,
                        })
                        .into();
                    dolad(Poza::ze_slozek(b.slozky().map(|x| -x)), g, &obr, 0.1)
                } else {
                    b
                };
                pozy[l] = navaz(pozy[j], rel, g);
                pevne[l] = false;
                zname[l] = true;
                fronta.push(std::cmp::Reverse(l));
            }
        }
    }
    for m in meze.windows(2) {
        let mut posledni = Poza::default();
        for i in m[0]..m[1] {
            if zname[i] {
                pozy[i].natoceni = rozvin(posledni.natoceni, pozy[i].natoceni);
                if g > 0. {
                    pozy[i].x = rozvin(posledni.x * g, pozy[i].x * g) / g;
                }
                posledni = pozy[i];
            }
        }
    }
    for _ in 0..12 {
        over()?;
        let rov: Vec<_> = pary.par_iter().map(|p| sestav(p, &pozy, g)).collect();
        let d = pcg(pary, &rov, &pevne, over)?;
        if skalar(&d, &d) < 1e-14 {
            break;
        }
        for (p, v) in pozy.iter_mut().zip(d) {
            *p = krok(*p, v)
        }
    }
    for m in meze.windows(2) {
        let mut i = m[0];
        while i < m[1] {
            if zname[i] {
                i += 1;
                continue;
            }
            let zac = i;
            while i < m[1] && !zname[i] {
                i += 1
            }
            let a = if zac > m[0] {
                pozy[zac - 1]
            } else if i < m[1] {
                pozy[i]
            } else {
                Poza::default()
            }
            .slozky();
            let b = if i < m[1] { pozy[i].slozky() } else { a };
            for (j, p) in pozy[zac..i].iter_mut().enumerate() {
                let t = (j + 1) as f64 / (i - zac + 1) as f64;
                *p = Poza::ze_slozek(from_fn(|k| a[k] + t * (b[k] - a[k])));
                p.odhad = true;
            }
        }
    }
    Ok(pozy)
}
