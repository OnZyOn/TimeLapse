use crate::Rysy;
use jadro::{Vysledek, stabilizace::*};
use std::collections::HashSet;
pub const MIN_BODU: usize = 25;
const MIN_BUNEK: usize = 29;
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
#[derive(Clone)]
pub struct Par {
    pub i: usize,
    pub j: usize,
    pub body: Vec<Shoda>,
    pub poza: Poza,
    pub(super) druha: Option<Poza>,
    pub sirka: f64,
    pub pixel: f64,
}
pub(crate) fn shody(a: &Rysy, b: &Rysy) -> Vec<Shoda> {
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
        Self::vytvor(s, i, j, k, false)
    }
    fn vytvor(s: &[Option<Rysy>], i: usize, j: usize, k: f64, slaby: bool) -> Option<Self> {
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
        par.poza = if slaby {
            if body.len() < 14 {
                return None;
            }
            let p = model(&body, par.mez());
            if !ridka(&body, &p.matice(0.), par.mez().powi(2)) {
                return None;
            }
            p
        } else {
            par.odhad(&body)?
        };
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
        if body.len() < MIN_BODU {
            return None;
        }
        let poza = model(body, self.mez());
        podpora(body, &poza.matice(0.), self.mez().powi(2)).then_some(poza)
    }
}

fn model(body: &[Shoda], mez: f64) -> Poza {
    let n = body.len();
    let mut poza = Poza::default();
    let mut stav = 233u64;
    let mut los = || {
        stav = stav.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((stav >> 24) % n as u64) as usize
    };
    let mez2 = mez.powi(2);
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
            .map(|b| b.vaha * (1. - b.chyba(&m) / mez2).max(0.))
            .sum::<f64>();
        if skore > nej {
            nej = skore;
            poza = p
        }
    }
    crate::vypocet::dolad(poza, 0., body, mez * 0.55)
}

pub fn podpora(body: &[Shoda], m: &Matice, mez: f64) -> bool {
    dost(body, m, mez, MIN_BODU, MIN_BUNEK, 4)
}
pub fn ridka(body: &[Shoda], m: &Matice, mez: f64) -> bool {
    dost(body, m, mez, 14, 10, 4)
}
fn dost(body: &[Shoda], m: &Matice, mez: f64, bodu: usize, bunek: usize, podil: usize) -> bool {
    let n = body.len();
    let mut obsazeno = [false; 192];
    let mut pocet = 0;
    for b in body {
        if b.chyba(m) <= mez {
            obsazeno[b.bunka] = true;
            pocet += 1
        }
    }
    pocet >= bodu && podil * pocet >= n && obsazeno.iter().filter(|&&b| b).count() >= bunek
}

// Slabší shody přijmeme jen v uzavřeném trojúhelníku.
pub fn dopln(
    s: &[Option<Rysy>],
    pary: &mut Vec<Par>,
    meze: &[usize],
    rady: &[std::ops::Range<usize>],
    k: f64,
    over: &impl Fn() -> Vysledek<()>,
) -> Vysledek<HashSet<(usize, usize)>> {
    let mut znamy = vec![false; s.len()];
    for p in pary.iter() {
        znamy[p.i] = true;
        znamy[p.j] = true;
    }
    let najdi = |i, j| {
        pary.binary_search_by_key(&(i, j), |p| (p.i, p.j))
            .ok()
            .map(|r| &pary[r])
    };
    let mut nove = Vec::new();
    for m in meze.windows(2) {
        for i in m[0] + 2..m[1] {
            if rady[i - 2..=i].iter().any(|r| r.is_empty()) || znamy[i - 2..=i].iter().all(|&b| b) {
                continue;
            }
            over()?;
            let mut kandidati = Vec::new();
            let mut hrana = |i, j| {
                if let Some(p) = najdi(i, j) {
                    return Some(p.poza.matice(0.));
                }
                let p = Par::vytvor(s, i, j, k, true)?;
                let mat = p.poza.matice(0.);
                kandidati.push(p);
                Some(mat)
            };
            let Some(a) = hrana(i, i - 1) else { continue };
            let Some(b) = hrana(i - 1, i - 2) else {
                continue;
            };
            let Some(c) = hrana(i, i - 2) else { continue };
            let Some(p) = kandidati.first() else { continue };
            if odchylka(&krat(&b, &a), &c, p.sirka) < 1.5 * p.pixel {
                nove.extend(kandidati);
            }
        }
    }
    let slabe = nove.iter().map(|p| (p.i, p.j)).collect();
    pary.extend(nove);
    pary.sort_by_key(|p| (p.i, p.j));
    pary.dedup_by_key(|p| (p.i, p.j));
    Ok(slabe)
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
            // Do 600 snímků spojí kotvu se všemi dřívějšími, dál stačí každá druhá,
            // čtvrtá a tak dále. Jinak by paměť rostla s druhou mocninou délky.
            let vzdalenost = (d - j) / 15;
            if !vzdalenost.is_multiple_of(vzdalenost.div_ceil(40).next_power_of_two()) {
                continue;
            }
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

/// Hrubý pohyb mezi sousedními snímky, kde hloubka scény nebo rychlá otočka
/// nedovolí přesný model. Společný může být jen kus obrazu, proto rozhoduje, že se
/// na jednom pohybu shodne většina bodů. Mezi různými záběry se neshodne.
pub fn hruby_krok(s: &[Option<Rysy>], i: usize, j: usize, g: f64, k: f64) -> Option<Hruby> {
    let (a, b) = (s[i].as_ref()?, s[j].as_ref()?);
    let body: Vec<_> = shody(a, b).into_iter().map(|b| b.oprav(k)).collect();
    if body.len() < 28 {
        return None;
    }
    let [w, h] = a.rozmer.map(|x| x as f64);
    let mez = 48. / w.hypot(h);
    let p = crate::vypocet::dolad(model(&body, mez), g, &body, mez * 0.25);
    dost(&body, &p.matice(g), mez * mez, 28, 14, 2).then_some(Hruby(p, body))
}

/// Krok mezi sousedy se shodami, ze kterých vznikl.
pub struct Hruby(pub Poza, Vec<Shoda>);

fn stredni_chyba(body: impl Iterator<Item = Shoda>, m: &Matice) -> f64 {
    let mut v: Vec<_> = body.map(|b| b.chyba(m)).collect();
    let n = v.len() / 2;
    if v.is_empty() {
        return 0.;
    }
    v.select_nth_unstable_by(n, f64::total_cmp).1.sqrt()
}

/// Odchylka, kterou už nevysvětlí nepřesnost bodů ani hloubka scény.
const ROZPOR: f64 = 0.0055;

impl Hruby {
    /// Body, které jsou i v dalším kroku: předchozí, vlastní a následující snímek.
    pub fn trojice(&self, dal: &Hruby) -> Vec<[[f64; 2]; 3]> {
        let klic = |b: [f64; 2]| b.map(f64::to_bits);
        let dalsi: std::collections::HashMap<_, _> =
            dal.1.iter().map(|v| (klic(v.b), v.a)).collect();
        self.1
            .iter()
            .filter_map(|u| Some([u.b, u.a, *dalsi.get(&klic(u.a))?]))
            .collect()
    }

    /// Prostřední odchylka shod od dané dráhy.
    pub fn chyba(&self, draha: &Matice) -> f64 {
        stredni_chyba(self.1.iter().copied(), draha)
    }

    /// Jestli snímky přes dráhu sednou i tam, kde ji určila menšina shod. Vysoký strom
    /// blízko dronu se pohne jinak než zem a okraj ze souseda by na něj nenavázal.
    pub fn navazuje(&self, draha: &Matice) -> bool {
        let mut v: Vec<_> = self.1.iter().map(|b| b.chyba(draha).sqrt()).collect();
        v.sort_unstable_by(f64::total_cmp);
        v.is_empty() || (v[v.len() / 2] <= 0.011 && v[v.len() * 4 / 5] <= 0.027)
    }

    /// Tolik shod na jednom pohybu nedá předmět ani opakující se vzor.
    pub fn hojny(&self) -> bool {
        self.1.len() >= 100
    }

    /// Jestli krok vysvětlí shody řádově lépe než dráha.
    pub fn odporuje(&self, draha: &Matice, krok: &Matice) -> bool {
        let [a, b] = [draha, krok].map(|m| self.chyba(m));
        a > ROZPOR && a > 3. * b
    }
}

impl Par {
    /// Jestli dráha mezi snímky páru neodpovídá jeho bodům.
    pub fn odporuje(&self, draha: &Matice, k: f64) -> bool {
        stredni_chyba(self.body.iter().map(|b| b.oprav(k)), draha) > ROZPOR
    }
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

// Na dlouhých hranách hledáme opakované návraty do stejné polohy.
// Hlasuje jen buňka s oboustrannou jednoznačnou shodou.
pub fn pevne_body(pary: &mut [Par], k: f64, over: &impl Fn() -> Vysledek<()>) -> Vysledek<()> {
    let mut hlasy = [0usize; 192];
    let mut dlouhe = 0;
    let mut souhlas = 0;
    let mut navraty = 0;
    let mut zacatek = usize::MAX;
    let mut konec = 0;
    for p in pary.iter().filter(|p| p.i - p.j >= 10) {
        over()?;
        dlouhe += 1;
        let mez = (0.7 * p.pixel).powi(2);
        let bunky = |model: Option<Matice>| {
            let mut hlas = [false; 192];
            for &b in &p.body {
                let chyba = match &model {
                    None => b.chyba(&JEDNOTKOVA),
                    Some(m) => b.oprav(k).chyba(m),
                };
                if chyba < mez {
                    hlas[b.bunka] = true
                }
            }
            (hlas.iter().filter(|&&v| v).count() >= MIN_BUNEK).then_some(hlas)
        };
        let hlas = if let Some(h) = bunky(None) {
            navraty += 1;
            h
        } else if let Some(q) = p.druha {
            // Stejně jako ve vyber_pohyb prověříme pomalejší vrstvu.
            let a = p.poza;
            let pomala = if a.x.hypot(a.y) < q.x.hypot(q.y) {
                a
            } else {
                q
            };
            let Some(h) = bunky(Some(pomala.matice(0.))) else {
                continue;
            };
            h
        } else {
            continue;
        };
        zacatek = zacatek.min(p.j);
        konec = konec.max(p.i);
        souhlas += 1;
        for (n, v) in hlasy.iter_mut().zip(hlas) {
            *n += usize::from(v)
        }
    }
    // Bez návratů požadujeme dvě rozlišitelné vrstvy na většině dlouhých hran.
    if souhlas < 4 || (navraty * 4 < dlouhe && souhlas * 3 < 2 * dlouhe) {
        return Ok(());
    }
    let prvni = pary.iter().map(|p| p.j).min().unwrap();
    let delka = pary.last().unwrap().i - prvni;
    if zacatek > prvni + delka / 3 || konec < prvni + 2 * delka / 3 {
        return Ok(());
    }
    let pevne = hlasy.map(|n| 2 * n >= souhlas);
    // Samotný horizont nebo malá oblast kolem úběžníku nestačí.
    let mut radky = [false; 12];
    let mut sloupce = [false; 16];
    for (i, &v) in pevne.iter().enumerate() {
        radky[i / 16] |= v;
        sloupce[i % 16] |= v;
    }
    let pocet = pevne.iter().filter(|&&v| v).count();
    let vyska = radky.iter().filter(|&&v| v).count();
    let sirka = sloupce.iter().filter(|&&v| v).count();
    // Kapota či zábradlí tvoří souvislý pás podél kraje. Mimo něj musí
    // jiný pohyb vysvětlit většinu buněk i po dlouhé prodlevě.
    let pas = |linie: &[bool], n: usize| {
        n * 2 <= linie.len()
            && (linie[..n].iter().all(|&b| b) || linie[linie.len() - n..].iter().all(|&b| b))
    };
    let mut vyber = pevne;
    if navraty * 4 >= 3 * dlouhe
        && pocet * 2 >= sirka * vyska
        && ((sirka >= 15 && pas(&radky, vyska)) || (vyska >= 11 && pas(&sloupce, sirka)))
    {
        let mut scena = 0;
        for p in pary.iter().filter(|p| p.i - p.j >= 10) {
            over()?;
            let body: Vec<_> = p
                .body
                .iter()
                .filter(|b| !pevne[b.bunka])
                .map(|b| b.oprav(k))
                .collect();
            if let Some(q) = p.odhad(&body) {
                let mut shoda = [false; 192];
                let m = q.matice(0.);
                let mez = p.mez().powi(2);
                for b in body {
                    if b.chyba(&m) < mez && b.chyba(&JEDNOTKOVA) > mez {
                        shoda[b.bunka] = true;
                    }
                }
                if 2 * shoda.iter().filter(|&&v| v).count() > 192 - pocet {
                    scena += 1;
                }
            }
        }
        if 2 * scena > dlouhe {
            vyber = pevne.map(|v| !v);
        }
    }
    if vyber == pevne && (pocet < 40 || vyska < 4 || sirka < 6) {
        return Ok(());
    }
    // I mezi návraty měříme skutečné chvění, včetně natočení.
    let mut odhady = Vec::with_capacity(pary.len());
    for p in pary.iter() {
        over()?;
        let body: Vec<_> = p
            .body
            .iter()
            .filter(|b| vyber[b.bunka])
            .map(|b| b.oprav(k))
            .collect();
        odhady.push(p.odhad(&body));
    }
    // Nezaměňovat vrstvy uprostřed záběru, když pevné body často chybějí.
    if odhady.iter().filter(|q| q.is_none()).count() * 20 > pary.len() {
        return Ok(());
    }
    for (p, odhad) in pary.iter_mut().zip(odhady) {
        if let Some(q) = odhad {
            p.poza = q;
            p.druha = None;
            p.body.retain(|b| vyber[b.bunka]);
        }
    }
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

// Body za horizontem se nepočítají.
pub fn odchylka(u: &Matice, v: &Matice, sirka: f64) -> f64 {
    let x = 0.35 * sirka;
    let y = 0.35 * (4. - sirka * sirka).sqrt();
    let mut suma = 0.;
    let mut n = 0;
    for r in [[-x, -y], [x, -y], [-x, y], [x, y], [0., 0.]] {
        let [s, t] = [zobraz(u, r), zobraz(v, r)];
        let d = (s[0] - t[0]).hypot(s[1] - t[1]);
        if d.is_finite() {
            suma += d;
            n += 1;
        }
    }
    suma / n as f64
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
                    let rozdil = |u, v| odchylka(u, v, p.sirka);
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

// U malé vrstvy nelze bezpečně extrapolovat natočení a měřítko do protějšího rohu.
fn posun(body: &[Shoda], pixel: f64) -> Option<(Poza, [bool; 192])> {
    let blizke: Vec<_> = body
        .iter()
        .filter(|b| b.chyba(&JEDNOTKOVA) <= (5. * pixel).powi(2))
        .collect();
    if blizke.len() < 12 {
        return None;
    }
    let [x, y] = [0, 1].map(|i| {
        let mut d: Vec<_> = blizke.iter().map(|b| b.b[i] - b.a[i]).collect();
        let n = d.len();
        *d.select_nth_unstable_by(n / 2, f64::total_cmp).1
    });
    let q = Poza {
        x,
        y,
        ..Poza::default()
    };
    let m = q.matice(0.);
    let mut bunky = [false; 192];
    let mut n = 0;
    for b in blizke {
        if b.chyba(&m) < (0.9 * pixel).powi(2) {
            n += 1;
            bunky[b.bunka] = true;
        }
    }
    (n >= 12 && bunky.iter().filter(|&&b| b).count() >= 6).then_some((q, bunky))
}

// Po vyřazení držáku ověříme podporu scény i na krátkých hranách.
pub fn bez_drzaku(pary: &mut [Par], bunky: &[bool; 192], k: f64) {
    for p in pary {
        let body: Vec<_> = p
            .body
            .iter()
            .filter(|b| !bunky[b.bunka])
            .map(|b| b.oprav(k))
            .collect();
        if let Some(q) = p.odhad(&body) {
            p.poza = q;
            p.druha = None;
            p.body.retain(|b| !bunky[b.bunka]);
        }
    }
}

pub enum Vrstva {
    Stativ(Vec<Poza>),
    Drzak(Box<[bool; 192]>),
}

// Jestliže jediná přeživší podobnost stojí na rohu a ani její body
// nesnesou společný posun, je bezpečnější korekci vynechat.
fn roh(body: &[Shoda], pixel: f64) -> Option<(Poza, [bool; 192])> {
    if body.len() < 12 {
        return None;
    }
    let q = model(body, 3. * pixel);
    let m = q.matice(0.);
    let mut bunky = [false; 192];
    let mut n = 0;
    let mut d = [0.; 2];
    let mut suma = 0.;
    for b in body.iter().filter(|b| b.chyba(&m) < (3. * pixel).powi(2)) {
        bunky[b.bunka] = true;
        n += 1;
        let [x, y] = zobraz(&m, b.a);
        d[0] += x - b.a[0];
        d[1] += y - b.a[1];
        suma += (x - b.a[0]).powi(2) + (y - b.a[1]).powi(2);
    }
    let pocet = bunky.iter().filter(|&&b| b).count();
    if n < 12 || !(6..MIN_BUNEK).contains(&pocet) {
        return None;
    }
    let f = n as f64;
    let rozptyl = suma / f - (d[0].powi(2) + d[1].powi(2)) / f.powi(2);
    (rozptyl > (2. * pixel).powi(2)).then_some((q, bunky))
}

// Dlouhé páry měříme před filtrem podpora: po rozpadu mraků mohou zbýt
// jen shody na skále. Každý snímek hlasuje nejvýše jednou.
pub fn mala_vrstva(
    s: &[Option<Rysy>],
    over: &(impl Fn() -> Vysledek<()> + Sync),
) -> Vysledek<Option<Vrstva>> {
    use rayon::prelude::*;
    let n = s.len();
    if n < 24 || s.iter().any(Option::is_none) {
        return Ok(None);
    }
    let r = |i: usize| s[i].as_ref().unwrap();
    let [w, h] = r(0).rozmer.map(|v| v as f64);
    let pixel = 2. / w.hypot(h);
    let vzorek = (0..8usize)
        .into_par_iter()
        .map(|i| {
            over()?;
            let j = i * (n / 2 - 1) / 7;
            // Různé rozestupy omezí náhodnou shodu s periodou chvění.
            let i = n - n / 2 + [0, 2, 1, 3, 5, 4, 6, 7][i] * (n / 2 - 1) / 7;
            let body = shody(r(i), r(j));
            let maly = posun(&body, pixel);
            let hlas = maly.or_else(|| roh(&body, pixel)).map(|(q, bunky)| {
                let pocet = bunky.iter().filter(|&&b| b).count();
                let m = q.matice(0.);
                let mez = if maly.is_some() { 1.5 } else { 3. };
                let jine: Vec<_> = body
                    .into_iter()
                    .filter(|b| b.chyba(&m) > (mez * pixel).powi(2))
                    .collect();
                let mut scena = [false; 192];
                if jine.len() > pocet && jine.len() >= 12 {
                    let mat = model(&jine, 2. * pixel).matice(0.);
                    for b in jine {
                        if b.chyba(&mat) < (1.5 * pixel).powi(2) {
                            scena[b.bunka] = true;
                        }
                    }
                }
                (
                    bunky,
                    maly.is_some(),
                    scena.iter().filter(|&&b| b).count() > pocet,
                )
            });
            Ok(hlas)
        })
        .collect::<Vysledek<Vec<_>>>()?;
    let mut hlasy = [0; 192];
    let (mut shod, mut male, mut jina) = (0, 0, 0);
    for (bunky, maly, konkurence) in vzorek.into_iter().flatten() {
        shod += 1;
        male += usize::from(maly);
        jina += usize::from(konkurence);
        for (h, b) in hlasy.iter_mut().zip(bunky) {
            *h += usize::from(b)
        }
    }
    let pevne = hlasy.map(|h| 2 * h >= shod);
    let pocet = pevne.iter().filter(|&&b| b).count();
    if shod < 7 || !(6..40).contains(&pocet) {
        return Ok(None);
    }
    if jina >= 3 {
        return Ok((male >= 7 && jina >= 6).then(|| Vrstva::Drzak(Box::new(pevne))));
    }
    if male < 7 {
        let mut kvadranty = [0; 4];
        for (i, &b) in pevne.iter().enumerate() {
            kvadranty[2 * (i / 96) + (i % 16) / 8] += usize::from(b);
        }
        let roh = kvadranty.contains(&pocet);
        return Ok(
            (roh && male == 0 && jina == 0).then(|| Vrstva::Stativ(vec![Poza::default(); n]))
        );
    }
    // Přímo proti prvnímu snímku, aby se nesčítal šum sousedních posunů.
    let mut kotva = r(0).clone();
    kotva.body.retain(|b| pevne[b.bunka]);
    let pozy = (0..n)
        .into_par_iter()
        .map(|i| {
            over()?;
            Ok(posun(&shody(&kotva, r(i)), pixel).map(|(q, _)| Poza {
                x: -q.x,
                y: -q.y,
                ..Poza::default()
            }))
        })
        .collect::<Vysledek<Vec<_>>>()?;
    let Some(mut pozy) = pozy.into_iter().collect::<Option<Vec<_>>>() else {
        return Ok(None);
    };
    if pozy.iter().all(|p| p.x.hypot(p.y) <= 0.7 * pixel) {
        pozy.fill(Poza::default())
    }
    Ok(Some(Vrstva::Stativ(pozy)))
}
