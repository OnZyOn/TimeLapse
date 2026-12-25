use std::collections::VecDeque;

use jadro::Obraz;

/// Maska celé sekvence. Váhy v rozsahu 0 až 1 jsou uložené po řádcích.
#[derive(Clone, Debug)]
pub struct MaskaNebe {
    pub sirka: u32,
    pub vyska: u32,
    pub vahy: Vec<f32>,
}

fn sousede(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < w).then_some(i + 1),
        (y > 0).then(|| i - w),
        (y + 1 < h).then_some(i + w),
    ]
    .into_iter()
    .flatten()
}

fn pruchod(obraz: &Obraz, w: usize, h: usize, hlasy: &mut [usize]) {
    let (sw, sh) = (obraz.sirka as usize, obraz.vyska as usize);
    let mut barvy = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (l, t) = (x * sw / w, y * sh / h);
            let r = ((x + 1) * sw / w).max(l + 1);
            let b = ((y + 1) * sh / h).max(t + 1);
            let mut rgb = [0.; 3];
            for py in t..b {
                for px in l..r {
                    let p = obraz.rgb(px as u32, py as u32);
                    for c in 0..3 {
                        rgb[c] += p[c];
                    }
                }
            }
            // Odmocnina zvýrazní rozdíly v tmavých tónech a utlumí rozdíly v jase mraků.
            barvy.push(rgb.map(|p| (p / ((r - l) * (b - t)) as f32).sqrt()));
        }
    }

    let rozdil = |i: usize, j: usize| {
        barvy[i]
            .into_iter()
            .zip(barvy[j])
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max)
    };
    let hladke: Vec<_> = (0..w * h)
        .map(|i| {
            barvy[i].iter().all(|p| p.is_finite())
                && sousede(i, w, h).filter(|&j| rozdil(i, j) > 0.045).count() < 2
        })
        .collect();
    let mut oblast = vec![false; w * h];
    let mut fronta = VecDeque::new();
    for x in 0..w {
        if hladke[x] {
            oblast[x] = true;
            fronta.push_back(x);
        }
    }
    while let Some(i) = fronta.pop_front() {
        for j in sousede(i, w, h) {
            if !oblast[j] && hladke[j] && rozdil(i, j) <= 0.045 {
                oblast[j] = true;
                fronta.push_back(j);
            }
        }
    }
    for (hlas, obloha) in hlasy.iter_mut().zip(oblast) {
        *hlas += usize::from(obloha);
    }
}

/// Najde společnou oblohu ve vzorcích ze sekvence.
pub fn najdi_nebe(vzorky: &[&Obraz]) -> Option<MaskaNebe> {
    let platny = |o: &&Obraz| {
        o.sirka > 0 && o.vyska > 0 && o.sirka as usize * o.vyska as usize == o.data.len()
    };
    let prvni = vzorky.iter().copied().find(platny)?;
    let delsi = prvni.sirka.max(prvni.vyska) as usize;
    let w = (prvni.sirka as usize * delsi.min(256) / delsi).max(1);
    let h = (prvni.vyska as usize * delsi.min(256) / delsi).max(1);
    let mut hlasy = vec![0; w * h];
    let mut pocet = 0;
    for obraz in vzorky.iter().copied().filter(platny) {
        pruchod(obraz, w, h, &mut hlasy);
        pocet += 1;
    }

    // I většinovou masku znovu spojíme s horním okrajem.
    let mut vzdalenosti = vec![0; w * h];
    let mut fronta = VecDeque::new();
    for x in 0..w {
        if hlasy[x] > pocet / 2 {
            vzdalenosti[x] = usize::MAX;
            fronta.push_back(x);
        }
    }
    while let Some(i) = fronta.pop_front() {
        for j in sousede(i, w, h) {
            if vzdalenosti[j] == 0 && hlasy[j] > pocet / 2 {
                vzdalenosti[j] = usize::MAX;
                fronta.push_back(j);
            }
        }
    }

    // V dostatku sloupců musí pod oblohou zbývat pás země.
    // Tím odmítneme jednolité plochy i hladké svislé pruhy v pohledu shora.
    let pas = (h / 10).max(1);
    let sloupce = (0..w)
        .filter(|&x| vzdalenosti[x] != 0 && (h - pas..h).all(|y| vzdalenosti[y * w + x] == 0))
        .count();
    if sloupce * 2 < w {
        return None;
    }

    for (i, &d) in vzdalenosti.iter().enumerate() {
        if d == 0 {
            fronta.push_back(i);
        }
    }
    while let Some(i) = fronta.pop_front() {
        for j in sousede(i, w, h) {
            if vzdalenosti[j] == usize::MAX {
                vzdalenosti[j] = vzdalenosti[i] + 1;
                fronta.push_back(j);
            }
        }
    }
    let odstup = (h * 2 / 100).max(1);
    let prechod = (h / 100).max(2);
    let vahy: Vec<_> = vzdalenosti
        .into_iter()
        .map(|d| d.saturating_sub(odstup).min(prechod) as f32 / prechod as f32)
        .collect();
    if vahy.iter().sum::<f32>() < 0.04 * (w * h) as f32 {
        return None;
    }
    Some(MaskaNebe {
        sirka: w as u32,
        vyska: h as u32,
        vahy,
    })
}
