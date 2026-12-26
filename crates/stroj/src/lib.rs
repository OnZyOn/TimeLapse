//! Úlohy na pozadí, mezipaměť, náhledy, deflicker a export. Rozhraní volá jen tyto funkce
//! z hlavního vlákna, žádná z nich nesmí blokovat déle než několik milisekund.
//!

pub use ::dokresleni::Metoda;
use jadro::*;
use obraz::{Motor, Parametry};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::ram;
#[cfg(unix)]
pub fn ram() -> u64 {
    static RAM: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *RAM.get_or_init(|| {
        let mut bajty = 0u64;
        let mut n = size_of_val(&bajty);
        let r = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&raw mut bajty).cast(),
                &mut n,
                std::ptr::null_mut(),
                0,
            )
        };
        if r == 0 && bajty > 0 { bajty } else { 8 << 30 }
    })
}
fn vlakna_pripravy(bajty: u64) -> usize {
    if bajty <= 8 << 30 {
        3
    } else if bajty <= 16 << 30 {
        5
    } else {
        8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Uloha {
    /// Čtení složky a metadat.
    Import,
    /// Příprava pracovních náhledů na pozadí.
    Nahledy,
    Deflicker,
    /// Měření pohybu kamery.
    Stabilizace,
    Dokresleni,
    Export,
}
#[derive(Clone, Debug)]
pub struct Prubeh {
    pub uloha: Uloha,
    pub hotovo: usize,
    pub celkem: usize,
    /// Česky, třeba „Průchod 2 z 6“.
    pub popis: String,
    pub zacatek: Instant,
}
impl Prubeh {
    pub fn podil(&self) -> f32 {
        self.hotovo as f32 / self.celkem.max(1) as f32
    }
    /// Odhad zbývajícího času, až když je z čeho počítat.
    pub fn zbyva(&self) -> Option<Duration> {
        let t = self.zacatek.elapsed();
        (self.hotovo > 0 && t.as_secs() >= 2)
            .then(|| t.mul_f32((1. - self.podil()).max(0.) / self.podil().max(1e-3)))
    }
}

#[derive(Clone, Debug)]
pub struct Import {
    pub nazev: String,
    pub fotky: Vec<Fotka>,
    pub serie: Option<Serie>,
    pub raw: Option<VolbyRaw>,
    /// Nečitelné soubory s důvodem.
    pub vadne: Vec<(PathBuf, String)>,
    /// Různé rozměry, chybějící EXIF a podobně.
    pub upozorneni: Vec<String>,
}
impl Import {
    /// Založí projekt. `delka_hdr` 1 znamená bez HDR. Druhá hodnota jsou fotografie z neúplné série.
    pub fn projekt(self, delka_hdr: usize) -> (Projekt, Vec<Fotka>) {
        let (snimky, zbytek) = seskup(self.fotky, delka_hdr);
        let mut p = Projekt::novy(self.nazev, snimky);
        p.raw = self.raw;
        (p, zbytek)
    }
}

/// Křivky jasu v EV, jedna hodnota na snímek. NaN znamená dosud nezměřeno.
#[derive(Clone, Debug, Default)]
pub struct Krivky {
    /// Po úpravách, před korekcí.
    pub puvodni: Vec<f32>,
    /// Podíl přepalů v měřené oblasti.
    pub prepaly: Vec<f32>,
    pub cil: Vec<f32>,
    pub po: Vec<f32>,
    pub skoky: Vec<usize>,
    pub nejiste: Vec<usize>,
}

pub use deflicker::MaskaNebe;

/// Výsledek hledání společné masky pro měření blikání.
#[derive(Clone, Debug)]
pub enum StavNebe {
    HledaSe,
    /// Mřížka vah v prostoru měřeného obrazu po ořezu, bez stabilizace.
    Nalezena(Arc<MaskaNebe>),
    Nenalezena,
}

#[derive(Clone, Debug)]
pub enum Udalost {
    Importovano(Import),
    /// Hotový deflicker. Rozhraní korekce zapíše do projektu.
    Deflicker {
        korekce: Vec<Korekce>,
        rms: f64,
        pruchody: u8,
    },
    /// Hotové měření pohybu. Rozhraní ho zapíše do projektu.
    Stabilizace(jadro::MereniPohybu),
    Exportovano(PathBuf, Vec<usize>),
    Upozorneni(String),
    Zruseno(Uloha),
    Chyba {
        uloha: Uloha,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum StavSnimku {
    Ceka,
    Pripraven,
    Vadny(String),
}

/// Zmenšenina v sRGB, RGBA.
#[derive(Clone, Debug)]
pub struct Maly {
    pub sirka: u32,
    pub vyska: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rezim {
    /// Bez úprav a korekcí, jen geometrie.
    Pred,
    /// Jen ořez v souřadnicích otočené fotografie, bez vyrovnání.
    PredOrez,
    Po,
    /// S úpravami, bez ořezu. Pro nástroj Ořez.
    BezOrezu,
}
pub struct Nahled {
    /// Rgba8Unorm s hodnotami sRGB.
    pub textura: wgpu::Texture,
    pub sirka: u32,
    pub vyska: u32,
    /// Ostrá verze je ještě na cestě, rozhraní se má zeptat znovu.
    pub docasny: bool,
}

#[derive(Clone)]
pub struct Stroj(Arc<Vnitrek>);
struct Vnitrek {
    limity: (u32, u64),
    motor: Motor,
    stav: Mutex<Stav>,
    exporty: PathBuf,
    disk: mezipamet::Disk,
    fronta: Mutex<nahledy::Fronta>,
    bazen: rayon::ThreadPool,
    viditelne: rayon::ThreadPool,
    miniatury: rayon::ThreadPool,
    predem: rayon::ThreadPool,
    rizeni: Arc<Rizeni>,
    budik: std::sync::mpsc::SyncSender<()>,
}
mod dokresleni;
pub use uloha_stabilizace::StavDokresleni;
mod export;
mod mezipamet;
mod nahledy;
mod snimek;
mod ukazka;
mod uloha_deflicker;
mod uloha_stabilizace;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
pub use ukazka::ukazka;
fn zam<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
#[derive(Default)]
struct Stav {
    v: Option<Verze>,
    generace: u64,
    uceni_pozastaveno: bool,
    bezi: HashMap<Uloha, (Arc<AtomicBool>, Prubeh)>,
    udalosti: Vec<Udalost>,
    podezrele: HashMap<Uloha, Vec<usize>>,
}
impl Stav {
    fn zastav_uceni(&mut self, rucne: bool) {
        if let Some((stop, _)) = self.bezi.get(&Uloha::Dokresleni) {
            self.uceni_pozastaveno |= rucne;
            stop.store(true, Relaxed);
        }
    }

    fn nove_mereni(&mut self) {
        self.uceni_pozastaveno = false;
        self.zastav_uceni(false);
        self.udalosti.retain(|e| {
            !matches!(
                e,
                Udalost::Stabilizace(_)
                    | Udalost::Zruseno(Uloha::Stabilizace)
                    | Udalost::Chyba {
                        uloha: Uloha::Stabilizace,
                        ..
                    }
            )
        });
    }

    fn oznam(&mut self, udalost: Udalost) {
        if matches!(
            udalost,
            Udalost::Chyba {
                uloha: Uloha::Dokresleni,
                ..
            }
        ) {
            self.uceni_pozastaveno = true;
        }
        self.udalosti.push(udalost);
    }

    fn zrus_stabilizaci(&mut self, p: &Projekt) {
        let dokresleni = |p: &Projekt| p.stabilizace.as_ref().is_some_and(|s| s.dokresleni);
        if self
            .v
            .as_ref()
            .is_some_and(|v| dokresleni(&v.p) != dokresleni(p))
        {
            self.uceni_pozastaveno = false;
        }
        if !p
            .stabilizace
            .as_ref()
            .is_some_and(|s| s.zapnuto && s.dokresleni)
        {
            self.zastav_uceni(false);
        }
        if self.v.as_ref().is_some_and(|v| {
            stejne_snimky(&v.p.snimky, &p.snimky) && v.p.deflicker.strihy == p.deflicker.strihy
        }) {
            return;
        }
        if let Some((stop, _)) = self.bezi.get(&Uloha::Stabilizace) {
            stop.store(true, Relaxed);
        }
        for u in &mut self.udalosti {
            if matches!(u, Udalost::Stabilizace(_)) {
                *u = Udalost::Zruseno(Uloha::Stabilizace);
            }
        }
    }

    fn zrus_deflicker(&mut self) {
        if let Some((stop, _)) = self.bezi.get(&Uloha::Deflicker) {
            stop.store(true, Relaxed);
        }
        // Výpočet mohl skončit těsně před změnou, ještě před převzetím události.
        for u in &mut self.udalosti {
            if matches!(u, Udalost::Deflicker { .. }) {
                *u = Udalost::Zruseno(Uloha::Deflicker);
            }
        }
    }
}
#[derive(Clone)]
struct Verze {
    p: Arc<Projekt>,
    data: Arc<nahledy::Data>,
    rev: u64,
    nebe: Arc<uloha_deflicker::Nebe>,
    mereni: Arc<std::sync::OnceLock<uloha_deflicker::Zmereno>>,
    plan: Option<Arc<jadro::Plan>>,
    rev_zdroje: u64,
    sit: Arc<uloha_stabilizace::Model>,
    potreba: Arc<std::sync::OnceLock<bool>>,
}
#[derive(Clone)]
struct Prace {
    s: Stroj,
    u: Uloha,
    gen_id: u64,
    stop: Arc<AtomicBool>,
    v: Option<Verze>,
}
// Vlákno Rayonu může během install v jiném fondu převzít další úlohu
// a zdržet tak odevzdání výsledku až do jejího konce.
#[derive(Default)]
struct Rizeni {
    pocet: Mutex<usize>,
    hotovo: std::sync::Condvar,
}
struct Dohled(Arc<Rizeni>);
impl Drop for Dohled {
    fn drop(&mut self) {
        let mut n = zam(&self.0.pocet);
        *n -= 1;
        if *n == 0 {
            self.0.hotovo.notify_all();
        }
    }
}
impl Rizeni {
    fn spawn(&self, f: impl FnOnce() + Send + 'static) {
        vlakno("Měření", f).expect("Nelze založit vlákno měření");
    }
    fn sleduj(self: &Arc<Self>) -> Dohled {
        *zam(&self.pocet) += 1;
        Dohled(self.clone())
    }
    fn pockej(&self, nejdele: Duration) {
        drop(
            self.hotovo
                .wait_timeout_while(zam(&self.pocet), nejdele, |n| *n != 0),
        );
    }
}
fn vlakno(jmeno: &str, f: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    thread::Builder::new().name(jmeno.into()).spawn(f).map(drop)
}
impl Stroj {
    /// `probud` se volá z libovolného vlákna, když má rozhraní co překreslit.
    pub fn novy(motor: Motor, _mezipamet: PathBuf, probud: Box<dyn Fn() + Send + Sync>) -> Self {
        Self::s_limity(motor, _mezipamet, probud, (8192, 256 << 20))
    }
    /// Přečte složky a soubory na pozadí. Výsledek přijde jako `Udalost::Importovano`.
    pub fn importuj(&self, cesty: Vec<PathBuf>) {
        self.spust(Uloha::Import, move |u| u.import(cesty))
    }
    /// Volá se po otevření projektu a po každé jeho změně. Sám pozná, co se musí přepočítat.
    pub fn nastav(&self, p: &Projekt) {
        self.zmena(p)
    }
    pub fn plan_stabilizace(&self, p: &Projekt) -> Option<Plan> {
        dokresleni::plan_pro_gpu(p, self.0.limity)
    }
    pub fn zavri(&self) {
        self.zavreni(false)
    }
    /// Zruší práci a počká na úklid i u úloh nahrazených novějším zadáním.
    pub fn ukonci(&self, nejdele: Duration) {
        let zacatek = Instant::now();
        self.zavreni(false);
        self.0
            .rizeni
            .pockej(nejdele.saturating_sub(zacatek.elapsed()));
    }
    pub fn udalosti(&self) -> Vec<Udalost> {
        std::mem::take(&mut zam(&self.0.stav).udalosti)
    }
    /// Snímky, které při měření vypadaly poškozené. Ptát se po události
    /// `Deflicker` nebo `Stabilizace`, u `Nahledy` po doběhnutí úlohy.
    /// Výsledek se zapíše `Projekt::nastav_podezrele`.
    pub fn vezmi_podezrele(&self, u: Uloha) -> Option<Vec<usize>> {
        zam(&self.0.stav).podezrele.remove(&u)
    }
    /// Běžící úlohy.
    pub fn prubeh(&self) -> Vec<Prubeh> {
        zam(&self.0.stav)
            .bezi
            .values()
            .map(|b| b.1.clone())
            .collect()
    }
    pub fn zrus(&self, u: Uloha) {
        if u == Uloha::Dokresleni {
            zam(&self.0.stav).zastav_uceni(true);
        } else {
            self.stop(u)
        }
    }
    pub fn stav(&self, _i: usize) -> StavSnimku {
        self.verze()
            .and_then(|v| zam(&v.data.ram).stav.get(_i).cloned())
            .unwrap_or(StavSnimku::Ceka)
    }
    /// Zmenšenina do filmového pásu, delší strana kolem 240 bodů. Chybějící se začne připravovat.
    pub fn maly(&self, i: usize) -> Option<Arc<Maly>> {
        self.miniatura(i)
    }
    /// Náhled snímku podle současného projektu, nejvýš `max` bodů na delší straně.
    /// Hned vrátí nejlepší dostupnou verzi, ostřejší připraví na pozadí.
    pub fn nahled(&self, i: usize, rezim: Rezim, max: u32) -> Option<Nahled> {
        self.zobraz(i, rezim, max, false)
    }
    /// Aktuální vykreslený snímek bez dočasných náhrad.
    /// Při přehrávání zmenší obraz tak, aby stačila data připravená dopředu.
    pub fn nahled_pro_porovnani(
        &self,
        i: usize,
        rezim: Rezim,
        max: u32,
        hraje: bool,
    ) -> Option<Nahled> {
        let max = if hraje {
            max.min(self.verze()?.max_plynule(i))
        } else {
            max
        };
        self.zobraz(i, rezim, max, true)
    }
    /// Histogram R, G, B a jasu upraveného snímku.
    pub fn histogram(&self, i: usize) -> Option<Arc<[[u32; 256]; 4]>> {
        self.hist(i)
    }
    /// Vrací stav hledání, pokud je měření oblohy zapnuté.
    pub fn stav_nebe(&self) -> Option<StavNebe> {
        let v = self.verze()?;
        v.p.deflicker.nebe.then(|| v.nebe.stav())
    }

    pub fn krivky(&self) -> Arc<Krivky> {
        self.verze()
            .map(|v| zam(&v.data.ram).krivky.clone())
            .unwrap_or_default()
    }
    /// Spustí měření, vyrovnání skoků a opakované průchody. Výsledek přijde jako událost.
    pub fn deflickeruj(&self) {
        self.spust(Uloha::Deflicker, |u| u.vyrovnej())
    }
    /// Změří pohyb kamery podle `Projekt::stabilizace`. Výsledek přijde jako událost.
    pub fn zmer_pohyb(&self) {
        self.spust(Uloha::Stabilizace, Prace::zmer_pohyb)
    }
    /// Exportuje do souboru videa, nebo do nové složky u JPG a TIFF. Existující cíl nepřepíše.
    /// Úsek používá indexy projektu před vynecháním snímků.
    pub fn exportuj(&self, _cil: PathBuf, usek: Option<std::ops::Range<usize>>) {
        self.spust(Uloha::Export, move |u| {
            u.export(_cil, None, usek, &[], None)
        })
    }
    pub fn exportuj_s_nastavenim(
        &self,
        cil: PathBuf,
        usek: Option<std::ops::Range<usize>>,
        nastaveni: NastaveniExportu,
    ) {
        self.spust(Uloha::Export, move |u| {
            u.export(cil, None, usek, &[], Some(nastaveni))
        })
    }
    /// Uloží jediný snímek, i sloučené HDR, v plném rozlišení jako JPG nebo TIFF podle přípony.
    /// Po potvrzení v dialogu nahradí existující cíl kromě zdrojových fotek.
    pub fn uloz_snimek(&self, _i: usize, _cil: PathBuf) {
        self.uloz_snimek_se_zbytkem(_i, _cil, Vec::new());
    }
    pub fn uloz_snimek_se_zbytkem(&self, i: usize, cil: PathBuf, zbytek: Vec<PathBuf>) {
        self.spust(Uloha::Export, move |u| {
            u.export(cil, Some(i), None, &zbytek, None)
        })
    }
    /// Rozměry výsledku pro dané nastavení exportu.
    pub fn rozmery_exportu(&self, n: &NastaveniExportu) -> Option<(u32, u32)> {
        export::rozmery(&self.verze()?.p, n)
    }
    /// Podklady pro asistenta: přehled a nejvýš osm zmenšených JPG bez metadat. Smí běžet na pozadí,
    /// proto se volá z pracovního vlákna.
    #[allow(clippy::type_complexity)]
    pub fn podklady(
        &self,
        s_nahledy: bool,
        oznacene: &[usize],
    ) -> Vysledek<(asistent::Prehled, Vec<(usize, Vec<u8>)>)> {
        self.prehled(s_nahledy, oznacene)
    }
    /// Navrhne nejvýš `pocet` klíčů podle změn jasu, vždy s prvním a posledním snímkem.
    pub fn navrhni_klice(&self, pocet: usize) -> Vec<usize> {
        uloha_deflicker::klice(&self.krivky().cil, pocet)
    }
    /// Velikost mezipaměti v bajtech.
    pub fn velikost_mezipameti(&self) -> u64 {
        self.0.disk.bajty.load(Relaxed)
    }
    pub fn vymaz_mezipamet(&self) {
        self.uklid(true)
    }
}

fn hlidej<T>(f: impl FnOnce() -> Vysledek<T>) -> Vysledek<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(jadro::t!(
            "Neočekávaná chyba pracovního vlákna.",
            "Unexpected worker thread error."
        )
        .into())
    })
}
impl Stroj {
    pub fn s_limity(
        motor: Motor,
        cesta: PathBuf,
        probud: Box<dyn Fn() + Send + Sync>,
        limity: (u32, u64),
    ) -> Self {
        let (budik, rx) = std::sync::mpsc::sync_channel(1);
        thread::spawn(move || {
            while rx.recv().is_ok() {
                let _ = hlidej(|| {
                    probud();
                    Ok(())
                });
                thread::sleep(Duration::from_millis(16))
            }
        });
        let pool = |n| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .expect("Nelze založit pracovní vlákna")
        };
        let exporty = cesta.join("exporty");
        let uklid = exporty.clone();
        thread::spawn(move || export::uklid(&uklid));
        let s = Self(Arc::new(Vnitrek {
            limity,
            exporty,
            motor,
            stav: Mutex::default(),
            disk: mezipamet::Disk::novy(cesta),
            fronta: Mutex::default(),
            bazen: pool(vlakna_pripravy(ram())),
            viditelne: pool(2),
            miniatury: pool(1),
            predem: pool(1),
            rizeni: Arc::default(),
            budik,
        }));
        s.uklid(false);
        s
    }
    fn bud(&self) {
        let _ = self.0.budik.try_send(());
    }
    fn verze(&self) -> Option<Verze> {
        zam(&self.0.stav).v.clone()
    }
    fn zavreni(&self, zmena: bool) {
        let mut s = zam(&self.0.stav);
        let zrusene: Vec<_> = [Uloha::Deflicker, Uloha::Stabilizace]
            .into_iter()
            .filter(|u| {
                zmena
                    && (s.bezi.contains_key(u)
                        || s.udalosti.iter().any(|e| {
                            matches!(
                                (u, e),
                                (Uloha::Deflicker, Udalost::Deflicker { .. })
                                    | (Uloha::Stabilizace, Udalost::Stabilizace(_))
                            )
                        }))
            })
            .collect();
        s.uceni_pozastaveno = false;
        s.podezrele.clear();
        s.generace += 1;
        for (b, _) in s.bezi.values() {
            b.store(true, Relaxed)
        }
        // Export, který zastavila jen změna zdrojů, ještě řekne, jak dopadl:
        // soubor mohl vzniknout dřív, než si všiml zastavení.
        s.bezi.retain(|u, _| zmena && *u == Uloha::Export);
        s.udalosti.retain(|e| {
            zmena
                && matches!(
                    e,
                    Udalost::Exportovano(..)
                        | Udalost::Chyba {
                            uloha: Uloha::Export,
                            ..
                        }
                )
        });
        if !zrusene.is_empty() {
            s.udalosti.extend(zrusene.into_iter().map(Udalost::Zruseno));
            self.bud();
        }
        let stare = s.v.take();
        drop(s);
        *zam(&self.0.fronta) = Default::default();
        if let Some(stare) = stare {
            let _ = vlakno("Uvolnění projektu", move || drop(stare));
        }
    }
    fn stop(&self, u: Uloha) {
        if u == Uloha::Nahledy
            && let Some(v) = self.verze()
        {
            v.data.mereni.fetch_add(1, Relaxed);
        }
        if let Some((b, _)) = zam(&self.0.stav).bezi.get(&u) {
            b.store(true, Relaxed)
        }
    }
    fn zacni(&self, u: Uloha) -> Prace {
        let mut s = zam(&self.0.stav);
        if u == Uloha::Export
            && let Some(v) = &s.v
        {
            zam(&v.data.ram).export(true);
        }
        if u == Uloha::Deflicker {
            // Zrušení předchozího výpočtu už nesmí ukončit nově zadaný.
            s.udalosti
                .retain(|e| !matches!(e, Udalost::Zruseno(Uloha::Deflicker)));
        }
        if u == Uloha::Stabilizace {
            s.nove_mereni();
        }
        s.podezrele.remove(&u);
        let stop = Arc::new(AtomicBool::new(false));
        if let Some((b, _)) = s.bezi.insert(
            u,
            (
                stop.clone(),
                Prubeh {
                    uloha: u,
                    hotovo: 0,
                    celkem: 1,
                    popis: jadro::t!("Příprava", "Preparing").into(),
                    zacatek: Instant::now(),
                },
            ),
        ) {
            b.store(true, Relaxed)
        }
        Prace {
            s: self.clone(),
            u,
            gen_id: s.generace,
            stop,
            v: s.v.clone(),
        }
    }
    fn spust(&self, u: Uloha, f: impl FnOnce(&Prace) -> Vysledek<Udalost> + Send + 'static) {
        self.spust_volitelne(u, move |pr| f(pr).map(Some))
    }
    fn spust_volitelne(
        &self,
        u: Uloha,
        f: impl FnOnce(&Prace) -> Vysledek<Option<Udalost>> + Send + 'static,
    ) {
        let dohled = self.0.rizeni.sleduj();
        let pr = self.zacni(u);
        let zaloha = pr.clone();
        if let Err(e) = vlakno(&format!("{u:?}"), move || {
            let _dohled = dohled;
            let r = hlidej(|| {
                pr.over()?;
                let _cinnost = matches!(
                    u,
                    Uloha::Export | Uloha::Deflicker | Uloha::Stabilizace | Uloha::Dokresleni
                )
                .then(apple::zacni_cinnost);
                f(&pr)
            });
            pr.konec(r)
        }) {
            zaloha.konec(Err(e.into()));
        }
    }
}
impl Prace {
    fn over(&self) -> Vysledek<()> {
        if self.stop.load(Relaxed) {
            Err(Chyba::Zruseno)
        } else {
            Ok(())
        }
    }
    fn projekt(&self) -> Vysledek<&Verze> {
        self.v
            .as_ref()
            .ok_or(jadro::t!("Není otevřený projekt.", "No project is open.").into())
    }
    fn zmen(&self, f: impl FnOnce(&mut Stav)) {
        let mut s = zam(&self.s.0.stav);
        if (s.generace == self.gen_id || self.u == Uloha::Export)
            && s.bezi
                .get(&self.u)
                .is_some_and(|x| Arc::ptr_eq(&x.0, &self.stop))
        {
            f(&mut s);
            self.s.bud()
        }
    }
    fn postup(&self, i: usize, n: usize, text: &str) {
        self.zmen(|s| {
            if let Some((_, p)) = s.bezi.get_mut(&self.u) {
                if p.popis != text {
                    p.zacatek = Instant::now();
                    p.popis = text.into();
                    p.hotovo = 0
                }
                p.hotovo = p.hotovo.max(i);
                p.celkem = n;
            }
        })
    }
    /// Poškozené fotky hledá ve vzorcích, které po měření zůstaly, bez dalšího čtení.
    fn hledej_poskozene(&self, v: &Verze) {
        let vzorky = zam(&v.data.ram).vzorky.clone();
        let otisky: Vec<_> = vzorky
            .iter()
            .zip(&v.p.snimky)
            .map(|(o, s)| {
                o.as_ref()
                    .filter(|_| !s.vynechan && s.dopocet.is_none())
                    .map(|o| otisk(&o.obraz()))
            })
            .collect();
        let podezrele = poskozene(&otisky);
        self.zmen(|s| {
            s.podezrele.insert(self.u, podezrele);
        });
    }
    fn konec(&self, r: Vysledek<Option<Udalost>>) {
        if matches!(self.u, Uloha::Nahledy | Uloha::Export) {
            apple::uvolni();
        }
        self.zmen(|s| {
            let zmenene_zdroje = self.u == Uloha::Export && s.generace != self.gen_id;
            s.bezi.remove(&self.u);
            if self.u == Uloha::Export
                && let Some(v) = &self.v
            {
                zam(&v.data.ram).export(false);
            }
            let udalost = match r {
                Ok(Some(u @ Udalost::Exportovano(..))) => u,
                _ if zmenene_zdroje => Udalost::Chyba {
                    uloha: self.u,
                    text: jadro::t!(
                        "Export se zrušil, protože se změnily zdrojové snímky. Spusťte ho znovu.",
                        "Export was canceled because the source frames changed. Start it again."
                    )
                    .into(),
                },
                _ if self.stop.load(Relaxed) => Udalost::Zruseno(self.u),
                Ok(Some(u)) => u,
                Ok(None) => return,
                Err(Chyba::Zruseno) => Udalost::Zruseno(self.u),
                Err(e) => Udalost::Chyba {
                    uloha: self.u,
                    text: e.to_string(),
                },
            };
            s.oznam(udalost)
        })
    }
}
#[cfg(test)]
mod testy;

#[test]
fn rizeni_mimo_rayon() {
    let (tx, rx) = std::sync::mpsc::channel();
    Rizeni::default().spawn(move || {
        tx.send((
            rayon::current_thread_index(),
            thread::current().name().is_some(),
        ))
        .unwrap();
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(3)).unwrap(),
        (None, true)
    );
}

#[test]
fn cekani_na_uklid_nahrazene_ulohy() {
    let r = Arc::new(Rizeni::default());
    let prvni = r.sleduj();
    let druha = r.sleduj();
    drop(druha);
    r.pockej(Duration::ZERO);
    let tmp = tempfile::tempdir().unwrap();
    let cesta = tmp.path().to_owned();
    vlakno("Úklid", move || {
        thread::sleep(Duration::from_millis(30));
        drop(tmp);
        drop(prvni);
    })
    .unwrap();
    r.pockej(Duration::from_secs(3));
    assert!(!cesta.exists());
}

#[test]
fn zmena_rusi_i_neprevzate_korekce() {
    let mut stav = Stav::default();
    let stop = Arc::new(AtomicBool::new(false));
    stav.bezi.insert(
        Uloha::Deflicker,
        (
            stop.clone(),
            Prubeh {
                uloha: Uloha::Deflicker,
                hotovo: 0,
                celkem: 1,
                popis: String::new(),
                zacatek: Instant::now(),
            },
        ),
    );
    stav.udalosti.push(Udalost::Deflicker {
        korekce: vec![],
        rms: 0.,
        pruchody: 1,
    });
    stav.zrus_deflicker();
    assert!(stop.load(Relaxed));
    assert!(matches!(
        stav.udalosti.as_slice(),
        [Udalost::Zruseno(Uloha::Deflicker)]
    ));
}

#[test]
fn ukonceni_ceka_na_zrusene_prace() {
    let Ok(motor) = Motor::samostatny() else {
        return;
    };
    let d = tempfile::tempdir().unwrap();
    let s = Stroj::novy(motor, d.path().into(), Box::new(|| {}));
    let (tx, rx) = std::sync::mpsc::channel();
    for u in [Uloha::Import, Uloha::Export, Uloha::Deflicker] {
        let tmp = tempfile::tempdir_in(d.path()).unwrap();
        let tx = tx.clone();
        s.spust(u, move |pr| {
            tx.send(tmp.path().to_owned()).unwrap();
            let zacatek = Instant::now();
            while pr.over().is_ok() && zacatek.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(20));
            drop(tmp);
            Err(Chyba::Zruseno)
        });
    }
    let cesty: Vec<_> = (0..3)
        .map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap())
        .collect();
    s.ukonci(Duration::from_secs(2));
    assert!(cesty.iter().all(|c| !c.exists()));
    assert!(s.prubeh().is_empty());
}

#[test]
fn zmena_zdroju_neztrati_vysledek_exportu() {
    let Ok(motor) = Motor::samostatny() else {
        return eprintln!("Přeskakuji, chybí grafická karta.");
    };
    let s = Stroj::novy(motor, PathBuf::new(), Box::new(|| {}));
    let hotovo = || Ok(Some(Udalost::Exportovano("a.mp4".into(), vec![])));
    // Doběhl před změnou, ale aplikace si událost ještě nepřevzala.
    s.zacni(Uloha::Export).konec(hotovo());
    s.zavreni(true);
    assert!(matches!(s.udalosti()[..], [Udalost::Exportovano(..)]));
    // Soubor vznikl, až když se zdroje změnily.
    let pr = s.zacni(Uloha::Export);
    s.zavreni(true);
    pr.konec(hotovo());
    assert!(matches!(s.udalosti()[..], [Udalost::Exportovano(..)]));
    // Skutečně zrušený export řekne proč.
    let pr = s.zacni(Uloha::Export);
    s.zavreni(true);
    assert!(pr.over().is_err());
    pr.konec(Err(Chyba::Zruseno));
    assert!(matches!(
        s.udalosti()[..],
        [Udalost::Chyba {
            uloha: Uloha::Export,
            ..
        }]
    ));
    assert!(s.prubeh().is_empty());
    // Zavřený projekt už o svém exportu nehlásí nic.
    let pr = s.zacni(Uloha::Export);
    s.zavri();
    pr.konec(hotovo());
    assert!(s.udalosti().is_empty());
}
