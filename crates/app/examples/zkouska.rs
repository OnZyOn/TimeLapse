//! Zkouška jádra na skutečných fotografiích: zkouska <složka> <krok> <výstup>. Složku jen čte.
use jadro::*;
use rayon::prelude::*;
use std::time::Instant;
fn main() -> Vysledek<()> {
    let a: Vec<String> = std::env::args().collect();
    let vystup = std::path::Path::new(&a[3]);
    let krok: usize = a[2].parse().unwrap();
    let vse = najdi_fotky(a[1].as_ref())?;
    let c: Vec<_> = vse.iter().step_by(krok).cloned().collect();
    let t = Instant::now();
    let meta: Vec<Metadata> = c
        .par_iter()
        .map(|p| apple::metadata(p))
        .collect::<Result<_, _>>()?;
    println!(
        "{} fotek, metadata {:?}\n{:?}",
        c.len(),
        t.elapsed(),
        meta[0]
    );
    println!("HDR: {:?}", najdi_serie(&meta).map(|s| s.delka));
    println!("volby RAW {:?}", apple::volby_raw(&c[0])?);
    let t = Instant::now();
    apple::nacti(&c[0], None, None)?;
    println!("plné rozlišení {:?}", t.elapsed());
    let raw = apple::volby_raw(&c[0])?;
    let t = Instant::now();
    let bazen = rayon::ThreadPoolBuilder::new()
        .num_threads(10)
        .build()
        .unwrap();
    let obrazy: Vec<Obraz> = bazen.install(|| {
        c.par_iter()
            .map(|p| apple::nacti(p, Some(1024), raw.as_ref()))
            .collect::<Result<_, _>>()
    })?;
    println!(
        "náhledy {:?}, {:.0} ms na kus",
        t.elapsed(),
        t.elapsed().as_secs_f64() * 1e3 / c.len() as f64
    );
    let n = NastaveniDeflickeru {
        oblasti: vec![[0.05, 0.02, 0.95, 0.35]],
        ..Default::default()
    };
    let motor = obraz::Motor::samostatny()?;
    let zdroje: Vec<_> = obrazy.iter().map(|o| motor.nahraj(o)).collect();
    let exif: Vec<_> = meta.iter().map(Metadata::ev).collect();
    let k0 = deflicker::krivka(
        &obrazy
            .iter()
            .map(|o| deflicker::zmer(o, &n.oblasti))
            .collect::<Vec<_>>(),
        &[],
    );
    let skoky = deflicker::vyrovnej_skoky(&k0, &exif, &n);
    println!("skoky: {:?}", deflicker::najdi_skoky(&k0, &exif, &n));
    let kresli = |i: usize, bl: f64| {
        let p = obraz::Parametry {
            korekce: Korekce {
                skok: skoky[i] as f32,
                blikani: bl as f32,
                barva: [0.; 2],
            },
            ..Default::default()
        };
        motor
            .vykresli_linearne(&zdroje[i], &p)
            .map(|o| deflicker::zmer(&o, &n.oblasti))
    };
    let t = Instant::now();
    let m: Vec<_> = (0..c.len())
        .map(|i| kresli(i, 0.))
        .collect::<Result<_, _>>()?;
    let k1 = deflicker::krivka(&m, &[]);
    let mut z = deflicker::Zjemneni::novy(&k1, &n);
    let mut m = m;
    while !z.hotovo() {
        for i in z.ke_kresleni() {
            m[i] = kresli(i, z.korekce()[i])?;
        }
        let k = deflicker::krivka(&m, &[]);
        let nova: Vec<_> = (0..c.len()).map(|i| (i, k.ev[i], k.barva[i])).collect();
        println!("průchod: RMS {:.4} EV", z.dalsi(&nova));
    }
    println!("deflicker {:?}", t.elapsed());
    let k2 = deflicker::krivka(&m, &[]);
    let chveni = |v: &[f64]| {
        let d: Vec<f64> = v.windows(3).map(|w| w[0] - 2. * w[1] + w[2]).collect();
        (
            (d.iter().map(|x| x * x).sum::<f64>() / d.len() as f64).sqrt(),
            d.iter().fold(0f64, |a, x| a.max(x.abs())),
        )
    };
    println!(
        "chvění (2. rozdíl, RMS a max): původní {:?}, po skocích {:?}, po deflickeru {:?}",
        chveni(&k0.ev),
        chveni(&k1.ev),
        chveni(&k2.ev)
    );
    let mut csv = String::from("i,exif,puvodni,skok,po_skocich,cil,vysledek,korekce,nejisty\n");
    for i in 0..c.len() {
        csv += &format!(
            "{i},{:.3},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{}\n",
            exif[i].unwrap_or(f64::NAN),
            k0.ev[i],
            skoky[i],
            k1.ev[i],
            z.cil()[i],
            k2.ev[i],
            z.korekce()[i],
            k2.nejisty[i]
        );
    }
    std::fs::write(vystup.join("krivky.csv"), csv)?;
    for i in [0, c.len() / 2, c.len() - 1] {
        let v = motor.vykresli(&zdroje[i], &Default::default())?;
        let p = vystup.join(format!("n{i}.jpg"));
        let _ = std::fs::remove_file(&p);
        apple::uloz_jpg(&p, v.sirka, v.vyska, &v.data, 90)?;
    }
    Ok(())
}
