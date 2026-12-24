use crate::{Mereni, vyhlazeni::vyres};

#[derive(Clone, Debug, Default)]
pub struct Krivka {
    pub ev: Vec<f64>,
    /// Platnost jasového měření. Prázdný vektor značí přímo zadanou křivku.
    pub platny_jas: Vec<bool>,
    pub nejisty: Vec<bool>,
    pub barva: Vec<[f64; 2]>,
}

impl Krivka {
    pub(crate) fn platne(&self, r: std::ops::Range<usize>) -> impl Iterator<Item = usize> + '_ {
        r.filter(|&i| self.platny_jas.get(i).copied().unwrap_or(true))
    }

    /// Doplní chybějící hodnoty od nejbližšího měřeného snímku v témže záběru.
    pub fn dopln_vypadky<T: Copy>(&self, hodnoty: &mut [T], strihy: &[usize]) {
        for r in crate::useky(hodnoty.len(), strihy) {
            let mut platne = self.platne(r.clone()).peekable();
            let mut levy = None;
            for i in r {
                if platne.next_if_eq(&i).is_some() {
                    levy = Some(i);
                    continue;
                }
                let soused = match (levy, platne.peek().copied()) {
                    (Some(a), Some(b)) if b - i < i - a => Some(b),
                    (a, b) => a.or(b),
                };
                if let Some(j) = soused {
                    hodnoty[i] = hodnoty[j];
                }
            }
        }
    }
}

fn median(mut v: &mut [(f32, f32)], mut cil: f32) -> f32 {
    loop {
        let i = v.len() / 2;
        let (mensi, p, vetsi) = v.select_nth_unstable_by(i, |a, b| a.0.total_cmp(&b.0));
        let vlevo: f32 = mensi.iter().map(|p| p.1).sum();
        if cil < vlevo {
            v = mensi
        } else if cil > vlevo + p.1 && !vetsi.is_empty() {
            cil -= vlevo + p.1;
            v = vetsi
        } else {
            return p.0;
        }
    }
}

fn slozka(m: &[Mereni], c: usize) -> (Vec<f64>, Vec<bool>) {
    let mut hrany = Vec::new();
    let mut v = Vec::new();
    let mut opora = vec![false; m.len()];
    let mut kotvy = vec![None; m.len()];
    for (i, s) in m.iter().enumerate() {
        if s.dlazdice.iter().any(|d| d.vahy[c] > 0.) {
            kotvy[i] = Some(if c == 0 { s.median } else { s.barva[c - 1] });
        }
        for posun in [1, 2, 4, 8] {
            if i < posun {
                break;
            }
            let j = i - posun;
            v.clear();
            let mut suma = 0.;
            for (a, b) in s.dlazdice.iter().zip(&m[j].dlazdice) {
                let w = a.vahy[c].min(b.vahy[c]);
                if w > 0. {
                    v.push((a.hodnoty[c] - b.hodnoty[c], w));
                    suma += w
                }
            }
            if v.is_empty() {
                continue;
            }
            let rozdil = median(&mut v, suma * 0.5);
            let shoda: f32 = v
                .iter()
                .filter(|p| (p.0 - rozdil).abs() < 0.08)
                .map(|p| p.1)
                .sum();
            let podil = shoda / s.dlazdice.len().max(m[j].dlazdice.len()) as f32;
            if podil >= 0.15 && shoda >= suma * 0.55 {
                opora[i] = true;
                opora[j] = true
            }
            hrany.push((j, i, rozdil as f64, (podil * (shoda / suma).powi(2)) as f64));
        }
    }
    // Minimalizujeme chybu rozdílů s Huberovými vahami. Slabé
    // absolutní kotvy omezí drift bez kopírování pohybu v záběru.
    let mut x: Vec<_> = kotvy.iter().map(|k| k.unwrap_or_default()).collect();
    for pruchod in 0..5 {
        let mut a = vec![[0.; 9]; m.len()];
        let mut b = vec![0.; m.len()];
        for i in 0..m.len() {
            let y = kotvy[i].unwrap_or_default();
            let w = 0.001 * (0.1 / (x[i] - y).abs()).min(1.);
            a[i][0] = w;
            b[i] = y * w;
        }
        for &(j, i, d, vaha) in &hrany {
            let w = if pruchod == 0 {
                vaha
            } else {
                vaha * (0.025 / (x[i] - x[j] - d).abs()).min(1.)
            };
            a[i][0] += w;
            a[j][0] += w;
            a[j][i - j] -= w;
            b[i] += w * d;
            b[j] -= w * d;
        }
        let nova = vyres(a, b);
        let ustaleno = nova.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-8);
        x = nova;
        if pruchod > 0 && ustaleno {
            break;
        }
    }
    // Neplatné snímky vyplníme jen uvnitř záběru.
    let mut zac: usize = 0;
    for i in 0..=m.len() {
        if i < m.len() && kotvy[i].is_none() {
            continue;
        }
        let levy = zac.checked_sub(1).map(|j| x[j]);
        let pravy = x.get(i).copied().or(levy).unwrap_or_default();
        let levy = levy.unwrap_or(pravy);
        for (j, hodnota) in x[zac..i].iter_mut().enumerate() {
            *hodnota = levy + (pravy - levy) * (j + 1) as f64 / (i + 1 - zac) as f64
        }
        zac = i + 1;
    }
    (x, opora)
}

pub fn krivka(mereni: &[Mereni], strihy: &[usize]) -> Krivka {
    let mut k = Krivka {
        platny_jas: mereni
            .iter()
            .map(|m| m.dlazdice.iter().any(|d| d.vahy[0] > 0.))
            .collect(),
        nejisty: vec![false; mereni.len()],
        ..Default::default()
    };
    for r in crate::useky(mereni.len(), strihy) {
        let m = &mereni[r.clone()];
        let ((jas, opora), (cervena, modra)) = if m.len() >= 256 {
            rayon::join(
                || slozka(m, 0),
                || rayon::join(|| slozka(m, 1).0, || slozka(m, 2).0),
            )
        } else {
            (slozka(m, 0), (slozka(m, 1).0, slozka(m, 2).0))
        };
        for (i, podpora) in opora.into_iter().enumerate() {
            k.nejisty[r.start + i] = m[i].platnost < 0.15 || (m.len() > 1 && !podpora);
        }
        k.ev.extend(jas);
        k.barva
            .extend(cervena.into_iter().zip(modra).map(|(a, b)| [a, b]));
    }
    k
}

#[test]
fn vypadek() {
    let obraz = |p| crate::zmer(&jadro::Obraz::z_funkce(1, 1, |_, _| [p; 3]), &[]);
    let k = krivka(&[obraz(0.5), obraz(0.), obraz(0.125), obraz(1.)], &[3]);
    assert_eq!(k.nejisty, [false, true, false, true]);
    assert!((k.ev[1] + 2.).abs() < 1e-7);
    assert_eq!(k.ev[3], 0.);
}

#[test]
fn ruzna_platnost_a_neshoda() {
    let snimek = |i| {
        crate::zmer(
            &jadro::Obraz::z_funkce(32, 18, |x, _| {
                let jas = match i {
                    0 if x < 4 => 0.,
                    1 if x >= 28 => 1.,
                    1 => 0.25,
                    2 if x < 16 => 0.125,
                    _ => 0.5,
                };
                [jas; 3]
            }),
            &[],
        )
    };
    let k = krivka(&[snimek(0), snimek(1)], &[]);
    assert_eq!(k.nejisty, [false, false]);
    assert!((k.ev[0] - k.ev[1] - 1.).abs() < 1e-6);
    let k = krivka(&[snimek(3), snimek(2)], &[]);
    assert!(k.nejisty[1]);
}

#[test]
fn bez_kresby() {
    for p in [0., 1.] {
        let m = crate::zmer(&jadro::Obraz::z_funkce(32, 18, |_, _| [p; 3]), &[]);
        let k = krivka(&vec![m; 12], &[]);
        assert_eq!(k.nejisty, [true; 12]);
        assert!(crate::Zjemneni::novy(&k, &Default::default()).hotovo());
    }
}
