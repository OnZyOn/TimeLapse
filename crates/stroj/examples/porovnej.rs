//! Porovná první snímek videa s uloženou fotkou: porovnej <video> <foto.jpg> [snímek.jpg]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = apple::snimek_videa(a[1].as_ref(), 0).unwrap();
    let f = image::open(&a[2]).unwrap().to_rgb8();
    let (w, h) = (v.0, v.1);
    let f = image::imageops::resize(&f, w, h, image::imageops::FilterType::Triangle);
    let mut s = [0f64; 3];
    let mut m = [0f64; 3];
    for (p, q) in v.2.iter().zip(f.pixels()) {
        for c in 0..3 {
            let d = p[c] as f64 - q[c] as f64;
            s[c] += d;
            m[c] += d.abs();
        }
    }
    let n = (w * h) as f64;
    println!(
        "{w}×{h}, průměrný rozdíl {:.2?}, absolutní {:.2?} z 255",
        s.map(|x| x / n),
        m.map(|x| x / n)
    );
}
