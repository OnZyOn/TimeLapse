use crate::{
    Zadani,
    parovani::{Par, Shoda, odchylka},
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
pub fn dolad(p: Poza, g: f64, body: &[Shoda], mez: f64) -> Poza {
    dolad_model(p, g, body, mez, false)
}
pub(super) fn dolad_model(mut p: Poza, g: f64, body: &[Shoda], mez: f64, stativ: bool) -> Poza {
    for l in 0..6 {
        let m = p.matice(g);
        let mut dm = from_fn(|i| zmena(p, i).matice(g));
        if stativ {
            dm[3] = m;
        }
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
fn sestav(p: &Par, pozy: &[Poza], g: f64, stativ: bool) -> Rovnice {
    let (a, b) = (pozy[p.i], pozy[p.j]);
    let l = inverze(&b.matice(g));
    let r = a.matice(g);
    let m = krat(&l, &r);
    let mut di = from_fn(|i| krat(&l, &zmena(a, i).matice(g)));
    let mut dj = from_fn(|i| krat(&inverze(&zmena(b, i).matice(g)), &r));
    if stativ {
        // Nulové derivace vyřadí změnu měřítka z obou póz.
        di[3] = m;
        dj[3] = m;
    }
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
#[cfg(test)]
pub fn vyres(
    pary: &mut Vec<Par>,
    mistni: &mut [Par],
    meze: &mut Vec<usize>,
    g: f64,
    k: f64,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<(Vec<Poza>, Vec<Option<Poza>>)> {
    vyres_s_doplnenim(&Default::default(), pary, mistni, meze, g, k, over)
}

pub fn vyres_s_doplnenim(
    slabe: &std::collections::HashSet<(usize, usize)>,
    pary: &mut Vec<Par>,
    mistni: &mut [Par],
    meze: &mut Vec<usize>,
    g: f64,
    k: f64,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<(Vec<Poza>, Vec<Option<Poza>>)> {
    let n = *meze.last().unwrap();
    pary.par_iter_mut()
        .chain(mistni.par_iter_mut())
        .try_for_each(|p| {
            over()?;
            for b in &mut p.body {
                *b = b.oprav(k)
            }
            p.poza = dolad(p.poza, g, &p.body, 1.5 * p.pixel);
            let mat = p.poza.matice(g);
            let mez = p.mez().powi(2);
            if !(crate::parovani::podpora(&p.body, &mat, mez)
                || (slabe.contains(&(p.i, p.j)) && crate::parovani::ridka(&p.body, &mat, mez)))
            {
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
    res_kroky(pary, mistni, &skupina, meze, g, over)
}

pub(super) fn res_kroky(
    pary: &mut Vec<Par>,
    mistni: &[Par],
    skupina: &[Option<usize>],
    meze: &[usize],
    g: f64,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<(Vec<Poza>, Vec<Option<Poza>>)> {
    let n = skupina.len();
    let kontrola = kratke_kroky(pary, mistni, skupina, meze, g, over)?;
    let pozy = oprav(pary, meze, g, &kontrola, over)?;
    let mut kroky = vec![None; n];
    for k in kontrola {
        kroky[k.i] = Some(k.poza);
    }
    Ok((pozy, kroky))
}

struct Krok {
    i: usize,
    j: usize,
    sirka: f64,
    poza: Poza,
    potvrzen: bool,
}

fn kratke_kroky(
    pary: &[Par],
    mistni: &[Par],
    skupina: &[Option<usize>],
    meze: &[usize],
    g: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<Vec<Krok>> {
    let n = skupina.len();
    let mut kratke = vec![[None; 3]; n];
    for p in pary
        .iter()
        .filter(|p| p.i - p.j <= 3 && p.druha.is_none())
        .chain(mistni.iter().filter(|p| !p.body.is_empty()))
    {
        kratke[p.i][p.i - p.j - 1] = Some((p.poza, p.sirka));
    }
    let mut kontrola = Vec::new();
    for m in meze.windows(2) {
        let rada: Vec<_> = (m[0]..m[1]).filter(|&i| skupina[i].is_some()).collect();
        for (t, &i) in rada.iter().enumerate().skip(1) {
            over()?;
            let j = rada[t - 1];
            let par = |a: usize, b: usize| *kratke[a].get(a - b - 1)?;
            let levy = t.checked_sub(2).and_then(|l| {
                let (a, w) = par(i, rada[l])?;
                let (b, _) = par(j, rada[l])?;
                Some((krat(&inverze(&b.matice(g)), &a.matice(g)), w))
            });
            let pravy = rada.get(t + 1).and_then(|&l| {
                let (a, w) = par(l, j)?;
                let (b, _) = par(l, i)?;
                Some((krat(&a.matice(g), &inverze(&b.matice(g))), w))
            });
            // Jediný chybný pár nesmí sám vyřadit všechny kotvy.
            let (poza, w, potvrzen) = match (par(i, j), levy, pravy) {
                (Some((p, w)), Some((a, _)), Some((b, _))) => (medoid(p, a, b, g, w), w, true),
                (Some((p, w)), a, b) => {
                    let shoda = a
                        .or(b)
                        .is_some_and(|(m, _)| odchylka(&p.matice(g), &m, w) <= 1.5 * w / 1024.);
                    (p, w, shoda)
                }
                (None, Some((a, w)), Some((b, _))) => {
                    (rozloz(a, g), w, odchylka(&a, &b, w) <= 1.5 * w / 1024.)
                }
                (None, Some((a, w)), None) | (None, None, Some((a, w))) => (rozloz(a, g), w, false),
                _ => continue,
            };
            kontrola.push(Krok {
                i,
                j,
                sirka: w,
                poza,
                potvrzen,
            });
        }
    }
    Ok(kontrola)
}

pub(super) fn spocitej(
    pary: &[Par],
    meze: &[usize],
    g: f64,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Poza>> {
    optimalizuj(pary, meze, g, false, over)
}

pub(super) fn optimalizuj(
    pary: &[Par],
    meze: &[usize],
    g: f64,
    stativ: bool,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Poza>> {
    let n = *meze.last().unwrap();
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
                if stativ {
                    pozy[l].meritko = 0.;
                }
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
        let rov: Vec<_> = pary
            .par_iter()
            .map(|p| sestav(p, &pozy, g, stativ))
            .collect();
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

/// Doplní polohy, které přesný model nezměřil, hrubými kroky mezi sousedy a spojí
/// části, které od sebe oddělila jen hloubka scény. Vrací začátky zbylých částí.
pub fn dopln_hrube(
    pozy: &mut [Poza],
    kroky: &mut [Option<Poza>],
    meze: &mut Vec<usize>,
    pevne: &[usize],
    g: f64,
    krok: impl Fn(usize) -> Option<Poza>,
) {
    let mut zacatek = 0;
    while zacatek + 1 < meze.len() {
        let zac = meze[zacatek];
        let mut konec = meze[zacatek + 1];
        let mut i = zac + 1;
        // Začátek souvislé řady hrubých kroků.
        let mut rada = None;
        // Připojená část začala nezměřenými snímky, její zbytek má ještě vlastní počátek.
        let mut cizi = false;
        while i < konec || (zacatek + 2 < meze.len() && !pevne.contains(&i)) {
            let nova_cast = i == konec;
            let hruby = pozy[i].odhad || rada.is_some() || nova_cast;
            // Poloha před sebou musí být známá, jinak není na co navázat.
            let k = (hruby && !pozy[i - 1].odhad).then(|| krok(i)).flatten();
            let Some(k) = k else {
                if nova_cast {
                    break;
                }
                if std::mem::take(&mut cizi) {
                    zacatek += 1;
                    meze.insert(zacatek, i);
                }
                rada = None;
                i += 1;
                continue;
            };
            if nova_cast {
                meze.remove(zacatek + 1);
                konec = meze[zacatek + 1];
                cizi = true;
            }
            // Přesné složení: navaz při změně přiblížení s perspektivou ujíždí.
            let mut p = rozloz(krat(&pozy[i - 1].matice(g), &k.matice(g)), g);
            p.natoceni = rozvin(pozy[i - 1].natoceni, p.natoceni);
            kroky[i] = Some(k);
            if pozy[i].odhad {
                pozy[i] = p;
                rada.get_or_insert(i);
            } else if std::mem::take(&mut cizi) {
                pripoj(&mut pozy[i..konec], p, g);
                rada = None;
            } else if let Some(od) = rada.take() {
                // Řada skončila u změřeného snímku, rozdíl se rozloží.
                let (a, b) = (p.slozky(), pozy[i].slozky());
                let n = (i - od + 1) as f64;
                for (j, q) in pozy[od..i].iter_mut().enumerate() {
                    let t = (j + 1) as f64 / n;
                    let v = q.slozky();
                    *q = Poza::ze_slozek(from_fn(|c| v[c] + t * (b[c] - a[c])));
                }
            }
            i += 1;
        }
        zacatek += 1;
    }
}

/// Kde dráha odporuje dobře změřenému kroku mezi sousedy, převezme krok a zbytek
/// části posune. Několik chybných dlouhých párů jinak pokřiví i spolehlivý let.
/// Nezměřené snímky před prvním změřeným navazuje pozpátku.
pub fn podle_kroku(
    pozy: &mut [Poza],
    kroky: &mut [Option<Poza>],
    meze: &[usize],
    g: f64,
    krok: impl Fn(usize) -> Option<Poza>,
    odporuje: impl Fn(usize, &Matice, &Matice) -> bool + Sync,
) {
    let hrube: Vec<_> = (0..pozy.len())
        .map(|i| (!meze.contains(&i)).then(|| krok(i)).flatten())
        .collect();
    for m in meze.windows(2) {
        let usek = m[0]..m[1];
        let Some(prvni) = usek.clone().find(|&i| !pozy[i].odhad) else {
            continue;
        };
        for i in (m[0] + 1..=prvni).rev() {
            let Some(k) = hrube[i] else { break };
            let m = krat(&pozy[i].matice(g), &inverze(&k.matice(g)));
            let mut p = rozloz(m, g);
            p.natoceni = rozvin(pozy[i].natoceni, p.natoceni);
            pozy[i - 1] = p;
            kroky[i] = Some(k);
        }
        let puvodni = pozy[usek.clone()].to_vec();
        let mut zmena = false;
        for i in prvni + 1..m[1] {
            let j = i - m[0];
            let rel = krat(&inverze(&puvodni[j - 1].matice(g)), &puvodni[j].matice(g));
            let novy = hrube[i].filter(|k| {
                !puvodni[j].odhad && !puvodni[j - 1].odhad && odporuje(i, &rel, &k.matice(g))
            });
            if !zmena && novy.is_none() {
                continue;
            }
            zmena = true;
            let rel = novy.map_or(rel, |k| {
                kroky[i] = Some(k);
                k.matice(g)
            });
            let mut p = rozloz(krat(&pozy[i - 1].matice(g), &rel), g);
            p.natoceni = rozvin(pozy[i - 1].natoceni, p.natoceni);
            p.odhad = puvodni[j].odhad;
            pozy[i] = p;
        }
    }
}

/// Přenese celou část tak, aby její první snímek ležel v póze `cil`.
fn pripoj(pozy: &mut [Poza], cil: Poza, g: f64) {
    let mut t = rozloz(krat(&cil.matice(g), &inverze(&pozy[0].matice(g))), g);
    let p = navaz(t, pozy[0], g);
    t.natoceni += rozvin(cil.natoceni, p.natoceni) - p.natoceni;
    for p in pozy {
        let odhad = p.odhad;
        *p = navaz(t, *p, g);
        p.odhad = odhad;
    }
}

fn rozloz(m: Matice, g: f64) -> Poza {
    if g == 0. {
        return Poza::ze_slozek([
            m[0][2],
            m[1][2],
            m[1][0].atan2(m[0][0]),
            m[0][0].hypot(m[1][0]).ln(),
        ]);
    }
    let cy = (g * m[0][2]).hypot(m[2][2]);
    let p = Poza::ze_slozek([
        (g * m[0][2]).atan2(m[2][2]) / g,
        (g * m[1][2]).atan2(cy) / g,
        m[1][0].atan2(m[1][1]),
        (m[1][0].hypot(m[1][1]) / cy).ln(),
    ]);
    // Při změně ohniska mezi rotacemi už součin nemusí mít přesně čtyři parametry.
    if odchylka(&p.matice(g), &m, 1.6) < 1e-12 {
        return p;
    }
    let body = [[0., 0.], [-0.5, -0.4], [0.5, 0.4], [-0.5, 0.4], [0.5, -0.4]].map(|a| Shoda {
        a,
        b: zobraz(&m, a),
        bunka: 0,
        vaha: 1.,
    });
    dolad(p, g, &body, 0.1)
}

// Ze tří možností má nejmenší součet vzdáleností ta naproti nejdelší straně.
pub(super) fn medoid(p: Poza, a: Matice, b: Matice, g: f64, w: f64) -> Poza {
    let m = p.matice(g);
    let da = odchylka(&m, &a, w);
    let db = odchylka(&m, &b, w);
    if da.min(db) <= 0.5 * w / 1024. || da.max(db) <= odchylka(&a, &b, w) {
        p
    } else {
        rozloz(if da < db { a } else { b }, g)
    }
}

// Stejný bod ve třech snímcích oddělí změnu rychlosti od paralaxy.
pub(super) fn zrychleni(a: &Par, b: &Par) -> Option<Poza> {
    let body: Vec<_> = a
        .body
        .iter()
        .filter_map(|u| {
            let v = b.body.iter().find(|v| v.b == u.a)?;
            Some(Shoda {
                b: from_fn(|j| 3. * u.a[j] - u.b[j] - v.a[j]),
                ..*u
            })
        })
        .collect();
    if body.len() < 24 {
        return None;
    }
    let p = dolad(Poza::default(), 0., &body, a.pixel * 1.5);
    let m = p.matice(0.);
    let pocet = body
        .iter()
        .filter(|u| u.chyba(&m) < a.mez().powi(2))
        .count();
    (pocet >= 18 && 2 * pocet >= body.len()).then_some(p)
}

// Vyrovnání rychlostí s vazbou na změřené zrychlení.
pub(super) fn vyrovnej(pozy: &mut [Poza], kroky: &[Option<Poza>], zmeny: &[Option<Poza>]) {
    let n = pozy.len();
    if n < 8 || pozy.iter().any(|p| p.odhad) || zmeny[2..].iter().flatten().count() <= n / 2 {
        return;
    }
    // Při shodě s místními kroky mají přednost globální kotvy.
    let mut chyby: Vec<_> = (1..n)
        .filter_map(|i| {
            let krok = kroky[i]?;
            Some(odchylka(
                &relativni(pozy, i, i - 1, 0.),
                &krok.matice(0.),
                1.6,
            ))
        })
        .collect();
    let stred = chyby.len() / 2;
    if chyby.len() <= n / 2 || *chyby.select_nth_unstable_by(stred, f64::total_cmp).1 <= 0.0004 {
        return;
    }
    // Třídiagonální soustava pro čtyři složky kroku.
    let mut v = vec![[0.; 4]; n];
    let mut d = vec![1.; n];
    let mut h = vec![0.; n];
    for i in 1..n {
        v[i] = rozloz(relativni(pozy, i, i - 1, 0.), 0.).slozky();
        if i >= 2
            && let Some(p) = zmeny[i]
        {
            let w = 36.;
            h[i] = w;
            d[i - 1] += w;
            d[i] += w;
            for (j, x) in p.slozky().into_iter().enumerate() {
                v[i - 1][j] -= w * x;
                v[i][j] += w * x;
            }
        }
    }
    for i in 2..n {
        let t = h[i] / d[i - 1];
        d[i] -= t * h[i];
        for j in 0..4 {
            v[i][j] += t * v[i - 1][j];
        }
    }
    for i in (1..n).rev() {
        for j in 0..4 {
            if i + 1 < n {
                v[i][j] += h[i + 1] * v[i + 1][j];
            }
            v[i][j] /= d[i];
        }
    }
    // Součet kroků se pomalu rozjíždí, dlouhý průběh proto drží globální pózy.
    let mut nove = pozy.to_vec();
    for i in 1..n {
        nove[i] = navaz(nove[i - 1], Poza::ze_slozek(v[i]), 0.);
    }
    // Za letu na přesné poloze vůči začátku nezáleží, u stojící kamery ano.
    let rozsah = [0, 1]
        .map(|c| {
            let v = pozy.iter().map(|p| p.slozky()[c]);
            v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min)
        })
        .into_iter()
        .fold(0., f64::max);
    let perioda = if rozsah > 0.2 { 60. } else { 15. };
    let opravy: [Vec<f64>; 4] = from_fn(|c| {
        let d: Vec<_> = pozy
            .iter()
            .zip(&nove)
            .map(|(a, b)| a.slozky()[c] - b.slozky()[c])
            .collect();
        vyhlad(&d, perioda, &vec![1.; n])
    });
    for (i, (p, q)) in pozy.iter_mut().zip(nove).enumerate() {
        let q = q.slozky();
        *p = Poza::ze_slozek(from_fn(|c| q[c] + opravy[c][i]));
    }
}

/// Jak pevně drží zjemnění původní dráhu. Oprava delší než asi 15 snímků se neuplatní.
const DRZI: f64 = 0.03;

/// Zjemní dráhu podle bodů viditelných ve třech snímcích po sobě. Blízké a vzdálené
/// věci se za letu posouvají různě a dráha pak o pár bodů poskakuje. Paralaxa se ale
/// mezi sousedy nemění skokem, takže co z trojice zbyde, je chyba dráhy. Oprava je jen
/// místní, dlouhý průběh drží dál původní dráha.
pub fn zjemni(
    pozy: &mut [Poza],
    meze: &[usize],
    g: f64,
    trojice: impl Fn(usize) -> Vec<[[f64; 2]; 3]> + Sync,
) {
    let n = pozy.len();
    let zbytky: Vec<Option<[f64; 2]>> = (0..n)
        .into_par_iter()
        .map(|j| {
            if j == 0 || j + 1 >= n || meze.contains(&j) || meze.contains(&(j + 1)) {
                return None;
            }
            if pozy[j - 1..=j + 1].iter().any(|p| p.odhad) {
                return None;
            }
            let body = trojice(j);
            if body.len() < 24 {
                return None;
            }
            let [zpet, dal] = [j - 1, j + 1].map(|i| relativni(pozy, i, j, g));
            let mut e: [Vec<f64>; 2] = Default::default();
            for [a, b, c] in body {
                let (u, v) = (zobraz(&zpet, a), zobraz(&dal, c));
                for k in 0..2 {
                    e[k].push(u[k] - 2. * b[k] + v[k]);
                }
            }
            Some(e.map(|mut v| {
                let k = v.len() / 2;
                *v.select_nth_unstable_by(k, f64::total_cmp).1
            }))
        })
        .collect();
    let mut opravy = vec![[0.; 2]; n];
    for c in 0..2 {
        // Sdružené gradienty pro (DᵀD + DRZI) x = -Dᵀe, D je druhá diference.
        let druha = |x: &[f64]| -> Vec<f64> {
            (0..n)
                .map(|j| zbytky[j].map_or(0., |_| x[j - 1] - 2. * x[j] + x[j + 1]))
                .collect()
        };
        let zpetne = |e: &[f64]| {
            let mut v = vec![0.; n];
            for j in (0..n).filter(|&j| zbytky[j].is_some()) {
                v[j - 1] += e[j];
                v[j] -= 2. * e[j];
                v[j + 1] += e[j];
            }
            v
        };
        // Velký zbytek je záměr nebo špatné shody, ne drobný šum.
        let e: Vec<_> = zbytky
            .iter()
            .map(|z| z.map_or(0., |z| z[c].clamp(-0.03, 0.03)))
            .collect();
        let mut x = vec![0.; n];
        let mut r: Vec<_> = zpetne(&e).into_iter().map(|v| -v).collect();
        let mut p = r.clone();
        let mut rr: f64 = r.iter().map(|v| v * v).sum();
        for _ in 0..120 {
            if rr < 1e-18 {
                break;
            }
            let mut q = zpetne(&druha(&p));
            for (q, p) in q.iter_mut().zip(&p) {
                *q += DRZI * p;
            }
            let t = rr / p.iter().zip(&q).map(|(a, b)| a * b).sum::<f64>();
            for i in 0..n {
                x[i] += t * p[i];
                r[i] -= t * q[i];
            }
            let novy: f64 = r.iter().map(|v| v * v).sum();
            for i in 0..n {
                p[i] = r[i] + novy / rr * p[i];
            }
            rr = novy;
        }
        for (o, x) in opravy.iter_mut().zip(x) {
            o[c] = x;
        }
    }
    for (p, [x, y]) in pozy.iter_mut().zip(opravy) {
        let (natoceni, odhad) = (p.natoceni, p.odhad);
        let posun = Poza::ze_slozek([x, y, 0., 0.]);
        *p = navaz(*p, posun, g);
        p.natoceni = rozvin(natoceni, p.natoceni);
        p.odhad = odhad;
    }
}

// V pixelech při šířce 1024.
const SUM: f64 = 0.75;

fn relativni(pozy: &[Poza], i: usize, j: usize, g: f64) -> Matice {
    krat(&inverze(&pozy[j].matice(g)), &pozy[i].matice(g))
}

fn spatne_kotvy(
    pary: &[Par],
    kontrola: &[Krok],
    pozy: &[Poza],
    chyby: &[f64],
    g: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<Vec<bool>> {
    let n = pozy.len();
    let median = |v: &mut [f64]| *v.select_nth_unstable_by(v.len() / 2, f64::total_cmp).1;
    let sum = median(&mut chyby.to_vec());
    let mez = (2. * sum).max(SUM);
    // Součin od začátku nepřerušené řady krátkých kroků.
    let mut cesta: Vec<_> = (0..n).map(|i| (i, JEDNOTKOVA)).collect();
    for k in kontrola {
        let (zac, m) = cesta[k.j];
        cesta[k.i] = (zac, krat(&m, &k.poza.matice(g)));
    }
    // Skok v jediném kroku mohou přímo vynutit kotvy na jeho koncích.
    let mut kotvy = vec![Vec::new(); n];
    for (r, p) in pary.iter().enumerate().filter(|(_, p)| p.i - p.j > 5) {
        over()?;
        kotvy[p.i].push(r);
        kotvy[p.j].push(r);
    }
    let par = |i, j| {
        pary.binary_search_by_key(&(i, j), |p| (p.i, p.j))
            .ok()
            .map(|r| pary[r].poza.matice(g))
    };
    let mut spatne = vec![false; pary.len()];
    for (t, k) in kontrola.iter().enumerate() {
        if !k.potvrzen || chyby[t] <= mez {
            continue;
        }
        // Vynecháme i přímé sousedy, skok může zabrat dva kroky.
        let mut okoli: Vec<_> = (t.saturating_sub(7)..(t + 8).min(kontrola.len()))
            .filter(|&u| t.abs_diff(u) > 1 && cesta[kontrola[u].i].0 == cesta[k.i].0)
            .map(|u| chyby[u])
            .collect();
        if okoli.is_empty() || chyby[t] <= 2.5 * median(&mut okoli) {
            continue;
        }
        let krok = k.poza.matice(g);
        let skok = krat(&inverze(&krok), &relativni(pozy, k.i, k.j, g));
        let mut hlasy = Vec::new();
        for &r in kotvy[k.i].iter().chain(&kotvy[k.j]) {
            over()?;
            let p = &pary[r];
            if p.i < k.i || p.j > k.j || cesta[p.i].0 != cesta[p.j].0 {
                continue;
            }
            // Se společnou kotvou porovnáváme jen jeden krok. Jinak
            // roste nejistota s odmocninou délky celé krátké cesty.
            let (i, j) = if p.i == k.i { (k.j, p.j) } else { (p.i, k.i) };
            let (zbytek, limit) = match par(i, j) {
                Some(m) => (m, mez),
                None => (
                    krat(&inverze(&cesta[j].1), &cesta[i].1),
                    mez.max(2. * sum * ((p.i - p.j) as f64).sqrt()),
                ),
            };
            // Vyjádříme měření z obou stran v souřadnicích téhož kroku.
            let m = p.poza.matice(g);
            let pres_kotvu = if p.i == k.i {
                krat(&inverze(&zbytek), &m)
            } else {
                krat(&m, &inverze(&zbytek))
            };
            let rozdil = krat(&inverze(&krok), &pres_kotvu);
            let chyba = |m| odchylka(&rozdil, m, p.sirka) * 1024. / p.sirka;
            // Nestačí velká chyba, musí odpovídat směru i velikosti skoku.
            if chyba(&JEDNOTKOVA) > limit && chyba(&skok) < 0.8 * chyby[t] {
                hlasy.push(r);
            }
        }
        if hlasy.len() >= 3 {
            for r in hlasy {
                spatne[r] = true;
            }
        }
    }
    Ok(spatne)
}

fn oprav(
    pary: &mut Vec<Par>,
    meze: &[usize],
    g: f64,
    kontrola: &[Krok],
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Poza>> {
    let n = *meze.last().unwrap();
    let mut nej: Vec<Poza> = Vec::new();
    let mut vyrazene: Vec<Par> = Vec::new();
    let mut dosud = (f64::INFINITY, f64::INFINITY);
    const KOL: usize = 8;
    for kolo in 0..=KOL {
        let pozy = spocitej(pary, meze, g, over)?;
        let mut chyby = Vec::with_capacity(kontrola.len());
        for k in kontrola {
            over()?;
            let m = relativni(&pozy, k.i, k.j, g);
            chyby.push(odchylka(&m, &k.poza.matice(g), k.sirka) * 1024. / k.sirka);
        }
        let max = chyby.iter().copied().fold(0., f64::max);
        let suma = chyby.iter().sum::<f64>();
        // Před i po zásahu porovnáme stejné ponechané kotvy.
        let ztrata = |q: &[Poza]| {
            pary.iter()
                .filter(|p| p.i - p.j > 5)
                .map(|p| {
                    (odchylka(&relativni(q, p.i, p.j, g), &p.poza.matice(g), p.sirka) / p.sirka)
                        .powi(2)
                })
                .sum::<f64>()
        };
        if kolo > 0
            && (max > dosud.0
                || suma > dosud.1
                || (max, suma) == dosud
                || ztrata(&pozy) > ztrata(&nej))
        {
            pary.append(&mut vyrazene);
            pary.sort_by_key(|p| (p.i, p.j));
            break;
        }
        dosud = (max, suma);
        nej = pozy;
        if kolo == KOL || max <= SUM {
            break;
        }
        let spatne = spatne_kotvy(pary, kontrola, &nej, &chyby, g, over)?;
        if !spatne.contains(&true) {
            break;
        }
        // Nejdřív spojíme ponechané hrany, pak zachováme i nezbytné mosty.
        let mut rodic: Vec<_> = (0..n).collect();
        let mut spoj = |p: &Par| {
            let mut koren = |mut i: usize| {
                while rodic[i] != i {
                    rodic[i] = rodic[rodic[i]];
                    i = rodic[i];
                }
                i
            };
            let (a, b) = (koren(p.i), koren(p.j));
            rodic[a] = b;
            a != b
        };
        for (p, &vyrad) in pary.iter().zip(&spatne) {
            over()?;
            if !vyrad {
                spoj(p);
            }
        }
        let mut vyrad = spatne.into_iter();
        vyrazene = pary
            .extract_if(.., |p| vyrad.next().unwrap() && !spoj(p))
            .collect();
        if vyrazene.is_empty() {
            break;
        }
    }
    Ok(nej)
}
