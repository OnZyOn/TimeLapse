use crate::{Krivka, cil};
use jadro::NastaveniDeflickeru;

struct Kanal {
    cil: f64,
    posledni: f64,
    pouzito: f64,
    mez: f64,
    aktivni: bool,
}
impl Kanal {
    fn novy(x: f64, y: f64, sila: f64, limit: f64) -> Self {
        Self {
            cil: x + sila * (y - x),
            posledni: x,
            pouzito: 0.,
            mez: limit * sila,
            aktivni: true,
        }
    }
    fn navrh(&mut self, odezva: f64) -> f64 {
        let chyba = self.cil - self.posledni;
        let dalsi = (self.pouzito + chyba / odezva).clamp(-self.mez, self.mez);
        self.aktivni = chyba.abs() > 0.01 && (dalsi - self.pouzito).abs() > 1e-8;
        if self.aktivni { dalsi } else { self.pouzito }
    }
    fn zmer(&mut self, x: f64, korekce: &mut f64, pokracuj: bool) {
        if !x.is_finite() {
            self.aktivni = false;
            return;
        }
        // Změna barev může pohnout i jasem původně v toleranci.
        if !self.aktivni {
            let zmena = (x - self.posledni).abs();
            self.posledni = x;
            if pokracuj && zmena > 1e-8 {
                *korekce = self.navrh(1.)
            }
            return;
        }
        let odezva = ((x - self.posledni) / (*korekce - self.pouzito)).clamp(0.3, 2.);
        let zlepseni = (x - self.cil).abs() < (self.posledni - self.cil).abs() - 1e-8;
        self.posledni = x;
        self.pouzito = *korekce;
        if pokracuj && zlepseni {
            *korekce = self.navrh(odezva)
        } else {
            self.aktivni = false
        }
    }
}

pub struct Zjemneni {
    cil: Vec<f64>,
    korekce: Vec<f64>,
    barva: Vec<[f64; 2]>,
    stav: Vec<[Kanal; 3]>,
    zbyva: u8,
}
impl Zjemneni {
    pub fn novy(prvni: &Krivka, n: &NastaveniDeflickeru) -> Self {
        let zbyva = if n.zapnuto { n.pruchody } else { 0 };
        let sila = if zbyva > 0 && n.sila.is_finite() {
            n.sila.clamp(0., 1.) as f64
        } else {
            0.
        };
        let delka = prvni.ev.len();
        let kanaly: [Vec<f64>; 3] = std::array::from_fn(|c| {
            if c == 0 {
                prvni.ev.clone()
            } else {
                (0..delka)
                    .map(|i| prvni.barva.get(i).map_or(0., |b| b[c - 1]))
                    .collect()
            }
        });
        let cile = kanaly.each_ref().map(|v| cil(v, n));
        let mut z = Self {
            cil: vec![],
            korekce: vec![],
            barva: vec![],
            stav: vec![],
            zbyva,
        };
        for i in 0..delka {
            let mut stav: [Kanal; 3] = std::array::from_fn(|c| {
                Kanal::novy(
                    kanaly[c][i],
                    cile[c][i],
                    if c == 0 || n.barva { sila } else { 0. },
                    if c == 0 { n.limit.max(0.) as f64 } else { 0.3 },
                )
            });
            z.cil.push(stav[0].cil);
            z.korekce.push(stav[0].navrh(1.));
            z.barva.push([stav[1].navrh(1.), stav[2].navrh(1.)]);
            z.stav.push(stav);
        }
        z
    }
    /// Zmrazený cíl včetně síly.
    pub fn cil(&self) -> &[f64] {
        &self.cil
    }
    pub fn korekce(&self) -> &[f64] {
        &self.korekce
    }
    pub fn barva(&self) -> &[[f64; 2]] {
        &self.barva
    }
    pub fn ke_kresleni(&self) -> Vec<usize> {
        (0..self.stav.len())
            .filter(|&i| self.zbyva > 0 && self.stav[i].iter().any(|k| k.aktivni))
            .collect()
    }
    pub fn hotovo(&self) -> bool {
        self.zbyva == 0 || !self.stav.iter().flatten().any(|k| k.aktivni)
    }
    pub fn dalsi(&mut self, nova: &[(usize, f64, [f64; 2])]) -> f64 {
        if !self.hotovo() {
            self.zbyva -= 1;
            for &(i, x, b) in nova {
                let Some(s) = self.stav.get_mut(i) else {
                    continue;
                };
                s[0].zmer(x, &mut self.korekce[i], self.zbyva > 0);
                for c in 0..2 {
                    s[c + 1].zmer(b[c], &mut self.barva[i][c], self.zbyva > 0)
                }
            }
        }
        (self
            .stav
            .iter()
            .map(|s| (s[0].cil - s[0].posledni).powi(2))
            .sum::<f64>()
            / self.stav.len().max(1) as f64)
            .sqrt()
    }
}

#[test]
fn sila_a_meze() {
    let k = Krivka {
        ev: vec![0., 2., 0.],
        barva: vec![[0.; 2], [1.; 2], [0.; 2]],
        ..Default::default()
    };
    let mut n = NastaveniDeflickeru {
        zapnuto: false,
        ..Default::default()
    };
    let z = Zjemneni::novy(&k, &n);
    assert!(z.hotovo());
    assert_eq!(z.korekce(), [0.; 3]);
    n.zapnuto = true;
    n.sila = 0.5;
    let mut z = Zjemneni::novy(&k, &n);
    assert_eq!(z.korekce()[1], -0.5);
    assert_eq!(z.barva()[1], [0.; 2]);
    z.dalsi(&[(1, 1.5, [1.; 2])]);
    assert!(z.hotovo());
    n.barva = true;
    n.sila = 1.;
    assert_eq!(Zjemneni::novy(&k, &n).barva()[1], [-0.3; 2]);
}
