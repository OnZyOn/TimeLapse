use super::*;
use ::stabilizace::{Rysy, Zadani, rysy, zmer};
use rayon::prelude::*;
use std::sync::atomic::AtomicUsize;

impl Prace {
    pub(super) fn zmer_pohyb(&self) -> Vysledek<Udalost> {
        let v = self.projekt()?;
        let p = &v.p;
        let over = || self.over();
        let body = najdi_rysy(
            p,
            |i| {
                let o = v.pracovni_pro_mereni(self, i)?;
                if o.sirka.max(o.vyska) > 1100 {
                    let mensi = zmensi(&o);
                    drop(o);
                    Ok(rysy(&mensi))
                } else {
                    Ok(rysy(&o))
                }
            },
            over,
            |i, n| self.postup(i, n, jadro::t!("Hledání bodů", "Finding matching points")),
        )?;
        let nast = p.stabilizace.as_ref();
        let vychozi = jadro::Stabilizace::default();
        let nast = nast.unwrap_or(&vychozi);
        let postup = |i, n| self.postup(i, n, jadro::t!("Výpočet pohybu", "Calculating motion"));
        over()?;
        postup(0, p.snimky.len());
        let mereni = zmer(
            &body,
            Zadani {
                strihy: &p.deflicker.strihy,
                zkresleni: nast.zkresleni,
                zkresleni_auto: nast.zkresleni_auto,
                vitr: nast.profil == Some(jadro::ProfilZaberu::StativVitr),
            },
            over,
            postup,
        )?;
        self.hledej_poskozene(v);
        Ok(Udalost::Stabilizace(mereni))
    }
}

fn najdi_rysy(
    p: &Projekt,
    mer: impl Fn(usize) -> Vysledek<Rysy> + Sync,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize) + Sync,
) -> Vysledek<Vec<Option<Rysy>>> {
    let n = p.snimky.len();
    let hotovo = AtomicUsize::new(0);
    postup(0, n);
    let chyba_cteni = std::sync::OnceLock::new();
    let body: Vec<_> = uloha_deflicker::MERENI.install(|| {
        p.snimky
            .par_iter()
            .enumerate()
            .map(|(i, s)| {
                over()?;
                let body = if s.vynechan {
                    None
                } else {
                    mer(i).map_err(|e| chyba_cteni.set(e)).ok()
                };
                over()?;
                postup(hotovo.fetch_add(1, Relaxed) + 1, n);
                Ok(body)
            })
            .collect::<Vysledek<_>>()
    })?;
    // Bez dvou přečtených snímků není co měřit. Skutečný důvod je chyba čtení,
    // ne málo detailů.
    if body.iter().flatten().count() < 2
        && let Some(e) = chyba_cteni.into_inner()
    {
        return Err(e);
    }
    Ok(body)
}

fn zmensi(o: &Obraz) -> Obraz {
    let meritko = f64::from(o.sirka.max(o.vyska)) / 1024.;
    let rozmer = |s| (f64::from(s) / meritko).round().max(1.) as u32;
    let (w, h) = (rozmer(o.sirka), rozmer(o.vyska));
    let mez = |i, vstup, vystup| f64::from(i) * f64::from(vstup) / f64::from(vystup);
    Obraz::z_funkce(w, h, |x, y| {
        let (l, r) = (mez(x, o.sirka, w), mez(x + 1, o.sirka, w));
        let (t, b) = (mez(y, o.vyska, h), mez(y + 1, o.vyska, h));
        let mut suma = [0.; 3];
        for j in t as u32..b.ceil() as u32 {
            let vaha_y = b.min(f64::from(j + 1)) - t.max(f64::from(j));
            for i in l as u32..r.ceil() as u32 {
                let vaha_x = r.min(f64::from(i + 1)) - l.max(f64::from(i));
                let vaha = (vaha_x * vaha_y) as f32;
                for (s, p) in suma.iter_mut().zip(o.rgb(i, j)) {
                    *s += p * vaha;
                }
            }
        }
        suma.map(|s| s / ((r - l) * (b - t)) as f32)
    })
}

#[test]
fn dron_vynechane_a_necitelne_snimky() {
    let mut p = Projekt::novy(
        "Test",
        jadro::seskup(
            vec![
                Fotka {
                    cesta: "dron.jpg".into(),
                    meta: Default::default(),
                };
                4
            ],
            1,
        )
        .0,
    );
    p.snimky[1].vynechan = true;
    let o = Obraz::z_funkce(128, 128, |_, _| [0.5; 3]);
    let body = najdi_rysy(
        &p,
        |i| match i {
            0 | 3 => Ok(rysy(&o)),
            1 => panic!("Vynechaný snímek se nesmí číst"),
            _ => Err("nečitelný".into()),
        },
        || Ok(()),
        |_, _| {},
    )
    .unwrap();
    assert!(body[0].is_some() && body[3].is_some());
    assert!(body[1..3].iter().all(Option::is_none));
}

#[test]
fn necitelne_snimky_hlasi_chybu_cteni() {
    let fotka = Fotka {
        cesta: "dron.jpg".into(),
        meta: Default::default(),
    };
    let p = Projekt::novy("Test", jadro::seskup(vec![fotka; 3], 1).0);
    let o = Obraz::z_funkce(128, 128, |_, _| [0.5; 3]);
    let chyba = najdi_rysy(
        &p,
        |i| match i {
            0 => Ok(rysy(&o)),
            _ => Err("Soubor chybí".into()),
        },
        || Ok(()),
        |_, _| {},
    )
    .unwrap_err();
    assert_eq!(chyba.to_string(), "Soubor chybí");
}

#[test]
fn dron_zmenseni_prumeruje_plochu() {
    let o = Obraz::z_funkce(2048, 2, |x, y| [(x % 2 + y) as f32; 3]);
    let mensi = zmensi(&o);
    assert_eq!((mensi.sirka, mensi.vyska), (1024, 1));
    assert!(mensi.data.iter().all(|p| p[0].to_f32() == 1.));
}

use ::dokresleni::Sit;
#[derive(Default)]
pub(super) struct Model {
    sit: std::sync::OnceLock<Sit>,
    zamek: Mutex<()>,
}
impl Model {
    pub(super) fn get(&self) -> Option<&Sit> {
        self.sit.get()
    }
}

#[derive(Clone, Debug)]
pub enum StavDokresleni {
    NeniTreba,
    Chybi,
    Uceni(Prubeh),
    Pripraveno,
    Pozastaveno,
}

pub(super) fn popis_uceni() -> &'static str {
    jadro::t!(
        "Učím se záběr pro dokreslení",
        "Learning the shot to fill in edges"
    )
}
impl Verze {
    fn potrebuje_sit(&self) -> bool {
        *self.potreba.get_or_init(|| {
            self.plan.as_ref().is_some_and(|p| {
                p.okraje
                    .iter()
                    .enumerate()
                    .any(|(i, o)| *o != [0.; 4] && p.pokryti(i) < 0.995)
            })
        })
    }
}
impl Stroj {
    pub fn stav_dokresleni(&self) -> StavDokresleni {
        let stav = zam(&self.0.stav);
        let Some(v) = stav.v.as_ref().filter(|v| v.potreba.get() == Some(&true)) else {
            return StavDokresleni::NeniTreba;
        };
        if v.sit.get().is_some() {
            return StavDokresleni::Pripraveno;
        }
        if let Some((_, q)) = stav.bezi.get(&Uloha::Dokresleni) {
            return StavDokresleni::Uceni(q.clone());
        }
        if let Some((_, q)) = stav.bezi.get(&Uloha::Export)
            && q.popis == popis_uceni()
        {
            return StavDokresleni::Uceni(q.clone());
        }
        if stav.uceni_pozastaveno {
            StavDokresleni::Pozastaveno
        } else {
            StavDokresleni::Chybi
        }
    }
    /// Zrušení přes zrus(Uloha::Dokresleni). Dokončení probudí rozhraní.
    pub fn nauc_dokresleni(&self) {
        if matches!(self.stav_dokresleni(), StavDokresleni::Chybi)
            && !zam(&self.0.stav).bezi.contains_key(&Uloha::Stabilizace)
        {
            self.spust_volitelne(Uloha::Dokresleni, |u| {
                u.zajisti_sit()?;
                Ok(None)
            })
        }
    }
    fn nastav_sit(&self, v: &Verze, sit: Sit) {
        let mut stav = zam(&self.0.stav);
        if v.sit.sit.set(sit).is_ok()
            && let Some(a) = &mut stav.v
            && Arc::ptr_eq(&a.sit, &v.sit)
        {
            a.rev += 1;
            a.rev_zdroje = a.rev;
            self.bud();
        }
    }
    pub(super) fn obnov_sit(&self, v: Verze) {
        let s = self.clone();
        let dohled = self.0.rizeni.sleduj();
        self.0.bazen.spawn_fifo(move || {
            let _d = dohled;
            if v.potrebuje_sit()
                && v.sit.get().is_none()
                && let Ok(_z) = v.sit.zamek.try_lock()
                && let Some(k) = s.0.disk.klic_site(&v.p)
                && let Some(sit) = s.0.disk.nacti_sit(&k)
            {
                s.nastav_sit(&v, sit)
            }
            s.bud();
        });
    }
}
impl Prace {
    pub(super) fn zajisti_sit(&self) -> Vysledek<()> {
        let v = self.projekt()?;
        if v.sit.get().is_some() || !v.potrebuje_sit() {
            return Ok(());
        }
        let text = popis_uceni();
        self.postup(0, 1, text);
        let _z = loop {
            self.over()?;
            match v.sit.zamek.try_lock() {
                Ok(z) => break z,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(_) => thread::sleep(Duration::from_millis(25)),
            }
        };
        if v.sit.get().is_some() {
            return Ok(());
        }
        let disk = &self.s.0.disk;
        let k = disk.klic_site(&v.p);
        if let Some(sit) = k.as_deref().and_then(|k| disk.nacti_sit(k)) {
            self.s.nastav_sit(v, sit);
            return Ok(());
        }
        let indexy: Vec<_> = (0..v.p.snimky.len())
            .filter(|&i| !v.p.snimky[i].vynechan)
            .collect();
        let n = indexy.len().min(24);
        let mut priklady = Vec::new();
        for j in 0..n {
            self.over()?;
            let i = indexy[j * (indexy.len() - 1) / (n - 1).max(1)];
            if let Ok(o) = v.pracovni(&self.s, i) {
                priklady.push(Arc::unwrap_or_clone(o))
            }
        }
        self.over()?;
        if priklady.is_empty() {
            return Err(jadro::t!(
                "Pro učení dokreslení se nepodařilo načíst žádný snímek.",
                "No frames could be read for edge fill training."
            )
            .into());
        }
        let sit = Sit::nauc(&priklady, || self.over(), |i, n| self.postup(i, n, text))?;
        self.over()?;
        if let Some(k) = k {
            disk.uloz_sit(&k, &sit)
        }
        self.s.nastav_sit(v, sit);
        Ok(())
    }
}

#[test]
fn dokresleni_uprednostni_dostatecne_pokryti() {
    let fotky = (0..5)
        .map(|i| Fotka {
            cesta: format!("{i}.jpg").into(),
            meta: jadro::Metadata {
                sirka: 4000,
                vyska: 3000,
                iso: Some(100.),
                zaverka: Some(if i < 2 { 0.01 } else { 0.001 }),
                ..Default::default()
            },
        })
        .collect();
    let mut p = Projekt::novy("Okraje", jadro::seskup(fotky, 1).0);
    for (x, stejna) in [(0.078, false), (0.03, true)] {
        p.stabilizace = Some(jadro::Stabilizace {
            max_priblizeni: 1.,
            mereni: Some(jadro::MereniPohybu {
                pozy: [0.08, x, -0.08, -0.08, -0.08]
                    .map(|x| jadro::Poza {
                        x,
                        ..Default::default()
                    })
                    .to_vec(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let plan = p.plan_stabilizace().unwrap();
        let (volba, _) = plan.vyber(0, 1, &[]);
        let podil = plan.vyber(0, 1, &[2, 3, 4]).1;
        assert!(podil > 0. && (podil >= 0.25) == stejna, "{podil}");
        assert_eq!(volba[0].0 == 1, stejna);
    }
}
