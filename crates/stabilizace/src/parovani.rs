use crate::Rysy;
use jadro::{Vysledek, stabilizace::*};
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
        if a.body.len().min(b.body.len()) < 25 {
            return None;
        }
        let [w, h] = a.rozmer.map(|x| x as f64);
        let sirka = 2. * w / w.hypot(h);
        let mut par = Self {
            i,
            j,
            body: shody(a, b),
            poza: Poza::default(),
            sirka,
            pixel: sirka / w,
        };
        par.odhad(k, &[1.; 192]).then_some(par)
    }
    pub fn mez(&self) -> f64 {
        (4. * self.sirka.max((4. - self.sirka * self.sirka).sqrt()) / 1024.).max(2. * self.pixel)
    }
    pub fn odhad(&mut self, k: f64, vahy: &[f64; 192]) -> bool {
        let n = self.body.len();
        if n < 25 {
            return false;
        }
        for b in &mut self.body {
            b.vaha = vahy[b.bunka];
        }
        let body: Vec<_> = self.body.iter().map(|b| b.oprav(k)).collect();
        let mut stav = 233u64;
        let mut los = || {
            stav = stav.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((stav >> 24) % n as u64) as usize
        };
        let mez = self.mez().powi(2);
        let mut nej = 0.;
        for _ in 0..128 {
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
                self.poza = p
            }
        }
        self.poza = crate::vypocet::dolad(self.poza, 0., &body, self.mez() * 0.55);
        podpora(&body, &self.poza.matice(0.), mez)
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
    pocet >= 25 && 4 * pocet >= n && obsazeno.iter().filter(|&&b| b).count() >= 29
}

// Nejbližší snímky drží návaznost, kotvy omezují hromadění chyby.
pub fn spoj(
    snimky: &[Option<Rysy>],
    i: usize,
    zac: usize,
    k: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<Vec<Par>> {
    let mut rada = Vec::new();
    let d = i - zac;
    if d == 0 {
        return Ok(rada);
    }
    let kotva = zac + (d - 1) / 15 * 15;
    let mut cile = vec![kotva];
    for krok in [1, 2, 5] {
        if d >= krok {
            cile.push(i - krok)
        }
    }
    cile.sort_unstable();
    cile.dedup();
    for j in cile {
        over()?;
        if let Some(p) = Par::novy(snimky, i, j, k) {
            rada.push(p)
        }
    }
    if d.is_multiple_of(15) {
        for j in (zac..kotva).step_by(15).rev() {
            over()?;
            if let Some(p) = Par::novy(snimky, i, j, k) {
                rada.push(p)
            } else {
                if j != zac
                    && let Some(p) = Par::novy(snimky, i, zac, k)
                {
                    rada.push(p)
                }
                break;
            }
        }
    }

    Ok(rada)
}
