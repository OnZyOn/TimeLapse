use super::*;
use crate::dokresleni::{chybi, pripravi_zdroj};
use half::f16;
use obraz::Zdroj;
type TexturaZdroj = (Zdroj, [u32; 4], bool);
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::AtomicUsize;

#[derive(Default)]
struct Priorita(AtomicUsize);
struct Prednost<'a>(&'a Priorita);
impl Drop for Prednost<'_> {
    fn drop(&mut self) {
        self.0.0.fetch_sub(1, Relaxed);
    }
}
impl Priorita {
    fn zacni(&self) -> Prednost<'_> {
        self.0.fetch_add(1, Relaxed);
        Prednost(self)
    }
    fn cekej(&self) {
        while self.0.load(Relaxed) > 0 {
            thread::sleep(Duration::from_millis(3));
        }
    }
}

fn strana(n: usize) -> u32 {
    let bodu = 1_000_000_000 / 6 / n.max(1);
    [320, 256, 192]
        .into_iter()
        .find(|&x| x * x <= bodu)
        .unwrap_or_else(|| bodu.isqrt().max(1)) as u32
}

pub(super) struct Vzorek {
    w: u32,
    h: u32,
    rgb: Vec<[f16; 3]>,
}
impl Vzorek {
    fn novy(o: &Obraz, max: u32) -> Self {
        let d = o.sirka.max(o.vyska);
        let rozmer = |x: u32| ((x * max.min(d) + d / 2) / d).max(1);
        let (w, h) = (rozmer(o.sirka), rozmer(o.vyska));
        let mut rgb = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let t = y * o.vyska / h;
            let b = (y + 1) * o.vyska / h;
            for x in 0..w {
                let l = x * o.sirka / w;
                let r = (x + 1) * o.sirka / w;
                let mut suma = [0.; 3];
                for j in t..b {
                    for i in l..r {
                        let p = o.rgb(i, j);
                        for c in 0..3 {
                            suma[c] += p[c];
                        }
                    }
                }
                let n = ((b - t) * (r - l)) as f32;
                rgb.push(suma.map(|a| f16::from_f32(a / n)));
            }
        }
        Self { w, h, rgb }
    }
    pub(super) fn obraz(&self) -> Obraz {
        Obraz::novy(
            self.w,
            self.h,
            self.rgb
                .iter()
                .map(|&[r, g, b]| [r, g, b, f16::ONE])
                .collect(),
        )
    }
}

struct Lru<K, T>(VecDeque<(K, T)>);
impl<K, T> Default for Lru<K, T> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}
impl<K: PartialEq, T: Clone> Lru<K, T> {
    fn dej(&mut self, k: &K) -> Option<T> {
        let i = self.0.iter().position(|a| &a.0 == k)?;
        let x = self.0.remove(i)?;
        let t = x.1.clone();
        self.0.push_front(x);
        Some(t)
    }
    fn vloz(&mut self, k: K, t: T, n: usize) {
        self.0.retain(|a| a.0 != k);
        self.0.push_front((k, t));
        self.0.truncate(n)
    }
}
type Hist = Arc<[[u32; 256]; 4]>;
type Klic = (usize, Rezim, u32, u64);
#[derive(Default)]
pub(super) struct Ram {
    pub stav: Vec<StavSnimku>,
    metody: std::collections::HashMap<usize, (Metoda, f32)>,
    pub krivky: Arc<Krivky>,
    pub hotove: Vec<usize>,
    opakovane: HashSet<usize>,
    pub vzorky: Vec<Option<Arc<Vzorek>>>,
    male: Lru<usize, Option<Arc<Maly>>>,
    obrazy: Lru<usize, Arc<Obraz>>,
    gpu: Lru<(usize, u64), TexturaZdroj>,
    sousede: Lru<(usize, Option<u32>), Arc<Obraz>>,
    nouzovy: Option<(Klic, wgpu::Texture)>,
    velke: Lru<(usize, u32, u64), TexturaZdroj>,
    textury: Lru<Klic, (wgpu::Texture, bool)>,
    nouzovy_hist: Option<((usize, u64), Hist)>,
    hist: Lru<(usize, u64), Hist>,
    svetlo: Vec<Option<[f32; 3]>>,
    neuplne: HashSet<usize>,
    posledni: Option<(usize, Instant)>,
    exportuje: bool,
    hra: bool,
    zpet: bool,
}
fn limit(bajty: u64, exportuje: bool) -> usize {
    (bajty / 16).min(if exportuje {
        200_000_000
    } else {
        1_500_000_000
    }) as usize
}
fn kopie(bajty: u64, exportuje: bool) -> usize {
    (48 * limit(bajty, exportuje) / 1_500_000_000).max(1)
}
impl Ram {
    pub(super) fn export(&mut self, bezi: bool) {
        self.exportuje = bezi;
        if bezi {
            self.velke.0.clear();
            self.sousede.0.clear();
            self.nouzovy_hist = None;
            self.nouzovy = None;
            self.textury.0.retain(|((_, _, max, _), _)| *max <= 1024);
            self.gpu.0.truncate(kopie(ram(), true));
            self.omez();
        }
    }
    fn omez(&mut self) {
        let mut zbyva = limit(ram(), self.exportuje);
        self.obrazy.0.retain(|(_, o)| {
            let vel = o.data.capacity() * 8;
            let ponech = vel <= zbyva;
            zbyva = zbyva.saturating_sub(vel);
            ponech
        });
    }
    fn obnov_vadne(&mut self) -> bool {
        let mut zmena = false;
        for (i, stav) in self.stav.iter_mut().enumerate() {
            if matches!(stav, StavSnimku::Vadny(_)) {
                // Probíhající měření má v seznamu hotových snímků vlastní pozici.
                self.opakovane.insert(i);
                *stav = StavSnimku::Ceka;
                zmena = true;
            }
        }
        self.male.0.retain(|(_, m)| m.is_some());
        if zmena {
            self.nouzovy_hist = None;
            self.nouzovy = None;
            self.textury
                .0
                .retain(|((i, ..), _)| self.stav[*i] != StavSnimku::Ceka);
        }
        zmena
    }
    // Stav patří datům snímku. Změna úprav vadný zdroj neopraví.
    fn vadny_zdroj(&self, t: Ukol) -> bool {
        let i = match t {
            Ukol::Histogram(i, _) | Ukol::Zobraz((i, ..)) | Ukol::Ostry((i, ..)) => i,
            Ukol::Maly(_) => return false,
        };
        matches!(self.stav[i], StavSnimku::Vadny(_))
    }
    pub fn ceka_na_svetlo(&self, i: usize) -> bool {
        self.stav[i.saturating_sub(10)..(i + 11).min(self.stav.len())].contains(&StavSnimku::Ceka)
    }
    fn obnov_opar(&mut self, i: usize) {
        if self.neuplne.contains(&i) && !self.ceka_na_svetlo(i) {
            self.neuplne.remove(&i);
            self.textury.0.retain(|((j, ..), _)| *j != i);
            self.hist.0.retain(|((j, _), _)| *j != i);
        }
    }
}
pub(super) struct Data {
    pub ram: Mutex<Ram>,
    zamky: Vec<Mutex<()>>,
    ostry: Mutex<()>,
    priorita: Priorita,
    pub mereni: AtomicU64,
}
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Ukol {
    Maly(usize),
    Zobraz(Klic),
    Ostry(Klic),
    Histogram(usize, u64),
}
#[derive(Default)]
pub(super) struct Fronta {
    rady: [VecDeque<Ukol>; 3],
    zadane: HashSet<Ukol>,
}
impl Fronta {
    fn vloz(&mut self, t: Ukol, r: usize) -> bool {
        // Druhé interaktivní vlákno musí zůstat volné pro nový snímek.
        if matches!(t, Ukol::Ostry(_)) && self.zadane.iter().any(|u| matches!(u, Ukol::Ostry(_))) {
            return false;
        }
        if !self.zadane.insert(t) {
            if r == 0
                && let Some(j) = self.rady[1].iter().position(|x| *x == t)
            {
                self.rady[1].remove(j);
            } else {
                return false;
            }
        }
        if self.rady[r].len() >= if r == 2 { 256 } else { 16 }
            && let Some(x) = self.rady[r].pop_front()
        {
            self.zadane.remove(&x);
        }
        self.rady[r].push_back(t);

        true
    }
}
fn zmena_mereni(a: &Projekt, b: &Projekt) -> bool {
    a.skvrny != b.skvrny
        || a.klice.len() != b.klice.len()
        || a.klice.iter().zip(&b.klice).any(|((i, u), (j, v))| {
            if i != j {
                return true;
            }
            if u == v {
                return false;
            }
            let mut bez_zrna = u.clone();
            bez_zrna.detail.zrno = v.detail.zrno;
            bez_zrna.detail.velikost_zrna = v.detail.velikost_zrna;
            &bez_zrna != v
        })
}

fn stejny_zpusob_mereni(a: &Projekt, b: &Projekt) -> bool {
    !zmena_mereni(a, b)
        && a.deflicker.nebe == b.deflicker.nebe
        && (b.deflicker.nebe || a.deflicker.oblasti == b.deflicker.oblasti)
        && a.deflicker.strihy == b.deflicker.strihy
}

fn plan(p: &Projekt, stara: Option<&Verze>, limity: (u32, u64)) -> Option<Arc<jadro::Plan>> {
    if let Some(v) = stara
        && v.p.stabilizace == p.stabilizace
        && v.p.geometrie == p.geometrie
        && v.p.deflicker.strihy == p.deflicker.strihy
        && stejne_snimky(&v.p.snimky, &p.snimky)
    {
        return v.plan.clone();
    }
    dokresleni::plan_pro_gpu(p, limity).map(Arc::new)
}

fn stejne_fotky(a: &Projekt, b: &Projekt) -> bool {
    a.raw == b.raw
        && a.snimky.len() == b.snimky.len()
        && a.snimky.iter().zip(&b.snimky).all(|(a, b)| {
            a.fotky == b.fotky
                && a.reference == b.reference
                && a.jen_reference == b.jen_reference
                && a.dopocet == b.dopocet
        })
}

fn stejne_zdroje(a: &Projekt, b: &Projekt) -> bool {
    stejne_fotky(a, b)
        && (!a.ma_dopocet()
            || (a.deflicker.strihy == b.deflicker.strihy
                && a.snimky
                    .iter()
                    .zip(&b.snimky)
                    .all(|(a, b)| a.vynechan == b.vynechan)))
}

impl Stroj {
    pub fn metoda_dopoctu(&self, i: usize) -> Option<(Metoda, f32)> {
        let v = self.verze()?;
        let a = zam(&v.data.ram);
        a.metody
            .get(&i)
            .copied()
            .filter(|_| a.stav[i] == StavSnimku::Pripraven)
    }
    pub(super) fn zmena(&self, p: &Projekt) {
        let stara = self.verze();
        let stejna = stara.as_ref().filter(|v| stejne_zdroje(&v.p, p));
        if stejna.is_some_and(|v| v.p.as_ref() == p) {
            return;
        }
        let n = p.snimky.len();
        let data = if let Some(v) = stejna {
            v.data.clone()
        } else {
            let jen_vyber_nebo_strih =
                p.ma_dopocet() && stara.as_ref().is_some_and(|v| stejne_fotky(&v.p, p));
            if !jen_vyber_nebo_strih {
                self.zavreni(true);
            }
            Arc::new(Data {
                ram: Mutex::new(Ram {
                    stav: vec![StavSnimku::Ceka; n],
                    vzorky: vec![None; n],
                    svetlo: vec![None; n],
                    krivky: Arc::new(Krivky {
                        prepaly: vec![f32::NAN; n],
                        puvodni: vec![f32::NAN; n],
                        po: vec![f32::NAN; n],
                        cil: vec![f32::NAN; n],
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                zamky: (0..n).map(|_| Mutex::new(())).collect(),
                ostry: Mutex::default(),
                priorita: Priorita::default(),
                mereni: AtomicU64::new(0),
            })
        };
        let plan = plan(p, stara.as_ref(), self.0.limity);
        // Shodné zdroje, ořez a výběr tvoří klíč masky v této verzi.
        let stejne_nebe = stejna.filter(|v| {
            v.p.geometrie == p.geometrie
                && v.p
                    .snimky
                    .iter()
                    .zip(&p.snimky)
                    .all(|(a, b)| a.vynechan == b.vynechan)
        });
        let stejne_mereni = stejne_nebe.filter(|v| stejny_zpusob_mereni(&v.p, p));
        let merit = stejne_mereni.is_none();
        let novy_cil = stara.as_ref().is_some_and(|v| v.p.deflicker != p.deflicker);
        let stejny_plan = stejna.filter(|v| v.plan == plan);
        let stejny_vyber = stejna.filter(|v| {
            v.p.snimky
                .iter()
                .zip(&p.snimky)
                .all(|(a, b)| a.vynechan == b.vynechan)
        });
        let mut v = Verze {
            nebe: stejne_nebe.map(|v| v.nebe.clone()).unwrap_or_default(),
            mereni: stejne_mereni.map(|v| v.mereni.clone()).unwrap_or_default(),
            potreba: stejny_plan.map(|v| v.potreba.clone()).unwrap_or_default(),
            sit: stejna.map(|v| v.sit.clone()).unwrap_or_default(),
            rev_zdroje: stejny_plan
                .and(stejny_vyber)
                .map_or_else(|| stejna.map_or(1, |v| v.rev + 1), |v| v.rev_zdroje),
            data,
            plan,
            p: Arc::new(p.clone()),
            rev: stejna.map_or(1, |v| v.rev + 1),
        };
        let id = {
            let mut stav = zam(&self.0.stav);
            if merit {
                stav.zrus_deflicker();
            }
            if stejna.is_some() {
                stav.zrus_stabilizaci(p);
            }
            if let Some(akt) = &stav.v
                && akt.rev >= v.rev
            {
                v.rev = akt.rev + 1;
                v.rev_zdroje = v.rev;
            }
            stav.v = Some(v.clone());
            merit.then(|| v.data.mereni.fetch_add(1, Relaxed) + 1)
        };
        if stejny_plan.is_none() && v.plan.as_ref().is_some_and(|p| !p.okraje.is_empty()) {
            self.obnov_sit(v.clone());
        }
        if stejna.is_none() && n > 0 {
            self.priprav_vse(n);
        }
        if let Some(id) = id
            && n > 0
        {
            self.mer(v, id)
        } else {
            self.prepocitej_graf(&v, novy_cil)
        }
    }
    pub fn zkus_znovu(&self) {
        let (v, id) = {
            let mut stav = zam(&self.0.stav);
            let Some(v) = stav.v.as_mut() else { return };
            let mut a = zam(&v.data.ram);
            if !a.obnov_vadne() {
                return;
            }
            v.nebe = Default::default();
            v.mereni = Default::default();
            (v.clone(), v.data.mereni.fetch_add(1, Relaxed) + 1)
        };
        self.priprav_vse(v.p.snimky.len());
        self.mer(v, id);
    }
    fn priprav_vse(&self, n: usize) {
        let u = self.zacni(Uloha::Nahledy);
        u.postup(0, n, jadro::t!("Příprava náhledů", "Preparing previews"));
        let dalsi = Arc::new(AtomicUsize::new(0));
        let hotovo = Arc::new(AtomicUsize::new(0));
        // Mac zůstane vzhůru, dokud pracuje aspoň jedno vlákno přípravy.
        let bdi = Arc::new(apple::zacni_cinnost());
        for _ in 0..n.min(self.0.bazen.current_num_threads()) {
            self.priprav(u.clone(), dalsi.clone(), hotovo.clone(), bdi.clone())
        }
    }
    fn priprav(
        &self,
        u: Prace,
        dalsi: Arc<AtomicUsize>,
        hotovo: Arc<AtomicUsize>,
        _bdi: Arc<apple::Cinnost>,
    ) {
        self.0.bazen.spawn_fifo(move || {
            let r = hlidej(|| {
                u.over()?;
                let v = u.projekt()?;
                let n = v.p.snimky.len();
                let i = dalsi.fetch_add(1, Relaxed);
                if i >= n {
                    return Ok(());
                }
                if zam(&v.data.ram).stav[i] == StavSnimku::Ceka {
                    let _ = v.nacti_pracovni(&u.s, i, false, Some(&u.stop));
                }
                let k = hotovo.fetch_add(1, Relaxed) + 1;
                u.postup(k, n, jadro::t!("Příprava náhledů", "Preparing previews"));
                if k == n {
                    // Poškozené hledáme jen po úplné přípravě.
                    if u.over().is_ok() && !zam(&v.data.ram).stav.contains(&StavSnimku::Ceka) {
                        u.hledej_poskozene(v);
                    }
                    u.konec(Ok(None))
                } else {
                    u.s.priprav(u.clone(), dalsi, hotovo, _bdi)
                }
                Ok(())
            });
            if let Err(e) = r {
                u.konec(Err(e));
                u.stop.store(true, Relaxed)
            }
        });
    }
    fn zadej(&self, v: &Verze, t: Ukol, r: usize) {
        let mut q = zam(&self.0.fronta);
        if zam(&v.data.ram).vadny_zdroj(t) || !q.vloz(t, r) {
            return;
        }
        drop(q);
        let s = self.clone();
        let v = v.clone();
        let pool = match r {
            0 => &self.0.viditelne,
            1 => &self.0.predem,
            _ => &self.0.miniatury,
        };
        pool.spawn_fifo(move || s.odber(&v, r))
    }
    fn odber(&self, v: &Verze, r: usize) {
        let (v, t) = {
            let stav = zam(&self.0.stav);
            let Some(v) = stav.v.as_ref().filter(|a| Arc::ptr_eq(&a.data, &v.data)) else {
                return;
            };
            let Some(t) = zam(&self.0.fronta).rady[r].pop_back() else {
                return;
            };
            (v.clone(), t)
        };
        let r = hlidej(|| v.proved(self, t, r == 0));
        let mut stav = zam(&self.0.stav);
        if stav
            .v
            .as_ref()
            .is_some_and(|a| Arc::ptr_eq(&a.data, &v.data))
        {
            zam(&self.0.fronta).zadane.remove(&t);
            if let Err(e) = r
                && !matches!(e, Chyba::Zruseno)
            {
                stav.udalosti.push(Udalost::Chyba {
                    uloha: Uloha::Nahledy,
                    text: e.to_string(),
                })
            }
            if !zam(&v.data.ram).vadny_zdroj(t) {
                self.bud()
            }
        }
    }
    pub(super) fn miniatura(&self, i: usize) -> Option<Arc<Maly>> {
        let v = self.verze()?;
        v.p.snimky.get(i)?;
        if let Some(m) = zam(&v.data.ram).male.dej(&i) {
            return m;
        }
        self.zadej(&v, Ukol::Maly(i), 2);
        None
    }
    pub(super) fn hist(&self, i: usize) -> Option<Hist> {
        let v = self.verze()?;
        v.p.snimky.get(i)?;
        let h = {
            let mut a = zam(&v.data.ram);
            a.obnov_opar(i);
            a.hist.dej(&(i, v.rev)).or_else(|| {
                a.nouzovy_hist
                    .as_ref()
                    .filter(|(k, _)| *k == (i, v.rev))
                    .map(|(_, h)| h.clone())
            })
        };
        if h.is_none() {
            self.zadej(&v, Ukol::Histogram(i, v.rev), 1)
        }
        h
    }
    pub(super) fn zobraz(&self, i: usize, r: Rezim, max: u32, hotovy: bool) -> Option<Nahled> {
        let v = self.verze()?;
        let n = v.p.snimky.len();
        if i >= n || max == 0 {
            return None;
        }
        let mut a = zam(&v.data.ram);
        let max = if a.exportuje { max.min(1024) } else { max };
        let k = (i, r, max, v.rev);

        if let Some((j, t)) = a.posledni {
            if i != j {
                a.zpet = i < j;
            }
            a.hra = t.elapsed() < Duration::from_millis(150)
                && (if j == i { a.hra } else { i.abs_diff(j) <= 3 });
        }
        if a.posledni.is_none_or(|(j, _)| i != j) {
            a.nouzovy_hist = None;
            a.nouzovy = None;
            a.posledni = Some((i, Instant::now()))
        }
        let smer = if a.zpet { -1 } else { 1 };
        let hra = a.hra;
        let exportuje = a.exportuje;
        a.obnov_opar(i);
        if !hotovy && let Some((_, t)) = a.nouzovy.as_ref().filter(|(j, _)| *j == k) {
            return Some(Nahled {
                sirka: t.width(),
                vyska: t.height(),
                textura: t.clone(),
                docasny: true,
            });
        }
        let x = a.textury.dej(&k);
        let zaloha = a
            .textury
            .0
            .iter()
            .find(|((j, m, w, _), _)| *j == i && *m == r && *w <= max)
            .map(|(_, x)| (x.0.clone(), true));
        drop(a);
        if x.is_none() {
            self.zadej(&v, Ukol::Zobraz(k), 0)
        } else if (hotovy || !hra)
            && !exportuje
            && x.as_ref().is_some_and(|x| x.1)
            && !zam(&self.0.fronta).zadane.contains(&Ukol::Zobraz(k))
        {
            self.zadej(&v, Ukol::Ostry(k), 0)
        }
        // WARP sdílí procesor s exportem. Viditelný snímek má dál
        // přednost, sousedy zatím nevykreslujeme do zásoby.
        let predem = if exportuje && self.0.motor.softwarovy() {
            0
        } else if hra {
            6
        } else {
            2
        };
        for d in (1..=predem).rev() {
            if let Some(j) = i.checked_add_signed(d * smer).filter(|&j| j < n) {
                let k = (j, r, max, v.rev);
                let a = zam(&v.data.ram);
                if a.stav[j] == StavSnimku::Pripraven && !a.textury.0.iter().any(|a| a.0 == k) {
                    drop(a);
                    self.zadej(&v, Ukol::Zobraz(k), 1)
                }
            }
        }
        let vybrany = if hotovy {
            x.filter(|(_, docasny)| !docasny)
        } else {
            x.or(zaloha)
        };
        vybrany.map(|(textura, docasny)| Nahled {
            sirka: textura.width(),
            vyska: textura.height(),
            textura,
            docasny,
        })
    }
}
impl Verze {
    /// Největší náhled, kterému i po ořezu a přiblížení stačí pracovní obraz.
    pub(super) fn max_plynule(&self, i: usize) -> u32 {
        let Some(s) = self.p.snimky.get(self.p.predloha(i)) else {
            return 1024;
        };
        let m = &s.hlavni().meta;
        let (w, h) = (m.sirka.max(1) as f32, m.vyska.max(1) as f32);
        let (x, y) = if self.p.geometrie.ctvrtky % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        };
        let [l, t, r, b] = self.p.geometrie.orez;
        let pomer = ((r - l) * x).max((b - t) * y) / w.max(h);
        let priblizeni = self.plan.as_deref().map_or(1., |p| p.priblizeni);
        ((1023. * pomer / priblizeni) as u32).clamp(256, 1024)
    }

    pub(super) fn pracovni(&self, s: &Stroj, i: usize) -> Vysledek<Arc<Obraz>> {
        self.nacti_pracovni(s, i, false, None)
    }

    pub(super) fn pracovni_pro_mereni(&self, u: &Prace, i: usize) -> Vysledek<Arc<Obraz>> {
        // Měření používá svůj snímek projektu i po obnově náhledů.
        self.nacti_pracovni_s_kontrolou(&u.s, i, false, &|| u.stop.load(Relaxed))
    }

    fn nacti_pracovni(
        &self,
        s: &Stroj,
        i: usize,
        viditelny: bool,
        stop: Option<&AtomicBool>,
    ) -> Vysledek<Arc<Obraz>> {
        self.nacti_pracovni_s_kontrolou(s, i, viditelny, &|| {
            stop.is_some_and(|b| b.load(Relaxed))
                || s.verze().is_none_or(|v| !Arc::ptr_eq(&v.data, &self.data))
        })
    }

    // Interaktivní čtení může předběhnout rozpracovaný snímek sekvence.
    pub(super) fn nacti_pracovni_s_kontrolou(
        &self,
        s: &Stroj,
        i: usize,
        viditelny: bool,
        zruseno: &(dyn Fn() -> bool + Sync),
    ) -> Vysledek<Arc<Obraz>> {
        let _z = (!viditelny).then(|| zam(&self.data.zamky[i]));
        {
            let mut a = zam(&self.data.ram);
            if let Some(o) = a.obrazy.dej(&i) {
                return Ok(o);
            }
            if let StavSnimku::Vadny(e) = &a.stav[i] {
                return Err(e.clone().into());
            }
        }
        // Přednost končí až zveřejněním výsledku v RAM. Rozpracovaná
        // sekvence pak může přeskočit zbývající expozice stejného snímku.
        let mut prednost = None;
        let r = s.0.disk.s_nactenim(&self.p, i, || {
            prednost = viditelny.then(|| self.data.priorita.zacni());
            let cti = || self.dekoduj(i, Some(1024), viditelny, zruseno);
            // Pod zámkem snímku nesmí Rayon převzít další požadavek na stejný index.
            if self.p.snimky[i].dopocet.is_some() {
                thread::scope(|t| t.spawn(cti).join().expect("Dopočet náhledu"))
            } else {
                cti()
            }
        });
        let nove = zam(&self.data.ram).vzorky[i].is_none();
        let hodnoty = r.as_ref().ok().filter(|_| nove).map(|o| {
            (
                obraz::opar_svetlo(o),
                Arc::new(Vzorek::novy(o, strana(self.p.snimky.len()))),
            )
        });
        let mut a = zam(&self.data.ram);
        if let Some(o) = a.obrazy.dej(&i) {
            return Ok(o);
        }
        if matches!(r, Err(Chyba::Zruseno)) {
            return Err(Chyba::Zruseno);
        }
        if a.stav[i] == StavSnimku::Ceka && !a.opakovane.remove(&i) {
            a.hotove.push(i);
        }
        match r {
            Ok(o) => {
                if let Some((svetlo, vzorek)) = hodnoty {
                    a.svetlo[i] = Some(svetlo);
                    a.vzorky[i] = Some(vzorek);
                }
                let o = Arc::new(o);
                a.stav[i] = StavSnimku::Pripraven;
                a.obrazy.0.push_front((i, o.clone()));
                a.omez();
                Ok(o)
            }
            Err(e) => {
                a.stav[i] = StavSnimku::Vadny(e.to_string());
                Err(e)
            }
        }
    }
    fn dekoduj(
        &self,
        i: usize,
        max: Option<u32>,
        viditelny: bool,
        stop: &dyn Fn() -> bool,
    ) -> Vysledek<Obraz> {
        if self.p.snimky[i].dopocet.is_some() {
            let d = snimek::dopocitej(&self.p, i, stop, |j| {
                if max == Some(1024)
                    && let Some(o) = zam(&self.data.ram).obrazy.dej(&j)
                {
                    return Ok(o);
                }
                self.skutecny(j, i, max, viditelny).map(Arc::new)
            })?;
            if max == Some(1024) {
                zam(&self.data.ram).metody.insert(i, (d.metoda, d.jistota));
            }
            return Ok(d.obraz);
        }
        self.skutecny(i, i, max, viditelny)
    }
    fn skutecny(&self, i: usize, cil: usize, max: Option<u32>, viditelny: bool) -> Vysledek<Obraz> {
        let s = &self.p.snimky[i];
        if s.reference >= s.fotky.len() {
            return Err(jadro::t!("Chybí fotografie.", "No photos found.").into());
        }
        let priorita = &self.data.priorita;
        let cti = |f: &Fotka| {
            if !viditelny {
                priorita.cekej();
                // Viditelný snímek mezitím mohl dokončit celou skupinu.
                if zam(&self.data.ram).obrazy.0.iter().any(|(j, _)| *j == cil) {
                    return Err(Chyba::Zruseno);
                }
            }
            apple::nacti(&f.cesta, max, self.p.raw.as_ref())
        };
        if !s.je_hdr() {
            return cti(s.hlavni());
        }
        let fotky = if viditelny {
            thread::scope(|scope| {
                let ulohy: Vec<_> = s
                    .fotky
                    .iter()
                    .map(|f| scope.spawn(move || cti(f)))
                    .collect();
                ulohy
                    .into_iter()
                    .map(|u| u.join().expect("Čtení HDR"))
                    .collect::<Vysledek<Vec<_>>>()
            })?
        } else {
            s.fotky.iter().map(cti).collect::<Vysledek<Vec<_>>>()?
        };
        obraz::sluc_hdr(
            &fotky,
            &s.fotky.iter().map(|f| f.meta.ev()).collect::<Vec<_>>(),
            s.reference,
        )
    }
    pub(super) fn zdroj(&self, s: &Stroj, i: usize) -> Vysledek<Zdroj> {
        // Podklady pro analýzu jsou vždy bez okraje.
        if chybi(self.plan.as_deref(), i) {
            return Ok(s.0.motor.nahraj(&*self.pracovni(s, i)?));
        }
        Ok(self.zdroj_pro(s, i, false)?.0)
    }
    fn zdroj_pro(&self, s: &Stroj, i: usize, viditelny: bool) -> Vysledek<TexturaZdroj> {
        let k = (i, self.rev_zdroje);
        if let Some(z) = zam(&self.data.ram).gpu.dej(&k) {
            return Ok(z);
        }
        let o = self.nacti_pracovni(s, i, viditelny, None)?;
        let z = if chybi(self.plan.as_deref(), i) {
            let (o, b, nouzove) = pripravi_zdroj(
                Arc::unwrap_or_clone(o),
                self.plan.as_deref().map(|p| (p, &self.p.geometrie)),
                s.0.limity,
                i,
                |j| self.nacti_pracovni(s, j, viditelny, None),
                self.sit.get(),
                || Ok(()),
            )?;
            (s.0.motor.nahraj(&o), b, nouzove)
        } else {
            (s.0.motor.nahraj(&o), [0; 4], false)
        };
        let mut a = zam(&self.data.ram);
        let n = kopie(ram(), a.exportuje);
        if !z.2 {
            a.gpu.vloz(k, z.clone(), n);
        }
        Ok(z)
    }
    pub(super) fn param(&self, s: &Stroj, i: usize, r: Rezim, max: Option<u32>) -> Parametry {
        self.param_pro(s, i, r, max, true)
    }
    fn param_pro(&self, s: &Stroj, i: usize, r: Rezim, max: Option<u32>, dopln: bool) -> Parametry {
        let mut q = Parametry {
            geometrie: self.p.geometrie.clone(),
            zobrazeni: self.plan.as_ref().map(|plan| plan.zobrazeni[i]),
            raw: je_raw(&self.p.snimky[self.p.predloha(i)].hlavni().cesta),
            max_strana: max,
            ..Default::default()
        };
        if r == Rezim::PredOrez {
            q.zobrazeni = None;
            q.geometrie.narovnani = 0.;
        }
        if !matches!(r, Rezim::Pred | Rezim::PredOrez) {
            q.upravy = self.p.upravy(i);
            q.masky = Some(self.p.masky_snimku(i));
            q.skvrny = self.p.skvrny.clone();
            q.zrno_semeno = i as u32;
            q.korekce = self.p.korekce(i)
        }
        if r == Rezim::BezOrezu {
            q.geometrie.orez = [0., 0., 1., 1.]
        }
        if q.upravy.opar != 0. {
            if !dopln {
                let mut a = zam(&self.data.ram);
                if a.ceka_na_svetlo(i) {
                    a.neuplne.insert(i);
                }
            }
            let mut suma = [0.; 3];
            let mut celkem = 0.;
            for j in i.saturating_sub(10)..(i + 11).min(self.p.snimky.len()) {
                if dopln && zam(&self.data.ram).stav[j] == StavSnimku::Ceka {
                    let _ = self.pracovni(s, j);
                }
                if let Some(a) = zam(&self.data.ram).svetlo[j] {
                    let w = (11 - i.abs_diff(j)) as f32;
                    celkem += w;
                    for c in 0..3 {
                        suma[c] += a[c] * w
                    }
                }
            }
            if celkem > 0. {
                q.opar_svetlo = Some(suma.map(|a| a / celkem))
            }
        }
        q
    }
    // Ani zápis miniatury na disk (který může čekat na údržbu) nesmí zdržet první obraz.
    fn rychly(&self, i: usize) -> Option<Arc<Maly>> {
        if self.p.snimky[i].dopocet.is_some() {
            return None;
        }
        {
            let mut a = zam(&self.data.ram);
            if a.stav[i] != StavSnimku::Ceka {
                return None;
            }
            if let Some(Some(m)) = a.male.dej(&i) {
                return Some(m);
            }
        }
        let (sirka, vyska, b) = apple::nahled(&self.p.snimky[i].hlavni().cesta, 240).ok()?;
        let m = Arc::new(Maly {
            sirka,
            vyska,
            data: b.into_flattened(),
        });
        zam(&self.data.ram).male.vloz(i, Some(m.clone()), 320);
        Some(m)
    }
    fn proved(&self, s: &Stroj, t: Ukol, viditelny: bool) -> Vysledek<()> {
        let m = &s.0.motor;
        let ram = &self.data.ram;
        match t {
            Ukol::Maly(i) => {
                let x = if self.p.snimky[i].dopocet.is_some() {
                    self.pracovni(s, i).ok().map(|o| {
                        let v = export::neutralni::vykresli(&Vzorek::novy(&o, 240).obraz());
                        Maly {
                            sirka: v.sirka,
                            vyska: v.vyska,
                            data: v
                                .data
                                .into_iter()
                                .flat_map(|p| p.map(|c| (c >> 8) as u8))
                                .collect(),
                        }
                    })
                } else {
                    s.0.disk.maly(&self.p, i).ok()
                }
                .map(Arc::new);
                zam(ram).male.vloz(i, x, 320)
            }
            Ukol::Histogram(i, rev) if rev == self.rev => {
                if let Ok((z, okraj, nouzove)) = self.zdroj_pro(s, i, false) {
                    let mut q = self.param_pro(s, i, Rezim::Po, Some(1024), false);
                    self.nastav_okraj(&mut q, i, okraj);
                    let v = m.vykresli(&z, &q)?;
                    let hist = Arc::new(obraz::histogram(&v));
                    if nouzove {
                        zam(ram).nouzovy_hist = Some(((i, rev), hist))
                    } else {
                        zam(ram).hist.vloz((i, rev), hist, 8)
                    }
                }
            }
            Ukol::Zobraz(k) | Ukol::Ostry(k) => {
                let (i, r, max, rev) = k;
                if rev != self.rev || (viditelny && zam(ram).posledni.is_some_and(|(j, _)| j != i))
                {
                    return Ok(());
                }
                let ostry = matches!(t, Ukol::Ostry(_));
                if (ostry || max > 1024) && zam(ram).exportuje {
                    return Ok(());
                }
                let f = self.p.snimky[self.p.predloha(i)].hlavni();
                let q = self.param_pro(s, i, r, Some(max), false);
                let [l, t, pravy, b] = q.geometrie.orez;
                let (w, h) = (f.meta.sirka, f.meta.vyska);
                let (x, y) = if q.geometrie.ctvrtky % 2 == 1 {
                    (h, w)
                } else {
                    (w, h)
                };
                let pomer =
                    ((pravy - l) * x as f32).max((b - t) * y as f32) / w.max(h).max(1) as f32;
                let plan = self.plan.as_deref().filter(|_| r != Rezim::PredOrez);
                let priblizeni = plan.map_or(1., |p| p.priblizeni);
                let cil = ((max as f32 * priblizeni / pomer).ceil() as u32).min(w.max(h));
                let (z, okraj, nouzove) = if ostry && cil > 1024 {
                    let _z = zam(&self.data.ostry);
                    let over = || {
                        if s.verze()
                            .is_none_or(|v| v.rev != rev || !Arc::ptr_eq(&v.data, &self.data))
                        {
                            return Err(Chyba::Zruseno);
                        }
                        let a = zam(ram);
                        if a.exportuje || a.posledni.is_some_and(|(j, _)| j != i) {
                            Err(Chyba::Zruseno)
                        } else {
                            Ok(())
                        }
                    };
                    over()?;
                    let ulozeny = {
                        let mut a = zam(ram);
                        if a.exportuje {
                            return Ok(());
                        }
                        (r != Rezim::PredOrez)
                            .then(|| a.velke.dej(&(i, cil, self.rev_zdroje)))
                            .flatten()
                    };
                    if let Some(z) = ulozeny {
                        z
                    } else {
                        let _prednost = self.data.priorita.zacni();
                        let max = (cil < w.max(h)).then_some(cil);
                        let o = self.dekoduj(i, max, true, &|| over().is_err())?;
                        let (o, b, nouzove) = pripravi_zdroj(
                            o,
                            plan.map(|p| (p, &self.p.geometrie)),
                            s.0.limity,
                            i,
                            |j| {
                                over()?;
                                if let Some(o) = zam(ram).sousede.dej(&(j, max)) {
                                    return Ok(o);
                                }
                                let o = Arc::new(self.dekoduj(j, max, true, &|| over().is_err())?);
                                over()?;
                                let mut a = zam(ram);
                                if !a.exportuje {
                                    a.sousede.vloz((j, max), o.clone(), 4);
                                    let mut volno = limit(crate::ram(), false) / 2;
                                    a.sousede.0.retain(|(_, o)| {
                                        let vel = o.data.capacity() * 8;
                                        if vel > volno {
                                            return false;
                                        }
                                        volno -= vel;
                                        true
                                    });
                                }
                                Ok(o)
                            },
                            self.sit.get(),
                            over,
                        )?;
                        if zam(ram).exportuje {
                            return Ok(());
                        }
                        over()?;
                        let z = (m.nahraj(&o), b, nouzove);
                        let mut a = zam(ram);
                        if a.exportuje {
                            return Ok(());
                        }
                        if !nouzove && r != Rezim::PredOrez {
                            a.velke.vloz((i, cil, self.rev_zdroje), z.clone(), 2);
                        }
                        z
                    }
                } else {
                    if viditelny
                        && r != Rezim::PredOrez
                        && !chybi(plan, i)
                        && let Some(a) = self.rychly(i)
                    {
                        let o = vlozeny(&a);
                        let mut p = q.clone();
                        p.raw = false;
                        let tex = m.vykresli_texturu(&m.nahraj(&o), &p)?;
                        zam(ram)
                            .textury
                            .vloz(k, (tex, true), if max <= 1024 { 18 } else { 8 });
                        s.bud()
                    }
                    let zdroj = if r == Rezim::PredOrez {
                        self.nacti_pracovni(s, i, viditelny, None)
                            .map(|o| (m.nahraj(&o), [0; 4], false))
                    } else {
                        self.zdroj_pro(s, i, viditelny)
                    };
                    let Ok(z) = zdroj else {
                        return Ok(());
                    };
                    z
                };

                let mut q = if q.upravy.opar != 0. {
                    self.param_pro(s, i, r, Some(max), false)
                } else {
                    q
                };
                if r != Rezim::PredOrez {
                    self.nastav_okraj(&mut q, i, okraj);
                }
                let tex = m.vykresli_texturu(&z, &q)?;
                let mut a = zam(ram);
                if (ostry || max > 1024) && a.exportuje {
                    return Ok(());
                }
                if nouzove {
                    if a.posledni.is_some_and(|(j, _)| j == i) {
                        a.nouzovy = Some((k, tex));
                    }
                    return Ok(());
                }
                // Srovnání při přehrávání drží dopředu šest snímků ve dvou podobách.
                let kolik = if max <= 1024 { 18 } else { 10 };
                a.textury.vloz(k, (tex, !ostry && cil > 1024), kolik);
                let mut velke = 0;
                a.textury.0.retain(|(_, (t, _))| {
                    if t.width().max(t.height()) > 4096 {
                        velke += 1;
                        velke <= 2
                    } else {
                        true
                    }
                });
            }
            _ => (),
        }
        Ok(())
    }
}
fn vlozeny(a: &Maly) -> Obraz {
    Obraz::z_funkce(a.sirka, a.vyska, |x, y| {
        let i = ((y * a.sirka + x) * 4) as usize;
        let [r, g, b] = [0, 1, 2].map(|c| export::linear(a.data[i + c] as f32 / 255.));
        [
            0.6274 * r + 0.3293 * g + 0.0433 * b,
            0.0691 * r + 0.9195 * g + 0.0114 * b,
            0.0164 * r + 0.088 * g + 0.8956 * b,
        ]
    })
}

#[cfg(test)]
mod testy {
    use super::*;
    #[test]
    fn cil_a_stabilizace_nemeni_klic_mereni() {
        let a = Projekt::novy("", vec![]);
        let mut b = a.clone();
        b.stabilizace = Some(Default::default());
        b.deflicker.perioda = 300.;
        b.deflicker.sila = 0.4;
        b.deflicker.dlouhodoba.insert(1, 0.1);
        b.deflicker.zapnuto = !a.deflicker.zapnuto;
        assert!(stejny_zpusob_mereni(&a, &b));
        b.deflicker.nebe = true;
        assert!(!stejny_zpusob_mereni(&a, &b));
        let a = b.clone();
        b.deflicker.oblasti.push([0., 0.5, 1., 1.]);
        assert!(stejny_zpusob_mereni(&a, &b));
    }

    #[test]
    fn zrno_nemeni_mereni() {
        let mut a = Projekt::novy("", vec![]);
        a.klice.insert(0, Default::default());
        let mut b = a.clone();
        let d = &mut b.klice.get_mut(&0).unwrap().detail;
        d.zrno = 45.;
        d.velikost_zrna = 80.;
        assert!(!zmena_mereni(&a, &b));
        b.klice.get_mut(&0).unwrap().detail.textura = 5.;
        assert!(zmena_mereni(&a, &b));
        let mut b = a.clone();
        b.skvrny.push(jadro::Skvrna {
            cil: [0.5; 2],
            zdroj: [0.4; 2],
            polomer: 0.02,
        });
        assert!(zmena_mereni(&a, &b));
    }
    #[test]
    fn viditelny_predbiha_prednacteni() {
        let mut q = Fronta::default();
        let k = (7, Rezim::Po, 2048, 1);
        let t = Ukol::Zobraz(k);
        assert!(q.vloz(t, 1));
        assert!(q.vloz(Ukol::Maly(0), 2));
        assert!(q.vloz(Ukol::Ostry((5, Rezim::Po, 2048, 1)), 0));
        assert!(!q.vloz(Ukol::Ostry(k), 0));
        assert!(q.vloz(t, 0));
        assert!(q.rady[1].is_empty());
        assert!(q.rady[0].pop_back() == Some(t));
        assert_eq!(q.rady[2].len(), 1);
    }

    #[test]
    fn jas_vzorku_sleduje_pracovni_krivku() {
        let mut velke = vec![];
        let mut male = vec![];
        for i in 0..12 {
            let zisk = 2f32.powf((i as f32 * 1.7).sin() * 0.43);
            let o = Obraz::z_funkce(1024, 576, |x, y| {
                let a = 0.12
                    + 0.25 * x as f32 / 1024.
                    + 0.08 * y as f32 / 576.
                    + 0.015 * ((x + 3 * y + i * 5) as f32 * 0.02).sin();
                [a * zisk * 1.2, a * zisk, a * zisk * 0.8]
            });
            let v = Vzorek::novy(&o, 320).obraz();
            assert_eq!((v.sirka, v.vyska), (320, 180));
            velke.push(deflicker::zmer(&o, &[]));
            male.push(deflicker::zmer(&v, &[]));
        }
        let a = deflicker::krivka(&velke, &[]).ev;
        let b = deflicker::krivka(&male, &[]).ev;
        for i in 1..a.len() {
            for j in 0..i {
                let chyba = (a[i] - a[j]) - (b[i] - b[j]);
                assert!(chyba.abs() < 0.003, "{i}, {j}: {chyba} EV");
            }
        }
    }

    #[test]
    fn pamet_vzorku() {
        for (n, d) in [(600, 320), (2000, 256), (4000, 192)] {
            assert_eq!(strana(n), d);
        }
        for n in [600, 2000, 4000, 10000, 100000] {
            assert!(n * 6 * (strana(n) as usize).pow(2) <= 1_000_000_000);
        }
    }

    #[test]
    fn sekvence_ceka_na_oba_nahledy() {
        let p = Priorita::default();
        let a = p.zacni();
        let b = p.zacni();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::scope(|s| {
            s.spawn(|| {
                tx.send(()).unwrap();
                p.cekej();
                tx.send(()).unwrap();
            });
            rx.recv().unwrap();
            drop(a);
            assert!(rx.recv_timeout(Duration::from_millis(20)).is_err());
            drop(b);
            rx.recv_timeout(Duration::from_secs(2)).unwrap();
        });
    }
}

#[test]
fn vadny_snimek_nevyzaduje_dalsi_prekresleni() {
    let mut ram = Ram {
        stav: vec![StavSnimku::Vadny(
            jadro::t!("Chyba čtení", "Read error").into(),
        )],
        ..Default::default()
    };
    for rev in 1..=2 {
        assert!(ram.vadny_zdroj(Ukol::Histogram(0, rev)));
        assert!(ram.vadny_zdroj(Ukol::Zobraz((0, Rezim::Po, 1024, rev))));
        assert!(ram.vadny_zdroj(Ukol::Ostry((0, Rezim::Po, 2048, rev))));
    }
    ram.hotove.push(0);
    ram.male.vloz(0, None, 1);
    assert!(ram.obnov_vadne());
    assert_eq!(ram.hotove, [0]);
    assert!(ram.opakovane.contains(&0) && ram.male.0.is_empty());
    assert_eq!(ram.stav[0], StavSnimku::Ceka);
    assert!(!ram.obnov_vadne());
    assert!(!ram.vadny_zdroj(Ukol::Histogram(0, 1)));
}

#[test]
fn pamet_nahledu() {
    for (gb, pocet, gpu) in [(8, 3, 17), (16, 5, 34), (24, 8, 48)] {
        let n = gb << 30;
        assert_eq!(vlakna_pripravy(n), pocet);
        assert_eq!(limit(n, false), (n as usize / 16).min(1_500_000_000));
        assert_eq!(kopie(n, false), gpu);
        assert_eq!(limit(n, true), 200_000_000);
    }
}

#[test]
fn dron_plan_a_zruseni_mereni() {
    let f = Fotka {
        cesta: "dron.jpg".into(),
        meta: jadro::Metadata {
            sirka: 1024,
            vyska: 768,
            ..Default::default()
        },
    };
    let mut p = Projekt::novy("Test", jadro::seskup(vec![f; 3], 1).0);
    p.stabilizace = Some(jadro::Stabilizace {
        mereni: Some(jadro::MereniPohybu {
            pozy: vec![jadro::Poza::default(); 3],
            ..Default::default()
        }),
        ..Default::default()
    });
    let v = Verze {
        nebe: Default::default(),
        mereni: Default::default(),
        p: Arc::new(p.clone()),
        plan: plan(&p, None, (16384, u64::MAX)),
        rev: 1,
        rev_zdroje: 1,
        sit: Default::default(),
        potreba: Default::default(),
        data: Arc::new(Data {
            ram: Mutex::new(Ram::default()),
            zamky: vec![],
            ostry: Mutex::default(),
            priorita: Priorita::default(),
            mereni: AtomicU64::new(0),
        }),
    };
    let puvodni = v.plan.as_ref().unwrap();
    p.klice.insert(0, Upravy::default());
    assert!(Arc::ptr_eq(
        puvodni,
        &plan(&p, Some(&v), (16384, u64::MAX)).unwrap()
    ));
    p.geometrie.orez = [0.1, 0.1, 0.9, 0.9];
    assert!(!Arc::ptr_eq(
        puvodni,
        &plan(&p, Some(&v), (16384, u64::MAX)).unwrap()
    ));
    p.stabilizace.as_mut().unwrap().zapnuto = false;
    assert!(plan(&p, Some(&v), (16384, u64::MAX)).is_none());

    let stop = Arc::new(AtomicBool::new(false));
    let mut stav = Stav {
        v: Some(v),
        udalosti: vec![Udalost::Stabilizace(jadro::MereniPohybu::default())],
        ..Default::default()
    };
    stav.bezi.insert(
        Uloha::Stabilizace,
        (
            stop.clone(),
            Prubeh {
                uloha: Uloha::Stabilizace,
                hotovo: 0,
                celkem: 3,
                popis: String::new(),
                zacatek: Instant::now(),
            },
        ),
    );
    let uceni = Arc::new(AtomicBool::new(false));
    let mut prubeh = stav.bezi[&Uloha::Stabilizace].1.clone();
    prubeh.uloha = Uloha::Dokresleni;
    stav.bezi.insert(Uloha::Dokresleni, (uceni.clone(), prubeh));
    for vypnout in [
        (|s: &mut jadro::Stabilizace| s.zapnuto = false) as fn(&mut jadro::Stabilizace),
        |s| s.dokresleni = false,
    ] {
        let mut novy = (*stav.v.as_ref().unwrap().p).clone();
        vypnout(novy.stabilizace.as_mut().unwrap());
        uceni.store(false, Relaxed);
        stav.zrus_stabilizaci(&novy);
        assert!(uceni.load(Relaxed));
        stav.oznam(Udalost::Zruseno(Uloha::Dokresleni));
        assert!(!stav.uceni_pozastaveno);
    }
    stav.zastav_uceni(true);
    stav.oznam(Udalost::Zruseno(Uloha::Dokresleni));
    stav.zrus_stabilizaci(&p);
    assert!(stav.uceni_pozastaveno);
    let mut vypnuto = p.clone();
    vypnuto.stabilizace.as_mut().unwrap().dokresleni = false;
    stav.zrus_stabilizaci(&vypnuto);
    assert!(!stav.uceni_pozastaveno);
    stav.zastav_uceni(true);
    uceni.store(false, Relaxed);
    stav.nove_mereni();
    assert!(uceni.load(Relaxed) && !stav.uceni_pozastaveno);
    stav.oznam(Udalost::Chyba {
        uloha: Uloha::Dokresleni,
        text: "Chyba".into(),
    });
    assert!(stav.uceni_pozastaveno);
    stav.zrus_stabilizaci(&p);
    assert!(!stop.load(Relaxed));
    for uprav in [
        (|p: &mut Projekt| p.snimky[0].fotky[0].cesta = "jiny.jpg".into()) as fn(&mut Projekt),
        |p| p.snimky[0].vynechan = true,
        |p| p.deflicker.strihy.push(1),
    ] {
        let mut novy = p.clone();
        uprav(&mut novy);
        stop.store(false, Relaxed);
        stav.udalosti = vec![Udalost::Stabilizace(jadro::MereniPohybu::default())];
        stav.zrus_stabilizaci(&novy);
        assert!(stop.load(Relaxed));
        assert!(matches!(
            stav.udalosti.as_slice(),
            [Udalost::Zruseno(Uloha::Stabilizace)]
        ));
    }
}

#[test]
fn rozkmitany_vyrez() {
    let tmp = tempfile::tempdir().unwrap();
    let scena = image::RgbImage::from_fn(352, 240, |x, y| {
        let v = (123. + 43. * (x as f32 * 0.17).sin() + 32. * (y as f32 * 0.2).cos()) as u8;
        image::Rgb([v; 3])
    });
    let posuny = [12, -12, 0, -12, 12];
    let mut fotky = vec![];
    for (i, x) in posuny.iter().enumerate() {
        let cesta = tmp.path().join(format!("{i}.png"));
        image::imageops::crop_imm(&scena, (16 + x) as u32, 0, 320, 240)
            .to_image()
            .save(&cesta)
            .unwrap();
        fotky.push(Fotka {
            meta: apple::metadata(&cesta).unwrap(),
            cesta,
        });
    }
    let mut p = Projekt::novy("Dron", seskup(fotky, 1).0);
    p.stabilizace = Some(jadro::Stabilizace {
        mereni: Some(MereniPohybu {
            pozy: posuny
                .map(|x| Poza::ze_slozek([x as f64 / 200., 0., 0., 0.]))
                .to_vec(),
            ..Default::default()
        }),
        max_priblizeni: 1.,
        dokresleni: true,
        ..Default::default()
    });
    let plan = p.plan_stabilizace().unwrap();
    assert!(plan.okraje[0][0] > 0.);
    let cti = |i| snimek::nacti(&p, i, None).map(Arc::new);
    let stred = cti(2).unwrap();
    let over = |data: &[[f16; 4]]| {
        assert_eq!(data.len(), 320 * 240);
        let mut suma = 0.;
        for (i, b) in data.iter().enumerate() {
            assert!(b[0].to_f32() > 0.);
            if i % 320 < 12 {
                suma += (b[0].to_f32() - stred.data[i][0].to_f32()).powi(2)
            }
        }
        let psnr = -10. * (suma / (12. * 240.)).log10();
        assert!(psnr > 28., "PSNR {psnr}");
    };
    let o = (*cti(0).unwrap()).clone();
    assert_eq!(
        pripravi_zdroj(
            o.clone(),
            Some((&plan, &p.geometrie)),
            (16384, u64::MAX),
            2,
            |_| panic!(),
            None,
            || Ok(())
        )
        .unwrap()
        .1,
        [0; 4]
    );
    assert!(matches!(
        pripravi_zdroj(
            o.clone(),
            Some((&plan, &p.geometrie)),
            (16384, u64::MAX),
            0,
            cti,
            None,
            || Err(Chyba::Zruseno)
        ),
        Err(Chyba::Zruseno)
    ));
    assert!(matches!(
        pripravi_zdroj(
            o.clone(),
            Some((&plan, &p.geometrie)),
            (16384, u64::MAX),
            0,
            |_| Err(Chyba::Zruseno),
            None,
            || Ok(())
        ),
        Err(Chyba::Zruseno)
    ));
    let (_, b, _) = pripravi_zdroj(
        o.clone(),
        Some((&plan, &p.geometrie)),
        (320, u64::MAX),
        0,
        |_| panic!(),
        None,
        || Ok(()),
    )
    .unwrap();
    assert_eq!(b, [0; 4]);
    let prvni = plan.sousede(0, 3)[0].0;
    let dalsi = std::cell::Cell::new(false);
    pripravi_zdroj(
        o.clone(),
        Some((&plan, &p.geometrie)),
        (16384, u64::MAX),
        0,
        |j| {
            if j == prvni {
                return Err("Vadný soused".into());
            }
            dalsi.set(true);
            cti(j)
        },
        None,
        || Ok(()),
    )
    .unwrap();
    assert!(dalsi.get());
    let (bez, _, nouzove) = pripravi_zdroj(
        o.clone(),
        Some((&plan, &p.geometrie)),
        (16384, u64::MAX),
        0,
        |_| Err("Vadný soused".into()),
        None,
        || Ok(()),
    )
    .unwrap();
    assert!(nouzove);
    assert!(bez.data.iter().all(|b| b[0].to_f32() > 0.));
    for n in 1..=2 {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        let (a, b, _) = pool
            .install(|| {
                pripravi_zdroj(
                    o.clone(),
                    Some((&plan, &p.geometrie)),
                    (16384, u64::MAX),
                    0,
                    cti,
                    None,
                    || Ok(()),
                )
            })
            .unwrap();
        assert_eq!(b[0], (plan.okraje[0][0] * 320.).ceil() as u32);
        let data: Vec<_> = a
            .data
            .chunks_exact(a.sirka as usize)
            .skip(b[1] as usize)
            .take(240)
            .flat_map(|r| r[b[0] as usize - 12..][..320].iter().copied())
            .collect();
        over(&data);
    }
    let Ok(m) = Motor::samostatny() else {
        eprintln!("Přeskakuji kontrolu GPU a exportu.");
        return;
    };
    let s = Stroj::novy(m, tmp.path().into(), Box::new(|| {}));
    s.nastav(&p);
    let v = s.verze().unwrap();
    let (z, okraj, _) = v.zdroj_pro(&s, 0, true).unwrap();
    let mut q = v.param(&s, 0, Rezim::Po, None);
    q.okraj = okraj;
    over(&s.0.motor.vykresli_linearne(&z, &q).unwrap().data);
    let cil = tmp.path().join("vysledek.tiff");
    s.uloz_snimek(0, cil.clone());
    let start = Instant::now();
    loop {
        if let Some(u) = s.udalosti().into_iter().next() {
            assert!(matches!(u, Udalost::Exportovano(..)));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10));
    }
    over(&apple::nacti(&cil, None, None).unwrap().data);
    s.ukonci(Duration::from_secs(2));
}

#[test]
fn zmena_zdroju_dopoctu() {
    let f = Fotka {
        cesta: "a.jpg".into(),
        meta: Default::default(),
    };
    let mut a = Projekt::novy("", seskup(vec![f; 4], 1).0);
    let mut b = a.clone();
    b.snimky[0].vynechan = true;
    assert!(stejne_zdroje(&a, &b));
    a.oznac_poskozeny(1, true);
    assert!(!stejne_zdroje(&a, &b));
    for uprav in [
        (|p: &mut Projekt| p.snimky[0].vynechan = true) as fn(&mut Projekt),
        |p| p.deflicker.strihy.push(1),
        |p| {
            p.oznac_poskozeny(2, true);
        },
        |p| {
            p.vloz_dopoctene(0, 1);
        },
        |p| {
            p.vloz_dopoctene(0, 1);
            p.snimky.pop();
        },
    ] {
        let mut b = a.clone();
        uprav(&mut b);
        assert!(!stejne_zdroje(&a, &b));
    }
}
