//! Ruční zkouška skutečných služeb: skutecny <claude|chatgpt|lokalni> <zadání> [náhled.jpg]. Spotřebuje část předplatného.
use asistent::*;
use std::sync::atomic::AtomicBool;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = match a[1].as_str() {
        "claude" => Sluzba::Claude,
        "lokalni" => Sluzba::Lokalni,
        _ => Sluzba::ChatGpt,
    };
    println!(
        "{:?} {:?}",
        stav(s),
        modely(s)
            .iter()
            .map(|m| m.nazev.clone())
            .collect::<Vec<_>>()
    );
    let t = std::time::Instant::now();
    let prehled = Prehled {
        snimku: 600,
        raw: 600,
        hdr: 600,
        fps: 25,
        skoky: vec![],
        krivka: (0..60)
            .map(|i| {
                (
                    i * 10,
                    -2.0 - i as f32 * 0.015 + if i % 2 == 0 { 0.08 } else { -0.08 },
                )
            })
            .collect(),
        statistiky: vec![
            Statistika {
                snimek: 0,
                jas_ev: -2.0,
                prepaly: 0.01,
            },
            Statistika {
                snimek: 599,
                jas_ev: -2.9,
                prepaly: 0.,
            },
        ],
        upravy: Default::default(),
        deflicker: Default::default(),
        export: Default::default(),
        klice: vec![],
        upravy_oznacenych: vec![],
    };
    let nahledy = a
        .get(3)
        .map(|c| (0, std::fs::read(c).unwrap()))
        .into_iter()
        .collect();
    let r = zeptej(
        s,
        None,
        &Dotaz {
            // Bez náhledu jde o celou sekvenci, s náhledem o jednu označenou fotku.
            oznacene: if a.len() > 3 { vec![0] } else { vec![] },
            zadani: a[2].clone(),
            prehled,
            nahledy,
        },
        &AtomicBool::new(false),
    );
    println!("{:?}\n{r:#?}", t.elapsed());
}
