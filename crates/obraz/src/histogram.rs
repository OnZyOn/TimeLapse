use crate::Vystup;
use jadro::Obraz;

pub fn histogram(v: &Vystup) -> [[u32; 256]; 4] {
    let mut h = [[0; 256]; 4];
    for &[r, g, b, _] in &v.data {
        let y = (2126 * r as u32 + 7152 * g as u32 + 722 * b as u32) / 10000;
        for (radek, x) in h.iter_mut().zip([r, g, b, y as u16]) {
            radek[(x >> 8) as usize] += 1;
        }
    }
    h
}

/// Medián barev v nejsvětlejších dvou procentech podle nejslabšího kanálu.
/// Samostatná barevná světla ani pár vadných bodů tak odhad neurčí.
pub fn opar_svetlo(o: &Obraz) -> [f32; 3] {
    let mut vzorky: Vec<_> = o
        .data
        .chunks(o.data.len().div_ceil(65536).max(1))
        .enumerate()
        .filter_map(|(i, a)| {
            let [r, g, b, _] = a[i.wrapping_mul(7919) % a.len()].map(f32::from);
            (r.is_finite() && g.is_finite() && b.is_finite()).then_some([r, g, b])
        })
        .collect();
    if vzorky.is_empty() {
        return [1.; 3];
    }
    let minimum = |a: &[f32; 3]| a[0].min(a[1]).min(a[2]);
    vzorky.sort_unstable_by(|a, b| minimum(b).total_cmp(&minimum(a)));
    let n = vzorky.len().div_ceil(50).max(5).min(vzorky.len());
    std::array::from_fn(|i| {
        vzorky[..n]
            .select_nth_unstable_by((n - 1) / 2, |a, b| a[i].total_cmp(&b[i]))
            .1[i]
            .clamp(0.001, 16.)
    })
}
