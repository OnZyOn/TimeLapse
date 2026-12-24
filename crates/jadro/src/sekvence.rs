use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const RASTR: &[&str] = &["jpg", "jpeg", "png", "tif", "tiff", "heic"];
pub const RAW: &[&str] = &[
    "dng", "pef", "cr2", "cr3", "crw", "nef", "nrw", "arw", "sr2", "raf", "rw2", "orf", "srw",
    "raw", "iiq", "3fr", "fff", "rwl",
];

fn pripona(cesta: &Path) -> String {
    cesta
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn je_raw(cesta: &Path) -> bool {
    RAW.contains(&pripona(cesta).as_str())
}
pub fn je_fotografie(cesta: &Path) -> bool {
    je_raw(cesta) || RASTR.contains(&pripona(cesta).as_str())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub sirka: u32,
    pub vyska: u32,
    /// Sekundy od 1970 v místním čase fotoaparátu, včetně zlomků.
    pub cas: Option<f64>,
    /// Čas závěrky v sekundách.
    pub zaverka: Option<f64>,
    pub clona: Option<f64>,
    pub iso: Option<f64>,
    /// Korekce expozice v EV.
    pub korekce: Option<f64>,
    pub fotoaparat: String,
    pub objektiv: String,
}
impl Metadata {
    /// Expozice nastavená na fotoaparátu, log₂(T·ISO/100/N²). Bez clony (starý objektiv) se N bere jako 1.
    pub fn ev(&self) -> Option<f64> {
        let (t, iso) = (self.zaverka?, self.iso?);
        let n = self.clona.filter(|n| *n > 0.).unwrap_or(1.);
        (t > 0. && iso > 0.).then(|| (t * iso / 100. / (n * n)).log2())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fotka {
    pub cesta: PathBuf,
    #[serde(default)]
    pub meta: Metadata,
}

/// Jeden snímek časosběru: jedna fotografie, nebo série expozic HDR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snimek {
    pub fotky: Vec<Fotka>,
    /// Index referenční expozice ve `fotky`.
    #[serde(default)]
    pub reference: usize,
    /// Vynechat z výsledku.
    #[serde(default)]
    pub vynechan: bool,
    /// Ze série použít jen referenční expozici, jako by se fotilo jednou.
    #[serde(default)]
    pub jen_reference: bool,
}
impl Snimek {
    pub fn hlavni(&self) -> &Fotka {
        &self.fotky[self.reference.min(self.fotky.len() - 1)]
    }
    pub fn je_hdr(&self) -> bool {
        self.fotky.len() > 1 && !self.jen_reference
    }
    /// Fotografie, ze kterých snímek opravdu vzniká.
    pub fn zdroje(&self) -> &[Fotka] {
        if self.je_hdr() || self.fotky.is_empty() {
            &self.fotky
        } else {
            std::slice::from_ref(self.hlavni())
        }
    }
}

/// Přirozené řazení názvů: IMG_9 je před IMG_10.
pub fn prirozene(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let cislo = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    s.trim_start_matches('0').to_owned()
                };
                let (m, n) = (cislo(&mut x), cislo(&mut y));
                let r = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if r.is_ne() {
                    return r;
                }
            }
            (Some(p), Some(q)) => {
                let r = p.to_lowercase().cmp(q.to_lowercase());
                if r.is_ne() {
                    return r;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Fotografie přímo ve složce v přirozeném pořadí. Dvojici RAW + JPG stejného jména zastoupí RAW.
pub fn najdi_fotky(slozka: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut vse: Vec<PathBuf> = std::fs::read_dir(slozka)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            je_fotografie(p)
                && p.is_file()
                && !p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .starts_with('.')
        })
        .collect();
    let surove: std::collections::HashSet<_> = vse
        .iter()
        .filter(|p| je_raw(p))
        .map(|p| p.with_extension(""))
        .collect();
    vse.retain(|p| je_raw(p) || !surove.contains(&p.with_extension("")));
    vse.sort_by(|a, b| {
        prirozene(
            &a.file_name().unwrap_or_default().to_string_lossy(),
            &b.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    Ok(vse)
}

/// Výsledek hledání sérií HDR.
#[derive(Clone, Debug, PartialEq)]
pub struct Serie {
    pub delka: usize,
    /// Indexy fotografií, které nepatří do žádné úplné série.
    pub neuplne: Vec<usize>,
}

/// Hledá opakující se vzor expozic délky 2 až 9. Potřebuje EXIF u všech fotografií.
/// Uvnitř série musí mít každé dvě expozice rozestup aspoň 0,5 EV a vzor se musí opakovat s tolerancí 0,2 EV.
pub fn najdi_serie(meta: &[Metadata]) -> Option<Serie> {
    let ev: Vec<f64> = meta.iter().map(Metadata::ev).collect::<Option<_>>()?;
    (2..=9).find_map(|n| {
        let celych = ev.len() / n;
        if celych == 0 || (celych < 2 && (n < 3 || ev.len() != n)) {
            return None;
        }
        let vzor = &ev[..n];
        for i in 0..n {
            for j in 0..i {
                if (vzor[i] - vzor[j]).abs() < 0.5 {
                    return None;
                }
            }
        }
        let sedi = ev.chunks_exact(n).all(|s| {
            let posun = s[0] - vzor[0];
            s.iter().zip(vzor).all(|(a, b)| (a - b - posun).abs() < 0.2)
        });
        // Rampa expozice (pořád stejným směrem) není opakovaná série.
        let rampa = celych >= 2
            && (ev[..=n].windows(2).all(|w| w[1] > w[0])
                || ev[..=n].windows(2).all(|w| w[1] < w[0]));
        (sedi && !rampa).then(|| Serie {
            delka: n,
            neuplne: (celych * n..ev.len()).collect(),
        })
    })
}

/// Seskupí fotografie po `delka`. Referencí je fotografie s prostřední expozicí.
/// Neúplný zbytek vrátí zvlášť, aby ho rozhraní mohlo ohlásit.
pub fn seskup(fotky: Vec<Fotka>, delka: usize) -> (Vec<Snimek>, Vec<Fotka>) {
    let delka = delka.max(1);
    let mut snimky = vec![];
    let mut it = fotky.into_iter().peekable();
    while it.peek().is_some() {
        let s: Vec<Fotka> = it.by_ref().take(delka).collect();
        if s.len() < delka {
            return (snimky, s);
        }
        let mut poradi: Vec<usize> = (0..delka).collect();
        poradi.sort_by(|&a, &b| {
            let e = |i: usize| s[i].meta.ev().unwrap_or(0.);
            e(a).total_cmp(&e(b))
        });
        snimky.push(Snimek {
            reference: poradi[delka / 2],
            fotky: s,
            vynechan: false,
            jen_reference: false,
        });
    }
    (snimky, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(ev: f64) -> Metadata {
        Metadata {
            zaverka: Some(ev.exp2()),
            iso: Some(100.),
            clona: Some(1.),
            ..Default::default()
        }
    }
    fn serie(v: &[f64]) -> Option<usize> {
        najdi_serie(&v.iter().map(|&e| m(e)).collect::<Vec<_>>()).map(|s| s.delka)
    }

    #[test]
    fn razeni() {
        let mut v = vec!["IMG_10", "img_9", "IMG_010", "A"];
        v.sort_by(|a, b| prirozene(a, b));
        assert_eq!(v, ["A", "img_9", "IMG_010", "IMG_10"]);
    }

    #[test]
    fn hdr_serie() {
        assert_eq!(serie(&[0., -2., 2., 0., -2., 2.]), Some(3));
        assert_eq!(serie(&[0., -2., 2.]), Some(3));
        assert_eq!(serie(&[-1., 1., -1., 1., -1.]), Some(2));
        // Klidná sekvence, rampa a jeden skok nejsou HDR.
        assert_eq!(serie(&[0.; 12]), None);
        assert_eq!(
            serie(&[0., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11.]),
            None
        );
        assert_eq!(serie(&[0., 0., 0., 1., 1., 1.]), None);
        // Série se během stmívání posouvá.
        assert_eq!(serie(&[0., -2., 2., 1., -1., 3., 2., 0., 4.]), Some(3));
    }

    #[test]
    fn neuplna_serie_se_ohlasi() {
        let v: Vec<_> = [0., -2., 2., 0., -2., 2., 0.].map(m).to_vec();
        assert_eq!(najdi_serie(&v).unwrap().neuplne, [6]);
        let f = v
            .into_iter()
            .map(|meta| Fotka {
                cesta: "x".into(),
                meta,
            })
            .collect();
        let (s, zbytek) = seskup(f, 3);
        assert_eq!((s.len(), zbytek.len(), s[0].reference), (2, 1, 0));
    }

    #[test]
    fn slozka_dava_prednost_raw() {
        let d = tempfile::tempdir().unwrap();
        for n in ["b2.JPG", "b10.jpg", "a.PEF", "a.jpg", "x.txt", "._a.jpg"] {
            std::fs::write(d.path().join(n), "").unwrap();
        }
        let n: Vec<_> = najdi_fotky(d.path())
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(n, ["a.PEF", "b2.JPG", "b10.jpg"]);
    }
    #[test]
    fn jen_prostredni_expozice() {
        let fotky = [-2., 0., 2.]
            .map(|ev| Fotka {
                cesta: format!("{ev}.dng").into(),
                meta: m(ev),
            })
            .to_vec();
        let mut s = seskup(fotky, 3).0.remove(0);
        assert!(s.je_hdr());
        assert_eq!(s.zdroje().len(), 3);
        s.jen_reference = true;
        assert!(!s.je_hdr());
        assert_eq!(s.zdroje(), [s.fotky[1].clone()]);
    }
}
