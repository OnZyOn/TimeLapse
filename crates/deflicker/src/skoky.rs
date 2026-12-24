use crate::Krivka;
use jadro::NastaveniDeflickeru;

fn rucni_znacky(delka: usize, n: &NastaveniDeflickeru) -> Vec<bool> {
    let mut znacky = vec![false; delka];
    for &i in &n.rucni_skoky {
        if let Some(z) = znacky.get_mut(i) {
            *z = true;
        }
    }
    znacky
}

fn kandidati<'a>(
    platne: &'a [usize],
    exif: &'a [Option<f64>],
    rucni: &'a [bool],
) -> impl Iterator<Item = (usize, Option<f64>)> + 'a {
    let hodnota = |i| {
        exif.get(i)
            .copied()
            .flatten()
            .filter(|v: &f64| v.is_finite())
    };
    let mut posledni_exif = platne.first().and_then(|&i| hodnota(i));
    platne.windows(2).enumerate().filter_map(move |(j, par)| {
        let [pred, i] = [par[0], par[1]];
        let rozdil = hodnota(i).and_then(|v| posledni_exif.replace(v).map(|p| v - p));
        let odhad = rozdil.filter(|d| d.abs() > 0.15 && d.is_finite());
        (odhad.is_some() || rucni[pred + 1..=i].contains(&true)).then_some((j + 1, odhad))
    })
}

/// Kandidáti včetně ručních značek, bez střihů.
pub fn najdi_skoky(k: &Krivka, exif: &[Option<f64>], n: &NastaveniDeflickeru) -> Vec<usize> {
    let rucni = rucni_znacky(k.ev.len(), n);
    let mut skoky = Vec::new();
    for r in crate::useky(k.ev.len(), &n.strihy) {
        let platne: Vec<_> = k.platne(r).collect();
        skoky.extend(kandidati(&platne, exif, &rucni).map(|(i, _)| platne[i]));
    }
    skoky
}

// Přímka vztažená ke středu mezi dvěma snímky.
fn primka(body: impl Iterator<Item = (f64, f64, f64)>) -> (f64, f64) {
    let (mut w, mut x, mut y, mut xx, mut xy) = (0., 0., 0., 0., 0.);
    for (t, v, p) in body {
        w += p;
        x += p * t;
        y += p * v;
        xx += p * t * t;
        xy += p * t * v
    }
    let sklon = (w * xy - x * y) / (w * xx - x * x).max(1e-10);
    ((y - sklon * x) / w.max(1e-10), sklon)
}

fn velikost(y: &[f64], l: &[usize], p: &[usize], odhad: Option<f64>) -> f64 {
    let stred = (*l.last().unwrap() as f64 + p[0] as f64) * 0.5;
    let strana = |indexy: &[usize]| primka(indexy.iter().map(|&j| (j as f64 - stred, y[j], 1.)));
    let (a, b) = (l.len(), p.len());
    let (leva, prava) = (strana(l), strana(p));
    let obraz = if a.min(b) >= 8 {
        prava.0 - leva.0
    } else {
        // U krátkých úseků přeneseme sklon z delší strany.
        let sklon = if b >= 8 {
            prava.1
        } else if a >= 8 {
            leva.1
        } else {
            0.
        };
        let uroven = |r: &[usize]| {
            r.iter()
                .map(|&j| y[j] - sklon * (j as f64 - stred))
                .sum::<f64>()
                / r.len() as f64
        };
        uroven(p) - uroven(l)
    };
    if let Some(e) = odhad {
        if obraz.abs() < 0.04 || obraz * e <= 0. {
            return 0.;
        }
        // Rozptyl průsečíku přímky roste při blikání a krátkém
        // pozorování. Přesná obrazová data mají přednost i před EXIF.
        let rozptyl = |r: &[usize], (uroven, sklon): (f64, f64)| {
            let delka = r.len() as f64;
            if delka < 3. {
                return 0.;
            }
            let suma = r
                .iter()
                .map(|&j| (y[j] - uroven - sklon * (j as f64 - stred)).powi(2))
                .sum::<f64>();
            4. * suma / (delka * (delka - 2.))
        };
        let chyba = rozptyl(l, leva) + rozptyl(p, prava);
        let vaha = if (obraz - e).abs() <= 2.5 * chyba.sqrt() {
            chyba / (chyba + 0.02_f64.powi(2))
        } else {
            0.
        };
        obraz + vaha * (e - obraz)
    } else {
        obraz
    }
}

pub fn vyrovnej_skoky(k: &Krivka, exif: &[Option<f64>], n: &NastaveniDeflickeru) -> Vec<f64> {
    let mut vysledek: Vec<_> = (0..k.ev.len())
        .map(|i| {
            let pred = n.dlouhodoba.range(..=i).next_back();
            let za = n.dlouhodoba.range(i..).next();
            match (pred, za) {
                (Some((&a, &x)), Some((&b, &y))) if a < b => {
                    x as f64 + (y as f64 - x as f64) * (i - a) as f64 / (b - a) as f64
                }
                _ => pred.or(za).map_or(0., |(_, x)| *x as f64),
            }
        })
        .collect();
    if !n.skoky {
        return vysledek;
    }
    let rucni = rucni_znacky(k.ev.len(), n);
    for r in crate::useky(k.ev.len(), &n.strihy) {
        let platne: Vec<_> = k.platne(r).collect();
        let mut skoky = kandidati(&platne, exif, &rucni).peekable();
        if skoky.peek().is_none() {
            continue;
        }
        let mut schody = vec![0.; platne.len()];
        let mut pred = 0;
        let mut pocet = 0;
        while let Some((i, odhad)) = skoky.next() {
            let za = skoky.peek().map_or(platne.len(), |&(j, _)| j);
            schody[i] = velikost(
                &k.ev,
                &platne[pred.max(i.saturating_sub(24))..i],
                &platne[i..za.min(i + 24)],
                odhad,
            );
            pred = i;
            pocet += 1;
        }
        for j in 1..schody.len() {
            schody[j] += schody[j - 1]
        }
        // Lokální lineární regrese s Gaussovým jádrem zachová i souvislou
        // rampu automatiky u okrajů. Dosah je omezen na tři směrodatné odchylky.
        // Vynechané snímky nezvětšují odstup mezi měřeními při vyhlazení schodů.
        for (i, &j) in platne.iter().enumerate() {
            let okoli = i.saturating_sub(60)..(i + 61).min(schody.len());
            let body = okoli.map(|t| {
                let d = t as f64 - i as f64;
                (d, schody[t], (-d * d / 800.).exp())
            });
            let hladka = if pocet <= 2 {
                // U osamělého skoku nesmí krátký záběr zaměnit skok za rampu.
                let (suma, vaha) = body.fold((0., 0.), |(s, w), (_, v, p)| (s + v * p, w + p));
                suma / vaha
            } else {
                primka(body).0
            };
            vysledek[j] += hladka - schody[i];
        }
    }
    k.dopln_vypadky(&mut vysledek, &n.strihy);
    vysledek
}

#[test]
fn automatika() {
    for typ in 0..3 {
        let ev: Vec<_> = (0..300)
            .map(|i| match typ {
                0 => (i % 2) as f64,
                1 => i as f64 * 0.2,
                _ => 0.,
            })
            .collect();
        let exif: Vec<_> = ev
            .iter()
            .enumerate()
            .map(|(i, &v)| Some(if typ == 2 { (i % 2) as f64 } else { v }))
            .collect();
        let k = Krivka {
            ev,
            ..Default::default()
        };
        let z = vyrovnej_skoky(&k, &exif, &Default::default());
        if typ == 0 {
            assert!(
                z.windows(2)
                    .zip(k.ev.windows(2))
                    .all(|(a, b)| (a[1] + b[1] - a[0] - b[0]).abs() < 0.01)
            )
        } else {
            assert!(z.iter().all(|v| v.abs() < 1e-8))
        }
    }
}

#[test]
fn znacky_strih_a_dlouhodoba() {
    let k = Krivka {
        ev: vec![0., 1., -2., -2.],
        ..Default::default()
    };
    let mut n = NastaveniDeflickeru {
        strihy: vec![2],
        rucni_skoky: vec![2, 1, 1, 99],
        ..Default::default()
    };
    assert_eq!(najdi_skoky(&k, &[], &n), [1]);
    let korekce = vyrovnej_skoky(&k, &[], &n);
    assert!((1. + korekce[1] - korekce[0]).abs() < 0.03);
    assert_eq!(korekce[2..], [0.; 2]);
    n.skoky = false;
    n.dlouhodoba.extend([(0, 0.), (2, 1.)]);
    assert_eq!(vyrovnej_skoky(&k, &[], &n), [0., 0.5, 1., 1.]);
}

#[test]
fn nepresna_clona_za_soumraku() {
    for skok in [0., 0.8, 1.04] {
        let ev = (0..200)
            .map(|i| -0.02 * i as f64 + if i >= 100 { skok } else { 0. })
            .collect();
        let k = Krivka {
            ev,
            ..Default::default()
        };
        let exif: Vec<_> = (0..200)
            .map(|i| Some(if i >= 100 { 1. } else { 0. }))
            .collect();
        let z = vyrovnej_skoky(&k, &exif, &Default::default());
        assert!((skok + z[100] - z[99]).abs() < 0.03);
        if skok == 0. {
            assert_eq!(z, [0.; 200])
        }
    }
}

#[test]
fn skok_u_vypadku() {
    for (vypadek, rucni) in [
        (99..100, false),
        (98..102, false),
        (100..101, false),
        (98..102, true),
    ] {
        let mereni: Vec<_> = (0..200)
            .map(|i| {
                if vypadek.contains(&i) {
                    return crate::Mereni::default();
                }
                let jas = if i < 100 { 0.125 } else { 0.25 };
                crate::zmer(&jadro::Obraz::z_funkce(1, 1, |_, _| [jas; 3]), &[])
            })
            .collect();
        let k = crate::krivka(&mereni, &[]);
        let exif: Vec<_> = (0..200)
            .map(|i| (!rucni && !vypadek.contains(&i)).then_some(if i < 100 { 0. } else { 1. }))
            .collect();
        let mut nast = NastaveniDeflickeru::default();
        if rucni {
            nast.rucni_skoky.push(100);
        }

        let pred = vypadek.start - 1;
        let za = vypadek.end;
        assert_eq!(najdi_skoky(&k, &exif, &nast), [za]);
        let korekce = vyrovnej_skoky(&k, &exif, &nast);
        let zbytek = k.ev[za] + korekce[za] - k.ev[pred] - korekce[pred];
        assert!(
            zbytek.abs() < 0.06,
            "{vypadek:?}, ruční {rucni}: {zbytek} EV"
        );
        for i in vypadek.clone() {
            let soused = if i - pred <= za - i { pred } else { za };
            assert_eq!(korekce[i], korekce[soused]);
        }

        nast.strihy.push(vypadek.start);
        assert!(najdi_skoky(&k, &exif, &nast).is_empty());
    }
}
