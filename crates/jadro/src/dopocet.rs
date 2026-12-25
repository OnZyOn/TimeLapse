use crate::stabilizace::{inverze, krat, zobraz};
use crate::{Dopocet, ProfilZaberu, Projekt};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sousede {
    pub vlevo: Option<usize>,
    pub vpravo: Option<usize>,
    pub t: f32,
    pub jen_nejblizsi: bool,
}
impl Sousede {
    pub fn nejblizsi(self) -> Option<usize> {
        if self.t > 0.5 {
            self.vpravo
        } else {
            self.vlevo.or(self.vpravo)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mezera {
    pub za: usize,
    pub pocet: usize,
    pub interval: f32,
    pub mezera: f32,
}

// EXIF neuchováváme jako text. Odhadneme nejhrubší možný desetinný krok.
fn rozliseni(casy: impl Iterator<Item = f64>) -> f64 {
    let mut krok = 1.;
    for c in casy {
        while krok > 0.000001 && (c - (c / krok).round() * krok).abs() > 0.0000005 {
            krok *= 0.1;
        }
    }
    krok
}

fn posun_mapu<T>(mapa: &mut BTreeMap<usize, T>, p: usize, pocet: usize, n: usize) {
    let presun = (pocet == 0).then(|| mapa.remove(&p)).flatten();
    for (i, v) in mapa.split_off(&p) {
        mapa.insert(if pocet == 0 { i - 1 } else { i + pocet }, v);
    }
    if let Some(v) = presun
        && let Some(i) = (0..n)
            .filter(|i| !mapa.contains_key(i))
            .min_by_key(|&i| (i + usize::from(i >= p)).abs_diff(p))
    {
        mapa.insert(i, v);
    }
}

impl Projekt {
    pub fn ma_dopocet(&self) -> bool {
        self.snimky.iter().any(|s| s.dopocet.is_some())
    }
    fn skutecny(&self, i: usize) -> bool {
        let s = &self.snimky[i];
        !s.vynechan && s.dopocet.is_none()
    }
    fn cas(&self, i: usize) -> Option<f64> {
        self.snimky[i].hlavni().meta.cas.filter(|c| c.is_finite())
    }
    pub fn zdroje_dopoctu(&self, i: usize) -> Option<Sousede> {
        let s = self.snimky.get(i)?;
        if s.vynechan || s.dopocet.is_none() {
            return None;
        }
        let strihy = &self.deflicker.strihy;
        let vlevo = (0..i)
            .rev()
            .take_while(|j| !strihy.contains(&(j + 1)))
            .find(|&j| self.skutecny(j));
        let vpravo = (i + 1..self.snimky.len())
            .take_while(|j| !strihy.contains(j))
            .find(|&j| self.skutecny(j));
        let mut vysl = Sousede {
            vlevo,
            vpravo,
            t: 0.,
            jen_nejblizsi: true,
        };
        match (vlevo, vpravo) {
            (None, None) => return None,
            (Some(l), Some(r)) => {
                vysl.jen_nejblizsi = (l + 1..r)
                    .filter(|&j| !self.snimky[j].vynechan)
                    .take(6)
                    .count()
                    > 5;
                vysl.t = (i - l) as f32 / (r - l) as f32;
                if s.dopocet == Some(Dopocet::Nahrada)
                    && let (Some(a), Some(b), Some(c)) = (self.cas(l), self.cas(i), self.cas(r))
                    && a < b
                    && b < c
                    && c - a >= 3. * rozliseni([a, b, c].into_iter())
                {
                    vysl.t = ((b - a) / (c - a)) as f32;
                }
            }
            _ => (),
        }
        Some(vysl)
    }
    /// Index pro rozměry a typ souboru před dekódováním obrazu.
    pub fn predloha(&self, i: usize) -> usize {
        self.zdroje_dopoctu(i)
            .and_then(Sousede::nejblizsi)
            .unwrap_or(i)
    }
    pub fn zrus_mereni(&mut self) {
        self.korekce.clear();
        if let Some(s) = &mut self.stabilizace {
            s.mereni = None;
        }
    }
    pub fn oznac_poskozeny(&mut self, i: usize, poskozeny: bool) -> bool {
        let Some(s) = self.snimky.get_mut(i) else {
            return false;
        };
        let nova = poskozeny.then_some(Dopocet::Nahrada);
        if s.dopocet == Some(Dopocet::Vlozeny) || s.dopocet == nova {
            return false;
        }
        s.dopocet = nova;
        self.zrus_mereni();
        true
    }
    pub fn vloz_dopoctene(&mut self, za: usize, pocet: usize) -> bool {
        let n = self.snimky.len();
        if za >= n || pocet == 0 || n.checked_add(pocet).is_none() {
            return false;
        }
        let p = za + 1;
        let strihy = &self.deflicker.strihy;
        let Some(l) = (0..p)
            .rev()
            .take_while(|&j| j == za || !strihy.contains(&(j + 1)))
            .find(|&j| self.skutecny(j))
        else {
            return false;
        };
        let r = (p..n)
            .take_while(|j| !strihy.contains(j))
            .find(|&j| self.skutecny(j));
        let casy = r.and_then(|r| Some((self.cas(l)?, self.cas(r)?, r + pocet - l)));
        let mut vzor = self.snimky[l].clone();
        vzor.dopocet = Some(Dopocet::Vlozeny);
        self.snimky.splice(
            p..p,
            (p..p + pocet).map(|j| {
                let mut s = vzor.clone();
                for f in &mut s.fotky {
                    f.meta.cas = casy
                        .filter(|&(a, b, _)| a < b)
                        .map(|(a, b, d)| a + (b - a) * (j - l) as f64 / d as f64);
                }
                s
            }),
        );
        self.posun_indexy(p, pocet);
        true
    }
    pub fn odeber_dopoctene(&mut self, i: usize) -> bool {
        if self.snimky.get(i).and_then(|s| s.dopocet) != Some(Dopocet::Vlozeny) {
            return false;
        }
        self.snimky.remove(i);
        self.posun_indexy(i, 0);
        true
    }
    // Nulový počet znamená odebrání jednoho snímku.
    fn posun_indexy(&mut self, p: usize, pocet: usize) {
        let n = self.snimky.len();
        let d = &mut self.deflicker;
        posun_mapu(&mut self.klice, p, pocet, n);
        // Úsek, ve kterém snímek přibyl nebo ubyl, už neplatí. Pozdější se jen posunou.
        self.rozlozeni = std::mem::take(&mut self.rozlozeni)
            .into_iter()
            .filter_map(|(od, mut r)| {
                if r.do_ < p {
                    Some((od, r))
                } else if pocet > 0 && od >= p {
                    r.do_ += pocet;
                    Some((od + pocet, r))
                } else if pocet == 0 && od > p {
                    r.do_ -= 1;
                    Some((od - 1, r))
                } else {
                    None
                }
            })
            .collect();
        posun_mapu(&mut d.dlouhodoba, p, pocet, n);
        let posun = |i: &mut usize| {
            if *i >= p {
                if pocet > 0 {
                    *i += pocet
                } else if *i > p {
                    *i -= 1
                }
            }
        };
        for v in [&mut d.strihy, &mut d.rucni_skoky] {
            v.iter_mut().for_each(posun);
            if pocet == 0 {
                let mut videne = HashSet::new();
                v.retain(|&i| i < n && videne.insert(i));
            }
        }
        d.chranene.retain_mut(|usek| {
            if pocet == 0 && *usek == [p, p] {
                return false;
            }
            if pocet == 0 && usek[1] == p {
                usek[1] -= 1;
            } else {
                posun(&mut usek[1]);
            }
            posun(&mut usek[0]);
            true
        });
        self.zrus_mereni();
    }

    /// Místa, kde se dron otočí mnohem rychleji než ve zbytku záběru, a kolik
    /// snímků tam vložit, aby se pohyb rozložil. Vyrovnání samo skok přes velký kus
    /// obrazu skrýt neumí. Už doplněná místa se nenabízejí znovu.
    pub fn rychle_otocky(&self) -> Vec<(usize, usize)> {
        let Some(m) = (self.stabilizace.as_ref())
            .filter(|s| s.profil_zaberu() == ProfilZaberu::Dron)
            .and_then(|s| s.mereni.as_ref())
            .filter(|m| m.pozy.len() == self.snimky.len())
        else {
            return Vec::new();
        };
        let strih = |i: usize| m.strihy.contains(&i) || self.deflicker.strihy.contains(&i);
        // Posun středu obrazu v podílu jeho šířky.
        let kroky: Vec<_> = (1..m.pozy.len())
            .map(|i| {
                let (a, b) = (&m.pozy[i - 1], &m.pozy[i]);
                if strih(i) || a.odhad || b.odhad || !self.skutecny(i - 1) || !self.skutecny(i) {
                    return None;
                }
                let g = m.perspektiva;
                let [x, y] = zobraz(&krat(&inverze(&a.matice(g)), &b.matice(g)), [0.; 2]);
                let meta = &self.snimky[i].hlavni().meta;
                let [w, h] = [meta.sirka, meta.vyska].map(|v| f64::from(v.max(1)));
                let d = x.hypot(y) * w.hypot(h) / (2. * w);
                d.is_finite().then_some(d)
            })
            .collect();
        let mut bezne: Vec<_> = kroky.iter().flatten().copied().collect();
        if bezne.len() < 8 {
            return Vec::new();
        }
        let mez = (2.5 * median(&mut bezne)).max(0.06);
        let rychle: Vec<_> = (0..kroky.len())
            .filter(|&i| kroky[i].is_none_or(|d| d > mez))
            .collect();
        rychle
            // Místa jen pár snímků od sebe patří k téže otočce.
            .chunk_by(|a, b| b - a <= 5)
            .filter(|usek| {
                // Přes velký skok ani nezměřené místo se snímky věrohodně nedopočítají.
                // Zpomalit jen část otočky by pohyb rozhodilo, proto se vynechá celá.
                // Mírnou otočku zvládne vyrovnání samo.
                let cela = (usek.iter()).all(|&i| kroky[i].is_some_and(|d| d <= SPOLECNE));
                cela && usek.iter().any(|&i| kroky[i] > Some(2. * mez))
            })
            .flatten()
            .filter_map(|&za| {
                let n = (kroky[za]? / mez).ceil() as usize;
                Some((za, n.saturating_sub(1).clamp(1, 5)))
            })
            .collect()
    }

    pub fn mezery(&self) -> Vec<Mezera> {
        let strihy: HashSet<_> = self.deflicker.strihy.iter().copied().collect();
        let intervaly: Vec<_> = (1..self.snimky.len())
            .map(|i| {
                if strihy.contains(&i) || !self.skutecny(i - 1) || !self.skutecny(i) {
                    return None;
                }
                let d = self.cas(i)? - self.cas(i - 1)?;
                (d > 0.).then_some(d)
            })
            .collect();
        (0..intervaly.len())
            .filter_map(|za| {
                let d = intervaly[za]?;
                let mut vlevo: Vec<_> = intervaly[..za]
                    .iter()
                    .rev()
                    .take(7)
                    .copied()
                    .map_while(|x| x)
                    .collect();
                let mut vpravo: Vec<_> = intervaly[za + 1..]
                    .iter()
                    .take(7)
                    .copied()
                    .map_while(|x| x)
                    .collect();
                let n = vlevo.len() + vpravo.len();
                if n < 8 {
                    return None;
                }
                let krok = rozliseni(
                    (za - vlevo.len()..=za + 1 + vpravo.len()).filter_map(|i| self.cas(i)),
                );
                let a = median(&mut vlevo);
                let b = median(&mut vpravo);
                vlevo.extend(vpravo);
                let m = median(&mut vlevo);
                let k = (d / m).round();
                if (a - b).abs() > 0.15 * a.min(b) || !(2.0..=6.0).contains(&k) || d < 1.6 * m {
                    return None;
                }
                for x in &mut vlevo {
                    *x = (*x - m).abs()
                }
                let mad = median(&mut vlevo);
                let chyba = (d - k * m).abs();
                if mad > 0.15 * m
                    || chyba > krok.max(0.15 * m).max(3. * mad)
                    || (m < 3. * krok
                        && (n < 12 || chyba > 0.01 * m || vlevo.iter().any(|&x| x > 0.01 * m)))
                {
                    return None;
                }
                Some(Mezera {
                    za,
                    pocet: k as usize - 1,
                    interval: m as f32,
                    mezera: d as f32,
                })
            })
            .collect()
    }
}
/// Největší posun v podílu šířky, přes který jde snímek věrohodně dopočítat.
const SPOLECNE: f64 = 0.4;

fn median(v: &mut [f64]) -> f64 {
    v.sort_unstable_by(f64::total_cmp);
    (v[v.len() / 2] + v[(v.len() - 1) / 2]) / 2.
}

#[cfg(test)]
mod testy {
    use crate::*;
    fn rada(n: usize) -> Projekt {
        let fotky = (0..n)
            .map(|i| Fotka {
                cesta: format!("stare/{i}.jpg").into(),
                meta: Metadata {
                    cas: Some(i as f64 * 5.),
                    ..Default::default()
                },
            })
            .collect();
        Projekt::novy("", seskup(fotky, 1).0)
    }
    #[test]
    fn rychle_otocky_najdou_jen_skoky() {
        let mut p = rada(20);
        for s in &mut p.snimky {
            (s.fotky[0].meta.sirka, s.fotky[0].meta.vyska) = (1920, 1080);
        }
        // Klidný let po 1 % šířky, mezi 9 a 10 otočka o 30 % a mezi 17 a 18 střih.
        let sirka = 2. * 1920. / 1920f64.hypot(1080.);
        let mut x = 0.;
        let pozy = (0..20)
            .map(|i| {
                x += sirka
                    * match i {
                        10 => 0.3,
                        18 => 0.5,
                        _ => 0.01,
                    };
                Poza {
                    x,
                    ..Default::default()
                }
            })
            .collect();
        let mut s = Stabilizace {
            mereni: Some(MereniPohybu {
                pozy,
                strihy: vec![18],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(p.rychle_otocky().is_empty());
        s.nastav_profil(ProfilZaberu::Kolejnice);
        p.stabilizace = Some(s.clone());
        assert!(p.rychle_otocky().is_empty(), "jen v profilu Dron");
        s.nastav_profil(ProfilZaberu::Dron);
        p.stabilizace = Some(s.clone());
        assert_eq!(p.rychle_otocky(), [(9, 4)]);
        // Přes většinu obrazu už dopočítat nejde.
        for q in &mut s.mereni.as_mut().unwrap().pozy[10..] {
            q.x += 0.3 * sirka;
        }
        p.stabilizace = Some(s.clone());
        assert!(p.rychle_otocky().is_empty());
        for q in &mut s.mereni.as_mut().unwrap().pozy[10..] {
            q.x -= 0.3 * sirka;
        }
        // Zpomalit jen kus otočky vedle nezměřeného místa by pohyb rozhodilo.
        s.mereni.as_mut().unwrap().pozy[12].odhad = true;
        p.stabilizace = Some(s.clone());
        assert!(p.rychle_otocky().is_empty());
        s.mereni.as_mut().unwrap().pozy[12].odhad = false;
        // Mírnou otočku zvládne vyrovnání samo.
        for q in &mut s.mereni.as_mut().unwrap().pozy[10..] {
            q.x -= 0.2 * sirka;
        }
        p.stabilizace = Some(s.clone());
        assert!(p.rychle_otocky().is_empty());
        for q in &mut s.mereni.as_mut().unwrap().pozy[10..] {
            q.x += 0.2 * sirka;
        }
        // Odhadnutá poloha není důvod měnit délku videa.
        s.mereni.as_mut().unwrap().pozy[10].odhad = true;
        p.stabilizace = Some(s.clone());
        assert!(p.rychle_otocky().is_empty());
        // Doplněné místo se po novém měření nenabídne znovu.
        s.mereni.as_mut().unwrap().pozy[10].odhad = false;
        p.stabilizace = Some(s);
        let pozy = p.stabilizace.as_ref().unwrap().mereni.clone().unwrap().pozy;
        assert!(p.vloz_dopoctene(9, 4));
        assert!(p.rychle_otocky().is_empty());
        let mut nove = pozy[..10].to_vec();
        nove.extend([pozy[9]; 4]);
        nove.extend_from_slice(&pozy[10..]);
        p.stabilizace.as_mut().unwrap().mereni = Some(MereniPohybu {
            pozy: nove,
            strihy: vec![22],
            ..Default::default()
        });
        assert!(p.rychle_otocky().is_empty());
    }
    #[test]
    fn rozlozeni_se_posune_s_pozdejsimi_useky() {
        let mut p = rada(12);
        p.klice = [0, 3, 7, 11].map(|i| (i, Upravy::default())).into();
        for (i, b) in [(0, 0.1), (3, 0.2), (7, 0.3)] {
            p.nastav_rozlozeni(i, [b, 0.5, 0.9]);
        }
        let puvodni = p.rozlozeni.clone();
        // Snímek přibude mezi 3 a 7: tento úsek se změnil, ostatní platí dál.
        assert!(p.vloz_dopoctene(4, 1));
        let stav: Vec<_> = p
            .rozlozeni
            .iter()
            .map(|(&i, r)| (i, r.do_, r.body[0]))
            .collect();
        assert_eq!(stav, [(0, 3, 0.1), (8, 12, 0.3)]);
        assert!(p.odeber_dopoctene(5));
        assert_eq!(p.rozlozeni[&0], puvodni[&0]);
        assert_eq!(p.rozlozeni[&7], puvodni[&7]);
        p.uklid_rozlozeni();
        assert_eq!(p.rozlozeni.len(), 2);
    }
    #[test]
    fn sousede_a_cas() {
        let mut p = rada(5);
        p.snimky[2].fotky[0].meta.cas = Some(7.);
        assert!(p.oznac_poskozeny(2, true));
        let z = |p: &Projekt| p.zdroje_dopoctu(2).unwrap();
        assert_eq!(z(&p).t, 0.2);
        p.snimky[2].fotky[0].meta.cas = Some(16.);
        assert_eq!(z(&p).t, 0.5);
        p.snimky[1].vynechan = true;
        assert_eq!(z(&p).vlevo, Some(0));
        p.deflicker.strihy.push(1);
        assert_eq!(z(&p).nejblizsi(), Some(3));
        assert_eq!(z(&p).t, 0.);
        p.deflicker.strihy.push(3);
        assert_eq!(p.zdroje_dopoctu(2), None);
        p.deflicker.strihy.clear();
        p.snimky[2].vynechan = true;
        assert_eq!(p.zdroje_dopoctu(2), None);
        assert!(p.oznac_poskozeny(2, false));
        assert!(p.vloz_dopoctene(3, 6));
        assert!(p.zdroje_dopoctu(4).unwrap().jen_nejblizsi);
        assert_eq!(p.zdroje_dopoctu(9).unwrap().nejblizsi(), Some(10));
    }
    #[test]
    fn indexy_obema_smery() {
        for n in 2..12 {
            let mut p = rada(n);
            for i in 0..n {
                p.klice.insert(i, Upravy::default());
                p.deflicker.dlouhodoba.insert(i, i as f32);
                p.deflicker.chranene.push([i, n - 1]);
                if i % 2 == 1 {
                    p.deflicker.strihy.push(i);
                }
                if i % 3 == 1 {
                    p.deflicker.rucni_skoky.push(i);
                }
            }
            for za in 0..n {
                for pocet in 1..=5 {
                    let mut q = p.clone();
                    assert!(q.vloz_dopoctene(za, pocet));
                    assert!(!q.odeber_dopoctene(za));
                    for i in (za + 1..=za + pocet).rev() {
                        assert!(!q.klice.contains_key(&i));
                        assert!(q.odeber_dopoctene(i));
                    }
                    assert_eq!(p, q);
                }
            }
        }
        let mut p = rada(4);
        p.stabilizace = Some(Stabilizace {
            mereni: Some(Default::default()),
            ..Default::default()
        });
        p.korekce = vec![Korekce::default(); 4];
        p.vloz_dopoctene(1, 1);
        assert!(p.korekce.is_empty() && p.stabilizace.as_ref().unwrap().mereni.is_none());
        p.deflicker.strihy = vec![2, 3];
        p.deflicker.dlouhodoba = std::collections::BTreeMap::from([(1, 1.), (2, 2.)]);
        assert!(p.odeber_dopoctene(2));
        assert_eq!(p.deflicker.dlouhodoba[&2], 2.);
        assert_eq!(p.deflicker.strihy, [2]);
    }
    #[test]
    fn verze_presun_a_historie() {
        let d = tempfile::tempdir().unwrap();
        let mut p = rada(3);
        let mut h = Historie::default();
        p.uloz(d.path()).unwrap();
        assert_eq!(Projekt::otevri(d.path()).unwrap().verze, 1);
        assert!(
            !std::fs::read_to_string(d.path().join("projekt.json"))
                .unwrap()
                .contains("dopocet")
        );
        h.zapis(p.clone());
        p.vloz_dopoctene(0, 1);
        assert_eq!(p.snimky[1].hlavni().meta.cas, Some(2.5));
        assert_eq!(p.snimky[1].pocet_fotek(), 0);
        assert_eq!(preskup_fotky(&p.snimky, &[], 1).0.len(), 3);
        assert!(h.zpet(&mut p) && !p.ma_dopocet());
        assert!(h.vpred(&mut p) && p.ma_dopocet());
        p.oznac_poskozeny(2, true);
        p.uloz(d.path()).unwrap();
        p.verze = 3;
        assert_eq!(Projekt::otevri(d.path()).unwrap(), p);
        assert_eq!(p.chybejici().len(), 2);
        for i in 0..3 {
            std::fs::write(d.path().join(format!("{i}.jpg")), []).unwrap();
        }
        assert_eq!(p.presmeruj(d.path()), 3);
        assert!(p.chybejici().is_empty());
        assert_eq!(p.snimky[1].hlavni().cesta, p.snimky[0].hlavni().cesta);
        assert_eq!(p.snimky[2].hlavni().cesta, d.path().join("1.jpg"));
    }
    #[test]
    fn navrhy_mezer() {
        for pocet in [1, 3] {
            let mut p = rada(19);
            assert!(p.mezery().is_empty());
            for (i, s) in p.snimky.iter_mut().enumerate() {
                let t = s.fotky[0].meta.cas.as_mut().unwrap();
                *t += (i % 3) as f64 * 0.02 + if i > 8 { pocet as f64 * 5. } else { 0. };
                s.fotky.push(s.hlavni().clone());
                s.reference = 1;
                s.fotky[0].meta.cas = None;
            }
            let m = p.mezery();
            assert_eq!(m.len(), 1);
            assert_eq!((m[0].za, m[0].pocet), (8, pocet));
            p.deflicker.strihy.push(9);
            assert!(p.mezery().is_empty());
            p.deflicker.strihy.clear();
            p.vloz_dopoctene(8, pocet);
            assert!(p.mezery().is_empty());
        }
        let mezery = |cas: fn(usize) -> f64| {
            let mut p = rada(19);
            for (i, s) in p.snimky.iter_mut().enumerate() {
                s.fotky[0].meta.cas = Some(cas(i));
            }
            p.mezery()
        };
        assert_eq!(mezery(|i| (i + usize::from(i > 8)) as f64 * 2.).len(), 1);
        assert!(mezery(|i| (i * 2 + if i > 8 { 3 } else { 0 }) as f64).is_empty());
        assert!(mezery(|i| (i * 5 + i.saturating_sub(8) * 5) as f64).is_empty());
        assert!(mezery(|i| (i * i + if i > 8 { 18 } else { 0 }) as f64).is_empty());
        assert!(mezery(|i| (i * 5 + if i > 8 { 300 } else { 0 }) as f64).is_empty());
        let mut p = rada(20);
        for s in &mut p.snimky {
            s.fotky[0].meta.cas = None;
        }
        assert!(p.mezery().is_empty());
    }
}
