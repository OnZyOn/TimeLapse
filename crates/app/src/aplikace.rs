//! Stav aplikace, události stroje, klávesy a rozložení okna.
use crate::dialogy::Dialog;
use crate::ikony::{self, Ikona};
use crate::panely::asistent::Asist;
use crate::panely::auto::Faze;
use crate::prace::{Potvrzeni, Prace, Ukladac, Umi, Zapis};
use crate::prvky::*;
use crate::soubory::*;
use crate::vyber::Vyber;
use crate::vzhled::*;
use eframe::egui::{
    self, Align2, Color32, Key, Modifiers, Panel, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use eframe::egui_wgpu::RenderState;
use jadro::*;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use stroj::{Prubeh, Stroj, Udalost, Uloha};

pub const REPOZITAR: &str = "OnZyOn/TimeLapse";
pub const VERZE: &str = env!("CARGO_PKG_VERSION");
/// Místo pro ovládací tlačítka okna vlevo nahoře.
const SEMAFOR: f32 = 84.;
fn prekresli_prubeh(ctx: &egui::Context, omezit: bool, sekundy: f32) {
    ctx.request_repaint_after_secs(if omezit { 0.33 } else { sekundy });
}

#[test]
fn prubeh_na_cpu_neblokuje_vstup() {
    let ctx = egui::Context::default();
    for _ in 0..3 {
        ctx.run_pass(Default::default(), |_| {})
            .drop_without_applying_deltas();
    }
    let vystup = ctx.run_pass(Default::default(), |ctx| {
        for s in [0., 0.1, 0.2] {
            prekresli_prubeh(ctx, true, s);
        }
    });
    let cekani = vystup.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!((0.25..0.5).contains(&cekani.as_secs_f32()));
    vystup.drop_without_applying_deltas();
    let vystup = ctx.run_pass(Default::default(), |ctx| {
        prekresli_prubeh(ctx, true, 0.);
        ctx.request_repaint();
    });
    assert!(
        vystup.viewport_output[&egui::ViewportId::ROOT]
            .repaint_delay
            .is_zero()
    );
    vystup.drop_without_applying_deltas();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Krok {
    Import,
    Hdr,
    Orez,
    Zachytne,
    Upravy,
    Rozpocet,
    Deflicker,
    Vyrovnani,
    Export,
}
impl Krok {
    pub const VSE: [Self; 9] = [
        Self::Import,
        Self::Hdr,
        Self::Orez,
        Self::Zachytne,
        Self::Upravy,
        Self::Rozpocet,
        Self::Deflicker,
        Self::Vyrovnani,
        Self::Export,
    ];
    pub fn nazev(self) -> &'static str {
        match self {
            Self::Import => jadro::t!("Fotky", "Photos"),
            Self::Hdr => jadro::t!("HDR", "HDR"),
            Self::Orez => jadro::t!("Ořez", "Crop"),
            Self::Zachytne => jadro::t!("Záchytné", "Keyframes"),
            Self::Upravy => jadro::t!("Úpravy", "Edit"),
            Self::Rozpocet => jadro::t!("Rozpočítání", "Blend"),
            Self::Deflicker => jadro::t!("Blikání", "Flicker"),
            Self::Vyrovnani => jadro::t!("Vyrovnání", "Stabilize"),
            Self::Export => jadro::t!("Export", "Export"),
        }
    }
}
/// Prostor mezi ovládáním okna a pěti tlačítky vpravo.
pub fn rozmisteni_kroku(ui: &Ui, r: Rect, viditelne: &[Krok]) -> Vec<Rect> {
    if viditelne.is_empty() {
        return Vec::new();
    }
    let sirky: Vec<f32> = viditelne
        .iter()
        .map(|k| {
            (sirka(ui, k.nazev(), tucne(13.)).max(sirka(ui, k.nazev(), zaklad()))
                + if matches!(k, Krok::Deflicker | Krok::Export) {
                    42.
                } else {
                    22.
                })
            .ceil()
        })
        .collect();
    let sirka = sirky.iter().sum::<f32>();
    let konec = r.right() - 180.;
    let zacatek = r.left() + SEMAFOR;
    let prostor = konec - zacatek;
    let mezer = (sirky.len() - 1).max(1) as f32;
    let mezera = ((prostor - sirka - 112.) / mezer).floor().clamp(0., 20.);
    let celkem = sirka + mezer * mezera;
    let mut x = (r.center().x - celkem / 2.)
        .round()
        .max(zacatek + if prostor - celkem >= 112. { 112. } else { 0. })
        .min(konec - celkem);
    sirky
        .into_iter()
        .map(|w| {
            let c = Rect::from_min_size(pos2(x, r.center().y - 15.), vec2(w, 30.));
            x += w + mezera;
            c
        })
        .collect()
}
fn zmena_dopoctu(a: &Projekt, b: &Projekt) -> bool {
    a.snimky.len() != b.snimky.len()
        || a.snimky
            .iter()
            .zip(&b.snimky)
            .any(|(a, b)| a.dopocet != b.dopocet)
}

fn zmena_nahledu_dopoctu(a: &Projekt, b: &Projekt) -> bool {
    (a.ma_dopocet() || b.ma_dopocet())
        && (!jadro::stejne_snimky(&a.snimky, &b.snimky) || a.deflicker.strihy != b.deflicker.strihy)
}

type StavHistorie = (Projekt, Bok);

/// Historie projektu včetně fotografií z nedokončené série.
#[derive(Default)]
pub struct Historie {
    zpet: Vec<StavHistorie>,
    vpred: Vec<StavHistorie>,
}
#[test]
fn cekajici_premereni_nesmaze_vpred() {
    let stav = |s| (Projekt::novy(s, vec![]), Bok::default());
    let mut h = Historie::default();
    h.zapis(stav("prvni"));
    h.vpred.push(stav("treti"));
    h.zapis_mereni(stav("druhy"), false, true);
    h.zapis_mereni(stav("druhy"), true, false);
    assert!(h.lze_vpred());
    assert_eq!(h.zpet.len(), 1);
    h.zapis_mereni(stav("druhy"), false, false);
    assert!(!h.lze_vpred());
    assert_eq!(h.zpet.len(), 2);
}
#[test]
fn poskozene_az_pri_mereni_pohybu_vrati_fullauto_k_blikani_jen_jednou() {
    let slozka = tempfile::tempdir().unwrap();
    let prostredi = Prostredi {
        data: slozka.path().join("data"),
        mezipamet: slozka.path().join("mezipamet"),
        offline: true,
    };
    let mut h = egui_kittest::Harness::builder()
        .wgpu()
        .build_eframe(|cc| Aplikace::nova(cc, prostredi, Default::default()));
    let a = h.state_mut();
    let fotky = (0..15)
        .map(|i| Fotka {
            cesta: slozka.path().join(format!("{i:02}.jpg")),
            meta: Metadata::default(),
        })
        .collect();
    let mut p = Projekt::novy("Vadná", jadro::seskup(fotky, 1).0);
    p.korekce = vec![Korekce::default(); 15];
    a.otevri_projekt(p, None, Bok::default());
    let mereni = || MereniPohybu {
        pozy: vec![Poza::default(); 15],
        ..Default::default()
    };
    a.panel.auto = crate::panely::auto::FullAuto::test_ceka_na_pohyb();
    a.zmer_pohyb();
    a.zmereny_pohyb = Some(mereni());
    a.zmerene_podezrele = Some(vec![7]);
    a.uloz_zmereny_pohyb();
    assert_eq!(a.panel.auto.faze(), Some(Faze::Blikani));
    let p = a.projekt().unwrap();
    assert_eq!(p.snimky[7].dopocet, Some(jadro::Dopocet::Nahrada));
    assert!(p.korekce.is_empty() && !p.pohyb_zmeren());
    // Druhé kolo ve stejné fázi už nic nenahradí.
    a.panel.auto.test_znovu_ceka_na_pohyb();
    assert!(!a.nahrad_v_auto(Faze::Pohyb, &[3]));
}

#[test]
fn otocky_zustanou_jen_kdyz_obraz_zklidni() {
    let mereni = |x: &[f64]| {
        let poza = |x: f64| Poza {
            x,
            ..Default::default()
        };
        MereniPohybu {
            pozy: x.iter().map(|&x| poza(x)).collect(),
            kroky: std::iter::once(None)
                .chain(x.windows(2).map(|w| Some(poza(w[1] - w[0]))))
                .collect(),
            ..Default::default()
        }
    };
    for (cuka, upraveno) in [(false, false), (true, false), (true, true)] {
        let slozka = tempfile::tempdir().unwrap();
        let prostredi = Prostredi {
            data: slozka.path().join("data"),
            mezipamet: slozka.path().join("mezipamet"),
            offline: true,
        };
        let mut h = egui_kittest::Harness::builder()
            .wgpu()
            .build_eframe(|cc| Aplikace::nova(cc, prostredi, Default::default()));
        let a = h.state_mut();
        let meta = Metadata {
            sirka: 4000,
            vyska: 3000,
            ..Default::default()
        };
        let fotky = (0..15)
            .map(|i| Fotka {
                cesta: slozka.path().join(format!("{i:02}.jpg")),
                meta: meta.clone(),
            })
            .collect();
        let mut p = Projekt::novy("Otočka", jadro::seskup(fotky, 1).0);
        let draha: Vec<_> = (0..15)
            .map(|i| 0.01 * f64::from(i) + if i > 7 { 0.5 } else { 0. })
            .collect();
        let mut s = Stabilizace::default();
        s.nastav_profil(ProfilZaberu::Dron);
        s.mereni = Some(mereni(&draha));
        p.stabilizace = Some(s);
        a.otevri_projekt(p, None, Bok::default());
        let pred = a.projekt().unwrap().clone();
        a.obnov_plan_dronu();
        let mista = a.projekt().unwrap().rychle_otocky();
        assert_eq!(mista.len(), 1);
        a.dopocitej_otocky(&mista);
        let n = a.n();
        assert!(n > 15 && a.meri_pohyb.is_some());
        if upraveno {
            a.uprav(|p| p.nazev = "Můj název".into());
        }
        // Po vložení buď plynulý let, nebo skoky sem a tam.
        let nova: Vec<_> = (0..n)
            .map(|i| 0.04 * i as f64 + if cuka && i % 4 < 2 { 0.9 } else { 0. })
            .collect();
        a.zmereny_pohyb = Some(mereni(&nova));
        a.uloz_zmereny_pohyb();
        if cuka && !upraveno {
            assert!(a.projekt() == Some(&pred));
            assert_eq!(a.otocky_nepomohly, pred.stabilizace.unwrap().mereni);
        } else {
            // Vlastní úpravu uživatele návrat zahodit nesmí.
            assert_eq!(a.n(), n);
            assert!(a.otocky_nepomohly.is_none());
        }
        assert!(a.otocky.is_none());
    }
}
#[test]
fn full_auto_sam_vystrihne_prudkou_otocku() {
    let slozka = tempfile::tempdir().unwrap();
    let prostredi = Prostredi {
        data: slozka.path().join("data"),
        mezipamet: slozka.path().join("mezipamet"),
        offline: true,
    };
    let mut h = egui_kittest::Harness::builder()
        .wgpu()
        .build_eframe(|cc| Aplikace::nova(cc, prostredi, Default::default()));
    let a = h.state_mut();
    let meta = Metadata {
        sirka: 4000,
        vyska: 3000,
        fotoaparat: "DJI".into(),
        ..Default::default()
    };
    let fotky = (0..60)
        .map(|i| Fotka {
            cesta: slozka.path().join(format!("{i:02}.jpg")),
            meta: meta.clone(),
        })
        .collect();
    a.otevri_projekt(
        Projekt::novy("Otočka", jadro::seskup(fotky, 1).0),
        None,
        Bok::default(),
    );
    a.panel.auto = crate::panely::auto::FullAuto::test_ceka_na_pohyb();
    a.zmer_pohyb();
    let poza = |x: f64| Poza {
        x,
        ..Default::default()
    };
    let draha: Vec<_> = (0..60)
        .map(|i| 0.01 * f64::from(i) + 0.6 * f64::from((i - 29).clamp(0, 4)))
        .collect();
    a.zmereny_pohyb = Some(MereniPohybu {
        pozy: draha.iter().map(|&x| poza(x)).collect(),
        kroky: std::iter::once(None)
            .chain(draha.windows(2).map(|w| Some(poza(w[1] - w[0]))))
            .collect(),
        ..Default::default()
    });
    a.uloz_zmereny_pohyb();
    let p = a.projekt().unwrap();
    let vynechane: Vec<_> = (0..60).filter(|&i| p.snimky[i].vynechan).collect();
    assert_eq!(vynechane, [30, 31, 32]);
    assert!(p.velke_otocky().is_empty());
    assert_eq!(a.panel.auto.faze(), Some(Faze::Porovnani));
    assert!(a.panel.auto.bezi());
    assert!(
        a.hlasky
            .iter()
            .any(|h| h.text.starts_with("Vystřihl jsem 3"))
    );
    a.zpet(false);
    let p = a.projekt().unwrap();
    assert!(p.stabilizace.is_none() && p.snimky.iter().all(|s| !s.vynechan));
}
#[test]
fn vitr_se_premeri_jednou_a_vrati_jednim_krokem() {
    for auto in [false, true] {
        let slozka = tempfile::tempdir().unwrap();
        let prostredi = Prostredi {
            data: slozka.path().join("data"),
            mezipamet: slozka.path().join("mezipamet"),
            offline: true,
        };
        let mut h = egui_kittest::Harness::builder()
            .wgpu()
            .build_eframe(|cc| Aplikace::nova(cc, prostredi, Default::default()));
        let a = h.state_mut();
        let fotka = Fotka {
            cesta: slozka.path().join("snimek.jpg"),
            meta: Metadata {
                sirka: 4000,
                vyska: 3000,
                ..Default::default()
            },
        };
        let snimky = (0..5)
            .map(|_| Snimek {
                fotky: vec![fotka.clone()],
                reference: 0,
                vynechan: false,
                jen_reference: false,
                dopocet: None,
                podezrely: None,
            })
            .collect();
        let mut p = Projekt::novy("Vítr", snimky);
        if auto {
            let mut s = Stabilizace::default();
            s.nastav_profil(ProfilZaberu::StativVitr);
            s.mereni = Some(MereniPohybu {
                pozy: vec![Poza::default(); 5],
                ..Default::default()
            });
            p.stabilizace = Some(s);
        }
        let pred = p.stabilizace.clone();
        a.otevri_projekt(p, None, Bok::default());
        if auto {
            a.panel.auto = crate::panely::auto::FullAuto::test_ceka_na_pohyb();
        }
        a.zmer_pohyb();
        assert_ne!(
            a.meri_pohyb.as_ref().unwrap().profil,
            Some(ProfilZaberu::StativVitr)
        );
        let posun = Poza {
            x: 0.003,
            ..Default::default()
        };
        let zpet = Poza {
            x: -posun.x,
            ..Default::default()
        };
        a.zmereny_pohyb = Some(MereniPohybu {
            pozy: vec![
                Poza::default(),
                posun,
                Poza::default(),
                posun,
                Poza::default(),
            ],
            kroky: vec![None, Some(posun), Some(zpet), Some(posun), Some(zpet)],
            ..Default::default()
        });
        a.uloz_zmereny_pohyb();
        assert_eq!(a.projekt().unwrap().stabilizace, pred);
        assert!(!a.otevreny.as_ref().unwrap().historie.lze_zpet());
        assert_eq!(
            a.meri_pohyb.as_ref().unwrap().profil,
            Some(ProfilZaberu::StativVitr)
        );
        if auto {
            assert!(a.panel.auto.ceka(Faze::Pohyb));
        }

        // Klidný druhý výsledek už nesmí změnit jednou zvolený profil.
        let m = MereniPohybu {
            pozy: vec![Poza::default(); 5],
            kroky: vec![
                None,
                Some(Poza::default()),
                Some(Poza::default()),
                Some(Poza::default()),
                Some(Poza::default()),
            ],
            ..Default::default()
        };
        a.zmereny_pohyb = Some(m.clone());
        a.uloz_zmereny_pohyb();
        assert!(a.meri_pohyb.is_none());
        let s = a.projekt().unwrap().stabilizace.as_ref().unwrap();
        assert_eq!(s.profil, Some(ProfilZaberu::StativVitr));
        assert_eq!(s.mereni, Some(m));
        if auto {
            assert_eq!(a.panel.auto.faze(), Some(Faze::Porovnani));
        }
        a.zpet(false);
        assert_eq!(a.projekt().unwrap().stabilizace, pred);
        assert!(!a.otevreny.as_ref().unwrap().historie.lze_zpet());
        a.zpet(true);
        assert!(a.projekt().unwrap().pohyb_zmeren());
    }
}

impl Historie {
    fn zapis_mereni(&mut self, pred: StavHistorie, automaticke: bool, obnov: bool) {
        // Export může zahájit čekající přeměření ještě před dalším průchodem UI.
        if !automaticke && !obnov {
            self.zapis(pred);
        }
    }

    /// Starší stavy o nálezu ještě nevědí, krok zpět by nabídku ztratil.
    fn dopln_podezrele(&mut self, p: &Projekt, indexy: &[usize]) {
        for (q, _) in self.zpet.iter_mut().chain(&mut self.vpred) {
            if crate::panely::stejne_skupiny(q, p) {
                for &i in indexy {
                    if let Some(s) = q.snimky.get_mut(i) {
                        s.podezrely.get_or_insert(true);
                    }
                }
            }
        }
    }

    fn zapis(&mut self, pred: StavHistorie) {
        self.vpred.clear();
        if self.zpet.last() != Some(&pred) {
            self.zpet.push(pred);
        }
        if self.zpet.len() > 100 {
            self.zpet.remove(0);
        }
    }
    pub fn lze_zpet(&self) -> bool {
        !self.zpet.is_empty()
    }
    pub fn lze_vpred(&self) -> bool {
        !self.vpred.is_empty()
    }
}

struct Otocky {
    /// Počet snímků, měření a neklid obrazu před vložením.
    n: usize,
    mereni: jadro::MereniPohybu,
    pred: f32,
    po_vlozeni: Box<Projekt>,
}

/// Otevřený projekt a vše, co se k němu váže.
pub struct Otevreny {
    pub p: Projekt,
    pub historie: Historie,
    /// Složka .timelapse zvolená uživatelem. Dokud chybí, ukládá se mezi rozpracované.
    pub cesta: Option<PathBuf>,
    pub rozpracovana: PathBuf,
    pub revize: u64,
    pub zapsana_revize: u64,
    pub ulozena_revize: u64,
    potvrzeni: Option<Potvrzeni>,
    /// Stav před právě probíhajícím tahem.
    pub tah: Option<StavHistorie>,
    /// Čas poslední změny, od kterého se počítá odklad uložení.
    pub zmeneno: Option<f64>,
    pub bok: Bok,
    pub exportovano: Option<PathBuf>,
    pub(crate) mezery: (u64, Vec<(usize, usize)>),
}
impl Otevreny {
    pub fn slozka(&self) -> &Path {
        self.cesta.as_deref().unwrap_or(&self.rozpracovana)
    }
    pub fn n(&self) -> usize {
        self.p.snimky.len()
    }
}

/// Co se má stát po uložení nebo zahození neuloženého projektu.
#[derive(Clone, Debug, PartialEq)]
pub enum Dalsi {
    Nic,
    UkonceniAplikace,
    Zavrit,
    Otevrit(PathBuf),
    Importovat(Vec<PathBuf>),
    DokoncitImport(Box<Projekt>, Vec<Fotka>, bool, bool),
    Restart,
    Ukazka,
}

pub struct Pohled {
    pub snimek: usize,
    pub krok: Krok,
    pub asistent: bool,
    pub pred: bool,
    pub porovnani: Option<crate::panely::porovnani::Porovnani>,
    pub prepaly: bool,
    pub tabulka: bool,
    /// 0 znamená přizpůsobit oknu, jinak násobek skutečných bodů fotografie.
    pub meritko: f32,
    /// Střed výřezu jako podíl obrazu.
    pub stred: Vec2,
    pub orez: Option<crate::nahled::Orez>,
    pub oblast: Option<usize>,
    /// Začátek a šířka viditelné části osy ve snímcích.
    pub osa_od: f64,
    pub osa_n: f64,
    pub hraje: Option<(f64, usize)>,
    pub hsl: usize,
    pub nastroj: crate::panely::Nastroj,
    zaklad_uprav: Option<(usize, Upravy)>,
}
impl Default for Pohled {
    fn default() -> Self {
        Self {
            snimek: 0,
            krok: Krok::Upravy,
            asistent: false,
            pred: false,
            porovnani: None,
            prepaly: false,
            tabulka: false,
            meritko: 0.,
            stred: Vec2::splat(0.5),
            orez: None,
            oblast: None,
            osa_od: 0.,
            osa_n: 1.,
            hraje: None,
            hsl: 0,
            nastroj: Default::default(),
            zaklad_uprav: None,
        }
    }
}

pub struct Hlaska {
    pub text: String,
    pub chyba: bool,
    pub konec: f64,
}

pub enum Akt {
    Nic,
    Kontrola {
        prace: Prace<Result<Option<aktualizace::Nova>, String>>,
        rucni: bool,
    },
    Aktualni,
    Nova(aktualizace::Nova),
    Priprava {
        nova: aktualizace::Nova,
        prubeh: aktualizace::Prubeh,
        prace: Prace<Result<aktualizace::Pripravena, String>>,
    },
    Pripravena(aktualizace::Nova, Box<aktualizace::Pripravena>),
    Chyba(String),
}
pub type KVymene = Arc<Mutex<Option<aktualizace::Pripravena>>>;

#[derive(Default)]
struct PlanDronu {
    stabilizace: Option<jadro::Stabilizace>,
    geometrie: jadro::Geometrie,
    strihy: Vec<usize>,
    snimky: (usize, Option<(u32, u32)>),
    vynechane: Vec<usize>,
    plan: Option<jadro::Plan>,
    okraje: (usize, f32),
    kontrola: Option<jadro::stabilizace::Kontrola>,
}

pub struct Aplikace {
    pub argumenty_aktualizace: Option<Vec<std::ffi::OsString>>,
    pub ctx: egui::Context,
    pub rs: Option<RenderState>,
    pub stroj: Stroj,
    pub prostredi: Prostredi,
    pub nastaveni: Nastaveni,
    pub otevreny: Option<Otevreny>,
    pub pohled: Pohled,
    pub dialog: Option<Dialog>,
    pub hlasky: Vec<Hlaska>,
    pub asist: Asist,
    pub akt: Akt,
    /// Uživatel chce restart, jakmile doběhne práce a projekt bude uložený.
    pub restart: bool,
    pub k_vymene: KVymene,
    pub umi: Umi,
    pub nahled: crate::nahled::Nahled,
    pub osa: crate::osa::Osa,
    pub panel: crate::panely::Panel,
    pub importuje: bool,
    /// Zkoušky nesmí otevřít skutečný dialog, výsledek dodají samy.
    pub bez_dialogu: bool,
    pub(crate) vyber: Option<crate::vyber::Cekajici>,
    /// Roste s každým otevřením a zavřením projektu.
    pub(crate) poradi_projektu: u64,
    pub ukazka: Option<Prace<Result<PathBuf, String>>>,
    ukladac: Ukladac,
    probuzeni: Arc<AtomicU64>,
    pomaly_prubeh: Option<Arc<AtomicBool>>,
    /// Co má stroj právě nastavené: revize projektu a zda jde o návrh asistenta.
    odeslano: Option<(u64, bool)>,
    plan_dronu: PlanDronu,
    obnov_mereni: bool,
    /// Přeměření blikání po náhradě poškozených patří ke stejnému kroku zpět.
    pub(crate) obnov_blikani: bool,
    /// Poškozené snímky z měření pohybu, čekají na zápis výsledku.
    zmerene_podezrele: Option<Vec<usize>>,
    automaticke_mereni: bool,
    /// Dopočítané otočky, dokud nové měření neukáže, že pomohly.
    otocky: Option<Otocky>,
    /// Měření, u kterého dopočítání otoček nepomohlo a znovu se nenabízí.
    pub(crate) otocky_nepomohly: Option<jadro::MereniPohybu>,
    pub(crate) meri_pohyb: Option<jadro::Stabilizace>,
    zmereny_pohyb: Option<jadro::MereniPohybu>,
    pub(crate) otisk_behu: Option<(u64, Vec<usize>)>,
    pub krivky: Arc<stroj::Krivky>,
    krivky_klic: (u64, u64),
    posledni_kontrola: Option<f64>,
    pub smi_zavrit: bool,
    titulek: String,
    pub schranka: Option<Upravy>,
    pub(crate) vzhledy: Vec<(String, Upravy)>,
    pub(crate) prace_vzhledu: Option<Prace<crate::soubory::VysledekVzhledu>>,
}

impl Aplikace {
    pub(crate) fn setri_cpu(&self) -> bool {
        self.pomaly_prubeh.as_ref().is_some_and(|b| b.load(Relaxed))
    }

    pub(crate) fn obnov_prubeh(&self, sekundy: f32) {
        prekresli_prubeh(&self.ctx, self.setri_cpu(), sekundy);
    }

    pub fn nova(cc: &eframe::CreationContext<'_>, prostredi: Prostredi, k_vymene: KVymene) -> Self {
        let ctx = cc.egui_ctx.clone();
        nastav(&ctx);
        let rs = cc.wgpu_render_state.clone();
        let motor = match &rs {
            Some(r) => obraz::Motor::ze_zarizeni(r.device.clone(), r.queue.clone()),
            None => obraz::Motor::samostatny().expect("Grafický čip není dostupný."),
        };
        let pomaly_prubeh = motor.softwarovy().then(|| Arc::new(AtomicBool::new(false)));
        let omezit = pomaly_prubeh.clone();
        let probuzeni = Arc::new(AtomicU64::new(0));
        let (p, c) = (probuzeni.clone(), ctx.clone());
        let limity = rs.as_ref().map_or((8192, 256 << 20), |r| {
            let l = r.device.limits();
            (l.max_texture_dimension_2d, l.max_buffer_size)
        });
        let stroj = Stroj::s_limity(
            motor,
            prostredi.mezipamet.clone(),
            Box::new(move || {
                p.fetch_add(1, Relaxed);
                prekresli_prubeh(&c, omezit.as_ref().is_some_and(|b| b.load(Relaxed)), 0.);
            }),
            limity,
        );
        let nastaveni = Nastaveni::nacti(&prostredi);
        let opustene = opustene(&prostredi);
        let mut a = Self {
            argumenty_aktualizace: None,
            rs,
            stroj,
            asist: Asist::default(),
            nastaveni,
            otevreny: None,
            pohled: Pohled::default(),
            dialog: (!opustene.is_empty()).then_some(Dialog::Obnova(opustene)),
            hlasky: vec![],
            akt: Akt::Nic,
            restart: false,
            k_vymene,
            umi: Umi::default(),
            nahled: Default::default(),
            osa: Default::default(),
            panel: Default::default(),
            importuje: false,
            bez_dialogu: false,
            vyber: None,
            poradi_projektu: 0,
            ukazka: None,
            ukladac: Ukladac::novy(&ctx),
            probuzeni,
            pomaly_prubeh,
            odeslano: None,
            plan_dronu: PlanDronu::default(),
            obnov_mereni: false,
            obnov_blikani: false,
            zmerene_podezrele: None,
            automaticke_mereni: false,
            otocky: None,
            otocky_nepomohly: None,
            meri_pohyb: None,
            zmereny_pohyb: None,
            otisk_behu: None,
            krivky: Default::default(),
            krivky_klic: (u64::MAX, 0),
            posledni_kontrola: None,
            smi_zavrit: false,
            titulek: String::new(),
            schranka: None,
            vzhledy: Vec::new(),
            prace_vzhledu: None,
            prostredi,
            ctx,
        };
        a.obnov_ucty();
        a
    }

    // Projekt a historie.

    pub fn cas(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }
    pub fn hlaska(&mut self, s: impl Into<String>) {
        self.pridej_hlasku(s.into(), false);
    }
    pub fn chyba(&mut self, s: impl Into<String>) {
        self.pridej_hlasku(s.into(), true);
    }
    fn pridej_hlasku(&mut self, text: String, chyba: bool) {
        let konec = self.cas() + if chyba { 9. } else { 4. };
        self.hlasky.retain(|h| h.text != text);
        self.hlasky.push(Hlaska { text, chyba, konec });
        if self.hlasky.len() > 3 {
            self.hlasky.remove(0);
        }
        self.ctx.request_repaint();
    }

    /// Každá změna projektu jde tudy. Vše, co se změní do uvolnění myši, je jeden krok zpět.
    pub fn uprav(&mut self, f: impl FnOnce(&mut Projekt)) {
        self.uprav_se_zbytkem(|p, _| f(p));
    }
    pub(crate) fn uprav_se_zbytkem(&mut self, f: impl FnOnce(&mut Projekt, &mut Vec<Fotka>)) {
        let cas = self.cas();
        let Some(o) = &mut self.otevreny else { return };
        if o.tah.is_none() {
            o.tah = Some((o.p.clone(), o.bok.clone()));
        }
        let pred = &o.tah.as_ref().unwrap().0;
        f(&mut o.p, &mut o.bok.zbytek);
        let rucni = self.panel.auto.bezi()
            && !self.panel.auto.zapisuje
            && (pred != &o.p || o.tah.as_ref().unwrap().1.zbytek != o.bok.zbytek);
        let zmena_indexu = zmena_dopoctu(pred, &o.p);
        let zmena_zdroju = zmena_indexu || !crate::panely::stejne_skupiny(pred, &o.p);
        let obnov_mereni = zmena_indexu
            && (pred.ma_dopocet() || o.p.ma_dopocet())
            && pred.stabilizace.as_ref().is_some_and(|s| s.zapnuto)
            && (pred.pohyb_zmeren() || self.automaticke_mereni)
            && o.p.chybi_mereni_pohybu();
        let zmena_nahledu = zmena_nahledu_dopoctu(pred, &o.p);
        if zmena_nahledu || zmena_zdroju {
            self.nahled.zapomen();
        }
        if zmena_indexu && zmena_nahledu && !pred.korekce.is_empty() && o.p.korekce.is_empty() {
            o.bok.blikani_zastaralo = true;
        }
        if zmena_zdroju {
            self.osa.zapomen(self.rs.as_ref());
            self.panel.usek_od = None;
            self.pohled.snimek = self.pohled.snimek.min(o.n().saturating_sub(1));
        }
        self.panel.export.zrus_cekani();
        o.revize += 1;
        o.zmeneno = Some(cas);
        if zmena_zdroju && self.meri_pohyb.is_some() {
            self.zrus_mereni_pohybu();
        }
        if zmena_indexu {
            self.zrus_dotaz();
            self.zahod_navrh();
        }
        if rucni {
            self.zastav_auto(true);
        }
        self.obnov_mereni |= obnov_mereni;
        self.asist.ukaz_navrh = false;
        if matches!(self.pohled.krok, Krok::Upravy | Krok::Orez) {
            self.over_krok();
        }
    }
    pub(crate) fn uzavri_tah(&mut self) {
        if !self.panel.auto.zapisuje && self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if let Some(o) = &mut self.otevreny
            && let Some(pred) = o.tah.take()
            && (pred.0 != o.p || pred.1.zbytek != o.bok.zbytek)
        {
            o.historie.zapis(pred);
        }
    }
    pub fn zpet(&mut self, vpred: bool) {
        self.zrus_vyber_bodu_jasu();
        self.uzavri_tah();
        let cas = self.cas();
        let Some(o) = &mut self.otevreny else { return };
        let puvodni_n = o.n();
        let (odkud, kam) = if vpred {
            (&mut o.historie.vpred, &mut o.historie.zpet)
        } else {
            (&mut o.historie.zpet, &mut o.historie.vpred)
        };
        let Some((p, mut bok)) = odkud.pop() else {
            return;
        };
        let zmena_skupin = !crate::panely::stejne_skupiny(&o.p, &p) || zmena_dopoctu(&o.p, &p);
        let zmena_stabilizace = o.p.stabilizace != p.stabilizace;
        let obnov_mereni = (zmena_skupin || zmena_stabilizace) && p.chybi_mereni_pohybu();
        if zmena_nahledu_dopoctu(&o.p, &p) {
            self.nahled.zapomen();
        }
        // S korekcemi se vrací i jejich otisk, jinak by platné vypadaly zastarale.
        bok.snimek = o.bok.snimek;
        bok.ignoruje_mezery = o.bok.ignoruje_mezery;
        std::mem::swap(&mut bok, &mut o.bok);
        let cela_osa = self.pohled.osa_n >= puvodni_n as f64;
        let misto = zmena_skupin
            .then(|| {
                let s = o.p.snimky.get(self.pohled.snimek)?;
                let cesta = &s.fotky.get(s.reference)?.cesta;
                p.snimky
                    .iter()
                    .position(|s| s.fotky.iter().any(|f| f.cesta == *cesta))
            })
            .flatten();
        kam.push((std::mem::replace(&mut o.p, p), bok));
        self.panel.export.zrus_cekani();
        o.revize += 1;
        o.zmeneno = Some(cas);
        self.zastav_auto(true);
        self.panel.usek_od = None;
        if zmena_skupin || zmena_stabilizace {
            self.zrus_mereni_pohybu();
        }
        self.obnov_mereni =
            obnov_mereni || (!zmena_skupin && !zmena_stabilizace && self.obnov_mereni);
        if zmena_skupin {
            self.zrus_dotaz();
            self.zrus_navrh_po_preskupeni();
            self.nahled.zapomen();
            self.osa.zapomen(self.rs.as_ref());
            self.panel.hdr = None;
        }

        self.pohled.oblast = None;
        let n = self.n();
        let snimek = misto.unwrap_or(self.pohled.snimek);
        self.pohled.snimek = snimek.min(n.saturating_sub(1));
        if n != puvodni_n && cela_osa {
            self.pohled.osa_od = 0.;
            self.pohled.osa_n = n as f64;
        }
        self.sleduj_vyber_uprav();
        self.osa.over(&mut self.pohled, n);
        self.over_krok();
        self.over_nastroj();
    }
    pub fn n(&self) -> usize {
        self.otevreny.as_ref().map_or(0, Otevreny::n)
    }
    pub fn projekt(&self) -> Option<&Projekt> {
        self.otevreny.as_ref().map(|o| &o.p)
    }
    pub fn neulozeny(&self) -> bool {
        self.otevreny.as_ref().is_some_and(|o| o.cesta.is_none())
    }
    /// Výběr snímků kontrolujeme zvlášť, aby další vynechání nezneplatnilo výsledek.
    pub fn otisk(p: &Projekt) -> u64 {
        Self::otisk_verze(p, false)
    }

    fn otisk_verze(p: &Projekt, stary: bool) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        let mut d = p.deflicker.clone();
        d.zapnuto = true;
        let mut klice = p.klice.clone();
        let vychozi = Detail::default();
        for u in klice.values_mut() {
            u.detail.zrno = vychozi.zrno;
            u.detail.velikost_zrna = vychozi.velikost_zrna;
        }
        // Bez retuší zachováme přesný vstup otisku z verze 1.1.
        serde_json::to_string(&(&klice, &p.geometrie, &d, p.snimky.len()))
            .unwrap_or_default()
            .hash(&mut h);
        if !p.skvrny.is_empty() {
            serde_json::to_string(&p.skvrny)
                .unwrap_or_default()
                .hash(&mut h);
        }
        if stary
            && let Some(s) = &p.stabilizace
            && s.zapnuto
            && s.mereni.is_some()
        {
            serde_json::to_string(s).unwrap_or_default().hash(&mut h);
        }
        if !stary && !p.rozlozeni.is_empty() {
            serde_json::to_string(&p.rozlozeni)
                .unwrap_or_default()
                .hash(&mut h);
        }
        for s in &p.snimky {
            s.reference.hash(&mut h);
            s.jen_reference.hash(&mut h);
            s.fotky.len().hash(&mut h);
            for f in &s.fotky {
                f.cesta.hash(&mut h);
            }
        }
        if p.ma_dopocet() {
            for s in &p.snimky {
                (
                    s.dopocet.map(|d| d as u8),
                    s.vynechan,
                    s.hlavni().meta.cas.map(f64::to_bits),
                )
                    .hash(&mut h);
            }
        }
        h.finish()
    }
    /// `None` = ještě nespuštěno, `Some(true)` = výsledek odpovídá úpravám.
    pub fn deflicker_plati(&self) -> Option<bool> {
        let o = self.otevreny.as_ref()?;
        if o.p.korekce.is_empty() {
            return o.bok.blikani_zastaralo.then_some(false);
        }
        Some(o.bok.otisk == Some(Self::otisk(&o.p)) && o.bok.pokryva(&o.p))
    }

    pub fn otevri_projekt(&mut self, mut p: Projekt, cesta: Option<PathBuf>, mut bok: Bok) {
        self.zrus_vyber_bodu_jasu();
        if p.rozlozeni.is_empty() && bok.otisk == Some(Self::otisk_verze(&p, true)) {
            bok.otisk = Some(Self::otisk(&p));
        }
        self.asist.obnov_rozpocet();
        self.krivky = Default::default();
        // Starší projekty bez klíčů mají shodný obraz i po doplnění výchozí fotky.
        if p.klice.is_empty() {
            let platil = bok.otisk == Some(Self::otisk(&p));
            if p.dopln_zachytnou() && platil {
                bok.otisk = Some(Self::otisk(&p));
            }
        }
        let cas = self.cas();
        let nazev = format!("{} {}", bezpecny_nazev(&p.nazev), ted());
        let novy = cesta.is_none();
        let chybi = p.chybejici().len();
        let n = p.snimky.len();
        self.zrus_dotaz();
        self.zahod_navrh();
        self.asist.chyba = None;
        self.stroj.zavri();
        self.importuje = false;
        self.poradi_projektu += 1;
        self.obnov_mereni = false;
        self.ukonci_mereni_pohybu();
        self.plan_dronu = PlanDronu::default();
        self.odeslano = None;
        if let Some(c) = &cesta {
            self.nastaveni.pridej_nedavny(c, &p);
            self.nastaveni.uloz(&self.prostredi);
        }
        self.zavri_porovnani();
        self.pohled = Pohled {
            snimek: bok.snimek.min(n.saturating_sub(1)),
            krok: if novy && p.snimky.iter().any(|s| s.pocet_fotek() > 1) {
                Krok::Hdr
            } else if novy {
                Krok::Orez
            } else {
                Krok::Upravy
            },
            osa_n: n.max(1) as f64,
            ..Default::default()
        };
        self.nahled.zapomen();
        self.osa.zapomen(self.rs.as_ref());
        self.otisk_behu = None;
        self.panel = Default::default();

        bok.dopln_vynechane(&p);
        self.otevreny = Some(Otevreny {
            p,
            historie: Default::default(),
            rozpracovana: volna_cesta(&self.prostredi.rozpracovane(), &nazev, Some("timelapse")),
            cesta,
            revize: 1,
            zapsana_revize: u64::from(!novy),
            ulozena_revize: u64::from(!novy),
            potvrzeni: None,
            tah: None,
            zmeneno: novy.then_some(cas),
            bok,
            exportovano: None,
            mezery: Default::default(),
        });
        self.nastav_krok(self.pohled.krok);
        self.sleduj_vyber_uprav();
        if chybi > 0 {
            self.dialog = Some(Dialog::Chybejici);
        }
        self.synchronizuj();
    }
    /// Otevře složku .timelapse. Neuložený projekt musí být vyřešený předem.
    pub fn otevri_slozku_projektu(&mut self, cesta: &Path) {
        match Projekt::otevri(cesta) {
            Ok(p) => self.otevri_projekt(p, Some(cesta.into()), Bok::nacti(cesta)),
            Err(e) => {
                self.nastaveni
                    .nedavne
                    .retain(|n| n.cesta != cesta || cesta.exists());
                self.chyba(jadro::tf!(
                    "Projekt se nepodařilo otevřít. {e}",
                    "Couldn’t open the project. {e}"
                ));
            }
        }
    }
    pub fn obnov(&mut self, cesta: &Path) {
        match Projekt::otevri(cesta) {
            Ok(p) => {
                self.otevri_projekt(p, None, Bok::nacti(cesta));
                // Pokračuje se ve stejné složce, aby nevznikla kopie.
                if let Some(o) = &mut self.otevreny {
                    o.rozpracovana = cesta.into();
                }
            }
            Err(e) => self.chyba(e.to_string()),
        }
    }
    pub fn zavri_projekt(&mut self) {
        if !self.over_ulozeni(&Dalsi::Zavrit) {
            return;
        }
        self.panel.auto.zavri();
        self.zrus_dotaz();
        self.asist.obnov_rozpocet();
        self.stroj.zavri();
        self.importuje = false;
        self.ukonci_mereni_pohybu();
        self.plan_dronu = PlanDronu::default();
        self.panel.export.zrus_cekani();
        self.zavri_porovnani();
        self.otevreny = None;
        self.poradi_projektu += 1;
        self.odeslano = None;
        self.asist.navrh = None;
        self.asist.ukaz_navrh = false;
        self.dialog = None;
    }

    /// Provede akci, která opouští projekt. Neuložený projekt se nejdřív nabídne k uložení.
    pub fn prejdi(&mut self, d: Dalsi) {
        self.zastav_auto(false);
        self.panel.export.zrus_cekani();
        if self.uloha(Uloha::Export).is_some() {
            self.dialog = Some(Dialog::Prerusit(d));
        } else if self.neulozeny() {
            self.dialog = Some(Dialog::Neulozeno(d));
        } else {
            self.proved(d);
        }
    }
    pub fn proved(&mut self, d: Dalsi) {
        if !matches!(d, Dalsi::Nic | Dalsi::Zavrit) && !self.over_ulozeni(&d) {
            return;
        }
        match d {
            Dalsi::Nic => {}
            Dalsi::UkonceniAplikace => {
                self.smi_zavrit = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Dalsi::Zavrit => self.zavri_projekt(),
            Dalsi::Otevrit(c) => self.otevri_slozku_projektu(&c),
            Dalsi::Importovat(c) => {
                self.importuje = true;
                self.stroj.importuj(c);
            }
            Dalsi::DokoncitImport(p, zbytek, dron, auto) => {
                self.otevri_projekt(
                    *p,
                    None,
                    Bok {
                        zbytek,
                        ..Default::default()
                    },
                );
                if auto {
                    self.spust_auto();
                } else if dron {
                    self.zmer_pohyb();
                }
            }
            Dalsi::Restart => self.restart = true,
            Dalsi::Ukazka => {
                let ctx = self.ctx.clone();
                self.ukazka = Some(Prace::spust(&ctx, |_| {
                    let d = tempfile::Builder::new()
                        .prefix("TimeLapse-ukazka-")
                        .tempdir()
                        .map_err(|e| e.to_string())?
                        .keep();
                    stroj::ukazka(&d.join(jadro::t!("Soumrak", "Dusk"))).map_err(|e| e.to_string())
                }));
            }
        }
    }
    /// Soubory a složky přetažené do okna nebo vybrané v dialogu.
    pub fn prijmi(&mut self, cesty: Vec<PathBuf>) {
        if let Some(p) = cesty.iter().find(|c| je_projekt(c)) {
            let p = p.clone();
            self.prejdi(Dalsi::Otevrit(p));
        } else if cesty.iter().any(|c| c.is_dir() || je_fotografie(c)) {
            self.prejdi(Dalsi::Importovat(cesty));
        } else if !cesty.is_empty() {
            self.chyba(jadro::t!(
                "Tento soubor neumím otevřít. Přetáhněte složku s fotografiemi nebo projekt.",
                "This file can’t be opened. Drop a folder of photos or a project."
            ));
        }
    }
    pub fn vyber_fotografie(&mut self) {
        let dialog = rfd::AsyncFileDialog::new().set_title(jadro::t!(
            "Vyberte složku s fotografiemi",
            "Choose a folder of photos"
        ));
        self.zadej_vyber(Vyber::Fotografie, dialog);
    }
    pub fn vyber_projekt(&mut self) {
        let dialog = rfd::AsyncFileDialog::new().set_title(jadro::t!(
            "Vyberte projekt TimeLapse",
            "Choose a TimeLapse project"
        ));
        #[cfg(unix)]
        let dialog = dialog.add_filter(
            jadro::t!("Projekt TimeLapse", "TimeLapse project"),
            &["timelapse"],
        );
        self.zadej_vyber(Vyber::Projekt, dialog);
    }

    // Ukládání.

    /// Uloží projekt. Napoprvé, nebo při `jinam`, se zeptá na umístění a uloží až po výběru.
    /// Vrací true, jen když je hned uloženo.
    pub fn uloz(&mut self, jinam: bool) -> bool {
        let Some(o) = &self.otevreny else {
            return false;
        };
        if o.cesta.is_none() || jinam {
            self.uloz_jinam(Dalsi::Nic);
            return false;
        }
        self.zapis();
        if !self.over_ulozeni(&Dalsi::Nic) {
            return false;
        }
        self.hlaska(jadro::t!("Uloženo.", "Saved."));
        true
    }

    /// Zeptá se na umístění, po výběru uloží a pokračuje s `dalsi`.
    pub(crate) fn uloz_jinam(&mut self, dalsi: Dalsi) {
        let Some(p) = self.projekt() else {
            return;
        };
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(jadro::t!("Uložit projekt", "Save project"))
            .set_file_name(format!("{}.timelapse", bezpecny_nazev(&p.nazev)));
        // Bez filtru by Windows nabídly anglické „All Files“.
        #[cfg(windows)]
        let dialog = dialog.add_filter(
            jadro::t!("Projekt TimeLapse", "TimeLapse project"),
            &["timelapse"],
        );
        self.zadej_vyber(Vyber::Ulozit(dalsi), dialog);
    }

    pub fn uloz_do(&mut self, cesta: &Path) -> bool {
        self.uloz_na_cestu(cesta, Dalsi::Nic)
    }

    pub(crate) fn uloz_na_cestu(&mut self, vybrana: &Path, dalsi: Dalsi) -> bool {
        let mut cesta = vybrana.to_path_buf();
        if !cesta.extension().is_some_and(|e| e == "timelapse") {
            cesta.as_mut_os_string().push(".timelapse");
        }
        if cesta.exists() {
            if !je_projekt(&cesta) && !crate::soubory::prazdna(&cesta) {
                self.chyba(jadro::t!(
                    "Na tomto místě už je něco jiného. Zvolte jiný název.",
                    "This name is already in use. Choose another name."
                ));
                return false;
            }
            if cesta != vybrana {
                self.dialog = Some(Dialog::Nahradit(cesta, dalsi));
                return false;
            }
        }
        let Some(o) = &mut self.otevreny else {
            return false;
        };
        // Nové místo převezmeme až po potvrzení obou souborů.
        let mut projekt = o.p.clone();
        projekt.nazev = nazev_slozky(&cesta);
        o.bok.snimek = self.pohled.snimek;
        let potvrzeni = self.ukladac.uloz(Zapis {
            projekt,
            slozka: cesta.clone(),
            bok: serde_json::to_vec_pretty(&o.bok).unwrap_or_default(),
            revize: o.revize,
        });
        if let Err(e) = potvrzeni.pockej() {
            self.restart = false;
            self.dialog = Some(Dialog::ChybaUlozeni(e, Some(cesta), dalsi));
            return false;
        }
        if o.cesta.is_none() && o.rozpracovana != cesta {
            smaz_rozpracovany(&self.prostredi, &o.rozpracovana);
        }
        o.p.nazev = nazev_slozky(&cesta);
        o.cesta = Some(cesta.clone());
        o.potvrzeni = None;
        o.zmeneno = None;
        o.ulozena_revize = o.revize;
        o.zapsana_revize = o.revize;
        self.nastaveni.pridej_nedavny(&cesta, &o.p);
        self.nastaveni.uloz(&self.prostredi);
        self.hlaska(jadro::t!(
            "Uloženo. Další změny se ukládají samy.",
            "Saved. Future changes save automatically."
        ));
        // Po pozdním výběru místa je dotaz na uložení ještě otevřený.
        if matches!(
            self.dialog,
            Some(Dialog::Neulozeno(_) | Dialog::ChybaUlozeni(..))
        ) {
            self.dialog = None;
        }
        self.proved(dalsi);
        true
    }
    pub fn zahod_rozpracovany(&mut self) {
        self.panel.auto.zavri();
        self.zrus_dotaz();
        if let Some(o) = self.otevreny.take()
            && o.cesta.is_none()
        {
            if let Some(p) = o.potvrzeni {
                let _ = p.pockej();
            }
            smaz_rozpracovany(&self.prostredi, &o.rozpracovana);
        }
        self.stroj.zavri();
        self.importuje = false;
        self.ukonci_mereni_pohybu();
        self.plan_dronu = PlanDronu::default();
        self.odeslano = None;
        self.poradi_projektu += 1;
    }
    pub(crate) fn ignoruj_mezery(&mut self) {
        let cas = self.cas();
        if let Some(o) = &mut self.otevreny {
            o.bok.ignoruje_mezery = true;
            o.revize += 1;
            o.zmeneno = Some(cas);
        }
    }

    fn zapis(&mut self) {
        let snimek = self.pohled.snimek;
        let Some(o) = &mut self.otevreny else { return };
        o.zmeneno = None;
        o.zapsana_revize = o.revize;
        o.bok.snimek = snimek;
        o.potvrzeni = Some(self.ukladac.uloz(Zapis {
            projekt: o.p.clone(),
            slozka: o.slozka().into(),
            bok: serde_json::to_vec_pretty(&o.bok).unwrap_or_default(),
            revize: o.revize,
        }));
    }
    /// Dopíše poslední změny a počká na disk. Volá se při opuštění projektu.
    pub fn zapis_hned(&mut self) -> Result<(), String> {
        self.uzavri_tah();
        let Some(o) = &self.otevreny else {
            return Ok(());
        };
        if o.potvrzeni.is_none() && o.ulozena_revize == o.revize {
            return Ok(());
        }
        if o.zapsana_revize != o.revize || o.potvrzeni.is_none() {
            self.zapis();
        }
        self.prevez_zapis(true)?;
        if self
            .otevreny
            .as_ref()
            .is_some_and(|o| o.ulozena_revize != o.revize)
        {
            return Err(jadro::t!(
                "Poslední změny nejsou uložené.",
                "Your latest changes are unsaved."
            )
            .into());
        }
        Ok(())
    }

    fn prevez_zapis(&mut self, cekat: bool) -> Result<(), String> {
        let Some(o) = &mut self.otevreny else {
            return Ok(());
        };
        let Some(p) = &o.potvrzeni else { return Ok(()) };
        let v = if cekat {
            p.pockej()
        } else if let Some(v) = p.hotovo() {
            v
        } else {
            return Ok(());
        };
        let revize = p.revize;
        o.potvrzeni = None;
        if v.is_ok() {
            o.ulozena_revize = revize;
        } else {
            o.zapsana_revize = 0;
            o.zmeneno = Some(self.ctx.input(|i| i.time) + 10.);
        }
        v
    }

    fn over_ulozeni(&mut self, dalsi: &Dalsi) -> bool {
        if let Err(e) = self.zapis_hned() {
            self.restart = false;
            self.dialog = Some(Dialog::ChybaUlozeni(e, None, dalsi.clone()));
            return false;
        }
        true
    }

    // Stroj.

    /// Předá stroji projekt, který má být vidět. Volá se po úpravách a před náhledem,
    /// takže obraz odpovídá posuvníku ještě ve stejném snímku obrazovky.
    pub fn synchronizuj(&mut self) {
        let Some(o) = &self.otevreny else { return };
        let navrh =
            self.pohled.porovnani.is_none() && self.asist.ukaz_navrh && self.asist.navrh.is_some();
        let klic = (o.revize, navrh);
        if self.odeslano == Some(klic) {
            return;
        }
        if navrh && let Some(n) = &self.asist.navrh {
            let mut p = o.p.clone();
            n.pouzij(&mut p);
            self.stroj.nastav(&p);
        } else {
            self.stroj.nastav(&o.p);
        }
        self.odeslano = Some(klic);
    }
    /// Mění se s každou změnou projektu i s každým výsledkem z pozadí.
    pub fn klic_obrazu(&self) -> (u64, u64) {
        let r = self.odeslano.map_or(0, |(r, n)| r * 2 + u64::from(n));
        (self.probuzeni.load(Relaxed), r)
    }
    pub fn uloha(&self, u: Uloha) -> Option<Prubeh> {
        self.stroj.prubeh().into_iter().find(|p| p.uloha == u)
    }
    pub fn deflickeruj(&mut self) -> bool {
        if self.otevreny.is_none()
            || self.otisk_behu.is_some()
            || self.uloha(Uloha::Deflicker).is_some()
        {
            return false;
        }
        self.asist.ukaz_navrh = false;
        self.obnov_blikani = false;
        self.synchronizuj();
        self.otisk_behu = self.projekt().map(|p| (Self::otisk(p), Bok::vynechane(p)));
        self.panel.export.zrus_cekani();
        self.stroj.deflickeruj();
        true
    }
    pub(crate) fn plan_dronu(&self) -> Option<&jadro::Plan> {
        self.plan_dronu.plan.as_ref()
    }

    pub(crate) fn kontrola_dronu(&self) -> Option<&jadro::stabilizace::Kontrola> {
        self.plan_dronu.kontrola.as_ref()
    }

    pub(crate) fn okraje_dronu(&self) -> (usize, f32) {
        self.plan_dronu.okraje
    }

    fn obnov_plan_dronu(&mut self) {
        let Some(o) = &self.otevreny else { return };
        let p = &o.p;
        let k = &mut self.plan_dronu;
        let snimky = (
            p.snimky.len(),
            p.snimky
                .iter()
                .find(|s| !s.vynechan)
                .map(|s| (s.hlavni().meta.sirka, s.hlavni().meta.vyska)),
        );
        if k.stabilizace != p.stabilizace
            || k.geometrie != p.geometrie
            || k.strihy != p.deflicker.strihy
            || k.snimky != snimky
            || p.snimky
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.vynechan.then_some(i))
                .ne(k.vynechane.iter().copied())
        {
            let plan = self.stroj.plan_stabilizace(p);
            let kontrola = if let Some(plan) = &plan {
                p.kontrola_stabilizace(plan)
            } else if p.pohyb_zmeren() && p.stabilizace.as_ref().is_some_and(|s| !s.zapnuto) {
                let mut q = p.clone();
                q.stabilizace.as_mut().unwrap().zapnuto = true;
                q.plan_stabilizace()
                    .and_then(|plan| q.kontrola_stabilizace(&plan))
            } else {
                None
            };
            let mut okraje = (0, 0_f32);
            if let Some(plan) = &plan {
                for okraj in &plan.okraje {
                    let nejvic = okraj.iter().copied().fold(0., f32::max);
                    okraje.0 += usize::from(nejvic > 0.);
                    okraje.1 = okraje.1.max(nejvic);
                }
            }
            *k = PlanDronu {
                stabilizace: p.stabilizace.clone(),
                geometrie: p.geometrie.clone(),
                strihy: p.deflicker.strihy.clone(),
                snimky,
                vynechane: Bok::vynechane(p),
                plan,
                okraje,
                kontrola,
            };
        }
    }

    pub(crate) fn lze_zmerit_pohyb(&self) -> bool {
        self.n() > 0
            && self.meri_pohyb.is_none()
            && self.uloha(Uloha::Stabilizace).is_none()
            && self.uloha(Uloha::Export).is_none()
    }

    pub(crate) fn zmer_pohyb_profilu(&mut self) {
        self.obnov_mereni = false;
        if self.panel.auto.ceka(Faze::Pohyb)
            || self.projekt().is_some_and(Projekt::chybi_mereni_pohybu)
        {
            if self.lze_zmerit_pohyb() {
                self.zmer_pohyb();
            } else {
                self.obnov_mereni = true;
            }
        }
    }

    /// První měření pozná, jestli dron visel, nebo letěl. Další nechá volbu uživatele.
    pub(crate) fn zmer_pohyb(&mut self) {
        if !self.lze_zmerit_pohyb() {
            return;
        }
        let mut nastaveni = self
            .projekt()
            .and_then(|p| p.stabilizace.clone())
            .unwrap_or_default();
        nastaveni.mereni = None;
        if self.panel.auto.ceka(Faze::Pohyb) && nastaveni.profil == Some(ProfilZaberu::StativVitr) {
            nastaveni.profil = None;
        }
        self.spust_mereni_pohybu(nastaveni);
    }

    fn spust_mereni_pohybu(&mut self, nastaveni: Stabilizace) {
        self.asist.ukaz_navrh = false;
        self.synchronizuj();
        let stejne_zadani = |s: &Stabilizace| {
            s.profil == nastaveni.profil
                && s.zkresleni == nastaveni.zkresleni
                && s.zkresleni_auto == nastaveni.zkresleni_auto
        };
        if let Some(p) = self.projekt()
            && !stejne_zadani(p.stabilizace.as_ref().unwrap_or(&Stabilizace::default()))
        {
            // Stroj si vezme snímek zadání při startu. Projekt zapíšeme až s výsledkem.
            let mut p = p.clone();
            p.stabilizace = Some(nastaveni.clone());
            self.stroj.nastav(&p);
            self.odeslano = None;
        }
        self.meri_pohyb = Some(nastaveni);
        self.stroj.zmer_pohyb();
    }

    fn ukonci_mereni_pohybu(&mut self) {
        self.meri_pohyb = None;
        self.zmereny_pohyb = None;
        self.zmerene_podezrele = None;
        self.automaticke_mereni = false;
        self.otocky = None;
        self.panel.export.zrus_cekani_na_pohyb();
    }

    pub(crate) fn zrus_mereni_pohybu(&mut self) {
        self.stroj.zrus(Uloha::Stabilizace);
        self.ukonci_mereni_pohybu();
    }

    fn uloz_zmereny_pohyb(&mut self) {
        if self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(m) = self.zmereny_pohyb.take() else {
            return;
        };
        let Some(mut s) = self.meri_pohyb.take() else {
            return;
        };
        if m.pozy.len() != self.n() || self.projekt().is_none() {
            return;
        }
        let podezrele = self.zmerene_podezrele.take();
        // Měření s poškozenými fotkami se zahodí a po náhradě zopakuje.
        if let Some(v) = &podezrele
            && self.nahrad_v_auto(Faze::Pohyb, v)
        {
            self.ukonci_mereni_pohybu();
            return;
        }
        if s.zkresleni_auto {
            s.zkresleni = m.zkresleni;
        }
        s.mereni = Some(m);
        let Some(p) = self.projekt() else { return };
        let prvni = p.stabilizace.is_none();
        let auto = self.panel.auto.ceka(Faze::Pohyb);
        if (prvni || auto) && s.profil != Some(ProfilZaberu::StativVitr) {
            let mut p = p.clone();
            p.stabilizace = Some(s);
            let kontrola = p.nastav_stabilizaci();
            let Some(nastaveni) = p.stabilizace.take() else {
                return;
            };
            s = nastaveni;
            let klidny = kontrola.as_ref().is_some_and(|k| k.klidny);
            let chveje_se = kontrola.as_ref().is_some_and(|k| k.pred >= 0.3);
            if auto || (s.rezim == RezimStabilizace::Zamknout && chveje_se) {
                crate::panely::auto::profil(&p, &mut s, klidny, chveje_se);
                if s.mereni.is_none() {
                    self.spust_mereni_pohybu(s);
                    return;
                }
            }
        }
        if s.profil == Some(jadro::ProfilZaberu::Dron) {
            let mut p = p.clone();
            p.stabilizace = Some(s.clone());
            s.rezim = if p.dron_leti() {
                jadro::RezimStabilizace::Plynule
            } else {
                jadro::RezimStabilizace::Zamknout
            };
        }
        // FullAuto prudké otočky rovnou vystřihne a dráhu vybere podle zbytku videa.
        let mut vystrizeno = Vec::new();
        if auto && s.profil == Some(jadro::ProfilZaberu::Dron) {
            let mut p = p.clone();
            p.stabilizace = Some(s.clone());
            if let Some(v) = &podezrele {
                p.nastav_podezrele(v);
            }
            vystrizeno = p.velke_otocky();
            if p.vystrihni_velke_otocky() > 0 {
                p.nastav_stabilizaci();
                if let Some(mut nove) = p.stabilizace.take() {
                    nove.zapnuto = true;
                    nove.rezim = s.rezim;
                    p.stabilizace = Some(nove.clone());
                    nove.rezim = if p.dron_leti() {
                        jadro::RezimStabilizace::Plynule
                    } else {
                        jadro::RezimStabilizace::Zamknout
                    };
                    s = nove;
                }
            }
        }
        let (rezim, sila, zapnuto) = (s.rezim, s.sila, s.zapnuto);
        self.uzavri_tah();
        let export = std::mem::take(&mut self.panel.export);
        let otocky = self.otocky.take();
        let vynechane: usize = vystrizeno.iter().map(ExactSizeIterator::len).sum();
        self.zapis_auto(Faze::Pohyb, |a| {
            a.uprav(|p| {
                p.stabilizace = Some(s);
                if let Some(v) = &podezrele {
                    p.nastav_podezrele(v);
                }
                for r in vystrizeno {
                    p.snimky[r].iter_mut().for_each(|s| s.vynechan = true);
                }
            });
            let automaticke = std::mem::take(&mut a.automaticke_mereni);
            let obnov = std::mem::take(&mut a.obnov_mereni);
            if let Some(o) = &mut a.otevreny
                && let Some(pred) = o.tah.take()
                && pred.0 != o.p
            {
                o.historie.zapis_mereni(pred, automaticke, obnov);
            }
        });
        // Stroj musí o poškozených vědět dřív, než z projektu začne počítat.
        self.synchronizuj();
        self.panel.export = export;
        self.obnov_plan_dronu();
        if let Some(o) = otocky
            && self.vrat_zbytecne_otocky(o)
        {
            return;
        }
        let castecne = self.plan_dronu().is_some_and(|plan| sila - plan.sila > 1.);
        let poskozene = self.projekt().map_or(0, |p| p.podezrele().len());
        self.hlaska(if poskozene > 0 {
            // Poškozené snímky měření zkreslí, rada k vyrovnání by byla mylná.
            let s = crate::vzhled::pocet(
                poskozene,
                ["snímek vypadá", "snímky vypadají", "snímků vypadá"],
                ["frame looks", "frames look"],
            );
            jadro::tf!(
                "{s} poškozeně. Nahradíte je v kroku Fotky.",
                "{s} damaged. You can replace them in the Photos step."
            )
        } else {
            zprava_o_vyrovnani(rezim, castecne, prvni, zapnuto, self.kontrola_dronu())
        });
        if vynechane > 0 {
            let snimky = crate::vzhled::pocet(
                vynechane,
                ["snímek", "snímky", "snímků"],
                ["frame", "frames"],
            );
            let zprava = jadro::tf!(
                "Vystřihl jsem {snimky}, kde se dron prudce otočil. Vrátíte je v panelu Dron.",
                "I cut out {snimky} where the drone turned sharply. You can restore them in the Drone panel."
            );
            self.panel.auto.doplni_vysvetleni(&zprava);
            self.hlaska(zprava);
        }
    }

    /// Vloží do prudkých otoček snímky a změří pohyb znovu.
    pub(crate) fn dopocitej_otocky(&mut self, mista: &[(usize, usize)]) {
        let pred = self.kontrola_dronu().map(|k| k.po);
        let mereni = (self.projekt())
            .and_then(|p| p.stabilizace.as_ref())
            .and_then(|s| s.mereni.clone());
        let n = self.n();
        self.vloz_chybejici(mista);
        self.uzavri_tah();
        self.zmer_pohyb();
        if let (Some(pred), Some(mereni), Some(p)) = (pred, mereni, self.projekt())
            && self.meri_pohyb.is_some()
        {
            self.otocky = Some(Otocky {
                n,
                mereni,
                pred,
                po_vlozeni: Box::new(p.clone()),
            });
        }
    }

    /// Dopočtené otočky nechá jen tam, kde se jimi obraz opravdu zklidnil.
    fn vrat_zbytecne_otocky(&mut self, otocky: Otocky) -> bool {
        // Rozdíl pod desetinu bodu není vidět.
        if (self.kontrola_dronu()).is_some_and(|k| k.po < otocky.pred + 0.1) {
            return false;
        }
        // Úpravy, které mezitím udělal uživatel, krok zpět zahodit nesmí.
        let mut p = otocky.po_vlozeni;
        let beze_zmen = self.projekt().is_some_and(|q| {
            p.stabilizace.clone_from(&q.stabilizace);
            if jadro::stejne_snimky(&p.snimky, &q.snimky) {
                p.snimky.clone_from(&q.snimky);
            }
            *p == *q
        });
        if !beze_zmen {
            return false;
        }
        for _ in 0..2 {
            if self.n() > otocky.n {
                self.zpet(false);
            }
        }
        self.otocky_nepomohly = Some(otocky.mereni);
        self.hlaska(jadro::t!(
            "Dopočtené snímky by obraz nezklidnily, záběr zůstal beze změny.",
            "The added frames wouldn’t make the image steadier, so the shot stays unchanged."
        ));
        true
    }

    /// Poškozené nalezené při přípravě náhledů. Zapíšou se bez vlastního kroku zpět.
    pub(crate) fn zapis_nahledy(&mut self) {
        if self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.synchronizuj();
        if self.uloha(Uloha::Nahledy).is_some() {
            return;
        }
        let Some(v) = self.stroj.vezmi_podezrele(Uloha::Nahledy) else {
            return;
        };
        self.uzavri_tah();
        let cas = self.cas();
        let Some(o) = &mut self.otevreny else { return };
        let mut p = o.p.clone();
        p.nastav_podezrele(&v);
        // Chybějící soubory by značky jen smazaly. Beze změny se projekt neukládá.
        if p == o.p || !p.chybejici().is_empty() {
            return;
        }
        o.historie.dopln_podezrele(&p, &v);
        o.p = p;
        o.revize += 1;
        o.zmeneno = Some(cas);
    }

    fn udalosti(&mut self) {
        let mut skoncilo_blikani =
            self.otisk_behu.is_some() && self.uloha(Uloha::Deflicker).is_none();
        let skoncilo_mereni = self.meri_pohyb.is_some() && self.uloha(Uloha::Stabilizace).is_none();
        for u in self.stroj.udalosti() {
            match u {
                Udalost::Importovano(i) => {
                    self.importuje = false;
                    if i.fotky.is_empty() {
                        self.chyba(jadro::t!(
                            "Ve složce nejsou žádné čitelné fotografie.",
                            "The folder contains no readable photos."
                        ));
                    } else {
                        self.dialog = Some(Dialog::novy_import(i));
                    }
                }
                Udalost::Stabilizace(m) => {
                    if self.meri_pohyb.is_some() {
                        self.zmereny_pohyb = Some(m);
                        if let Some(v) = self.stroj.vezmi_podezrele(Uloha::Stabilizace) {
                            self.zmerene_podezrele = Some(v);
                        }
                    }
                }
                Udalost::Deflicker {
                    korekce,
                    rms,
                    pruchody,
                } => {
                    let export = self.panel.export.vezmi_blikani();
                    let otisk = self.otisk_behu.take();
                    let krivky = self.stroj.krivky();
                    if otisk.is_none() || self.n() != korekce.len() {
                        continue;
                    }
                    let podezrele = self.stroj.vezmi_podezrele(Uloha::Deflicker);
                    if let Some(v) = &podezrele
                        && self.nahrad_v_auto(Faze::Blikani, v)
                    {
                        continue;
                    }
                    let obnova = std::mem::take(&mut self.obnov_blikani);
                    let pred = blikani_pred(&krivky, &korekce);
                    let bez_zmeny = korekce.iter().all(|k| k.ev().abs() < 0.001);
                    self.zapis_auto(Faze::Blikani, |a| {
                        a.uprav(|p| {
                            p.korekce = korekce;
                            p.deflicker.zapnuto = true;
                            if let Some(v) = &podezrele {
                                p.nastav_podezrele(v);
                            }
                        });
                        if obnova && let Some(o) = &mut a.otevreny {
                            o.tah = None;
                        }
                    });
                    self.synchronizuj();
                    if let Some(o) = &mut self.otevreny {
                        (o.bok.otisk, o.bok.vynechane_pri_behu) = otisk.unzip();
                        o.bok.rms_pred = pred;
                        o.bok.rms_po = Some(rms);
                        o.bok.pruchody = pruchody;
                        o.bok.blikani_zastaralo = false;
                    }
                    if export.is_some() {
                        let plati = self.deflicker_plati();
                        self.panel.export.po_blikani(export, plati);
                    }
                    self.hlaska(if rms >= 0.01 {
                        jadro::t!("Blikání se zmenšilo.", "Flicker was reduced.")
                    } else if bez_zmeny {
                        jadro::t!(
                            "Sekvence nebliká, korekce není potřeba.",
                            "The sequence has no flicker and needs no correction."
                        )
                    } else {
                        jadro::t!("Blikání odstraněno", "Flicker removed")
                    });
                }
                Udalost::Exportovano(c, nahrady) => {
                    self.hlaska(jadro::tf!("Uloženo: {}", "Saved: {}", nazev_souboru(&c)));
                    self.panel.export.hotovo(c.clone(), nahrady);
                    if let Some(o) = &mut self.otevreny {
                        o.exportovano = Some(c);
                    }
                }
                Udalost::Upozorneni(s) => self.chyba(s),
                Udalost::Zruseno(u) => {
                    self.chyba_auto(
                        u,
                        jadro::t!("Výpočet byl zrušen.", "Processing was canceled."),
                    );
                    skoncilo_blikani |= u == Uloha::Deflicker;
                    if u == Uloha::Stabilizace {
                        self.ukonci_mereni_pohybu();
                    }
                    self.importuje &= u != Uloha::Import;
                    self.hlaska(match u {
                        Uloha::Dokresleni => continue,
                        Uloha::Import => jadro::t!("Import je zrušený.", "Import canceled."),
                        Uloha::Nahledy => jadro::t!(
                            "Příprava náhledů je zrušená.",
                            "Preview generation canceled."
                        ),
                        Uloha::Stabilizace => jadro::t!(
                            "Měření pohybu je zrušené.",
                            "Motion measurement was canceled."
                        ),
                        Uloha::Deflicker => jadro::t!(
                            "Odstranění blikání je zrušené.",
                            "Flicker removal canceled."
                        ),
                        Uloha::Export => jadro::t!(
                            "Export je zrušený. Neúplný soubor se smazal.",
                            "Export canceled. The partial file was deleted."
                        ),
                    });
                }
                Udalost::Chyba { uloha, text } => {
                    self.chyba_auto(uloha, &text);
                    skoncilo_blikani |= uloha == Uloha::Deflicker;
                    if uloha == Uloha::Stabilizace {
                        self.ukonci_mereni_pohybu();
                    }
                    self.importuje &= uloha != Uloha::Import;
                    self.chyba(text);
                }
            }
        }
        if skoncilo_blikani {
            self.otisk_behu = None;
            if self.panel.export.ceka_na_blikani() {
                self.panel.export.zrus_cekani();
            }
        }
        self.zapis_nahledy();
        // Při změně skupin stroj může zahodit úlohu i její událost.
        if skoncilo_mereni && self.meri_pohyb.is_some() && self.zmereny_pohyb.is_none() {
            self.ukonci_mereni_pohybu();
            self.hlaska(jadro::t!(
                "Měření pohybu je zrušené.",
                "Motion measurement was canceled."
            ));
        }
        if let Err(e) = self.prevez_zapis(false) {
            self.chyba(jadro::tf!(
                "Projekt se nepodařilo uložit. {e}",
                "Couldn’t save the project. {e}"
            ));
        }
        if let Some(v) = self.ukazka.as_ref().and_then(Prace::hotovo) {
            self.ukazka = None;
            match v {
                Some(Ok(c)) => {
                    self.importuje = true;
                    self.stroj.importuj(vec![c]);
                }
                Some(Err(e)) => self.chyba(e),
                None => self.chyba(jadro::t!(
                    "Ukázku se nepodařilo vytvořit.",
                    "Couldn’t create the sample project."
                )),
            }
        }
        let klic = self.klic_obrazu();
        if klic != self.krivky_klic && self.otevreny.is_some() {
            self.krivky_klic = klic;
            self.krivky = self.stroj.krivky();
        }
    }

    // Aktualizace.

    pub fn zkontroluj_aktualizace(&mut self, rucni: bool) {
        self.posledni_kontrola = Some(self.cas());
        if matches!(
            self.akt,
            Akt::Kontrola { .. } | Akt::Priprava { .. } | Akt::Pripravena(..)
        ) {
            return;
        }
        if self.prostredi.offline {
            if rucni {
                self.akt = Akt::Chyba(
                    jadro::t!(
                        "Aplikace běží bez přístupu k síti.",
                        "TimeLapse is offline."
                    )
                    .into(),
                );
            }
            return;
        }
        let ctx = self.ctx.clone();
        self.akt = Akt::Kontrola {
            prace: Prace::spust(&ctx, |_| {
                aktualizace::zkontroluj(REPOZITAR, VERZE).map_err(|e| e.to_string())
            }),
            rucni,
        };
    }
    pub fn stahni_aktualizaci(&mut self) {
        let Akt::Nova(n) = &self.akt else { return };
        let (n, prubeh, ctx) = (n.clone(), aktualizace::Prubeh::default(), self.ctx.clone());
        let (m, q) = (n.clone(), prubeh.clone());
        self.restart = true;
        self.akt = Akt::Priprava {
            nova: n,
            prubeh,
            prace: Prace::spust(&ctx, move |stop| {
                aktualizace::priprav(&m, &q, stop).map_err(|e| e.to_string())
            }),
        };
    }
    /// Proč se restart musí odložit.
    pub fn brani_restartu(&self) -> Option<&'static str> {
        if self
            .stroj
            .prubeh()
            .iter()
            .any(|p| p.uloha != Uloha::Nahledy)
        {
            Some(jadro::t!(
                "Počká se, až doběhne práce na pozadí.",
                "Waiting for background tasks to finish."
            ))
        } else if self.neulozeny() {
            Some(jadro::t!(
                "Nejdřív uložte projekt.",
                "Save the project first."
            ))
        } else if self.asist.bezi() {
            Some(jadro::t!(
                "Počká se na odpověď asistenta.",
                "Waiting for the assistant to reply."
            ))
        } else {
            None
        }
    }
    fn aktualizuj(&mut self) {
        let cas = self.cas();
        if self.nastaveni.kontrolovat
            && !self.prostredi.offline
            && self.posledni_kontrola.is_none_or(|t| cas - t > 86400.)
        {
            self.zkontroluj_aktualizace(false);
        }
        self.akt = match std::mem::replace(&mut self.akt, Akt::Nic) {
            Akt::Kontrola { prace, rucni } => match prace.hotovo() {
                None => Akt::Kontrola { prace, rucni },
                Some(Some(Ok(Some(n)))) => Akt::Nova(n),
                Some(Some(Ok(None))) if rucni => Akt::Aktualni,
                Some(Some(Err(e))) if rucni => Akt::Chyba(e),
                _ => Akt::Nic,
            },
            Akt::Priprava {
                nova,
                prubeh,
                prace,
            } => match prace.hotovo() {
                None => {
                    self.ctx.request_repaint_after_secs(0.1);
                    Akt::Priprava {
                        nova,
                        prubeh,
                        prace,
                    }
                }
                Some(Some(Ok(p))) => Akt::Pripravena(nova, Box::new(p)),
                Some(Some(Err(e))) => Akt::Chyba(e),
                Some(None) => Akt::Chyba(
                    jadro::t!(
                        "Aktualizaci se nepodařilo připravit.",
                        "Couldn’t prepare the update."
                    )
                    .into(),
                ),
            },
            Akt::Pripravena(n, p) if self.restart && self.brani_restartu().is_none() => {
                if !self.over_ulozeni(&Dalsi::Restart) {
                    self.akt = Akt::Pripravena(n, p);
                    return;
                }
                if let Ok(mut k) = self.k_vymene.lock() {
                    *k = Some(*p);
                }
                self.smi_zavrit = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                Akt::Nova(n)
            }
            a => a,
        };
    }

    // Pohyb po sekvenci.

    pub fn jdi(&mut self, i: usize) {
        let n = self.n();
        if n == 0 {
            return;
        }
        self.pohled.snimek = match self.pohled.krok {
            Krok::Upravy if self.pohled.porovnani.is_none() => self.nejblizsi(i.min(n - 1)),
            Krok::Orez => self
                .projekt()
                .and_then(|p| p.snimky.iter().position(|s| !s.vynechan))
                .unwrap_or(0),
            _ => i.min(n - 1),
        };
        self.sleduj_vyber_uprav();
        self.pohled.hraje = None;
        self.osa.ukaz(&mut self.pohled, n);
        self.ctx.request_repaint();
    }
    pub fn posun(&mut self, o: isize) {
        if self.pohled.krok == Krok::Upravy && self.pohled.porovnani.is_none() {
            if let Some(i) = self.sousedni_klic(o > 0) {
                self.osa.zrus_vyber();
                self.jdi(i);
            }
        } else {
            self.jdi(self.pohled.snimek.saturating_add_signed(o));
        }
    }
    pub fn prehraj(&mut self) {
        if self.pohled.porovnani.is_none() && matches!(self.pohled.krok, Krok::Upravy | Krok::Orez)
        {
            return;
        }
        let cas = self.cas();
        if self.pohled.hraje.take().is_none() && self.n() > 1 {
            if self.pohled.snimek + 1 >= self.n() {
                self.pohled.snimek = 0;
                self.sleduj_vyber_uprav();
            }
            self.pohled.hraje = Some((cas, self.pohled.snimek));
        }
    }
    fn hraj(&mut self) {
        let (Some((od, prvni)), Some(p)) = (self.pohled.hraje, self.projekt()) else {
            return;
        };
        let (fps, n) = (p.export.fps.max(1) as f64, self.n());
        if self.pohled.porovnani.is_some() {
            self.hraj_porovnani(od, fps, n);
            return;
        }
        let krok = ((self.cas() - od) * fps) as usize;
        // Vynechané snímky se přeskočí stejně jako ve výsledku.
        let hrane: Vec<usize> = (0..n).filter(|&i| !p.snimky[i].vynechan).collect();
        if hrane.is_empty() {
            self.pohled.hraje = None;
            return;
        }
        let zacatek = hrane.partition_point(|&i| i < prvni);
        self.pohled.snimek = hrane[(zacatek + krok) % hrane.len()];
        self.osa.ukaz(&mut self.pohled, n);
        self.ctx.request_repaint_after_secs((1. / fps) as f32 / 2.);
    }

    // Klíče.

    /// Který klíč se úpravou na současném snímku změní.
    pub fn cilovy_klic(&self) -> usize {
        self.nejblizsi(self.pohled.snimek)
    }
    fn nejblizsi(&self, i: usize) -> usize {
        self.projekt()
            .and_then(|p| p.klice.keys().min_by_key(|k| k.abs_diff(i)))
            .copied()
            .unwrap_or(0)
    }
    fn vybrane_klice(&self) -> Vec<usize> {
        self.oznacene()
            .into_iter()
            .filter(|i| self.projekt().is_some_and(|p| p.klice.contains_key(i)))
            .collect()
    }
    pub fn zapis_upravy(&mut self, mut u: Upravy) {
        self.sleduj_vyber_uprav();
        u.omez();
        let k = self.cilovy_klic();
        let vyber = self.vybrane_klice();
        let i = self.pohled.snimek;
        self.uprav(|p| {
            if vyber.len() >= 2 && vyber.contains(&i) {
                Self::uprav_vyber(p, &vyber, k, &u);
            } else {
                p.klice.insert(k, u);
            }
        });
    }

    fn uprav_vyber(p: &mut Projekt, vyber: &[usize], i: usize, u: &Upravy) {
        let pred = p.upravy(i);
        // Všechny výchozí hodnoty musí pocházet ze stejné interpolace.
        let zmeny: Vec<_> = vyber
            .iter()
            .map(|&j| (j, Self::sluc_upravy(&p.upravy(j), &pred, u)))
            .collect();
        p.klice.extend(zmeny);
    }
    /// Přenese celé hodnoty parametrů, které se od základu liší.
    pub fn sluc_upravy(cil: &Upravy, zaklad: &Upravy, aktualni: &Upravy) -> Upravy {
        let mut vysledek = cil.clone();
        fn prenes<T: PartialEq + Clone>(cil: &mut T, pred: &T, po: &T) {
            if po != pred {
                cil.clone_from(po);
            }
        }
        macro_rules! pole {
            ($cil:expr, $pred:expr, $po:expr; $($pole:ident),+ $(,)?) => {
                $(prenes(&mut $cil.$pole, &$pred.$pole, &$po.$pole);)+
            }
        }
        pole!(vysledek, zaklad, aktualni;
            expozice, kontrast, svetla, stiny, bila, cerna, krivka, teplota, odstin, zivost,
            sytost, zretelnost, opar, doostreni, sum, vinetace,
        );
        pole!(vysledek.detail, zaklad.detail, aktualni.detail;
            textura, polomer, maskovani, barevny_sum, zrno, velikost_zrna,
            vinetace_stred, vinetace_kulatost, vinetace_mekkost,
        );
        pole!(vysledek.tonovani, zaklad.tonovani, aktualni.tonovani; vyvazeni, prolnuti);
        for (i, kolo) in vysledek.tonovani.kola.iter_mut().enumerate() {
            pole!(kolo, zaklad.tonovani.kola[i], aktualni.tonovani.kola[i]; odstin, sytost, jas);
        }
        for (i, krivka) in vysledek.krivky_rgb.0.iter_mut().enumerate() {
            prenes(krivka, &zaklad.krivky_rgb.0[i], &aktualni.krivky_rgb.0[i]);
        }
        for (i, barva) in vysledek.hsl.iter_mut().enumerate() {
            for (j, slozka) in barva.iter_mut().enumerate() {
                prenes(slozka, &zaklad.hsl[i][j], &aktualni.hsl[i][j]);
            }
        }
        // Nejdřív uvolníme místo pro případné nové masky.
        vysledek.masky.retain(|m| {
            !zaklad.masky.iter().any(|z| z.id == m.id)
                || aktualni.masky.iter().any(|a| a.id == m.id)
        });
        for po in &aktualni.masky {
            let volno = vysledek.masky.len() < MASEK;
            let pred = zaklad.masky.iter().find(|m| m.id == po.id);
            let cil = vysledek.masky.iter_mut().find(|m| m.id == po.id);
            match (pred, cil) {
                (Some(z), Some(m)) => {
                    pole!(m, z, po; tvar, mekkost, sila, obratit, jas);
                    pole!(m.upravy, z.upravy, po.upravy;
                        expozice, kontrast, svetla, stiny, teplota, odstin, sytost, zretelnost,
                    );
                }
                (None, None) if volno => vysledek.masky.push(*po),
                _ => {}
            }
        }
        vysledek
    }

    pub(crate) fn sleduj_vyber_uprav(&mut self) {
        let i = self.pohled.snimek;
        if self
            .pohled
            .zaklad_uprav
            .as_ref()
            .is_none_or(|(snimek, _)| *snimek != i)
        {
            self.pohled.zaklad_uprav = self.projekt().map(|p| (i, p.upravy(i)));
        }
    }

    fn zmeny_klicu(
        p: &Projekt,
        zaklad: &Upravy,
        aktualni: &Upravy,
    ) -> Option<Vec<(usize, Upravy)>> {
        if zaklad == aktualni {
            return None;
        }
        Some(
            p.klice
                .iter()
                .filter_map(|(&k, u)| {
                    let sloucene = Self::sluc_upravy(u, zaklad, aktualni);
                    (*u != sloucene).then_some((k, sloucene))
                })
                .collect(),
        )
    }

    pub fn pouzij_upravy_na_klice(&mut self) {
        self.sleduj_vyber_uprav();
        let Some(p) = self.projekt().filter(|p| p.klice.len() >= 2) else {
            return;
        };
        let i = self.pohled.snimek;
        let aktualni = p.upravy(i);
        let Some((_, zaklad)) = &self.pohled.zaklad_uprav else {
            return;
        };
        let Some(zmeny) = Self::zmeny_klicu(p, zaklad, &aktualni) else {
            self.hlaska(jadro::t!(
                "Od výběru záchytné fotky se nic nezměnilo.",
                "Nothing changed since you selected this keyframe."
            ));
            return;
        };
        let n = zmeny.len();
        if n > 0 {
            self.uzavri_tah();
            self.uprav(|p| p.klice.extend(zmeny));
            self.uzavri_tah();
        }
        self.pohled.zaklad_uprav = self.projekt().map(|p| (i, p.upravy(i)));
        self.hlaska(match n {
            1 => jadro::t!("Změněna 1 záchytná fotka.", "Changed 1 keyframe.").to_owned(),
            2..=4 => jadro::tf!("Změněny {n} záchytné fotky.", "Changed {n} keyframes."),
            _ => jadro::tf!("Změněno {n} záchytných fotek.", "Changed {n} keyframes."),
        });
    }

    pub(crate) fn nahrad_upravy(&mut self, mut u: Upravy) {
        self.sleduj_vyber_uprav();
        u.omez();
        let k = self.cilovy_klic();
        let vyber = self.vybrane_klice();
        self.uprav(|p| Self::nahrad_vyber(p, &vyber, k, u));
    }

    fn nahrad_vyber(p: &mut Projekt, vyber: &[usize], k: usize, u: Upravy) {
        if vyber.is_empty() {
            p.klice.insert(k, u);
        } else {
            p.klice.extend(vyber.iter().map(|&i| (i, u.clone())));
        }
    }

    pub fn pouzij_vzhled(&mut self, u: Upravy) {
        self.uzavri_tah();
        self.nahrad_upravy(u);
        self.uzavri_tah();
    }

    pub fn prepni_klic(&mut self) {
        let i = self.pohled.snimek;
        if matches!(self.pohled.krok, Krok::Orez | Krok::Upravy) {
            return;
        }
        if self.projekt().is_some_and(|p| p.klice.contains_key(&i)) {
            self.uprav(|p| {
                p.odeber_zachytnou(i);
            });
        } else {
            self.oznac_vzorove(&[i]);
        }
    }
    pub fn sousedni_klic(&self, vpred: bool) -> Option<usize> {
        let (p, i) = (self.projekt()?, self.pohled.snimek);
        if vpred {
            p.klice.range(i + 1..).next().map(|(k, _)| *k)
        } else {
            p.klice.range(..i).next_back().map(|(k, _)| *k)
        }
    }
    pub fn kopiruj_upravy(&mut self) {
        if !self.je_zachytna() {
            return;
        }
        let Some(p) = self.projekt() else { return };
        let u = p.upravy(self.pohled.snimek);
        if let Ok(s) = serde_json::to_string(&u) {
            self.ctx.copy_text(s);
        }
        self.schranka = Some(u);
        self.hlaska(jadro::t!("Úpravy jsou zkopírované.", "Edits copied."));
    }
    fn je_zachytna(&self) -> bool {
        self.pohled.krok != Krok::Orez
            && self
                .projekt()
                .is_some_and(|p| p.klice.contains_key(&self.pohled.snimek))
    }
    pub fn vloz_upravy(&mut self, text: Option<&str>) {
        if !self.je_zachytna() {
            return;
        }
        let u = text
            .and_then(|s| serde_json::from_str::<Upravy>(s).ok())
            .or_else(|| self.schranka.clone());
        match u {
            Some(u) => {
                self.nahrad_upravy(u);
                self.hlaska(jadro::t!("Úpravy jsou vložené.", "Edits pasted."));
            }
            None => self.hlaska(jadro::t!(
                "Ve schránce nejsou žádné úpravy.",
                "The clipboard contains no edits."
            )),
        }
    }
    pub fn smaz_vybrane(&mut self) {
        if let Some(k) = self.pohled.oblast.take() {
            self.uprav(|p| {
                if k < p.deflicker.oblasti.len() {
                    p.deflicker.oblasti.remove(k);
                }
            });
        } else if self
            .projekt()
            .is_some_and(|p| p.klice.contains_key(&self.pohled.snimek))
        {
            self.prepni_klic();
        }
    }
    pub fn viditelne_kroky(&self) -> Vec<Krok> {
        let hdr = self.ma_serie();
        Krok::VSE
            .into_iter()
            .filter(|k| hdr || *k != Krok::Hdr)
            .collect()
    }
    fn over_krok(&mut self) {
        if let Some(o) = &mut self.otevreny {
            o.p.dopln_zachytnou();
            if self.pohled.krok == Krok::Upravy {
                self.osa.over_klice(&o.p);
            }
        }
        if matches!(self.pohled.krok, Krok::Orez | Krok::Upravy) {
            self.jdi(self.pohled.snimek);
        }
    }
    pub fn nastav_krok(&mut self, k: Krok) {
        self.zavri_porovnani();
        if k != Krok::Orez
            && let Some(o) = self.pohled.orez.take()
        {
            self.pohled.snimek = o.snimek.min(self.n().saturating_sub(1));
        }
        if self.pohled.krok != k {
            self.zrus_vyber_bodu_jasu();
            self.osa.zrus_vyber();
            self.asist.ukaz_navrh = false;
            self.pohled.zaklad_uprav = None;
        }
        self.pohled.krok = k;
        self.pohled.asistent = false;
        self.pohled.hraje = None;
        self.pohled.nastroj = Default::default();
        if k == Krok::Orez && self.pohled.orez.is_none() {
            self.osa.plocha = None;
            self.osa.radek_klicu = None;
            self.pohled.pred = false;
            self.pohled.orez = Some(crate::nahled::Orez {
                snimek: self.pohled.snimek,
                pomer: crate::nahled::Pomer::Volny,
            });
        }
        if k != Krok::Deflicker {
            self.pohled.oblast = None;
        }
        self.over_krok();
    }
    // Klávesy.

    fn klavesy(&mut self) {
        let ctx = self.ctx.clone();
        if ctx.text_edit_focused() {
            return;
        }
        const P: Modifiers = Modifiers::COMMAND;
        const PS: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        let zkratka = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if self.dialog.is_some() || egui::Popup::is_any_open(&ctx) {
            return;
        }
        #[cfg(windows)]
        for (k, p) in [
            (Key::W, crate::nabidka::Prikaz::Zavrit),
            (Key::Q, crate::nabidka::Prikaz::Ukoncit),
        ] {
            if zkratka(P, k) {
                return self.prikaz(p);
            }
        }
        if zkratka(P, Key::O) {
            return self.vyber_projekt();
        }
        if zkratka(P, Key::N) || zkratka(P, Key::I) {
            return self.vyber_fotografie();
        }
        if zkratka(P, Key::Comma) {
            self.dialog = Some(Dialog::Nastaveni);
            return;
        }
        if zkratka(Modifiers::NONE, Key::Questionmark)
            || zkratka(Modifiers::SHIFT, Key::Questionmark)
            || ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Text(t) if t == "?"))
            })
        {
            self.dialog = Some(Dialog::Zkratky);
            return;
        }
        if self.otevreny.is_none() {
            return;
        }
        if !matches!(self.pohled.krok, Krok::Orez | Krok::Upravy)
            && self.pohled.tabulka
            && zkratka(P, Key::A)
        {
            self.osa.vyber_vse(self.n(), self.pohled.snimek);
        }
        if zkratka(PS, Key::S) {
            self.uloz(true);
        } else if zkratka(P, Key::S) {
            self.uloz(false);
        }
        if zkratka(PS, Key::Z) {
            self.zpet(true);
        } else if zkratka(P, Key::Z) {
            self.zpet(false);
        }
        if zkratka(P, Key::E) {
            self.nastav_krok(Krok::Export);
        }
        for (i, k) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            // Česká klávesnice má v horní řadě „+ěšč“, proto rozhoduje i poloha klávesy.
            let cislo = ctx.input_mut(|i| {
                let puvodne = i.events.len();
                i.events.retain(|e| {
                    !matches!(e, egui::Event::Key { key, physical_key, pressed: true, modifiers, .. }
                        if (*key == k || *physical_key == Some(k)) && modifiers.matches_exact(P))
                });
                i.events.len() < puvodne
            });
            if cislo && let Some(&k) = self.viditelne_kroky().get(i) {
                self.nastav_krok(k);
            }
        }
        let schranka: Vec<_> = ctx.input(|i| {
            i.events
                .iter()
                .filter(|e| matches!(e, egui::Event::Copy | egui::Event::Paste(_)))
                .cloned()
                .collect()
        });
        for e in schranka {
            match e {
                egui::Event::Copy => self.kopiruj_upravy(),
                egui::Event::Paste(s) => self.vloz_upravy(Some(&s)),
                _ => {}
            }
        }
        if self.pohled.porovnani.is_some() {
            if zkratka(Modifiers::NONE, Key::Escape) {
                self.zavri_porovnani();
                return;
            }
            if zkratka(Modifiers::NONE, Key::Space) {
                self.prehraj();
                return;
            }
        }
        const N: Modifiers = Modifiers::NONE;
        let fokus = ctx.memory(|m| m.focused().is_some());
        if (zkratka(N, Key::Delete) || zkratka(N, Key::Backspace))
            && !self.smaz_bod_jasu()
            && !fokus
            && !self.smaz_v_nastroji()
        {
            self.smaz_vybrane();
        }
        // Zaměřený ovládací prvek má před zkratkami bez klávesy ⌘ přednost.
        if fokus {
            return;
        }
        if zkratka(N, Key::Space) {
            self.prehraj();
        }
        if zkratka(Modifiers::SHIFT, Key::ArrowLeft) {
            self.posun(-10);
        } else if zkratka(N, Key::ArrowLeft) {
            self.posun(-1);
        }
        if zkratka(Modifiers::SHIFT, Key::ArrowRight) {
            self.posun(10);
        } else if zkratka(N, Key::ArrowRight) {
            self.posun(1);
        }
        if zkratka(N, Key::ArrowUp)
            && let Some(k) = self.sousedni_klic(false)
        {
            self.jdi(k);
        }
        if zkratka(N, Key::ArrowDown)
            && let Some(k) = self.sousedni_klic(true)
        {
            self.jdi(k);
        }
        if zkratka(N, Key::Home) {
            self.jdi(0);
        }
        if zkratka(N, Key::End) {
            self.jdi(usize::MAX);
        }
        if !ctx.input(|i| i.modifiers.command) && zkratka(N, Key::C) {
            self.prepni_orez();
        }
        if zkratka(N, Key::K) {
            self.prepni_klic();
        }
        if zkratka(N, Key::Backslash) || zkratka(N, Key::B) {
            self.pohled.pred = !self.pohled.pred;
        }
        if zkratka(N, Key::Z) {
            self.pohled.meritko = if self.pohled.meritko == 0. { 1. } else { 0. };
        }
        // Esc se nespotřebuje: rozepsané číselné pole, které se kreslí až potom,
        // by jinak hodnotu místo zahození uložilo.
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.pohled.nastroj = Default::default();

            self.pohled.oblast = None;
            self.osa.zrus_vyber();
        }
    }

    // Rozložení.

    fn horni_lista(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        #[cfg(unix)]
        {
            let tazeni = ui.interact(r, ui.scope_id().with("okno"), Sense::click_and_drag());
            if tazeni.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if tazeni.double_clicked() {
                let m = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
            }
        }
        let y = r.center().y;

        // Kroky uprostřed okna.
        let mut kroky = Rect::NOTHING;
        if self.otevreny.is_some() {
            let viditelne = self.viditelne_kroky();
            let mut pred = None;
            for (k, c) in viditelne.iter().zip(rozmisteni_kroku(ui, r, &viditelne)) {
                if let Some(x) = pred
                    && c.left() - x >= 20.
                {
                    ikony::kresli(
                        ui.painter(),
                        pos2((c.left() + x) * 0.5, y),
                        Ikona::Vpravo,
                        TEXT3,
                    );
                }
                self.krok(ui, *k, c);
                kroky = kroky.union(c);
                pred = Some(c.right());
            }
        }
        // Název projektu vlevo.
        let vlevo = r.left() + SEMAFOR;
        let konec = if kroky.is_positive() {
            kroky.left() - 16.
        } else {
            r.center().x
        };
        if konec - vlevo >= 96.
            && let Some(o) = &self.otevreny
        {
            let nazev = if o.cesta.is_some() {
                o.p.nazev.clone()
            } else {
                jadro::tf!("{} (neuloženo)", "{} (unsaved)", o.p.nazev)
            };
            let c = Rect::from_min_max(pos2(vlevo, y - 14.), pos2(konec, y + 14.));
            let t = text_do(
                ui.painter(),
                c.left_center(),
                Align2::LEFT_CENTER,
                &nazev,
                zaklad(),
                TEXT2,
                c.width(),
            );
            ui.interact(t, ui.scope_id().with("nazev"), Sense::hover())
                .on_hover_text(o.slozka().display().to_string());
        }

        // Akce vpravo.
        let pravo = Rect::from_min_max(
            pos2(r.right() - 300., r.top()),
            pos2(r.right() - 12., r.bottom()),
        );
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(pravo)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        u.spacing_mut().item_spacing.x = 4.;
        if IkonaTl::nova(
            Ikona::Nastaveni,
            jadro::t!(
                crate::platforma("Nastavení (⌘,)", "Nastavení (Ctrl+,)"),
                crate::platforma("Settings (⌘,)", "Settings (Ctrl+,)")
            ),
        )
        .ukaz(&mut u)
        .clicked()
        {
            self.dialog = Some(Dialog::Nastaveni);
        }
        if IkonaTl::nova(
            Ikona::Ucty,
            jadro::t!("Účty Claude a ChatGPT", "Claude and ChatGPT accounts"),
        )
        .ukaz(&mut u)
        .clicked()
        {
            self.obnov_ucty();
            self.dialog = Some(Dialog::Ucty);
        }
        if self.otevreny.is_some() {
            if IkonaTl::nova(
                Ikona::Ulozit,
                jadro::t!(
                    crate::platforma("Uložit (⌘S)", "Uložit (Ctrl+S)"),
                    crate::platforma("Save (⌘S)", "Save (Ctrl+S)")
                ),
            )
            .ukaz(&mut u)
            .clicked()
            {
                self.uloz(false);
            }
            let (z, v) = self.otevreny.as_ref().map_or((false, false), |o| {
                (o.historie.lze_zpet(), o.historie.lze_vpred())
            });
            if IkonaTl::nova(
                Ikona::Vpred,
                jadro::t!(
                    crate::platforma("Vpřed (⇧⌘Z)", "Vpřed (Ctrl+Shift+Z)"),
                    crate::platforma("Redo (⇧⌘Z)", "Redo (Ctrl+Shift+Z)")
                ),
            )
            .povoleno(v)
            .ukaz(&mut u)
            .clicked()
            {
                self.zpet(true);
            }
            if IkonaTl::nova(
                Ikona::Zpet,
                jadro::t!(
                    crate::platforma("Zpět (⌘Z)", "Zpět (Ctrl+Z)"),
                    crate::platforma("Undo (⌘Z)", "Undo (Ctrl+Z)")
                ),
            )
            .povoleno(z)
            .ukaz(&mut u)
            .clicked()
            {
                self.zpet(false);
            }
        }
    }
    pub(crate) fn ma_serie(&self) -> bool {
        self.projekt()
            .is_some_and(|p| p.snimky.iter().any(|s| s.pocet_fotek() > 1))
    }

    pub fn krok_hotovy(&self, k: Krok) -> bool {
        let Some(o) = &self.otevreny else {
            return false;
        };
        match k {
            Krok::Import
            | Krok::Hdr
            | Krok::Upravy
            | Krok::Orez
            | Krok::Zachytne
            | Krok::Rozpocet
            | Krok::Vyrovnani => false,
            Krok::Deflicker => self.deflicker_plati() == Some(true),
            Krok::Export => o.exportovano.is_some(),
        }
    }
    fn krok(&mut self, ui: &mut Ui, k: Krok, c: Rect) {
        let o = ui.interact(c, ui.scope_id().with(("krok", k as u8)), Sense::click());
        let ted = self.pohled.krok == k;
        let hotovo = self.krok_hotovy(k);
        let p = ui.painter();
        if ted || o.hovered() || o.has_focus() {
            p.rect_filled(
                c,
                15.,
                if ted {
                    PRVEK
                } else {
                    PRVEK.gamma_multiply(0.6)
                },
            );
        }
        let s = pos2(c.left() + 16., c.center().y);
        let barva = if ted || o.hovered() { TEXT } else { TEXT2 };
        let zastarale = k == Krok::Deflicker && !hotovo && self.deflicker_plati() == Some(false);
        if hotovo {
            p.circle_filled(
                s,
                9.,
                if ted {
                    MODRA
                } else {
                    HOTOVO.gamma_multiply(0.2)
                },
            );
            ikony::kresli(
                p,
                s,
                Ikona::Hotovo,
                if ted { Color32::WHITE } else { HOTOVO },
            );
        } else if zastarale {
            p.circle_filled(s, 3.5, VAROVANI);
        }
        let (bod, kotva) = if hotovo || zastarale {
            (pos2(c.left() + 31., c.center().y), Align2::LEFT_CENTER)
        } else {
            (c.center(), Align2::CENTER_CENTER)
        };
        text(
            p,
            bod,
            kotva,
            k.nazev(),
            if ted { tucne(13.) } else { zaklad() },
            barva,
        );
        let popis = jadro::tf!(
            "Krok {}{}",
            "Step {}{}",
            k.nazev(),
            if hotovo {
                jadro::t!(", hotovo", ", done")
            } else if zastarale {
                jadro::t!(", úpravy se změnily", ", edits changed")
            } else {
                ""
            }
        );
        o.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::Tab, true, ted, &popis));
        if o.clicked() {
            self.nastav_krok(k);
        }
    }

    fn stavovy_radek(&mut self, ui: &mut Ui) {
        let r = ui.max_rect().shrink2(vec2(OKRAJ, 0.));
        let mut u = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let ukaz = |ui: &mut Ui, s: &str, b: Color32| {
            let w = sirka(ui, s, male());
            let (r, o) = ui.allocate_exact_size(vec2(w, 20.), Sense::hover());
            text(
                ui.painter(),
                r.left_center(),
                Align2::LEFT_CENTER,
                s,
                male(),
                b,
            );
            o.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, s));
            o
        };
        // Úlohy s vlastním panelem se ukazují i tady, aby je bylo vidět z každého kroku.
        let mut prubeh = self.stroj.prubeh();
        prubeh.sort_by_key(|q| !matches!(q.uloha, Uloha::Dokresleni | Uloha::Import));
        for q in prubeh.iter().take(2) {
            let nazev = match q.uloha {
                Uloha::Import => jadro::t!("Čtení fotografií", "Reading photos"),
                Uloha::Nahledy => jadro::t!("Příprava náhledů", "Generating previews"),
                Uloha::Deflicker => jadro::t!("Odstranění blikání", "Removing flicker"),
                Uloha::Dokresleni => jadro::t!("Učení pro dokreslení", "Learning to fill edges"),
                Uloha::Stabilizace => jadro::t!("Měření pohybu", "Measuring motion"),
                Uloha::Export => "Export",
            };
            // Import hlásí, co právě dělá, třeba stahování z iCloudu.
            let nazev = if q.uloha == Uloha::Import && !q.popis.is_empty() {
                &q.popis
            } else {
                nazev
            };
            ukaz(&mut u, nazev, TEXT2);
            let (b, _) = u.allocate_exact_size(vec2(120., 4.), Sense::hover());
            u.painter().rect_filled(b, 2., PRVEK_NAD);
            u.painter().rect_filled(
                Rect::from_min_size(
                    b.min,
                    vec2((b.width() * q.podil().clamp(0., 1.)).max(4.), 4.),
                ),
                2.,
                MODRA,
            );
            ukaz(
                &mut u,
                &jadro::tf!(
                    "{} z {}",
                    "{} of {}",
                    cislo(q.hotovo as f64, 0),
                    cislo(q.celkem as f64, 0)
                ),
                TEXT2,
            );
            // Na úvodu má import vlastní tlačítko, s otevřeným projektem jen tady.
            if (q.uloha == Uloha::Dokresleni || q.uloha == Uloha::Import && self.otevreny.is_some())
                && u.small_button(jadro::t!("Zrušit", "Cancel")).clicked()
            {
                self.stroj.zrus(q.uloha);
                self.importuje &= q.uloha != Uloha::Import;
            }
            u.add_space(12.);
        }
        if prubeh.is_empty() {
            if let Some(o) = &self.otevreny {
                let s = match (&o.cesta, o.ulozena_revize == o.revize) {
                    (_, false) => jadro::t!("Ukládá se…", "Saving…"),
                    (Some(_), true) => jadro::t!("Všechny změny jsou uložené", "All changes saved"),
                    (None, true) => jadro::t!(
                        crate::platforma(
                            "Rozpracovaný projekt, uložte ho klávesami ⌘S",
                            "Rozpracovaný projekt, uložte ho klávesami Ctrl+S"
                        ),
                        crate::platforma(
                            "Unsaved project. Press ⌘S to save",
                            "Unsaved project. Press Ctrl+S to save"
                        )
                    ),
                };
                ukaz(&mut u, s, TEXT3);
            }
        } else {
            self.obnov_prubeh(0.1);
        }
        let mut v = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        ukaz(&mut v, &format!("TimeLapse {VERZE}"), TEXT3);
        let nova = match &self.akt {
            Akt::Nova(n) => Some(jadro::tf!("Nová verze {}", "New version {}", n.verze)),
            Akt::Priprava { prubeh, .. } => Some(jadro::tf!(
                "{} {}\u{a0}%",
                "{} {}%",
                prubeh.faze(),
                (prubeh.podil() * 100.).round()
            )),
            Akt::Pripravena(..) => {
                Some(jadro::t!("Aktualizace je připravená", "Update ready").into())
            }
            _ => None,
        };
        if let Some(s) = nova {
            v.add_space(8.);
            let o = odznak(&mut v, &s, MODRA_SVETLA).interact(Sense::click());
            if o.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.dialog = Some(Dialog::Aktualizace);
            }
        }
    }

    fn hlasky_ui(&mut self, plocha: Rect) {
        let cas = self.cas();
        self.hlasky.retain(|h| h.konec > cas);
        let mut y = plocha.bottom() - 16.;
        let mut zavrit = None;
        for (k, h) in self.hlasky.iter().enumerate().rev() {
            self.ctx
                .request_repaint_after_secs((h.konec - cas).max(0.05) as f32);
            let sir = (plocha.width() - 48.).clamp(240., 460.);
            let o = egui::Area::new(egui::Id::unique(("hlaska", k)))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(plocha.center().x, y))
                .pivot(Align2::CENTER_BOTTOM)
                .show(&self.ctx, |ui| {
                    let mut job =
                        egui::text::LayoutJob::simple(h.text.clone(), zaklad(), TEXT, sir - 76.);
                    job.sections[0].format.line_height = Some(18.);
                    let g = ui.painter().layout_job(job);
                    let v = vec2(g.size().x + 76., g.size().y + 20.);
                    let (r, _) = ui.allocate_exact_size(v, Sense::hover());
                    let p = ui.painter();
                    p.rect(
                        r,
                        10.,
                        Color32::from_rgb(50, 50, 46),
                        Stroke::new(1., PRVEK_VYBRANY),
                        egui::StrokeKind::Inside,
                    );
                    let (i, b) = if h.chyba {
                        (Ikona::Varovani, CHYBA)
                    } else {
                        (Ikona::Hotovo, HOTOVO)
                    };
                    ikony::kresli(p, pos2(r.left() + 20., r.top() + 19.), i, b);
                    p.galley(pos2(r.left() + 38., r.top() + 10.), g, TEXT);
                    let z = Rect::from_center_size(
                        pos2(r.right() - 19., r.top() + 19.),
                        Vec2::splat(24.),
                    );
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(z));
                    let zavira =
                        IkonaTl::nova(Ikona::Krizek, jadro::t!("Zavřít zprávu", "Dismiss message"))
                            .velikost(24.)
                            .barva(TEXT2)
                            .ukaz(&mut c)
                            .clicked();
                    ui.response().widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Alert, true, &h.text)
                    });
                    zavira
                });
            if o.inner {
                zavrit = Some(k);
            }
            y -= o.response.rect.height() + 8.;
        }
        if let Some(k) = zavrit {
            self.hlasky.remove(k);
        }
    }

    fn pretazeni(&mut self, ui: &mut Ui) {
        let (nad, pustene) =
            ui.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone()));
        if nad {
            let r = ui.ctx().content_rect();
            let p = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("pretazeni"),
            ));
            p.rect_filled(r, 0., Color32::from_black_alpha(150));
            let c = r.shrink(24.);
            p.rect_stroke(
                c,
                14.,
                Stroke::new(2., MODRA_SVETLA),
                egui::StrokeKind::Inside,
            );
            text(
                &p,
                c.center(),
                Align2::CENTER_CENTER,
                jadro::t!("Pusťte fotografie nebo projekt", "Drop photos or a project"),
                tucne(20.),
                TEXT,
            );
        }
        #[cfg_attr(windows, allow(unused_mut))]
        let mut cesty: Vec<PathBuf> = pustene
            .into_iter()
            .map(|f| f.path().to_path_buf())
            .collect();
        // Soubor z Finderu počká, až se zavře otevřený dialog.
        #[cfg(target_os = "macos")]
        if self.vyber.is_none() && self.dialog.is_none() {
            cesty.extend(apple::otevrene_soubory());
        }
        if !cesty.is_empty() {
            self.prijmi(cesty);
        }
    }

    fn zavirani(&mut self) {
        if self.smi_zavrit || !self.ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.vyber.is_some() {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if self.uloha(Uloha::Export).is_some() || self.neulozeny() {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.prejdi(Dalsi::UkonceniAplikace);
        } else if self.over_ulozeni(&Dalsi::UkonceniAplikace) {
            self.smi_zavrit = true;
        } else {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }
}

pub(crate) fn neklid_obrazu(k: &jadro::stabilizace::Kontrola) -> String {
    let cislo = |x: f32| {
        let cislo = format!("{x:.1}");
        jadro::t!(cislo.replace('.', ","), cislo)
    };
    let (pred, po) = (cislo(k.pred), cislo(k.po));
    jadro::tf!(
        "Neklid obrazu klesl z {pred} na {po} bodu.",
        "Image shake dropped from {pred} to {po} pixels."
    )
}

fn zprava_o_vyrovnani(
    rezim: jadro::RezimStabilizace,
    castecne: bool,
    prvni: bool,
    zapnuto: bool,
    kontrola: Option<&jadro::stabilizace::Kontrola>,
) -> String {
    if !zapnuto && kontrola.is_some_and(|k| k.klidny) {
        return jadro::t!(
            "Záběr je klidný, vyrovnání nepotřebuje.",
            "The shot is steady; it needs no stabilization."
        )
        .into();
    }
    if !zapnuto {
        return jadro::t!(
            if prvni {
                "Záběr je dost klidný, vyrovnání by ho zhoršilo. Zůstalo proto vypnuté."
            } else {
                "Pohyb je změřený. Vyrovnání zůstalo vypnuté."
            },
            if prvni {
                "The footage is already steady and stabilization would make it worse, so it was left off."
            } else {
                "Motion measured. Stabilization remains off."
            },
        )
        .into();
    }
    match (rezim, castecne) {
        (jadro::RezimStabilizace::Zamknout, true) => jadro::t!(
            "Záběr je vyrovnaný jen zčásti, kamera se hodně posouvá. Zkuste volbu Kolejnice.",
            "The footage is only partly stabilized because the camera moves a lot. Try Slider."
        ),
        (jadro::RezimStabilizace::Plynule, true) => jadro::t!(
            "Záběr je vyrovnaný jen zčásti. Pomůže vyšší přiblížení.",
            "The footage is only partly stabilized. A higher maximum zoom will help."
        ),
        (_, false) => {
            if let Some(k) = kontrola.filter(|k| k.po < k.pred) {
                let neklid = neklid_obrazu(k);
                return jadro::tf!(
                    "Roztřesený záběr je vyrovnaný. {neklid}",
                    "Shaky footage stabilized. {neklid}"
                );
            }
            jadro::t!(
                "Roztřesený záběr je vyrovnaný.",
                "Shaky footage stabilized."
            )
        }
    }
    .into()
}

#[test]
fn dron_hlasi_automaticke_vypnuti() {
    assert_eq!(
        zprava_o_vyrovnani(jadro::RezimStabilizace::Zamknout, false, true, false, None),
        jadro::t!(
            "Záběr je dost klidný, vyrovnání by ho zhoršilo. Zůstalo proto vypnuté.",
            "The footage is already steady and stabilization would make it worse, so it was left off."
        )
    );
}

/// Velikost blikání před korekcí: odchylka vyrovnané křivky od cíle v EV.
fn blikani_pred(k: &stroj::Krivky, korekce: &[Korekce]) -> Option<f64> {
    let v: Vec<f64> = k
        .puvodni
        .iter()
        .zip(&k.cil)
        .zip(korekce)
        .map(|((a, b), c)| (a + c.skok - b) as f64)
        .filter(|x| x.is_finite())
        .collect();
    (!v.is_empty()).then(|| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt())
}

/// Maže jen složku uvnitř Rozpracovaných, nikdy projekt uživatele.
fn smaz_rozpracovany(p: &Prostredi, cesta: &Path) {
    if cesta.parent() == Some(&p.rozpracovane()) && je_projekt(cesta) {
        let _ = std::fs::remove_dir_all(cesta);
    }
}
pub fn smaz_opustene(p: &Prostredi, v: &[Nedavny]) {
    for n in v {
        smaz_rozpracovany(p, &n.cesta);
    }
}

impl eframe::App for Aplikace {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.argumenty_aktualizace.is_some() {
            if ctx.cumulative_frame_nr() < 3 {
                ctx.request_repaint();
            } else if let Some(args) = self.argumenty_aktualizace.take() {
                aktualizace::potvrd_spusteni(args.into_iter());
            }
        }
        self.over_vyber();
        if self.smi_zavrit {
            return;
        }
        // Dokud je otevřený dialog souboru, na pozadí se nic nemění ani nezavírá.
        if self.vyber.is_some() {
            self.zavirani();
            return;
        }
        // Vstup dál probouzí eframe ihned. Odložené žádosti od pracovníků
        // se sloučí a na rozdíl od request_repaint nevyžádají druhý snímek.
        if let Some(b) = &self.pomaly_prubeh {
            b.store(!self.stroj.prubeh().is_empty(), Relaxed);
        }
        self.udalosti();
        self.uloz_zmereny_pohyb();
        if self.obnov_mereni && self.lze_zmerit_pohyb() && !ctx.input(|i| i.pointer.any_down()) {
            self.obnov_mereni = false;
            if self.projekt().is_some_and(Projekt::chybi_mereni_pohybu) {
                self.zmer_pohyb();
                self.automaticke_mereni = true;
            }
        }
        self.ceka_export();
        self.obnov_plan_dronu();
        if self.meri_pohyb.is_none()
            && matches!(self.stroj.stav_dokresleni(), stroj::StavDokresleni::Chybi)
        {
            self.stroj.nauc_dokresleni();
        }
        self.asistent_logika();
        self.aktualizuj();
        self.zavirani();
        self.automat();
        self.hraj();
        self.sleduj_vyber_uprav();
        let cas = self.cas();
        if !matches!(self.dialog, Some(Dialog::ChybaUlozeni(..)))
            && let Some(o) = &self.otevreny
            && o.zapsana_revize != o.revize
            && o.tah.is_none()
            && let Some(t) = o.zmeneno
        {
            if cas - t >= 1. {
                self.zapis();
            } else {
                self.ctx
                    .request_repaint_after_secs((1.02 - (cas - t)) as f32);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.zahod_vstup_pri_vyberu(ui.ctx());
        #[cfg(unix)]
        frame.set_traffic_lights_position(ui.ctx(), egui::Rangef::new(0., LISTA), 18.);
        #[cfg(windows)]
        {
            let export = self.uloha(Uloha::Export).is_some();
            crate::nabidka::lista(ui, self, export);
        }
        #[cfg(unix)]
        {
            crate::nabidka::nastav_snimek(self.uloha(Uloha::Export).is_some());
            self.nastav_nabidku_vytvorenych();
        }
        for p in crate::nabidka::prikazy() {
            if self.smi_zavrit {
                return;
            }
            self.prikaz(p);
        }
        if self.smi_zavrit {
            return;
        }
        self.klavesy();
        let ramec = |b: Color32| egui::Frame::new().fill(b);
        Panel::top("lista")
            .exact_size(LISTA)
            .resizable(false)
            .show_separator_line(false)
            .frame(ramec(POZADI))
            .show(ui, |ui| {
                self.horni_lista(ui);
                let r = ui.max_rect();
                ui.painter()
                    .hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1., LINKA));
            });
        Panel::bottom("stav")
            .exact_size(STAVOVY)
            .resizable(false)
            .show_separator_line(false)
            .frame(ramec(POZADI))
            .show(ui, |ui| {
                self.stavovy_radek(ui);
                let r = ui.max_rect();
                ui.painter()
                    .hline(r.x_range(), r.top() + 0.5, Stroke::new(1., LINKA));
            });
        let mut plocha = ui.available_rect_before_wrap();
        if self.otevreny.is_some() {
            let w = if plocha.width() >= 1400. { 352. } else { 328. };
            Panel::right("panel")
                .exact_size(w)
                .resizable(false)
                .show_separator_line(false)
                .frame(ramec(PANEL))
                .show(ui, |ui| {
                    if self.pohled.porovnani.is_some() {
                        self.panel_porovnani(ui);
                    } else {
                        self.pravy_panel(ui);
                    }
                    let r = ui.max_rect();
                    ui.painter()
                        .vline(r.left() + 0.5, r.y_range(), Stroke::new(1., LINKA));
                });
            // Panel mohl změnit i počet snímků, osa se proto ptá až na nový stav.
            self.synchronizuj();
            let h = if plocha.height() >= 760. { 268. } else { 220. };
            let porovnani = self.pohled.porovnani.is_some();
            match self.pohled.krok {
                Krok::Orez if !porovnani => {
                    Panel::bottom("popis_orezu")
                        .exact_size(40.)
                        .resizable(false)
                        .frame(ramec(PANEL))
                        .show(ui, |ui| {
                            text(
                                ui.painter(),
                                ui.max_rect().center(),
                                Align2::CENTER_CENTER,
                                jadro::t!(
                                    "Ořez první fotografie platí pro celé video.",
                                    "The crop of the first photo applies to the whole video."
                                ),
                                zaklad(),
                                TEXT2,
                            );
                        });
                }
                Krok::Upravy if !porovnani => {
                    Panel::bottom("zachytne")
                        .exact_size(128.)
                        .resizable(false)
                        .frame(ramec(PANEL))
                        .show(ui, |ui| self.pas_zachytnych(ui));
                }
                _ => {
                    let blikani = self.pohled.krok == Krok::Deflicker && !porovnani;
                    Panel::bottom(if blikani { "osa_blikani" } else { "osa" })
                        .default_size(if blikani { plocha.height() * 0.59 } else { h })
                        .size_range(if blikani {
                            plocha.height() * 0.59..=plocha.height() * 0.59
                        } else {
                            200.0..=(plocha.height() * 0.6).max(220.)
                        })
                        .resizable(!blikani)
                        .show_separator_line(false)
                        .frame(ramec(PANEL))
                        .show(ui, |ui| {
                            self.casova_osa(ui);
                            let r = ui.max_rect();
                            ui.painter()
                                .hline(r.x_range(), r.top() + 0.5, Stroke::new(1., LINKA));
                        });
                }
            }
            self.synchronizuj();
            if self.pohled.nastroj == crate::panely::Nastroj::Skvrny {
                self.obnov_plan_dronu();
            }
            plocha = ui.available_rect_before_wrap();
            egui::CentralPanel::no_frame()
                .frame(ramec(PLATNO))
                .show(ui, |ui| self.nahled_ui(ui));
        } else {
            egui::CentralPanel::no_frame()
                .frame(ramec(POZADI))
                .show(ui, |ui| self.uvod(ui));
        }
        self.hlasky_ui(plocha);
        self.dialogy();
        if self.dialog.is_none() {
            self.pretazeni(ui);
        }
        self.blokuj_pri_vyberu();
        self.spust_vyber(frame);
        self.uzavri_tah();
        let t = self
            .projekt()
            .map_or("TimeLapse".into(), |p| format!("{} – TimeLapse", p.nazev));
        if t != self.titulek {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.titulek = t;
        }
    }

    fn on_exit(&mut self) {
        let zacatek = std::time::Instant::now();
        self.asist.zastav();
        if !self.smi_zavrit
            && let Err(e) = self.zapis_hned()
        {
            eprintln!("Projekt se při ukončení nepodařilo uložit. {e}");
        }
        // Na zápis i úklid rozpracovaného exportu je dohromady pět sekund.
        self.stroj
            .ukonci(std::time::Duration::from_secs(5).saturating_sub(zacatek.elapsed()));
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        POZADI.to_normalized_gamma_f32()
    }
}

#[test]
fn pouziti_beze_zmen_neprepise_klice() {
    let mut p = Projekt::novy("test", vec![]);
    let zaklad = Upravy {
        expozice: 2.,
        kontrast: 10.,
        ..Default::default()
    };
    let druhy = Upravy {
        kontrast: -10.,
        ..Default::default()
    };
    p.klice = [(0, zaklad.clone()), (8, druhy.clone())].into();
    assert!(Aplikace::zmeny_klicu(&p, &zaklad, &zaklad).is_none());
    let aktualni = Upravy {
        expozice: 1.,
        ..zaklad.clone()
    };
    p.klice.insert(0, aktualni.clone());
    p.klice
        .extend(Aplikace::zmeny_klicu(&p, &zaklad, &aktualni).unwrap());
    assert_eq!(
        p.klice[&8],
        Upravy {
            expozice: 1.,
            ..druhy
        }
    );
    assert!(Aplikace::zmeny_klicu(&p, &aktualni, &aktualni).is_none());
}

#[test]
fn vzorove_prenos_vychazi_z_puvodni_interpolace() {
    let mut p = Projekt::novy("test", vec![]);
    for (i, kontrast) in [(0, 0.), (6, 30.), (10, 10.)] {
        p.klice.insert(
            i,
            Upravy {
                kontrast,
                ..Default::default()
            },
        );
    }
    let pred = p.upravy(4);
    let mut nova = p.upravy(2);
    nova.expozice = 1.5;
    nova.masky.push(zkusebni_maska(1));
    Aplikace::uprav_vyber(&mut p, &[2, 4], 2, &nova);
    assert_eq!(p.upravy(2), nova);
    assert_eq!(
        p.upravy(4),
        Upravy {
            expozice: 1.5,
            masky: nova.masky,
            ..pred
        }
    );
    assert_eq!(p.upravy(6).expozice, 0.);
}

#[test]
fn vzorove_otisk_zahrnuje_geometrii_retuse_a_detail_bez_zrna() {
    let mut p = Projekt::novy("test", vec![]);
    p.klice.insert(0, Upravy::default());
    let otisk = Aplikace::otisk(&p);
    let mut puvodni = std::hash::DefaultHasher::new();
    let mut d = p.deflicker.clone();
    d.zapnuto = true;
    serde_json::to_string(&(&p.klice, &p.geometrie, &d, p.snimky.len()))
        .unwrap()
        .hash(&mut puvodni);
    assert_eq!(otisk, puvodni.finish());
    p.geometrie.ctvrtky = 1;
    assert_ne!(otisk, Aplikace::otisk(&p));
    p.geometrie.ctvrtky = 0;
    let u = p.klice.get_mut(&0).unwrap();
    u.detail.zrno = 45.;
    u.detail.velikost_zrna = 73.;
    assert_eq!(otisk, Aplikace::otisk(&p));
    p.klice.get_mut(&0).unwrap().detail.textura = 12.;
    assert_ne!(otisk, Aplikace::otisk(&p));
    p.klice.insert(0, Upravy::default());
    p.skvrny.push(Skvrna {
        cil: [0.2; 2],
        zdroj: [0.3; 2],
        polomer: 0.02,
    });
    assert_ne!(otisk, Aplikace::otisk(&p));
}

#[cfg(test)]
fn zkusebni_maska(id: u32) -> Maska {
    Maska {
        id,
        tvar: Tvar::Prechod {
            stred: [0.5; 2],
            uhel: 0.,
            sirka: 0.1,
        },
        mekkost: 10.,
        sila: 90.,
        obratit: false,
        jas: None,
        upravy: Mistni::default(),
    }
}

#[test]
fn vzorove_nahrazeni_prenese_i_shodne_hodnoty_a_id_masek() {
    let mut p = Projekt::novy("test", vec![]);
    let u = Upravy {
        masky: vec![zkusebni_maska(42)],
        ..Default::default()
    };
    p.klice.insert(
        3,
        Upravy {
            kontrast: 17.,
            ..Default::default()
        },
    );
    p.klice.insert(5, u.clone());
    Aplikace::nahrad_vyber(&mut p, &[3, 5], 5, u.clone());
    assert_eq!(p.klice[&3], u);
    assert_eq!(p.klice[&5], u);
    Aplikace::nahrad_vyber(&mut p, &[], 3, Upravy::default());
    Aplikace::nahrad_vyber(&mut p, &[3, 5], 3, Upravy::default());
    assert_eq!(p.klice[&5], Upravy::default());
}

#[test]
fn vzorove_slouceni_meni_jen_dotcene_slozky() {
    let zaklad = Upravy::default();
    let mut cil = zaklad.clone();
    cil.detail.zrno = 15.;
    cil.tonovani.kola[1].jas = 7.;
    cil.tonovani.vyvazeni = 9.;
    cil.krivky_rgb.0[2][1] = 0.3;
    cil.hsl[2][1] = 13.;
    let zmen = |u: &mut Upravy| {
        u.detail.textura = 10.;
        u.tonovani.kola[1].sytost = 45.;
        u.tonovani.prolnuti = 25.;
        u.krivky_rgb.0[0][2] = 0.6;
        u.hsl[2][0] = 12.;
    };
    let mut po = zaklad.clone();
    zmen(&mut po);
    let sloucene = Aplikace::sluc_upravy(&cil, &zaklad, &po);
    zmen(&mut cil);
    assert_eq!(sloucene, cil);
}

#[test]
fn vzorove_masky_podle_id_zachovaji_mistni_upravy_a_limit() {
    let zaklad = Upravy {
        masky: vec![zkusebni_maska(2), zkusebni_maska(1)],
        ..Default::default()
    };
    let mut po = zaklad.clone();
    po.masky.remove(0);
    po.masky[0].sila = 40.;
    po.masky[0].upravy.stiny = 15.;
    po.masky.extend([zkusebni_maska(20), zkusebni_maska(21)]);
    let mut cil = Upravy {
        masky: (1..=MASEK as u32).map(zkusebni_maska).collect(),
        ..Default::default()
    };
    cil.masky[0].obratit = true;
    cil.masky[0].upravy.kontrast = 12.;
    let sloucene = Aplikace::sluc_upravy(&cil, &zaklad, &po);
    cil.masky.remove(1);
    cil.masky[0].sila = 40.;
    cil.masky[0].upravy.stiny = 15.;
    cil.masky.push(zkusebni_maska(20));
    assert_eq!(sloucene, cil);
    assert_eq!(Aplikace::sluc_upravy(&po, &zaklad, &po), po);
}

#[test]
fn otisk_a_vyber_dopoctu() {
    let f = Fotka {
        cesta: "a.jpg".into(),
        meta: Default::default(),
    };
    let mut p = Projekt::novy("", seskup(vec![f; 3], 1).0);
    let stary = Aplikace::otisk(&p);
    p.snimky[0].vynechan = true;
    assert_eq!(Aplikace::otisk(&p), stary);
    p.oznac_poskozeny(1, true);
    let novy = Aplikace::otisk(&p);
    assert_ne!(novy, stary);
    let mut bok = Bok {
        otisk: Some(novy),
        ..Default::default()
    };
    bok.dopln_vynechane(&p);
    assert!(bok.pokryva(&p));
    p.snimky[2].vynechan = true;
    assert!(!bok.pokryva(&p));
    assert_ne!(Aplikace::otisk(&p), novy);
    p.snimky[2].vynechan = false;
    p.snimky[1].dopocet = Some(Dopocet::Vlozeny);
    assert_ne!(Aplikace::otisk(&p), novy);
}
