//! Poškozené fotky (například zachráněné z vadné karty): v hlavičce jsou v pořádku,
//! ale obraz je posunutý nebo zbarvený, takže nenavazuje na své okolí.
use crate::{Obraz, Projekt};
use std::{iter::successors, ops::Range};

const SLOUPCE: u32 = 16;
const RADKY: u32 = 12;
const HODNOT: usize = (SLOUPCE * RADKY * 3) as usize;
/// Největší rozdíl otisků, při kterém na sebe snímky navazují.
const NAVAZUJE: f32 = 0.12;
/// Největší krok v řetězu.
const KROK: usize = 12;
/// Delší úsek mimo řetěz už je jiný záběr, ne shluk vadných fotek.
const SHLUK: usize = 5;
/// Kratší řetěz nestačí jako důkaz, jak má záběr vypadat.
const RETEZ: usize = 6;

/// Průměry polí po gamě vydělené průměrem snímku, na konci sám průměr.
pub fn otisk(o: &Obraz) -> Vec<f32> {
    let mut v = Vec::with_capacity(HODNOT + 1);
    // Meze pole, i u obrazu menšího než mřížka aspoň jeden bod.
    let meze = |i: u32, n: u32, delka: u32| {
        let od = i * delka / n;
        od..((i + 1) * delka / n).max(od + 1)
    };
    for y in 0..RADKY {
        for x in 0..SLOUPCE {
            let mut suma = [0f32; 3];
            let mut n = 0.;
            for j in meze(y, RADKY, o.vyska) {
                for i in meze(x, SLOUPCE, o.sirka) {
                    for (s, p) in suma.iter_mut().zip(o.rgb(i, j)) {
                        *s += p;
                    }
                    n += 1.;
                }
            }
            v.extend(suma.map(|s| (s / n).max(0.).powf(1. / 2.2)));
        }
    }
    let prumer = (v.iter().sum::<f32>() / HODNOT as f32).max(1e-3);
    v.iter_mut().for_each(|a| *a /= prumer);
    v.push(prumer);
    v
}

fn navazuje(a: &[f32], b: &[f32]) -> bool {
    let rozdil: f32 = a
        .iter()
        .zip(b)
        .take(HODNOT)
        .map(|(a, b)| (a - b).abs())
        .sum();
    rozdil < NAVAZUJE * HODNOT as f32
}

/// Blesk nebo záblesk světla jen přidá, skoro žádné místo neztmavne.
fn jen_svetlejsi(snimek: &[f32], vzor: &[f32]) -> bool {
    let (Some(&s), Some(&v)) = (snimek.last(), vzor.last()) else {
        return false;
    };
    let tmavsi = snimek
        .iter()
        .zip(vzor)
        .take(HODNOT)
        .filter(|(a, b)| **a * s < 0.9 * **b * v)
        .count();
    tmavsi < HODNOT / 10
}

/// Nejdelší řada navazujících snímků v úseku.
fn retez(o: &[&[f32]], usek: Range<usize>) -> Vec<usize> {
    let zacatek = usek.start;
    let mut delky = Vec::<(usize, usize)>::with_capacity(usek.len());
    let mut konec = zacatek;
    let mut nejdelsi = 0;
    for i in usek {
        let mut nej = (1, i);
        for j in (zacatek.max(i.saturating_sub(KROK))..i).rev() {
            let delka = delky[j - zacatek].0 + 1;
            if delka > nej.0 && navazuje(o[i], o[j]) {
                nej = (delka, j);
            }
        }
        delky.push(nej);
        if nej.0 > nejdelsi {
            (nejdelsi, konec) = (nej.0, i);
        }
    }
    let mut v: Vec<_> = successors((nejdelsi > 0).then_some(konec), |&i| {
        Some(delky[i - zacatek].1).filter(|&j| j != i)
    })
    .collect();
    v.reverse();
    v
}

/// Indexy vadných snímků. `None` je vynechaný, nečitelný nebo vytvořený snímek.
pub fn poskozene(otisky: &[Option<Vec<f32>>]) -> Vec<usize> {
    let (indexy, o): (Vec<usize>, Vec<&[f32]>) = otisky
        .iter()
        .enumerate()
        .filter_map(|(i, o)| Some((i, o.as_deref()?)))
        .unzip();
    let n = o.len();
    let mut vadne = vec![];
    let mut useky: Vec<_> = std::iter::once(0..n).collect();
    while let Some(usek) = useky.pop() {
        let r = retez(&o, usek.clone());
        let (Some(&prvni), Some(&posledni)) = (r.first(), r.last()) else {
            continue;
        };
        if r.len() < RETEZ {
            continue;
        }
        let mut over = |cast: Range<usize>, uvnitr: bool, vzory: [usize; 2]| {
            if cast.len() > SHLUK {
                useky.push(cast);
                return;
            }
            // Na kraji mohou navazující snímky být jiný záběr. Vedle jiného řetězu
            // uprostřed sekvence neoznačíme nic.
            let kraj = cast.start == 0 || cast.end == n;
            let jiny_zaber =
                cast.len() > 1 && cast.clone().skip(1).all(|i| navazuje(o[i - 1], o[i]));
            if !uvnitr && (!kraj || jiny_zaber) {
                return;
            }
            for i in cast {
                let vzor = if vzory[0].abs_diff(i) <= vzory[1].abs_diff(i) {
                    vzory[0]
                } else {
                    vzory[1]
                };
                if !jen_svetlejsi(o[i], o[vzor]) {
                    vadne.push(indexy[i]);
                }
            }
        };
        over(usek.start..prvni, false, [prvni, prvni]);
        for d in r.windows(2) {
            over(d[0] + 1..d[1], true, [d[0], d[1]]);
        }
        over(posledni + 1..usek.end, false, [posledni, posledni]);
    }
    vadne.sort_unstable();
    vadne
}

impl Projekt {
    /// Snímky, které vypadají poškozené a uživatel o nich ještě nerozhodl.
    pub fn podezrele(&self) -> Vec<usize> {
        self.snimky
            .iter()
            .enumerate()
            .filter(|(_, s)| s.podezrely == Some(true) && !s.vynechan && s.dopocet.is_none())
            .map(|(i, _)| i)
            .collect()
    }
    /// Zapíše výsledek nového měření. Snímky, které si uživatel ponechal, nemění.
    pub fn nastav_podezrele(&mut self, indexy: &[usize]) {
        for s in &mut self.snimky {
            if s.podezrely == Some(true) {
                s.podezrely = None;
            }
        }
        for &i in indexy {
            if let Some(s) = self.snimky.get_mut(i)
                && s.podezrely.is_none()
            {
                s.podezrely = Some(true);
            }
        }
    }
    /// Podezřelé snímky nahradí dopočtenými a vrátí jejich počet.
    pub fn nahrad_podezrele(&mut self) -> usize {
        self.podezrele()
            .into_iter()
            .filter(|&i| self.oznac_poskozeny(i, true))
            .count()
    }
    pub fn ponech_podezrele(&mut self) {
        for i in self.podezrele() {
            self.snimky[i].podezrely = Some(false);
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::{Fotka, seskup};

    #[test]
    fn zachytne_se_vyhnou_podezrelym() {
        let fotky = (0..21)
            .map(|i| Fotka {
                cesta: format!("{i:02}.jpg").into(),
                meta: Default::default(),
            })
            .collect();
        let mut p = Projekt::novy("test", seskup(fotky, 1).0);
        let klice = |p: &Projekt| p.klice.keys().copied().collect::<Vec<_>>();
        p.nastav_podezrele(&[0, 10, 11, 20]);
        p.rozmisti_zachytne(3);
        assert_eq!(klice(&p), [1, 9, 19]);
        // Ponechaný je zdravý.
        p.ponech_podezrele();
        p.rozmisti_zachytne(3);
        assert_eq!(klice(&p), [0, 10, 20]);
        p.snimky.iter_mut().for_each(|s| s.podezrely = None);
        p.nastav_podezrele(&(0..21).collect::<Vec<_>>());
        p.rozmisti_zachytne(3);
        assert_eq!(klice(&p), [0, 10, 20]);
    }

    /// Neopakující se scéna posunutá o `x` bodů, `jina` je úplně jiné místo.
    fn obraz(x: f32, jina: bool) -> Obraz {
        let uzel = move |i: i32, j: i32| {
            let h = (i as u32)
                .wrapping_mul(73_856_093)
                .wrapping_add((j as u32).wrapping_mul(19_349_663))
                .wrapping_add(if jina { 83_492_791 } else { 0 });
            (h.wrapping_mul(2_654_435_761) >> 24) as f32 / 260.
        };
        Obraz::z_funkce(96, 72, move |i, j| {
            let (u, v) = ((i as f32 + x) / 14., j as f32 / 14.);
            let (a, b) = (u.floor() as i32, v.floor() as i32);
            let (s, t) = (u.fract(), v.fract());
            let radek = |b| uzel(a, b) * (1. - s) + uzel(a + 1, b) * s;
            let v = 0.01 + radek(b) * (1. - t) + radek(b + 1) * t;
            [v, v * 0.9, v * 0.8]
        })
    }
    /// Purpurový nádech a obraz posunutý do strany.
    fn vadny(k: usize) -> Obraz {
        let o = obraz(17. + k as f32 * 11., false);
        Obraz::z_funkce(96, 72, |i, j| {
            let [r, g, b] = o.rgb(i, j);
            [r, g * 0.3, b]
        })
    }
    fn zaber(n: usize, vadne: &[usize]) -> Vec<Option<Vec<f32>>> {
        (0..n)
            .map(|i| {
                Some(otisk(&if vadne.contains(&i) {
                    vadny(i % 3)
                } else {
                    // Vznášející se dron se jen lehce chvěje.
                    obraz((i % 4) as f32 * 0.3, false)
                }))
            })
            .collect()
    }

    #[test]
    fn najde_jednotlive_shluky_i_konec() {
        for vadne in [
            vec![10, 25, 33],
            vec![12, 13, 14, 30],
            vec![0, 41, 43, 45, 46, 48],
            vec![47, 48, 49],
        ] {
            assert_eq!(poskozene(&zaber(50, &vadne)), vadne);
        }
        let mut v = zaber(50, &[20]);
        v[19] = None;
        v[21] = None;
        assert_eq!(poskozene(&v), [20]);
    }

    #[test]
    fn otocka_prulet_strih_a_blesk_nevadi() {
        let z = |f: &dyn Fn(usize) -> Obraz| -> Vec<_> {
            (0..60).map(|i| Some(otisk(&f(i)))).collect()
        };
        let zadne: [usize; 0] = [];
        // Prudká otočka na jiné místo a klid po ní.
        let otocka = z(&|i| match i {
            0..25 => obraz(0., false),
            25..33 => obraz((i - 24) as f32 * 9., false),
            _ => obraz(3., true),
        });
        assert_eq!(poskozene(&otocka), zadne);
        assert_eq!(poskozene(&z(&|i| obraz(i as f32 * 0.6, false))), zadne);
        assert_eq!(poskozene(&z(&|i| obraz(0., i >= 30))), zadne);
        let blesk = z(&|i| {
            let o = obraz(0., false);
            if i != 20 && i != 59 {
                return o;
            }
            Obraz::z_funkce(96, 72, |x, y| {
                let svetlo = if x < 48 { 0.5 } else { 0. };
                o.rgb(x, y).map(|v| v + svetlo)
            })
        });
        assert!(!navazuje(
            blesk[19].as_deref().unwrap(),
            blesk[20].as_deref().unwrap()
        ));
        assert_eq!(poskozene(&blesk), zadne);
        assert_eq!(poskozene(&zaber(4, &[2])), zadne);
    }

    #[test]
    fn rozhodnuti_uzivatele_a_projekt() {
        let f = Fotka {
            cesta: "a.jpg".into(),
            meta: Default::default(),
        };
        let mut p = Projekt::novy("", seskup(vec![f; 8], 1).0);
        let d = tempfile::tempdir().unwrap();
        let ulozeny = |p: &Projekt| {
            p.uloz(d.path()).unwrap();
            Projekt::otevri(d.path()).unwrap()
        };
        assert_eq!(ulozeny(&p).verze, 1);
        p.nastav_podezrele(&[1, 2, 99]);
        assert_eq!(p.podezrele(), [1, 2]);
        assert_eq!(ulozeny(&p).verze, crate::VERZE_PROJEKTU);
        p.ponech_podezrele();
        p.nastav_podezrele(&[1, 3, 4]);
        assert_eq!(p.podezrele(), [3, 4]);
        assert_eq!(p.snimky[1].podezrely, Some(false));
        p.nastav_podezrele(&[5]);
        assert_eq!(p.podezrele(), [5]);
        assert_eq!(p.nahrad_podezrele(), 1);
        assert!(p.podezrele().is_empty() && p.snimky[5].dopocet.is_some());
        let q = ulozeny(&p);
        assert_eq!(q.snimky, p.snimky);
    }
}
