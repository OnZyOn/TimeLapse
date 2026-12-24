use crate::Rysy;
use jadro::{Vysledek, stabilizace::*};
use std::collections::HashSet;
pub const MIN_BODU: usize = 25;
pub type Bod = [f64; 2];
#[derive(Clone, Copy)]
pub struct Shoda {
    pub a: Bod,
    pub b: Bod,
    pub bunka: usize,
    pub vaha: f64,
}
impl Shoda {
    pub fn oprav(self, k: f64) -> Self {
        Self {
            a: narovnej(self.a, k),
            b: narovnej(self.b, k),
            ..self
        }
    }
    pub fn chyba(self, m: &Matice) -> f64 {
        let [x, y] = zobraz(m, self.a);
        (x - self.b[0]).powi(2) + (y - self.b[1]).powi(2)
    }
}
pub struct Par {
    pub i: usize,
    pub j: usize,
    pub body: Vec<Shoda>,
    pub poza: Poza,
    druha: Option<Poza>,
    pub sirka: f64,
    pub pixel: f64,
}
fn shody(a: &Rysy, b: &Rysy) -> Vec<Shoda> {
    let mut zpet = vec![(257, 0); b.body.len()];
    let mut volby = Vec::new();
    for (i, u) in a.body.iter().enumerate() {
        let mut prvni = 257;
        let mut druhy = 257;
        let mut index = 0;
        for (j, (v, z)) in b.body.iter().zip(&mut zpet).enumerate() {
            let d = (u.kod[0] ^ v.kod[0]).count_ones()
                + (u.kod[1] ^ v.kod[1]).count_ones()
                + (u.kod[2] ^ v.kod[2]).count_ones()
                + (u.kod[3] ^ v.kod[3]).count_ones();
            if d < z.0 {
                *z = (d, i)
            }
            if d < prvni {
                druhy = prvni;
                prvni = d;
                index = j
            } else {
                druhy = druhy.min(d)
            }
        }
        if prvni <= 70 && 5 * prvni <= 4 * druhy && druhy > 0 {
            volby.push((i, index))
        }
    }
    volby
        .into_iter()
        .filter(|&(i, j)| zpet[j].1 == i)
        .map(|(i, j)| Shoda {
            a: a.body[i].p,
            b: b.body[j].p,
            bunka: a.body[i].bunka,
            vaha: 1.,
        })
        .collect()
}
fn dvojice(u: Shoda, v: Shoda) -> Option<Poza> {
    let [x, y] = [0, 1].map(|i| v.a[i] - u.a[i]);
    let [p, q] = [0, 1].map(|i| v.b[i] - u.b[i]);
    let d = x * x + y * y;
    if d < 0.01 {
        return None;
    }
    let c = (x * p + y * q) / d;
    let s = (x * q - y * p) / d;
    let e = c.hypot(s);
    if !(0.5..2.).contains(&e) {
        return None;
    }
    Some(Poza::ze_slozek([
        u.b[0] - c * u.a[0] + s * u.a[1],
        u.b[1] - s * u.a[0] - c * u.a[1],
        s.atan2(c),
        e.ln(),
    ]))
}
impl Par {
    fn novy(s: &[Option<Rysy>], i: usize, j: usize, k: f64) -> Option<Self> {
        let a = s[i].as_ref()?;
        let b = s[j].as_ref()?;
        if a.body.len().min(b.body.len()) < MIN_BODU {
            return None;
        }
        let [w, h] = a.rozmer.map(|x| x as f64);
        let sirka = 2. * w / w.hypot(h);
        let mut par = Self {
            i,
            j,
            body: shody(a, b),
            poza: Poza::default(),
            druha: None,
            sirka,
            pixel: sirka / w,
        };
        let body: Vec<_> = par.body.iter().map(|b| b.oprav(k)).collect();
        par.poza = par.odhad(&body)?;
        let m = par.poza.matice(0.);
        let mez = par.mez().powi(2);
        let zbytek: Vec<_> = body.into_iter().filter(|b| b.chyba(&m) > mez).collect();
        par.druha = par
            .odhad(&zbytek)
            .filter(|p| (p.x - par.poza.x).hypot(p.y - par.poza.y) > 1.4 * par.mez());
        Some(par)
    }
    pub fn mez(&self) -> f64 {
        (4. * self.sirka.max((4. - self.sirka * self.sirka).sqrt()) / 1024.).max(2. * self.pixel)
    }
    fn odhad(&self, body: &[Shoda]) -> Option<Poza> {
        let n = body.len();
        if n < MIN_BODU {
            return None;
        }
        let mut poza = Poza::default();
        let mut stav = 233u64;
        let mut los = || {
            stav = stav.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((stav >> 24) % n as u64) as usize
        };
        let mez = self.mez().powi(2);
        let mut nej = 0.;
        for _ in 0..128 {
            if nej > 0.85 * n as f64 {
                break;
            }
            let Some(p) = dvojice(body[los()], body[los()]) else {
                continue;
            };
            let m = p.matice(0.);
            let skore = body
                .iter()
                .map(|b| b.vaha * (1. - b.chyba(&m) / mez).max(0.))
                .sum::<f64>();
            if skore > nej {
                nej = skore;
                poza = p
            }
        }
        poza = crate::vypocet::dolad(poza, 0., body, self.mez() * 0.55);
        podpora(body, &poza.matice(0.), mez).then_some(poza)
    }
}

pub fn podpora(body: &[Shoda], m: &Matice, mez: f64) -> bool {
    let n = body.len();
    let mut obsazeno = [false; 192];
    let mut pocet = 0;
    for b in body {
        if b.chyba(m) <= mez {
            obsazeno[b.bunka] = true;
            pocet += 1
        }
    }
    pocet >= MIN_BODU && 4 * pocet >= n && obsazeno.iter().filter(|&&b| b).count() >= 29
}

// Nejbližší snímky drží návaznost, kotvy omezují hromadění chyby.
pub fn spoj(
    snimky: &[Option<Rysy>],
    indexy: &[usize],
    k: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<Vec<Par>> {
    let mut rada = Vec::new();
    if indexy.len() < 2 {
        return Ok(rada);
    }
    let d = indexy.len() - 1;
    let i = indexy[d];
    let kotva = (d - 1) / 15 * 15;
    let mut cile = vec![kotva];
    for krok in [1, 2, 5] {
        if d >= krok {
            cile.push(d - krok)
        }
    }
    cile.sort_unstable();
    cile.dedup();
    for j in cile {
        over()?;
        if let Some(p) = Par::novy(snimky, i, indexy[j], k) {
            rada.push(p)
        }
    }
    if d.is_multiple_of(15) {
        for j in (0..kotva).step_by(15).rev() {
            over()?;
            if let Some(p) = Par::novy(snimky, i, indexy[j], k) {
                rada.push(p)
            } else {
                if j != 0
                    && let Some(p) = Par::novy(snimky, i, indexy[0], k)
                {
                    rada.push(p)
                }
                break;
            }
        }
    }

    Ok(rada)
}

// Snímky bez jediné hrany se dopočítají ze sousedů.
pub fn skupiny(pary: &[Par], n: usize) -> Vec<Vec<usize>> {
    let mut hrany = vec![Vec::new(); n];
    for p in pary {
        hrany[p.i].push(p.j);
        hrany[p.j].push(p.i);
    }
    let mut vysledek = Vec::new();
    for i in 0..n {
        if hrany[i].is_empty() {
            continue;
        }
        let mut skupina = Vec::new();
        let mut fronta = vec![i];
        while let Some(j) = fronta.pop() {
            if !hrany[j].is_empty() {
                skupina.push(j);
                fronta.append(&mut hrany[j]);
            }
        }
        skupina.sort_unstable();
        vysledek.push(skupina);
    }
    vysledek
}

pub fn premosti(
    s: &[Option<Rysy>],
    pary: &mut Vec<Par>,
    rady: &[std::ops::Range<usize>],
    k: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<()> {
    let casti = skupiny(pary, s.len());
    let kotva = |i: &&usize| (rady[**i].len() - 1).is_multiple_of(15);
    for dvoj in casti.windows(2) {
        let a = &dvoj[0];
        let b = &dvoj[1];
        if rady[a[0]].start != rady[b[0]].start {
            continue;
        }
        let konec = a.partition_point(|&i| i < b[0]);
        let (drive, leva) = a[..konec].split_at(konec.saturating_sub(3));
        let (prava, pozdeji) = b.split_at(3.min(b.len()));
        for &i in prava
            .iter()
            .chain(pozdeji.iter().find(kotva).or(pozdeji.last()))
        {
            for &j in leva
                .iter()
                .chain(drive.iter().rfind(kotva).or(drive.first()))
            {
                over()?;
                if let Some(p) = Par::novy(s, i, j, k) {
                    pary.push(p)
                }
            }
        }
    }
    pary.sort_by_key(|p| (p.i, p.j));
    Ok(())
}

// Každá buňka hlasuje jednou za pár. Na dlouhých úsecích má
// pomalejší vrstva větší váhu, protože se méně projeví chvění.
pub fn vyber_pohyb(pary: &mut [Par], k: f64, over: &impl Fn() -> Vysledek<()>) -> Vysledek<()> {
    if !pary.iter().any(|p| p.druha.is_some()) {
        return Ok(());
    }
    let mut hlasy = [0.; 192];
    let mut celkem = [0.; 192];
    for p in pary.iter() {
        over()?;
        let delka = (p.i - p.j).min(30) as f64;
        let mut hlas = [0i32; 192];
        let a = p.poza.matice(0.);
        let b = p.druha.map(|q| q.matice(0.));
        let mez = p.mez().powi(2);
        let smer = match p.druha {
            Some(q) if q.x.hypot(q.y) < p.poza.x.hypot(p.poza.y) => -1.,
            None if delka < 10. => continue,
            _ => 1.,
        };
        for bod in &p.body {
            let u = bod.oprav(k);
            if u.chyba(&a) <= mez {
                hlas[u.bunka] += 1
            } else if b.as_ref().is_some_and(|m| u.chyba(m) <= mez) {
                hlas[u.bunka] -= 1
            }
        }
        for (i, h) in hlas.into_iter().enumerate() {
            if h != 0 {
                hlasy[i] += delka * smer * h.signum() as f64;
                celkem[i] += delka;
            }
        }
    }
    for p in pary {
        over()?;
        let Some(q) = p.druha else { continue };
        let a = p.poza.matice(0.);
        let b = q.matice(0.);
        let mez = p.mez().powi(2);
        let mut skore = [0.; 2];
        let mut pocet = [0.; 2];
        for bod in &p.body {
            let u = bod.oprav(k);
            for (j, m) in [&a, &b].into_iter().enumerate() {
                if u.chyba(m) <= mez {
                    skore[j] += hlasy[u.bunka] / (1. + celkem[u.bunka]);
                    pocet[j] += 1.;
                }
            }
        }
        let rozdil = skore[1] / pocet[1] - skore[0] / pocet[0];
        if rozdil > 0.05 || (rozdil.abs() <= 0.05 && q.x.hypot(q.y) < p.poza.x.hypot(p.poza.y)) {
            p.poza = q
        }
        let m = p.poza.matice(0.);
        p.body.retain(|u| u.oprav(k).chyba(&m) <= mez);
    }
    Ok(())
}

// Hrany z jednoho snímku, od nejkratší, tedy s klesajícím cílem.
type Hrany = Vec<Vec<(usize, Matice)>>;

// Složí pohyb ze snímku `i` do `j` po nejdelších, nebo nejkratších krocích.
// Hrany v `pouzite` vynechá a svoje do nich připíše.
fn cesta(
    hrany: &Hrany,
    (i, j): (usize, usize),
    dlouze: bool,
    pouzite: &mut HashSet<(usize, usize)>,
) -> Option<Matice> {
    let mut trasa = vec![(i, Poza::default().matice(0.))];
    let mut slepe = HashSet::new();
    while let Some(&(k, m)) = trasa.last() {
        if k == j {
            pouzite.extend(trasa.windows(2).map(|u| (u[0].0, u[1].0)));
            return Some(m);
        }
        let dosah = &hrany[k][..hrany[k].partition_point(|h| h.0 >= j)];
        let volna = |h: &&(usize, Matice)| !slepe.contains(&h.0) && !pouzite.contains(&(k, h.0));
        let dalsi = if dlouze {
            dosah.iter().rev().find(volna)
        } else {
            dosah.iter().find(volna)
        };
        if let Some((cil, krok)) = dalsi {
            trasa.push((*cil, krat(krok, &m)));
        } else {
            slepe.insert(k);
            trasa.pop();
        }
    }
    None
}

// Dlouhá hrana se může chytit jiné vrstvy scény než sousední snímky.
// Vyřadí se, když jí shodně odporují dvě cesty bez společné hrany.
pub fn over_dlouhe(
    pary: &mut Vec<Par>,
    n: usize,
    g: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<()> {
    pary.sort_by_key(|p| (p.i - p.j, p.i));
    let mut hrany: Hrany = vec![Vec::new(); n];
    let mut nechat = Vec::with_capacity(pary.len());
    for p in pary.iter() {
        over()?;
        let m = p.poza.matice(g);
        let delka = p.i - p.j;
        let mut pouzite = HashSet::new();
        let odporuje = delka > 5
            && cesta(&hrany, (p.i, p.j), true, &mut pouzite)
                .zip(cesta(&hrany, (p.i, p.j), false, &mut pouzite))
                .is_some_and(|(a, b)| {
                    let x = 0.35 * p.sirka;
                    let y = 0.35 * (4. - p.sirka * p.sirka).sqrt();
                    // Body za horizontem se nepočítají.
                    let rozdil = |u: &Matice, v: &Matice| {
                        let d: Vec<_> = [[-x, -y], [x, -y], [-x, y], [x, y], [0., 0.]]
                            .map(|r| {
                                let [s, t] = [zobraz(u, r), zobraz(v, r)];
                                (s[0] - t[0]).hypot(s[1] - t[1])
                            })
                            .into_iter()
                            .filter(|d| d.is_finite())
                            .collect();
                        d.iter().sum::<f64>() / d.len() as f64
                    };
                    let chyba = rozdil(&m, &a).min(rozdil(&m, &b));
                    // Na delší cestě se nasčítá i víc nepřesností.
                    let mez = p.mez() * (0.5 + delka as f64 / 120.);
                    chyba > mez && 2. * rozdil(&a, &b) < chyba
                });
        if !odporuje {
            hrany[p.i].push((p.j, m));
        }
        nechat.push(!odporuje);
    }
    let mut nechat = nechat.into_iter();
    pary.retain(|_| nechat.next().unwrap());
    pary.sort_by_key(|p| (p.i, p.j));
    Ok(())
}
