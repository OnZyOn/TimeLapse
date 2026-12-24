use crate::{Doplneny, Okraj, Zdroj};
use half::f16;
use jadro::{
    Obraz, Vysledek,
    stabilizace::{narovnej, zkresli, zobraz},
};
use rayon::prelude::*;
use std::array::from_fn;

type Barva = [f32; 3];
type Bod = [f32; 2];

fn mezi<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    from_fn(|i| a[i] + t * (b[i] - a[i]))
}
fn cti(o: &Obraz, x: u32, y: u32) -> Barva {
    o.rgb(x, y).map(|a| if a.is_finite() { a } else { 0. })
}
fn vzorek(o: &Obraz, [x, y]: Bod) -> Option<Barva> {
    if !(x >= -0.001 && x <= o.sirka as f32 - 0.999 && y >= -0.001 && y <= o.vyska as f32 - 0.999) {
        return None;
    }
    let (u, v) = (x as u32, y as u32);
    let (a, b) = ((u + 1).min(o.sirka - 1), (v + 1).min(o.vyska - 1));
    let t = (x - u as f32).max(0.);
    let z = (y - v as f32).max(0.);
    let radek = |j| {
        let c = o.rgb(u, j);
        if t == 0. { c } else { mezi(c, o.rgb(a, j), t) }
    };
    let c = radek(v);
    let rgb = if z == 0. { c } else { mezi(c, radek(b), z) };
    rgb.into_iter().all(f32::is_finite).then_some(rgb)
}
fn jas([r, g, b]: Barva) -> f32 {
    0.2627 * r + 0.678 * g + 0.0593 * b
}

#[derive(Clone, Copy)]
struct Mrizka {
    stred: [f64; 2],
    r: f64,
}
impl Mrizka {
    fn nova(o: &Obraz) -> Self {
        let (w, h) = (o.sirka as f64, o.vyska as f64);
        Self {
            stred: [(w - 1.) / 2., (h - 1.) / 2.],
            r: w.hypot(h) / 2.,
        }
    }
    fn bod(self, x: i32, y: i32, k: f64) -> [f64; 2] {
        let p = [
            (x as f64 - self.stred[0]) / self.r,
            (y as f64 - self.stred[1]) / self.r,
        ];
        if k == 0. { p } else { narovnej(p, k) }
    }
}
struct Soused<'a> {
    z: &'a Zdroj<'a>,
    m: Mrizka,
    k: f64,
}
impl Soused<'_> {
    fn bod(&self, p: [f64; 2]) -> Bod {
        let q = zkresli(zobraz(&self.z.matice, p), self.k);
        from_fn(|i| (q[i] * self.m.r + self.m.stred[i]) as f32)
    }
}

#[derive(Clone, Copy)]
struct Strana {
    osa: usize,
    delka: i32,
    hloubka: i32,
    sirka: i32,
    kroku: usize,
}
impl Strana {
    fn xy(self, u: i32, d: i32) -> [i32; 2] {
        let v = if self.osa < 2 {
            -d
        } else {
            self.hloubka - 1 + d
        };
        if self.osa.is_multiple_of(2) {
            [v, u]
        } else {
            [u, v]
        }
    }
    fn poloha(self, u: i32) -> f32 {
        (u as f32 + 0.5) * self.kroku as f32 / self.delka as f32
    }
}
fn median(a: &mut [f32], jinak: f32) -> f32 {
    if a.is_empty() {
        jinak
    } else {
        *a.select_nth_unstable_by(a.len() / 2, f32::total_cmp).1
    }
}
fn posun(p: Bod, d: Bod) -> Bod {
    [p[0] + d[0], p[1] + d[1]]
}

#[derive(Clone, Copy)]
struct Shoda {
    d: Bod,
    zisk: Barva,
    chyba: f32,
    pokryti: f32,
}
fn zmer(cil: &Obraz, m: Mrizka, s: &Soused, str: Strana, i: usize) -> Shoda {
    let krok = str.delka as f32 / str.kroku as f32;
    let stred = (i as f32 + 0.5) * krok;
    let mut body = Vec::new();
    for j in 0..24 {
        let u = (stred + (j as f32 - 11.5) * krok / 19.).floor() as i32;
        if !(0..str.delka).contains(&u) {
            continue;
        }
        for h in [0, 1, 3, 5, 8, 12, 17, 23] {
            if h >= str.hloubka {
                break;
            }
            let [x, y] = str.xy(u, -h);
            let a = cti(cil, x as u32, y as u32);
            body.push((s.bod(m.bod(x, y, s.k)), a, jas(a)));
        }
    }
    // Odchylka od mediánu poměru jasů potlačí změnu expozice i pohyb ve scéně.
    let mut pomery = Vec::with_capacity(body.len());
    let mut chyba = |d: Bod| {
        pomery.clear();
        for &(p, _, a) in &body {
            if let Some(b) = vzorek(s.z.obraz, posun(p, d)).map(jas)
                && a > 0.001
                && b > 0.001
            {
                pomery.push((a - b) / (a + b));
            }
        }
        if pomery.len() < 8 {
            return 1.;
        }
        let z = median(&mut pomery, 0.);
        pomery.iter().map(|a| (a - z).abs().min(0.08)).sum::<f32>() / pomery.len() as f32
    };
    let mut d = [0.; 2];
    let mut e = chyba(d);
    for (krok, r) in [(2., 3), (1., 2), (0.5, 1), (0.25, 1), (0.125, 1)] {
        if e < 0.00015 {
            break;
        }
        // U jemné textury může dvoubodový krok minout i sousední minimum.
        let (p, r) = if krok == 1. && e > 0.035 {
            ([0.; 2], 3)
        } else {
            (d, r)
        };
        for y in -r..=r {
            for x in -r..=r {
                if x == 0 && y == 0 {
                    continue;
                }
                let q = posun(p, [x as f32 * krok, y as f32 * krok]);
                let c = chyba(q) + 0.000025 * (q[0].abs() + q[1].abs());
                if c < e {
                    e = c;
                    d = q
                }
            }
        }
    }
    let mut zisky: [Vec<f32>; 3] = from_fn(|_| Vec::new());
    for (p, a, _) in body {
        if let Some(b) = vzorek(s.z.obraz, posun(p, d)) {
            for j in 0..3 {
                if (0.004..0.995).contains(&a[j]) && (0.004..0.995).contains(&b[j]) {
                    zisky[j].push(a[j] / b[j]);
                }
            }
        }
    }
    let mut rozptyl = 0.;
    let zisk = zisky.map(|mut a| {
        let z = median(&mut a, 1.).clamp(0.25, 4.);
        for v in &mut a {
            *v = (*v / z - 1.).abs()
        }
        rozptyl += median(&mut a, 0.) / 3.;
        z
    });
    let mut n = 0;
    for j in 0..8 {
        for h in 1..=4 {
            let [x, y] = str.xy(
                (stred + (j as f32 - 3.5) * krok / 8.) as i32,
                (str.sirka * h + 3) / 4,
            );
            if vzorek(s.z.obraz, posun(s.bod(m.bod(x, y, s.k)), d)).is_some() {
                n += 1;
            }
        }
    }
    Shoda {
        d,
        zisk,
        chyba: 18. * e + 3. * rozptyl,
        pokryti: n as f32 / 32.,
    }
}

struct Usek {
    shody: Vec<Shoda>,
    poradi: Vec<usize>,
}
fn priprav(
    cil: &Obraz,
    m: Mrizka,
    zdroje: &[Soused],
    str: Strana,
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Vec<Usek>> {
    let rada: Vec<Vec<_>> = (0..str.kroku)
        .into_par_iter()
        .map(|i| {
            zdroje
                .iter()
                .map(|s| {
                    over()?;
                    Ok(zmer(cil, m, s, str, i))
                })
                .collect::<Vysledek<_>>()
        })
        .collect::<Vysledek<_>>()?;
    Ok(rada
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut shody = r.clone();
            for (j, a) in shody.iter_mut().enumerate() {
                for soused in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                    if let Some(b) = rada.get(soused).map(|v| v[j])
                        && b.chyba < 0.6
                    {
                        let rozdil = (a.d[0] - b.d[0]).abs() + (a.d[1] - b.d[1]).abs();
                        if rozdil < 1.5 {
                            a.d = mezi(a.d, b.d, 0.2);
                        }
                        if (0..3).all(|c| (a.zisk[c] / b.zisk[c] - 1.).abs() < 0.08) {
                            a.zisk = mezi(a.zisk, b.zisk, 0.2);
                        }
                    }
                }
            }
            let mut poradi: Vec<_> = (0..r.len()).collect();
            poradi.sort_by(|&a, &b| {
                let cena =
                    |j: usize| shody[j].chyba.min(1.5) - 0.25 * shody[j].pokryti + 0.025 * j as f32;
                cena(a).total_cmp(&cena(b))
            });
            Usek { shody, poradi }
        })
        .collect())
}

type Vzorek = (Barva, f32);
fn prolnout(a: Option<Vzorek>, b: Option<Vzorek>, t: f32) -> Option<Vzorek> {
    match (a, b) {
        (Some((a, u)), Some((b, v))) => Some((mezi(a, b, t), u + (v - u) * t)),
        _ => a.or(b),
    }
}
impl Usek {
    fn barva(&self, zdroje: &[Soused], p: [f64; 2]) -> Option<Vzorek> {
        let mut prvni = None;
        let mut t = 0.;
        for &j in &self.poradi {
            let a = self.shody[j];
            let s = &zdroje[j];
            let o = s.z.obraz;
            let q = posun(s.bod(p), a.d);
            if let Some(b) = vzorek(o, q) {
                let v = Some((from_fn(|c| b[c] * a.zisk[c]), 1. / (1. + a.chyba)));
                let rezerva = q[0]
                    .min(q[1])
                    .min(o.sirka as f32 - 1. - q[0])
                    .min(o.vyska as f32 - 1. - q[1]);
                if prvni.is_some() {
                    // Když oba snímky končí společně, zachováme první.
                    let presah = rezerva - 4. * (1. - t);
                    if presah > 0. {
                        return prolnout(prvni, v, t * prechod(presah));
                    }
                    continue;
                }
                if rezerva >= 4. {
                    return v;
                }
                prvni = v;
                t = (1. - rezerva / 4.).min(1.);
            }
        }
        prvni
    }
}
struct Pas {
    str: Strana,
    useky: Vec<Usek>,
    rozdily: Vec<Barva>,
    navazuje: Vec<bool>,
}
impl Pas {
    fn barva(&self, zdroje: &[Soused], p: [f64; 2], u: i32) -> Option<Vzorek> {
        let f = self
            .str
            .poloha(u)
            .clamp(0., self.useky.len() as f32 - 0.001);
        let i = f as usize;
        let a = self.useky[i].barva(zdroje, p);
        let sirka = (8. * self.str.kroku as f32 / self.str.delka as f32).min(0.2);
        let od = f.fract();
        let (j, t) = if od < sirka && i > 0 {
            (i - 1, od)
        } else if od > 1. - sirka && i + 1 < self.useky.len() {
            (i + 1, 1. - od)
        } else {
            return a;
        };
        prolnout(a, self.useky[j].barva(zdroje, p), 0.5 * (1. - t / sirka))
    }
    fn sev(
        &self,
        zdroje: &[Soused],
        p: [f64; 2],
        u: i32,
        a: Barva,
        siroky: f32,
        detail: f32,
    ) -> Barva {
        if !self.navazuje[u as usize] {
            return a;
        }
        let v = u as usize / 4;
        let nizke = mezi(self.rozdily[v], self.rozdily[v + 1], (u % 4) as f32 / 4.);
        let b = if detail > 0. {
            self.barva(zdroje, p, u).map(|p| p.0)
        } else {
            None
        };
        let t = if b.is_some() { detail } else { 0. };
        let smes = mezi(a, b.unwrap_or(a), t);
        from_fn(|c| smes[c] + (siroky - t) * nizke[c])
    }
    // Nízké frekvence rozdílu měříme jen podél švu.
    fn rozdil(&self, cil: &Obraz, m: Mrizka, zdroje: &[Soused], k: f64, u: i32) -> Barva {
        let mut rozdil = [0.; 3];
        let mut n = 0.;
        for j in -3..=3 {
            let v = u + j * 3;
            if !(0..self.str.delka).contains(&v) || !self.navazuje[v as usize] {
                continue;
            }
            for h in [0, 2, 4, 6] {
                if h >= self.str.hloubka {
                    break;
                }
                let [x, y] = self.str.xy(v, -h);
                if let Some((b, _)) = self.barva(zdroje, m.bod(x, y, k), v) {
                    let a = cti(cil, x as u32, y as u32);
                    for c in 0..3 {
                        rozdil[c] += b[c] - a[c]
                    }
                    n += 1.;
                }
            }
        }
        if n > 0. {
            rozdil.map(|v| v / n)
        } else {
            rozdil
        }
    }
}

fn prechod(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn prodluz(o: &Obraz, x: i32, y: i32, d: i32) -> Barva {
    let mut soucet = [0.; 3];
    let r = (d / 3).clamp(1, 12);
    let w = o.sirka as i32 - 1;
    let h = o.vyska as i32 - 1;
    for j in -3..=3 {
        let u = if (0..=w).contains(&x) { x + j * r } else { x };
        let v = if (0..=h).contains(&y) { y + j * r } else { y };
        let a = cti(o, u.clamp(0, w) as u32, v.clamp(0, h) as u32);
        for c in 0..3 {
            soucet[c] += a[c]
        }
    }
    soucet.map(|a| a / 7.)
}

/// Doplní okraj z nejbližších snímků v původní zkreslené mřížce.
pub fn dopln(
    cil: &Obraz,
    okraj: Okraj,
    k: f64,
    zdroje: &[Zdroj],
    over: impl Fn() -> Vysledek<()> + Sync,
) -> Vysledek<Doplneny> {
    over()?;
    let k = if k.is_finite() { k } else { 0. };
    let m = Mrizka::nova(cil);
    let zdroje: Vec<_> = zdroje
        .iter()
        .map(|z| Soused {
            z,
            m: Mrizka::nova(z.obraz),
            k,
        })
        .collect();
    let Okraj {
        vlevo,
        nahore,
        vpravo,
        dole,
    } = okraj;
    let (w, h) = (cil.sirka as i32, cil.vyska as i32);
    let (sirka, vyska) = (cil.sirka + vlevo + vpravo, cil.vyska + nahore + dole);
    let kratka = w.min(h);
    let pasmo = (kratka / 50).max(6).min((kratka / 3).max(1));
    let mut pasy = Vec::new();
    for (osa, s) in [vlevo, nahore, vpravo, dole].into_iter().enumerate() {
        if s == 0 || kratka == 0 {
            continue;
        }
        let (delka, hloubka) = if osa % 2 == 0 { (h, w) } else { (w, h) };
        let str = Strana {
            osa,
            delka,
            hloubka,
            sirka: s as i32,
            kroku: (delka / 24).clamp(1, 16) as usize,
        };
        let useky = priprav(cil, m, &zdroje, str, &over)?;
        let mut pas = Pas {
            str,
            useky,
            rozdily: vec![],
            navazuje: vec![],
        };
        if !zdroje.is_empty() {
            pas.navazuje = (0..delka)
                .into_par_iter()
                .map(|u| {
                    let [x, y] = str.xy(u, 1);
                    pas.barva(&zdroje, m.bod(x, y, k), u).is_some()
                })
                .collect();
            pas.rozdily = (0..=delka / 4 + 1)
                .into_par_iter()
                .map(|j| pas.rozdil(cil, m, &zdroje, k, j * 4))
                .collect();
        }
        pasy.push(pas);
    }
    over()?;
    let n = sirka as usize * vyska as usize;
    let mut data = vec![[f16::ZERO; 4]; n];
    let mut jistota = vec![0; n];
    let krok = (sirka as usize).max(1);
    data.par_chunks_mut(krok)
        .zip(jistota.par_chunks_mut(krok))
        .enumerate()
        .try_for_each(|(radek, (rgb, jist))| -> Vysledek<()> {
            if radek % 16 == 0 {
                over()?
            }
            if kratka == 0 {
                return Ok(());
            }
            let y = radek as i32 - nahore as i32;
            let l = vlevo as usize;
            let r = l + w as usize;
            let uvnitr = (0..h).contains(&y);
            if uvnitr {
                let a = y as usize * w as usize;
                rgb[l..r].copy_from_slice(&cil.data[a..a + w as usize]);
                jist[l..r].fill(255);
            }
            let cely = !uvnitr
                || (!zdroje.is_empty()
                    && ((nahore > 0 && y < pasmo) || (dole > 0 && y >= h - pasmo)));
            let kraj = |s| {
                if s > 0u32 && !zdroje.is_empty() {
                    pasmo as usize
                } else {
                    0
                }
            };
            let konce = if cely {
                [0..krok, 0..0]
            } else {
                [0..l + kraj(vlevo), r - kraj(vpravo)..krok]
            };
            for index in konce.into_iter().flatten() {
                let x = index as i32 - vlevo as i32;
                let vzd = [-x, -y, x - w + 1, y - h + 1];
                let Some(pas) = pasy.iter().max_by_key(|p| vzd[p.str.osa]) else {
                    continue;
                };
                let d = vzd[pas.str.osa];
                let poloha = |p: &Pas| if p.str.osa.is_multiple_of(2) { y } else { x };
                let u = poloha(pas);
                let roh = || {
                    pasy.iter()
                        .find(|p| p.str.osa % 2 != pas.str.osa % 2 && d - vzd[p.str.osa] < 6)
                        .map(|p| (p, 0.5 * prechod(1. - (d - vzd[p.str.osa]) as f32 / 6.)))
                };
                let barva = if d > 0 {
                    let vz = if zdroje.is_empty() {
                        None
                    } else {
                        let p = m.bod(x, y, k);
                        let a = pas.barva(&zdroje, p, u);
                        if let Some((jiny, t)) = roh() {
                            prolnout(a, jiny.barva(&zdroje, p, poloha(jiny)), t)
                        } else {
                            a
                        }
                    };
                    if let Some((b, q)) = vz {
                        jist[index] =
                            (254. * q / (1. + 3. * d as f32 / kratka as f32)).clamp(1., 254.) as u8;
                        b
                    } else {
                        prodluz(cil, x, y, d)
                    }
                } else {
                    let a = cti(cil, x as u32, y as u32);
                    let siroky = prechod(1. + d as f32 / pasmo as f32);
                    let detail = prechod(1. + d as f32 / pasmo.min(6) as f32);
                    let p = if detail > 0. { m.bod(x, y, k) } else { [0.; 2] };
                    let sev = |str: &Pas| str.sev(&zdroje, p, poloha(str), a, siroky, detail);
                    let b = sev(pas);
                    if let Some((jiny, t)) = roh() {
                        mezi(b, sev(jiny), t)
                    } else {
                        b
                    }
                };
                let [r, g, b] = barva.map(|v| f16::from_f32(v.clamp(-65504., 65504.)));
                let alfa = if d > 0 { f16::ONE } else { rgb[index][3] };
                rgb[index] = [r, g, b, alfa];
            }
            Ok(())
        })?;
    over()?;
    Ok(Doplneny {
        obraz: Obraz::novy(sirka, vyska, data),
        okraj,
        jistota,
    })
}

#[cfg(test)]
mod testy {
    use super::*;
    use jadro::{
        Chyba,
        stabilizace::{JEDNOTKOVA, Matice},
    };
    const W: u32 = 640;
    const H: u32 = 480;
    fn scena(x: f32, y: f32) -> Barva {
        let a = 0.36 + 0.12 * (x * 0.23 + y * 0.13).sin() + 0.08 * (y * 0.39 - x * 0.09).cos();
        [a + 0.05 * (x * 0.61).cos(), a, a + 0.07 * (y * 0.33).sin()]
    }
    fn posuv(o: &Obraz, x: f64, y: f64) -> Matice {
        let mut m = JEDNOTKOVA;
        m[0][2] = x / Mrizka::nova(o).r;
        m[1][2] = y / Mrizka::nova(o).r;
        m
    }
    fn vlevo() -> Okraj {
        Okraj {
            vlevo: 40,
            ..Okraj::default()
        }
    }
    fn pokus(zisk: f32, chyba: f64, vrstvy: bool, k: f64) -> f32 {
        let cil = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let m = Mrizka::nova(&cil);
        let obraz = Obraz::z_funkce(W, H, |x, y| {
            let [u, v] = m.bod(x as i32, y as i32, k);
            let d = if vrstvy && y >= H / 2 { 46. } else { 40. };
            let [a, b] = zkresli([u - d / m.r, v], k);
            scena((a * m.r + m.stred[0]) as f32, (b * m.r + m.stred[1]) as f32).map(|c| c * zisk)
        });
        let z = Zdroj {
            obraz: &obraz,
            matice: posuv(&cil, 40. + chyba, 0.),
        };
        let d = dopln(&cil, vlevo(), k, &[z], || Ok(())).unwrap();
        let mut suma = 0.;
        for y in 0..H {
            for x in 0..40 {
                let a = d.obraz.rgb(x, y);
                let b = scena(x as f32 - 40., y as f32);
                for c in 0..3 {
                    suma += (a[c] - b[c]).powi(2)
                }
                if k == 0. && !vrstvy {
                    assert!(d.jistota[(y * (W + 40) + x) as usize] > 128);
                }
            }
        }
        let psnr = -10. * (suma / (H * 40 * 3) as f32).log10();
        eprintln!("{zisk}× chyba {chyba} vrstvy {vrstvy} k {k}: {psnr:.2} dB");
        psnr
    }
    #[test]
    fn posun() {
        assert!(pokus(1., 0., false, 0.) >= 38.);
    }
    #[test]
    fn expozice() {
        assert!(pokus(1.3, 0., false, 0.) >= 38.);
    }
    #[test]
    fn odchylka() {
        assert!(pokus(1., -3., false, 0.) >= 38.);
    }
    #[test]
    fn paralaxa() {
        assert!(pokus(1., 3., true, 0.) >= 32.);
    }
    #[test]
    fn zkresleni() {
        assert!(pokus(1., 0., false, 0.08) >= 38.);
    }
    #[test]
    fn roh_a_vnitrek() {
        let o = Obraz::z_funkce(W, H, |x, y| scena(x as f32, y as f32));
        let zdroje = [(40., 0.), (0., 20.)].map(|(x, y)| Zdroj {
            obraz: &o,
            matice: posuv(&o, x, y),
        });
        let d = dopln(
            &o,
            Okraj {
                nahore: 20,
                ..vlevo()
            },
            0.,
            &zdroje,
            || Ok(()),
        )
        .unwrap();
        assert_eq!(d.jistota[0], 0);
        assert!(d.obraz.rgb(0, 0)[0] > 0.);
        for y in 0..H as usize {
            let a = y * W as usize;
            let b = (y + 20) * d.obraz.sirka as usize + 40;
            assert!(d.jistota[b..b + W as usize].iter().all(|&v| v == 255));
            if y >= 10 {
                assert_eq!(
                    o.data[a + 10..a + W as usize],
                    d.obraz.data[b + 10..b + W as usize]
                );
            }
        }
    }
    #[test]
    fn bez_zdroju() {
        let o = Obraz::z_funkce(3, 2, |_, _| [0.5; 3]);
        for okraj in [
            Okraj::default(),
            Okraj {
                dole: 2,
                vpravo: 4,
                ..Default::default()
            },
        ] {
            let d = dopln(&o, okraj, 0., &[], || Ok(())).unwrap();
            assert_eq!(d.jistota.iter().filter(|&&a| a == 255).count(), 6);
            assert!(d.obraz.data.iter().all(|p| p == &o.data[0]));
        }
    }
    #[test]
    fn nahradni_zdroj() {
        let cil = Obraz::z_funkce(128, 96, |_, _| [0.5; 3]);
        let mut prvni = cil.clone();
        let mut druhy = cil.clone();
        for y in 0..96 {
            for x in 112..128 {
                druhy.data[y * 128 + x][0] = f16::ONE;
            }
        }
        prvni.data[50 * 128 + 120][1] = f16::NAN;
        let z = [&prvni, &druhy].map(|obraz| Zdroj {
            obraz,
            matice: posuv(&cil, -16., -8.),
        });
        let d = dopln(
            &cil,
            Okraj {
                vpravo: 16,
                dole: 8,
                ..Default::default()
            },
            f64::NAN,
            &z,
            || Ok(()),
        )
        .unwrap();
        assert_eq!(d.obraz.rgb(136, 58)[0], 1.);
        assert_eq!(d.obraz.rgb(135, 58)[0], 0.5);
        assert_eq!(d.obraz.rgb(143, 103)[0], 0.5);
        assert!(d.obraz.data.iter().flatten().all(|v| v.is_finite()));
        for (i, &q) in d.jistota.iter().enumerate() {
            let (x, y) = (i % 144, i / 144);
            if (x >= 128 && y < 8) || (y >= 96 && x < 16) {
                assert_eq!(q, 0);
            } else {
                assert!(q > 128, "{x},{y}: {q}");
            }
        }
    }
    #[test]
    fn zruseni() {
        let o = Obraz::z_funkce(32, 32, |_, _| [0.; 3]);
        let pocet = std::sync::atomic::AtomicUsize::new(0);
        assert!(matches!(
            dopln(&o, vlevo(), 0., &[], || {
                if pocet.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2 {
                    Err(Chyba::Zruseno)
                } else {
                    Ok(())
                }
            }),
            Err(Chyba::Zruseno)
        ));
    }
    #[test]
    #[ignore]
    fn rychlost() {
        let o = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32, y as f32));
        let a = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32 - 125., y as f32 - 95.));
        let b = Obraz::z_funkce(4000, 3000, |x, y| scena(x as f32 - 135., y as f32 - 105.));
        let zdroje = [
            Zdroj {
                obraz: &a,
                matice: posuv(&o, 122., 95.),
            },
            Zdroj {
                obraz: &b,
                matice: posuv(&o, 135., 103.),
            },
        ];
        for _ in 0..4 {
            let zacatek = std::time::Instant::now();
            let d = dopln(
                &o,
                Okraj {
                    vlevo: 120,
                    nahore: 90,
                    ..Default::default()
                },
                0.,
                &zdroje,
                || Ok(()),
            )
            .unwrap();
            eprintln!("4000 × 3000: {:?}", zacatek.elapsed());
            assert!(d.jistota[0] > 128);
        }
    }
}
