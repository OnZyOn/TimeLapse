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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dopocet {
    Nahrada,
    Vlozeny,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dopocet: Option<Dopocet>,
    /// `true` vypadá poškozeně, `false` si ho uživatel i tak ponechal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub podezrely: Option<bool>,
}
/// Shoda všeho, co má vliv na obraz. Podezření z poškození ho nemění.
pub fn stejne_snimky(a: &[Snimek], b: &[Snimek]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.fotky == b.fotky
                && a.reference == b.reference
                && a.vynechan == b.vynechan
                && a.jen_reference == b.jen_reference
                && a.dopocet == b.dopocet
        })
}
impl Snimek {
    pub fn pocet_fotek(&self) -> usize {
        if self.dopocet == Some(Dopocet::Vlozeny) {
            0
        } else {
            self.fotky.len()
        }
    }
    pub fn hlavni(&self) -> &Fotka {
        &self.fotky[self.reference.min(self.fotky.len() - 1)]
    }
    pub fn je_hdr(&self) -> bool {
        self.fotky.len() > 1 && !self.jen_reference
    }
    /// Fotografie, ze kterých snímek opravdu vzniká.
    pub fn zdroje(&self) -> &[Fotka] {
        if self.dopocet.is_some() {
            return &[];
        }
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

/// Fotoaparát po IMG_9999 pokračuje od IMG_0001. Vrátí index první fotografie focení,
/// pokud seřazené názvy vypadají jako takové přetočení, jinak 0.
fn pretoceni(f: &[Fotka]) -> usize {
    let mut prvni = None;
    let mut cisla = Vec::with_capacity(f.len());
    for a in f {
        let nazev = a.cesta.file_stem().unwrap_or_default().to_string_lossy();
        let zaklad = nazev.trim_end_matches(|c: char| c.is_ascii_digit());
        let cislice = &nazev[zaklad.len()..];
        let Ok(cislo) = cislice.parse::<u32>() else {
            return 0;
        };
        let rada = (zaklad.to_owned(), cislice.len());
        if *prvni.get_or_insert_with(|| rada.clone()) != rada {
            return 0;
        }
        cisla.push(cislo);
    }
    let Some(rozsah) = prvni
        .filter(|(_, mist)| *mist >= 4)
        .and_then(|(_, mist)| 10_u32.checked_pow(mist as u32))
    else {
        return 0;
    };
    if cisla[0] > 1 || cisla[cisla.len() - 1] != rozsah - 1 {
        return 0;
    }
    // Souvislá řada od 0001 do 9999 takovou mezeru nemá.
    cisla
        .windows(2)
        .position(|w| w[1] - w[0] > rozsah / 2)
        .map_or(0, |i| i + 1)
}

/// Pořadí importu podle času, při shodě nebo chybějících časech podle názvu.
pub fn serad(f: &mut [Fotka]) {
    f.sort_by(|a, b| {
        prirozene(
            &a.cesta.file_name().unwrap_or_default().to_string_lossy(),
            &b.cesta.file_name().unwrap_or_default().to_string_lossy(),
        )
        .then(a.cesta.cmp(&b.cesta))
    });
    let zacatek = pretoceni(f);
    f.rotate_left(zacatek);
    if f.iter().all(|a| a.meta.cas.is_some_and(f64::is_finite)) {
        f.sort_by(|a, b| {
            a.meta
                .cas
                .partial_cmp(&b.meta.cas)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }
}

/// Výsledek hledání sérií HDR.
#[derive(Clone, Debug, PartialEq)]
pub struct Serie {
    pub delka: usize,
    /// Indexy fotografií, které nepatří do žádné úplné série.
    pub neuplne: Vec<usize>,
}

/// Hledá opakující se vzor expozic délky 2 až 9.
pub fn najdi_serie(meta: &[Metadata]) -> Option<Serie> {
    let rada = Expozice::z_metadat(meta.iter())?;
    if rada.ev.windows(2).all(|w| w[1] > w[0]) || rada.ev.windows(2).all(|w| w[1] < w[0]) {
        if meta.len() < 3 || meta.len() > 9 {
            return None;
        }
        return rada.serie(meta.len());
    }
    let mut nejlepsi = None;
    for n in 2..=9 {
        let Some(s) = rada.serie(n) else { continue };
        if s.neuplne.is_empty() {
            return Some(s);
        }
        if nejlepsi
            .as_ref()
            .is_none_or(|v: &Serie| s.skore() < v.skore())
        {
            nejlepsi = Some(s);
        }
    }
    nejlepsi
}

/// Počet snímků a vynechaných fotografií v náhledu importu.
pub fn pocty_importu(n: usize, delka: usize, serie: Option<&Serie>) -> (usize, usize) {
    let delka = delka.max(1);
    let zbyde = serie
        .filter(|s| s.delka == delka)
        .map_or(n % delka, |s| s.neuplne.len());
    (n.saturating_sub(zbyde) / delka, zbyde)
}

impl Serie {
    // Při shodě dáme přednost souvislým sériím od začátku.
    fn skore(&self) -> (usize, bool, usize, std::cmp::Reverse<usize>) {
        (
            self.neuplne.len(),
            self.neuplne.first() == Some(&0),
            self.neuplne.windows(2).filter(|w| w[1] != w[0] + 1).count(),
            std::cmp::Reverse(self.delka),
        )
    }
}

struct Expozice {
    ev: Vec<f64>,
    mezery: Vec<bool>,
}

impl Expozice {
    fn z_metadat<'a>(meta: impl Iterator<Item = &'a Metadata>) -> Option<Self> {
        let mut ev = Vec::new();
        let mut cas = Vec::new();
        for m in meta {
            ev.push(m.ev()?);
            cas.push((m.cas, m.zaverka?));
        }
        let odstupy: Vec<_> = cas
            .windows(2)
            .map(|w| {
                let [(a, t), (b, u)] = [w[0], w[1]];
                a.zip(b).map(|(a, b)| (b - a, t, u))
            })
            .collect();
        let mut zname: Vec<_> = odstupy
            .iter()
            .flatten()
            .map(|&(d, t, _)| (d - t).max(0.))
            .collect();
        let kvartil = zname.len().saturating_sub(1) / 4;
        let mez = if zname.is_empty() {
            f64::INFINITY
        } else {
            (4. * *zname.select_nth_unstable_by(kvartil, f64::total_cmp).1).max(1.)
        };
        let mezery = odstupy
            .iter()
            .map(|d| d.is_some_and(|(d, t, u)| d > mez + 2. * t.max(u)))
            .collect();
        Some(Self { ev, mezery })
    }

    fn zbytek(&self, n: usize) -> Vec<usize> {
        if let Some(s) = self.serie(n) {
            return s.neuplne;
        }
        // I při ruční volbě bez opakovaného vzoru respektujeme pauzy.
        let mut od = 0;
        let mut zbytek = vec![];
        for (i, &mezera) in self.mezery.iter().enumerate() {
            if mezera {
                let konec = i + 1;
                zbytek.extend(konec - (konec - od) % n..konec);
                od = konec;
            }
        }
        // Při příliš mnoha výpadcích seskupíme jen podle počtu.
        if zbytek.len() + (self.ev.len() - od) % n > self.ev.len() / 4 {
            return vec![];
        }
        zbytek
    }

    fn serie(&self, n: usize) -> Option<Serie> {
        let delka = self.ev.len();
        if !(2..=9).contains(&n) || (delka < 2 * n && !(delka == n && n >= 3)) {
            return None;
        }
        let okno = |i: usize| &self.ev[i..i + n];
        let sedi = |s: &[f64], vzor: &[f64]| {
            let posun = s[0] - vzor[0];
            s.iter().zip(vzor).all(|(a, b)| (a - b - posun).abs() < 0.2)
        };
        // Zkusíme všechny fáze na začátku, uprostřed i na konci.
        let mut vzory: Vec<&[f64]> = vec![];
        let mut nejlepsi: Option<Serie> = None;
        for od in [
            0,
            (delka / 2).saturating_sub(n),
            delka.saturating_sub(2 * n),
        ] {
            for i in od..=(od + n).min(delka - n) {
                let vzor = okno(i);
                if vzor
                    .iter()
                    .enumerate()
                    .any(|(j, x)| vzor[..j].iter().any(|y| (x - y).abs() < 0.5))
                    || vzory.iter().any(|v| sedi(vzor, v))
                {
                    continue;
                }
                // Úplný vzor od začátku má přednost před časovými údaji.
                if i == 0
                    && delka.is_multiple_of(n)
                    && self.ev.chunks_exact(n).all(|s| sedi(s, vzor))
                {
                    return Some(Serie {
                        delka: n,
                        neuplne: vec![],
                    });
                }
                vzory.push(vzor);
                let mut neuplne = Vec::new();
                let mut j = 0;
                while j + n <= delka {
                    if sedi(okno(j), vzor) && !self.mezery[j..j + n - 1].contains(&true) {
                        j += n;
                    } else {
                        neuplne.push(j);
                        j += 1;
                    }
                }
                neuplne.extend(j..delka);
                let shod = (delka - neuplne.len()) / n;
                if shod * 2 <= delka / n || (shod < 2 && delka != n) {
                    continue;
                }
                let serie = Serie { delka: n, neuplne };
                if serie.neuplne.is_empty() {
                    return Some(serie);
                }
                if nejlepsi.as_ref().is_none_or(|s| serie.skore() < s.skore()) {
                    nejlepsi = Some(serie);
                }
            }
        }
        nejlepsi
    }
}

/// Vrátí i neúplné série na původní místo před změnou délky.
pub fn preskup_fotky(
    snimky: &[Snimek],
    zbytek: &[Fotka],
    delka: usize,
) -> (Vec<Snimek>, Vec<Fotka>) {
    let mut fotky: Vec<_> = snimky
        .iter()
        .filter(|s| s.pocet_fotek() > 0)
        .flat_map(|s| &s.fotky)
        .chain(zbytek)
        .cloned()
        .collect();
    serad(&mut fotky);
    let (mut nove, zbytek) = seskup(fotky, delka);
    if delka == 1 && snimky.iter().all(|s| s.pocet_fotek() <= 1) {
        let poskozene: std::collections::HashSet<_> = snimky
            .iter()
            .filter(|s| s.dopocet == Some(crate::Dopocet::Nahrada))
            .map(|s| &s.hlavni().cesta)
            .collect();
        for s in &mut nove {
            if poskozene.contains(&s.hlavni().cesta) {
                s.dopocet = Some(crate::Dopocet::Nahrada);
            }
        }
    }
    (nove, zbytek)
}

/// Seskupí fotografie po `delka`. Referencí je fotografie s prostřední expozicí.
/// Neúplný zbytek vrátí zvlášť, aby ho rozhraní mohlo ohlásit.
pub fn seskup(fotky: Vec<Fotka>, delka: usize) -> (Vec<Snimek>, Vec<Fotka>) {
    let delka = delka.max(1);
    let mut snimky = vec![];
    let mut zbytek = vec![];
    let mut neuplne = (delka > 1)
        .then(|| Expozice::z_metadat(fotky.iter().map(|f| &f.meta)))
        .flatten()
        .map(|r| r.zbytek(delka))
        .unwrap_or_default()
        .into_iter()
        .peekable();
    let mut it = fotky.into_iter().enumerate().peekable();
    while let Some(&(i, _)) = it.peek() {
        if neuplne.next_if_eq(&i).is_some() {
            zbytek.push(it.next().unwrap().1);
            continue;
        }
        let s: Vec<Fotka> = it.by_ref().take(delka).map(|(_, f)| f).collect();
        if s.len() < delka {
            zbytek.extend(s);
            break;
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
            dopocet: None,
            podezrely: None,
        });
    }
    (snimky, zbytek)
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
    fn razeni_po_pretoceni_cisel() {
        let serazene = |cisla: &[&str], cas: Option<f64>| {
            let mut f: Vec<_> = cisla
                .iter()
                .map(|n| Fotka {
                    cesta: format!("DSC_{n}.NEF").into(),
                    meta: Metadata {
                        cas,
                        ..Default::default()
                    },
                })
                .collect();
            serad(&mut f);
            f.iter()
                .map(|a| a.cesta.to_string_lossy()[4..].replace(".NEF", ""))
                .collect::<Vec<_>>()
        };
        let pretocene = ["9998", "9999", "0001", "0002"];
        for cas in [None, Some(5.)] {
            assert_eq!(serazene(&["0001", "0002", "9998", "9999"], cas), pretocene);
        }
        // Bez obou krajů řady nebo při různých názvech pořadí neměníme.
        for beze_zmeny in [
            ["0001", "0002", "9000", "9001"],
            ["0500", "0501", "9998", "9999"],
            ["0001", "4000", "7000", "9999"],
            ["001", "002", "998", "999"],
            ["0001", "0002", "9999", "9999b"],
        ] {
            assert_eq!(serazene(&beze_zmeny, None), beze_zmeny);
        }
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
    fn hdr_mezery_pocitaji_s_odsumenim() {
        let meta = [0., 4.25, 8.5, 12.75, 21., 29.].map(|cas| {
            let mut f = m(2.);
            f.cas = Some(cas);
            f
        });
        // Běžná prodleva 0,25 s, závěrka 4 s. Po odšumění může uplynout až 9 s.
        assert_eq!(Expozice::z_metadat(meta.iter()).unwrap().mezery, [false; 5]);
        let mut s_pauzou = meta;
        s_pauzou[5].cas = Some(30.25);
        assert!(Expozice::z_metadat(s_pauzou.iter()).unwrap().mezery[4]);
    }

    #[test]
    fn hdr_dlouhe_expozice() {
        for vzor in [
            &[0., -3., 3.][..],
            &[0., -2., 2.],
            &[0., -2., 2., -4., 4.],
            &[-4., -2., 0., 2., 4.],
            &[2., 0., -2.],
        ] {
            let n = vzor.len();
            for zaklad in [0.25_f64, 1., 2., 4.] {
                for pauza in [0., 150.] {
                    for cele in [false, true] {
                        let mut cas = 0_f64;
                        let mut meta = vec![];
                        for _ in 0..40 {
                            for &ev in vzor {
                                let mut f = m(zaklad.log2() + ev);
                                f.cas = Some(if cele { cas.floor() } else { cas });
                                cas += f.zaverka.unwrap() + 0.3;
                                meta.push(f);
                            }
                            cas += pauza;
                        }
                        for chybi in [false, true] {
                            let od = 20 * n;
                            let neuplne = if chybi {
                                meta.remove(od + n / 2);
                                (od..od + n - 1).collect()
                            } else {
                                vec![]
                            };
                            let serie = najdi_serie(&meta).unwrap();
                            assert_eq!(
                                serie,
                                Serie { delka: n, neuplne },
                                "{vzor:?} {zaklad} {pauza} {cele} {chybi}"
                            );
                            let fotky = meta
                                .iter()
                                .cloned()
                                .map(|meta| Fotka {
                                    cesta: "x".into(),
                                    meta,
                                })
                                .collect();
                            let (snimky, z) = seskup(fotky, n);
                            assert_eq!(snimky.len(), 40 - usize::from(chybi));
                            assert_eq!(z.len(), serie.neuplne.len());
                            for s in snimky {
                                for (f, &ev) in s.fotky.iter().zip(vzor) {
                                    assert_eq!(f.meta.ev(), Some(zaklad.log2() + ev));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn hdr_pauzy_neporusi_uplny_vzor_ani_rucni_delku() {
        for vzor in [[0., -2., 2.], [0.; 3]] {
            let meta: Vec<_> = (0..12)
                .map(|i| {
                    let mut f = m(vzor[i % 3]);
                    f.cas = Some((i / 2 * 30) as f64);
                    f
                })
                .collect();
            if vzor[1] != 0. {
                assert_eq!(
                    najdi_serie(&meta),
                    Some(Serie {
                        delka: 3,
                        neuplne: vec![]
                    })
                );
            }
            assert!(
                Expozice::z_metadat(meta.iter())
                    .unwrap()
                    .zbytek(3)
                    .is_empty()
            );
        }
    }

    #[test]
    fn preskupeni_vrati_neuplnou_serii_na_puvodni_misto() {
        let fotky: Vec<_> = (0..15)
            .filter(|&i| i != 7)
            .map(|i| {
                let mut meta = m([0., -2., 2.][i % 3]);
                meta.cas = Some(i as f64);
                Fotka {
                    cesta: format!("{}.jpg", 15 - i).into(),
                    meta,
                }
            })
            .collect();
        let (s, z) = seskup(fotky.clone(), 3);
        assert_eq!(z, fotky[6..8]);
        let (jednotlive, zbytek) = preskup_fotky(&s, &z, 1);
        assert!(jednotlive.iter().map(Snimek::hlavni).eq(&fotky));
        assert_eq!(preskup_fotky(&jednotlive, &zbytek, 3), (s, z));
    }

    #[test]
    fn import_pocita_i_neuplne_serie_uprostred() {
        let s = Serie {
            delka: 3,
            neuplne: vec![3, 4, 8, 9],
        };
        assert_eq!(pocty_importu(13, 3, Some(&s)), (3, 4));
        assert_eq!(pocty_importu(13, 2, Some(&s)), (6, 1));
        assert_eq!(pocty_importu(13, 3, None), (4, 1));
    }

    #[test]
    fn hdr_vypadek() {
        for chybi in 0..12 {
            let meta: Vec<_> = (0..12)
                .filter(|&i| i != chybi)
                .map(|i| {
                    let mut a = m([0., -2., 2.][i % 3]);
                    a.cas = Some((i / 3 * 10) as f64);
                    a
                })
                .collect();
            let serie = najdi_serie(&meta).unwrap();
            assert_eq!(serie.delka, 3);
            let od = chybi / 3 * 3;
            assert_eq!(serie.neuplne, [od, od + 1]);
            let (s, z) = seskup(
                meta.into_iter()
                    .map(|meta| Fotka {
                        cesta: "x".into(),
                        meta,
                    })
                    .collect(),
                3,
            );
            assert_eq!((s.len(), z.len()), (3, 2));
            assert!(
                s.iter()
                    .all(|s| s.fotky.iter().all(|f| f.meta.cas == s.hlavni().meta.cas))
            );
        }
        for vzor in [[0., -2., 2.], [-2., 0., 2.]] {
            for chybi in 3..6 {
                let meta: Vec<_> = (0..9)
                    .filter(|&i| i != chybi)
                    .map(|i| m(vzor[i % 3]))
                    .collect();
                assert_eq!(
                    najdi_serie(&meta).unwrap(),
                    Serie {
                        delka: 3,
                        neuplne: vec![3, 4]
                    },
                    "{vzor:?} {chybi}"
                );
            }
        }
        let f = Fotka {
            cesta: "x".into(),
            meta: Default::default(),
        };
        let (s, z) = seskup(vec![f; 8], 3);
        assert_eq!((s.len(), z.len()), (2, 2));
    }

    #[test]
    fn hdr_mezera_mezi_zabery() {
        let f = [0., 2., 0., -2., 2., 0., -2., 2., 0., -2., 2.]
            .into_iter()
            .enumerate()
            .map(|(i, ev)| {
                let mut meta = m(ev);
                meta.cas = Some(if i < 2 { 0. } else { 10. });
                Fotka {
                    cesta: "x".into(),
                    meta,
                }
            })
            .collect();
        let (s, z) = seskup(f, 3);
        assert_eq!((s.len(), z.len()), (3, 2));
        assert!(s[0].fotky.iter().all(|f| f.meta.cas == Some(10.)));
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
