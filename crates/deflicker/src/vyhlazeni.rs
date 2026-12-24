use jadro::NastaveniDeflickeru;
use std::f64::consts::PI;

// Symetrická kladně definitní soustava. Ukládáme jen horní pás
// včetně diagonály a při eliminaci upravujeme i pravou stranu.
pub(crate) fn vyres<const S: usize>(mut a: Vec<[f64; S]>, mut b: Vec<f64>) -> Vec<f64> {
    for i in 0..b.len() {
        let konec = (i + S).min(b.len());
        for j in i + 1..konec {
            let f = a[i][j - i] / a[i][0];
            for k in j..konec {
                a[j][k - j] -= f * a[i][k - i]
            }
            b[j] -= f * b[i];
        }
    }
    for i in (0..b.len()).rev() {
        for j in i + 1..(i + S).min(b.len()) {
            b[i] -= a[i][j - i] * b[j]
        }
        b[i] /= a[i][0];
    }
    b
}

pub fn cil(ev: &[f64], n: &NastaveniDeflickeru) -> Vec<f64> {
    let lambda = (2. * (PI / (n.perioda as f64).clamp(5., 300.)).sin()).powi(-4);
    let mut pevne = vec![false; ev.len()];
    for &[a, b] in &n.chranene {
        if let Some(p) = pevne.get_mut(a..b.saturating_add(1).min(ev.len())) {
            p.fill(true)
        }
    }
    let mut vysledek = ev.to_vec();
    for rozsah in crate::useky(ev.len(), &n.strihy) {
        let y = &ev[rozsah.clone()];
        let pevne = &pevne[rozsah.clone()];
        if y.windows(3)
            .all(|t| (t[0] - 2. * t[1] + t[2]).abs() < 1e-12)
        {
            continue;
        }
        // Jednorázový výrazný záblesk nesmí ovlivnit ani okolí.
        let mut data = y.to_vec();
        for i in 1..y.len() - 1 {
            let odhad = (y[i - 1] + y[i + 1]) * 0.5;
            if !pevne[i] && (y[i] - odhad).abs() > 0.5 && (y[i - 1] - y[i + 1]).abs() < 0.16 {
                data[i] = odhad;
            }
        }
        let mut x = data.clone();
        for _ in 0..20 {
            let mut a = vec![[0.; 3]; y.len()];
            let mut b = vec![0.; y.len()];
            for i in 0..y.len() {
                let w = (0.08 / (x[i] - data[i]).abs()).min(1.);
                a[i][0] = w;
                b[i] = w * data[i];
            }
            // Při rychlém kmitání by fáze krajního vzorku určovala
            // sklon celého okraje. Odhadneme ho ze dvou půlperiod.
            let h = (n.perioda as usize / 2).clamp(2, 150).min(y.len() / 2);
            if h >= 4 {
                for (i, zac) in [(0, 0), (y.len() - 2, y.len() - 2 * h)] {
                    let okno = &data[zac..zac + 2 * h];
                    let obraty = okno
                        .windows(3)
                        .filter(|v| (v[1] - v[0]) * (v[2] - v[1]) < 0.)
                        .count();
                    if obraty < 4 || pevne[i] || pevne[i + 1] {
                        continue;
                    }
                    let sklon = (okno[h..].iter().sum::<f64>() - okno[..h].iter().sum::<f64>())
                        / (h * h) as f64;
                    a[i][0] += lambda;
                    a[i][1] -= lambda;
                    a[i + 1][0] += lambda;
                    b[i] -= lambda * sklon;
                    b[i + 1] += lambda * sklon;
                }
            }
            // Přesná okrajová podmínka. Druhé diference sahají i přes
            // hranici ochrany, známé hodnoty přecházejí na pravou stranu.
            for i in 0..y.len() - 2 {
                let d = [1., -2., 1.];
                for j in 0..3 {
                    if pevne[i + j] {
                        continue;
                    }
                    for k in 0..3 {
                        let v = lambda * d[j] * d[k];
                        if pevne[i + k] {
                            b[i + j] -= v * y[i + k]
                        } else if k >= j {
                            a[i + j][k - j] += v
                        }
                    }
                }
            }
            let nova = vyres(a, b);
            let hotovo = nova.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-7);
            x = nova;
            if hotovo {
                break;
            }
        }
        vysledek[rozsah].copy_from_slice(&x);
    }
    vysledek
}

#[test]
fn hranice() {
    let mut n = NastaveniDeflickeru::default();
    for i in 0..=3 {
        let y = &[1., 2., 3.][..i];
        assert_eq!(cil(y, &n), y)
    }
    assert_eq!(cil(&[0., 3., 0.], &n), [0.; 3]);
    n.strihy = vec![3];
    assert_eq!(cil(&[0., 0., 0., 5., 5., 5.], &n), [0., 0., 0., 5., 5., 5.]);
    n.strihy.clear();
    n.chranene = vec![[40, 60]];
    let mut y = [0.; 100];
    y[40..=60].fill(0.2);
    let x = cil(&y, &n);
    assert_eq!(x[40..=60], y[40..=60]);
    assert!((x[39] - x[40]).abs() < 0.02);
}
#[test]
fn perioda() {
    let y: Vec<_> = (0..300)
        .map(|i| 0.05 * (2. * PI * i as f64 / 30.).sin())
        .collect();
    let x = cil(&y, &Default::default());
    for i in 60..240 {
        assert!((x[i] - y[i] * 0.5).abs() < 0.001)
    }
}
