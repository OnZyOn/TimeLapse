use crate::stabilizace::{inverze, krat, zobraz};
use crate::{Dopocet, MereniPohybu, Metadata, ProfilZaberu, Projekt};
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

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

    fn mereni_dronu(&self) -> Option<&MereniPohybu> {
        self.stabilizace
            .as_ref()
            .filter(|s| s.profil_zaberu() == ProfilZaberu::Dron)
            .and_then(|s| s.mereni.as_ref())
            .filter(|m| m.pozy.len() == self.snimky.len())
    }

    /// Kroky mezi sousedními snímky a mez, od které je krok rychlý. Krok `k` vede
    /// ze snímku `k` na `k + 1`. S `vratit` se počítá, jako by žádný snímek vynechaný
    /// nebyl.
    fn kroky_otocek(&self, m: &MereniPohybu, vratit: bool) -> Option<(Vec<Krok>, f64)> {
        let strih = |i: usize| m.strihy.contains(&i) || self.deflicker.strihy.contains(&i);
        let mimo = |i: usize| {
            let s = &self.snimky[i];
            s.dopocet.is_some() || s.vynechan && !vratit
        };
        let kroky: Vec<_> = (1..m.pozy.len())
            .map(|i| {
                if strih(i) || mimo(i - 1) || mimo(i) {
                    return Krok::Preruseni;
                }
                if m.pozy[i - 1].odhad || m.pozy[i].odhad {
                    return Krok::Nezmereny;
                }
                let v = posun_stredu(m, i - 1, i, &self.snimky[i].hlavni().meta);
                if v[0].hypot(v[1]).is_finite() {
                    Krok::Zmereny(v)
                } else {
                    Krok::Nezmereny
                }
            })
            .collect();
        let mut bezne: Vec<_> = kroky.iter().filter_map(|k| k.delka()).collect();
        if bezne.len() < 8 {
            return None;
        }
        let mez = (2.5 * median(&mut bezne)).max(0.06);
        Some((kroky, mez))
    }

    /// Místa, kde se dron otočí mnohem rychleji než ve zbytku záběru, a kolik
    /// snímků tam vložit, aby se pohyb rozložil. Vyrovnání samo skok přes velký kus
    /// obrazu skrýt neumí. Už doplněná místa se nenabízejí znovu.
    pub fn rychle_otocky(&self) -> Vec<(usize, usize)> {
        // Poškozené fotky vypadají jako otočky, nejdřív se musí vyřešit.
        if !self.podezrele().is_empty() {
            return Vec::new();
        }
        let Some((posuny, mez)) = self
            .mereni_dronu()
            .and_then(|m| self.kroky_otocek(m, false))
        else {
            return Vec::new();
        };
        let velke = self.velke_otocky();
        let kroky: Vec<_> = posuny.iter().map(|k| k.delka()).collect();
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
                    // Otočka přes celý obraz se raději vystřihne.
                    && !(celkovy_posun(&posuny[usek[0]..=usek[usek.len() - 1]]) >= CELY_OBRAZ
                        && velke.iter().any(|r| r.contains(&(usek[0] + 1))))
            })
            .flatten()
            .filter_map(|&za| {
                let n = (kroky[za]? / mez).ceil() as usize;
                Some((za, n.saturating_sub(1).clamp(1, 5)))
            })
            .collect()
    }

    /// Části, kde se dron prudce otočí jinam a které je lepší z videa vystřihnout.
    /// Klidné snímky na obou stranách zůstávají.
    pub fn velke_otocky(&self) -> Vec<Range<usize>> {
        if !self.podezrele().is_empty() {
            return Vec::new();
        }
        self.hledej_velke_otocky(false)
    }

    /// Velké otočky, které jsou z videa už vystřižené a jde je vrátit.
    pub fn vystrizene_otocky(&self) -> Vec<Range<usize>> {
        let mut otocky = self.hledej_velke_otocky(true);
        otocky.retain(|r| self.snimky[r.clone()].iter().all(|s| s.vynechan));
        otocky
    }

    /// Vynechá velké otočky a vrátí počet nově vynechaných snímků.
    pub fn vystrihni_velke_otocky(&mut self) -> usize {
        let mut n = 0;
        for r in self.velke_otocky() {
            for s in &mut self.snimky[r] {
                n += usize::from(!s.vynechan);
                s.vynechan = true;
            }
        }
        n
    }

    fn hledej_velke_otocky(&self, vratit: bool) -> Vec<Range<usize>> {
        let Some(m) = self.mereni_dronu() else {
            return Vec::new();
        };
        let Some((mut kroky, mez)) = self.kroky_otocek(m, vratit) else {
            return Vec::new();
        };
        // Dlouhý nezměřený úsek je spíš mlha nebo voda, o otočce nic neříká.
        for usek in kroky.chunk_by_mut(|a, b| a == b) {
            if usek[0] == Krok::Nezmereny && usek.len() > NEZMERENA_OTOCKA {
                usek.fill(Krok::Preruseni);
            }
        }
        let preruseni = |od: usize, do_: usize| kroky[od..do_].contains(&Krok::Preruseni);
        let rychle: Vec<_> = (0..kroky.len())
            .filter(|&i| match kroky[i] {
                Krok::Zmereny(_) => kroky[i].delka() > Some(mez),
                Krok::Nezmereny => true,
                Krok::Preruseni => false,
            })
            .collect();
        let mut otocky: Vec<_> = rychle
            .chunk_by(|&a, &b| b - a <= 5 && !preruseni(a, b))
            .filter(|usek| {
                let zmereny = || usek.iter().filter_map(|&i| kroky[i].delka());
                zmereny().any(|d| d > SPOLECNE)
                    // Samotný nezměřený úsek (mlha, voda) otočka není.
                    || (zmereny().any(|d| d > 2. * mez)
                        && usek.iter().any(|&i| kroky[i] == Krok::Nezmereny))
                    || celkovy_posun(&kroky[usek[0]..=usek[usek.len() - 1]]) >= CELY_OBRAZ
            })
            // Snímky mezi posledním klidným před otočkou a prvním klidným po ní.
            .map(|usek| usek[0] + 1..usek[usek.len() - 1] + 1)
            .collect();

        let n = self.snimky.len();
        // Pár nezměřených snímků, po kterých obraz na předchozí vůbec nenavazuje:
        // dron se mezitím otočil úplně jinam.
        let mut od = 0;
        for usek in m.pozy.chunk_by(|a, b| a.odhad == b.odhad) {
            let r = od..od + usek.len();
            od = r.end;
            if usek[0].odhad
                && usek.len() <= NEZMERENA_OTOCKA
                && r.start > 0
                && r.end < n
                && (r.start..=r.end).any(|i| m.strihy.contains(&i))
                && !(r.start..=r.end).any(|i| self.deflicker.strihy.contains(&i))
                && (r.clone()).all(|i| {
                    self.snimky[i].dopocet.is_none() && (vratit || !self.snimky[i].vynechan)
                })
            {
                otocky.push(r);
            }
        }
        otocky.sort_unstable_by_key(|r| r.start);
        let pouzite = |r: Range<usize>| {
            self.snimky[r]
                .iter()
                .filter(|s| vratit || !s.vynechan)
                .count()
        };
        let strih = |i: usize| m.strihy.contains(&i) || self.deflicker.strihy.contains(&i);
        // Krátký zbytek mezi dvěma otočkami nebo u kraje videa za ukázání nestojí.
        let mut spojene: Vec<Range<usize>> = Vec::new();
        for r in otocky {
            match spojene.last_mut() {
                Some(p) if r.start <= p.end => p.end = p.end.max(r.end),
                Some(p) if pouzite(p.end..r.start) < NEJKRATSI && !(p.end..=r.start).any(strih) => {
                    p.end = r.end;
                }
                _ => spojene.push(r),
            }
        }
        if let Some(r) = spojene.first_mut()
            && pouzite(0..r.start) < NEJKRATSI
        {
            r.start = 0;
        }
        if let Some(r) = spojene.last_mut()
            && pouzite(r.end..n) < NEJKRATSI
        {
            r.end = n;
        }
        spojene.retain(|r| !r.is_empty());
        let celkem = pouzite(0..n);
        let zbyde = celkem - spojene.iter().map(|r| pouzite(r.clone())).sum::<usize>();
        // Raději nic nenabízet než zničit video.
        if 2 * zbyde < celkem || zbyde < NEJKRATSI {
            spojene.clear();
        }
        spojene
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
pub(crate) const SPOLECNE: f64 = 0.4;
/// Otočka, po které se obraz celý vymění.
const CELY_OBRAZ: f64 = 1.;
/// Nejvíc nezměřených kroků po sobě, které ještě mohou patřit k otočce.
const NEZMERENA_OTOCKA: usize = 15;
/// Kratší část videa mezi vystřiženými otočkami ani u kraje nezůstane.
const NEJKRATSI: usize = 25;

/// Pohyb mezi dvěma sousedními snímky.
#[derive(Clone, Copy, PartialEq)]
enum Krok {
    /// Posun středu obrazu v podílech jeho šířky.
    Zmereny([f64; 2]),
    Nezmereny,
    /// Střih, vynechaný nebo vytvořený snímek.
    Preruseni,
}
impl Krok {
    fn delka(self) -> Option<f64> {
        match self {
            Krok::Zmereny([x, y]) => Some(x.hypot(y)),
            _ => None,
        }
    }
}

/// Posun středu obrazu ze snímku `a` na `b` v podílech šířky.
pub(crate) fn posun_stredu(m: &MereniPohybu, a: usize, b: usize, meta: &Metadata) -> [f64; 2] {
    let g = m.perspektiva;
    let [x, y] = zobraz(
        &krat(&inverze(&m.pozy[a].matice(g)), &m.pozy[b].matice(g)),
        [0.; 2],
    );
    let [w, h] = [meta.sirka, meta.vyska].map(|v| f64::from(v.max(1)));
    let pomer = w.hypot(h) / (2. * w);
    [x * pomer, y * pomer]
}

/// Jak daleko se obraz celkem posunul. Chvění sem a tam se vyruší.
fn celkovy_posun(kroky: &[Krok]) -> f64 {
    let [x, y] = kroky.iter().fold([0.; 2], |[x, y], k| match *k {
        Krok::Zmereny([a, b]) => [x + a, y + b],
        _ => [x, y],
    });
    f64::hypot(x, y)
}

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
    /// Dronový let po 1 % šířky. `kroky` přepíšou posun na daný snímek.
    fn let_dronu(n: usize, kroky: &[(usize, f64)]) -> Projekt {
        let mut p = rada(n);
        for s in &mut p.snimky {
            (s.fotky[0].meta.sirka, s.fotky[0].meta.vyska) = (1920, 1080);
        }
        let sirka = 2. * 1920. / 1920f64.hypot(1080.);
        let mut x = 0.;
        let pozy = (0..n)
            .map(|i| {
                let krok = kroky.iter().find(|k| k.0 == i).map_or(0.01, |k| k.1);
                x += sirka * krok;
                Poza {
                    x,
                    ..Default::default()
                }
            })
            .collect();
        let mut s = Stabilizace {
            mereni: Some(MereniPohybu {
                pozy,
                ..Default::default()
            }),
            ..Default::default()
        };
        s.nastav_profil(ProfilZaberu::Dron);
        p.stabilizace = Some(s);
        p
    }
    fn mereni(p: &mut Projekt) -> &mut MereniPohybu {
        p.stabilizace.as_mut().unwrap().mereni.as_mut().unwrap()
    }

    #[test]
    fn velke_otocky_vystrihnou_jen_otocku() {
        // Otočka přes několik snímků uprostřed.
        let mut p = let_dronu(100, &[(50, 0.3), (51, 0.5), (52, 0.3)]);
        let otocka = 50..52;
        assert_eq!(p.velke_otocky(), [otocka]);
        assert!(p.vystrizene_otocky().is_empty());
        assert!(p.rychle_otocky().is_empty());
        assert_eq!(p.vystrihni_velke_otocky(), 2);
        assert!(p.velke_otocky().is_empty() && p.rychle_otocky().is_empty());
        assert_eq!(p.vystrizene_otocky(), vec![50..52]);
        // U začátku a u konce se vezme i krátký zbytek.
        assert_eq!(
            let_dronu(100, &[(10, 0.5), (11, 0.5)]).velke_otocky(),
            vec![0..11]
        );
        assert_eq!(
            let_dronu(100, &[(90, 0.5), (91, 0.5)]).velke_otocky(),
            vec![90..100]
        );
        // Jediný velký skok nemá co vystřihnout, jen krátký zbytek u kraje.
        assert!(let_dronu(100, &[(50, 0.6)]).velke_otocky().is_empty());
        assert_eq!(let_dronu(100, &[(10, 0.6)]).velke_otocky(), vec![0..10]);
        assert_eq!(let_dronu(100, &[(90, 0.6)]).velke_otocky(), vec![90..100]);
        // Krátký zbytek mezi dvěma otočkami, přes střih se ale nespojují.
        let mut p = let_dronu(100, &[(40, 0.6), (55, 0.6)]);
        assert_eq!(p.velke_otocky(), vec![40..55]);
        p.deflicker.strihy = vec![48];
        assert!(p.velke_otocky().is_empty());
    }

    #[test]
    fn velke_otocky_nezmerene_a_postupne() {
        let mut p = let_dronu(100, &[(50, 0.2)]);
        assert!(p.velke_otocky().is_empty());
        mereni(&mut p).pozy[53].odhad = true;
        assert_eq!(p.velke_otocky(), vec![50..54]);
        // Samotná mlha nebo voda otočka není.
        let mut p = let_dronu(100, &[]);
        for q in &mut mereni(&mut p).pozy[40..60] {
            q.odhad = true;
        }
        assert!(p.velke_otocky().is_empty());
        // Ani když vedle ní dron zrychlí, nebo je u jednoho snímku pohyb jen svižnější.
        let mut p = let_dronu(100, &[(39, 0.2)]);
        for q in &mut mereni(&mut p).pozy[40..60] {
            q.odhad = true;
        }
        assert!(p.velke_otocky().is_empty());
        let mut p = let_dronu(100, &[(50, 0.08)]);
        mereni(&mut p).pozy[53].odhad = true;
        assert!(p.velke_otocky().is_empty());
        // Po pár nezměřených snímcích je vidět něco úplně jiného.
        let mut p = let_dronu(100, &[]);
        for q in &mut mereni(&mut p).pozy[50..58] {
            q.odhad = true;
        }
        assert!(p.velke_otocky().is_empty());
        mereni(&mut p).strihy = vec![58];
        let otocka = 50..58;
        assert_eq!(p.velke_otocky(), std::slice::from_ref(&otocka));
        assert_eq!(p.vystrihni_velke_otocky(), 8);
        assert!(p.velke_otocky().is_empty());
        assert_eq!(p.vystrizene_otocky(), [otocka]);
        p.snimky.iter_mut().for_each(|s| s.vynechan = false);
        // Skutečný střih mezi záběry otočka není.
        p.deflicker.strihy = vec![58];
        assert!(p.velke_otocky().is_empty());
        // Mírné kroky, které dohromady posunou obraz o celou šířku.
        let kroky: Vec<_> = (50..57).map(|i| (i, 0.16)).collect();
        let p = let_dronu(100, &kroky);
        assert_eq!(p.velke_otocky(), vec![50..56]);
        assert!(p.rychle_otocky().is_empty(), "vystřižení má přednost");
        // Stejně rychlé chvění sem a tam otočka není.
        let kroky: Vec<_> = (50..57)
            .map(|i| (i, if i % 2 == 0 { 0.16 } else { -0.16 }))
            .collect();
        assert!(let_dronu(100, &kroky).velke_otocky().is_empty());
    }

    #[test]
    fn velke_otocky_neznici_video() {
        let kroky: Vec<_> = (30..91).map(|i| (i, 0.3)).collect();
        assert!(let_dronu(120, &kroky[..5]).velke_otocky().len() == 1);
        // Zbylo by méně než polovina.
        let mut dlouha = kroky.clone();
        dlouha.extend((91..100).map(|i| (i, 0.3)));
        assert!(let_dronu(120, &dlouha).velke_otocky().is_empty());
        // Zbylo by méně než 25 snímků.
        assert!(let_dronu(30, &[(10, 0.6)]).velke_otocky().is_empty());
        let mut p = let_dronu(100, &[(50, 0.5), (51, 0.5)]);
        p.stabilizace
            .as_mut()
            .unwrap()
            .nastav_profil(ProfilZaberu::Kolejnice);
        assert!(p.velke_otocky().is_empty());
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
