//! Přepaly a barevný nádech bez úprav: svetla <složka> <první fotka série> <výstup>. Složku jen čte.
use jadro::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let od: usize = a[2].parse().unwrap();
    let f = najdi_fotky(a[1].as_ref()).unwrap();
    let raw = apple::volby_raw(&f[od + 1]).unwrap();
    let o: Vec<_> = f[od..od + 3]
        .iter()
        .map(|c| apple::nacti(c, Some(1600), raw.as_ref()).unwrap())
        .collect();
    let ev: Vec<_> = f[od..od + 3]
        .iter()
        .map(|c| apple::metadata(c).unwrap().ev())
        .collect();
    let h = obraz::sluc_hdr(&o, &ev, 1).unwrap();
    let m = obraz::Motor::samostatny().unwrap();
    for (co, x) in [("stred", &o[1]), ("hdr", &h)] {
        let co = format!("{co}-{od}");
        let v = m
            .vykresli(
                &m.nahraj(x),
                &obraz::Parametry {
                    raw: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let n = v.data.len() as f64;
        let bile = v
            .data
            .iter()
            .filter(|p| p[..3].iter().any(|&x| x >= 65000))
            .count() as f64
            / n;
        // Nebe: horní třetina, rozdělená podle jasu. Zelená proti průměru červené a modré.
        let mut nebe: Vec<_> = v.data[..v.data.len() / 3]
            .iter()
            .map(|p| [0, 1, 2].map(|c| p[c] as f64 / 257.))
            .collect();
        nebe.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let zelen: Vec<_> = nebe
            .chunks(nebe.len() / 4 + 1)
            .map(|c| {
                (c.iter().map(|p| p[1] - (p[0] + p[2]) / 2.).sum::<f64>() / c.len() as f64 * 10.)
                    .round()
                    / 10.
            })
            .collect();
        println!(
            "{co}: přepaly {:.2} %, zelená proti R a B podle jasu nebe {zelen:?}",
            bile * 100.
        );
        apple::uloz_jpg(
            std::path::Path::new(&a[3])
                .join(format!("{co}.jpg"))
                .as_path(),
            v.sirka,
            v.vyska,
            &v.data,
            92,
        )
        .unwrap();
    }
}
