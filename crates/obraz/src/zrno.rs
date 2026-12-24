// Stejný šum jako v editor.wgsl, po průměrování snímků.
fn roh(x: u32, y: u32, semeno: u32) -> f32 {
    let mut h = x
        .wrapping_mul(1597334677)
        .wrapping_add(y.wrapping_mul(3812015801))
        .wrapping_add(semeno.wrapping_mul(747796405));
    h = (h ^ (h >> 16)).wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(3266489917);
    (h ^ (h >> 16)) as f32 / 4294967296. - 0.5
}

fn sum(x: f32, y: f32, semeno: u32) -> f32 {
    let hladce = |t: f32| t * t * (3. - 2. * t);
    let (a, b) = (hladce(x.fract()), hladce(y.fract()));
    let (i, j) = (x as u32, y as u32);
    let radek = |k| roh(i, k, semeno) * (1. - a) + roh(i + 1, k, semeno) * a;
    radek(j) * (1. - b) + radek(j + 1) * b
}

pub fn zrno_radku(radek: &mut [[u16; 4]], y: usize, vyska: u32, d: &jadro::Detail, semeno: u32) {
    if d.zrno <= 0. {
        return;
    }
    let velikost = vyska as f32 * (0.00045 + d.velikost_zrna * 0.00004);
    let y = (y as f32 + 0.5) / velikost;
    for (x, p) in radek.iter_mut().enumerate() {
        let x = (x as f32 + 0.5) / velikost;
        let s = 1.2 * (sum(x, y, semeno) + 0.5 * sum(2. * x, 2. * y, semeno.wrapping_add(1)));
        let [r, g, b, _] = p.map(|v| v as f32 / 65535.);
        let l = 0.2627 * r + 0.678 * g + 0.0593 * b;
        let z = s * (d.zrno / 100.) * l * (1. - l) * 0.65;
        for v in &mut p[..3] {
            *v = (((*v as f32 / 65535.) + z) * 65535.).round() as u16;
        }
    }
}

#[test]
fn zrno_a_prumer() {
    let mut d = jadro::Detail::default();
    let mut r = [[32768; 4]; 1024];
    zrno_radku(&mut r, 0, 1024, &d, 17);
    assert_eq!(r, [[32768; 4]; 1024]);
    d.zrno = 100.;
    let mut soucet = 0i64;
    let mut ctverce = 0i64;
    for y in 0..1024 {
        r.fill([32768; 4]);
        zrno_radku(&mut r, y, 1024, &d, 17);
        for p in r {
            assert_eq!(p, [p[0], p[0], p[0], 32768]);
            let z = p[0] as i64 - 32768;
            soucet += z;
            ctverce += z * z;
        }
    }
    assert!(soucet.abs() < 40 * 1024 * 1024);
    // Původní rovnoměrné zrno má ve středních tónech odchylku přibližně 3074.
    let odchylka = (ctverce as f64 / (1024. * 1024.)).sqrt();
    assert!((2900. ..3250.).contains(&odchylka));
}

#[test]
fn plynule_zrno() {
    assert!((sum(1.001, 0.5, 7) - sum(0.999, 0.5, 7)).abs() < 0.00001);
    assert!((sum(0.5, 0.5, 7) - sum(0., 0., 7)).abs() > 0.01);
}
