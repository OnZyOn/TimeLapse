//! Opakovatelná scéna pro ukázku a obrazové zkoušky.
use jadro::{Oblast, Obraz};

pub const OBLAST: Oblast = [0., 0., 5. / 6., 1.];

struct Nahoda(u64);
impl Nahoda {
    fn dalsi(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 40) as f32 / 16777216.
    }
}

pub struct Scena {
    pozadi: Obraz,
    pub blikani: Vec<f64>,
    pub trend: Vec<f64>,
    pub fotoaparat: Vec<f64>,
    pub pohyb: bool,
}
impl Scena {
    /// Pravá šestina je vyhrazena pro nezávislou kontrolu.
    pub fn nova(sirka: u32, vyska: u32, pocet: usize, semeno: u64) -> Self {
        let mut nahoda = Nahoda(semeno);
        let pozadi = Obraz::z_funkce(sirka, vyska, |x, y| {
            let u = x as f32 / sirka as f32;
            let v = y as f32 / vyska as f32;
            let jas = if u > 5. / 6. && v < 0.08 {
                0.83
            } else if v < 0.6 + 0.12 * (u * 11.).sin() {
                0.32 + 0.17 * v
            } else {
                0.16 + 0.08 * u
            };
            [jas * 1.08, jas, jas * 0.84]
        });
        let mut pozadi = pozadi;
        for p in &mut pozadi.data {
            let zrno = 0.9 + 0.2 * nahoda.dalsi();
            for c in &mut p[..3] {
                *c = half::f16::from_f32(c.to_f32() * zrno)
            }
        }
        let mut blikani = Vec::new();
        while blikani.len() < pocet {
            let perioda = 2 + 2 * (4. * nahoda.dalsi()) as usize;
            for i in 0..perioda {
                blikani.push(0.2 * (std::f64::consts::TAU * i as f64 / perioda as f64).cos())
            }
        }
        blikani.truncate(pocet);
        Self {
            pozadi,
            blikani,
            trend: vec![0.; pocet],
            fotoaparat: vec![0.; pocet],
            pohyb: false,
        }
    }
    pub fn snimek(&self, i: usize, korekce: f64) -> Obraz {
        let zisk = (self.trend[i] + self.fotoaparat[i] + self.blikani[i] + korekce).exp2() as f32;
        let sirka = self.pozadi.sirka;
        let oblast = (sirka as f64 * 5. / 6.).round() as u64;
        Obraz::z_funkce(sirka, self.pozadi.vyska, |x, y| {
            let x64 = x as u64;
            let p = if self.pohyb && x64 < oblast && (x64 + 7 * i as u64) % oblast < oblast * 3 / 10
            {
                let jas = 0.08 + 0.04 * (y as f32 * 0.7).sin();
                [jas, jas * 0.8, jas * 1.5]
            } else {
                self.pozadi.rgb(x, y)
            };
            p.map(|a| a * zisk)
        })
    }
}

#[test]
fn opakovatelnost() {
    let f = || Scena::nova(32, 18, 8, 7).snimek(3, 0.);
    assert_eq!(f(), f());
}
