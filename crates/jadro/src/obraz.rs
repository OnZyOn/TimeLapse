use half::f16;

/// Lineární Rec.2020 (D65), RGBA. Hodnota 1,0 je bílá fotoaparátu, hodnoty nad ní jsou povolené.
#[derive(Clone, Debug, PartialEq)]
pub struct Obraz {
    pub sirka: u32,
    pub vyska: u32,
    pub data: Vec<[f16; 4]>,
}

/// Váhy jasu Y pro lineární Rec.2020.
pub const JAS: [f32; 3] = [0.2627, 0.6780, 0.0593];

impl Obraz {
    pub fn novy(sirka: u32, vyska: u32, data: Vec<[f16; 4]>) -> Self {
        assert_eq!(data.len(), sirka as usize * vyska as usize);
        Self { sirka, vyska, data }
    }

    /// Vytvoří obraz z funkce (x, y) → lineární RGB.
    pub fn z_funkce(sirka: u32, vyska: u32, f: impl Fn(u32, u32) -> [f32; 3]) -> Self {
        let mut data = Vec::with_capacity(sirka as usize * vyska as usize);
        for y in 0..vyska {
            for x in 0..sirka {
                let [r, g, b] = f(x, y).map(f16::from_f32);
                data.push([r, g, b, f16::ONE]);
            }
        }
        Self { sirka, vyska, data }
    }

    pub fn rgb(&self, x: u32, y: u32) -> [f32; 3] {
        let p = self.data[y as usize * self.sirka as usize + x as usize];
        [p[0].to_f32(), p[1].to_f32(), p[2].to_f32()]
    }

    pub fn jas(&self, x: u32, y: u32) -> f32 {
        self.rgb(x, y).iter().zip(JAS).map(|(a, b)| a * b).sum()
    }
}
