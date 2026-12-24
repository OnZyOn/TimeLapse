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
                let o = v.pracovni(&self.s, i).ok()?;
                if o.sirka.max(o.vyska) > 1100 {
                    let mensi = zmensi(&o);
                    drop(o);
                    Some(rysy(&mensi))
                } else {
                    Some(rysy(&o))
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
            },
            over,
            postup,
        )?;
        Ok(Udalost::Stabilizace(mereni))
    }
}

fn najdi_rysy(
    p: &Projekt,
    mer: impl Fn(usize) -> Option<Rysy> + Sync,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize) + Sync,
) -> Vysledek<Vec<Option<Rysy>>> {
    let n = p.snimky.len();
    let hotovo = AtomicUsize::new(0);
    postup(0, n);
    uloha_deflicker::MERENI.install(|| {
        p.snimky
            .par_iter()
            .enumerate()
            .map(|(i, s)| {
                over()?;
                let body = if s.vynechan { None } else { mer(i) };
                over()?;
                postup(hotovo.fetch_add(1, Relaxed) + 1, n);
                Ok(body)
            })
            .collect()
    })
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
                3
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
            0 => Some(rysy(&o)),
            1 => panic!("Vynechaný snímek se nesmí číst"),
            _ => None,
        },
        || Ok(()),
        |_, _| {},
    )
    .unwrap();
    assert!(body[0].is_some());
    assert!(body[1..].iter().all(Option::is_none));
}

#[test]
fn dron_zmenseni_prumeruje_plochu() {
    let o = Obraz::z_funkce(2048, 2, |x, y| [(x % 2 + y) as f32; 3]);
    let mensi = zmensi(&o);
    assert_eq!((mensi.sirka, mensi.vyska), (1024, 1));
    assert!(mensi.data.iter().all(|p| p[0].to_f32() == 1.));
}
