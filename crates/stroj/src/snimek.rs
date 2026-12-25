use super::*;
pub(super) use jadro::serad;
use rayon::prelude::*;
use std::collections::HashSet;
impl Prace {
    pub(super) fn import(&self, cesty: Vec<PathBuf>) -> Vysledek<Udalost> {
        nacti_import(
            &self.s.0.bazen,
            cesty,
            || self.over(),
            |i, n| self.postup(i, n, jadro::t!("Čtení metadat", "Reading metadata")),
        )
        .map(Udalost::Importovano)
    }
}
pub(super) fn nacti_import(
    bazen: &rayon::ThreadPool,
    cesty: Vec<PathBuf>,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize) + Sync,
) -> Vysledek<Import> {
    let mut vadne = vec![];
    let mut seznam = vec![];
    for c in cesty {
        over()?;
        if c.is_dir() {
            match najdi_fotky(&c) {
                Ok(f) => seznam.extend(f),
                Err(e) => {
                    let text = jadro::tf!(
                        "Složku {} nejde přečíst: {}",
                        "Couldn’t read the folder {}: {}",
                        c.display(),
                        e
                    );
                    vadne.push((c, text))
                }
            }
        } else {
            seznam.push(c)
        }
    }
    let mut videne = HashSet::new();
    seznam.retain(|c| videne.insert(c.canonicalize().unwrap_or_else(|_| c.clone())));
    let n = seznam.len();
    let hotovo = std::sync::atomic::AtomicUsize::new(0);
    let vysledky: Vec<_> = bazen.install(|| {
        seznam
            .into_par_iter()
            .map(|c| {
                over()?;
                let m = apple::metadata(&c);
                postup(hotovo.fetch_add(1, Relaxed) + 1, n);
                Ok((c, m))
            })
            .collect::<Vysledek<_>>()
    })?;
    let mut fotky = vec![];
    for (cesta, r) in vysledky {
        match r {
            Ok(meta) => fotky.push(Fotka { cesta, meta }),
            Err(e) => vadne.push((cesta, e.to_string())),
        }
    }
    // Bez jediné fotografie se důvody v importu nezobrazí, ohlásíme proto první z nich.
    if fotky.is_empty()
        && let Some((_, duvod)) = vadne.first()
    {
        return Err(duvod.clone().into());
    }
    serad(&mut fotky);
    let mut upozorneni = vec![];
    let mut raw = None;
    if let Some(f) = fotky.first() {
        let mut varuj = |test: fn(&Fotka, &Fotka) -> bool, text: &str| {
            if fotky.iter().any(|g| test(f, g)) {
                upozorneni.push(text.into())
            }
        };
        varuj(
            |a, b| (a.meta.sirka, a.meta.vyska) != (b.meta.sirka, b.meta.vyska),
            jadro::t!(
                "Fotografie mají různé rozměry.",
                "The photos have different dimensions."
            ),
        );
        varuj(
            |a, b| a.meta.fotoaparat != b.meta.fotoaparat,
            jadro::t!(
                "Fotografie pocházejí z různých fotoaparátů.",
                "The photos were taken with different cameras."
            ),
        );
        varuj(
            |_, b| b.meta.cas.is_none() || b.meta.ev().is_none(),
            jadro::t!(
                "Některým fotografiím chybí údaje EXIF.",
                "Some photos are missing EXIF data."
            ),
        );
        varuj(
            |a, b| je_raw(&a.cesta) != je_raw(&b.cesta),
            jadro::t!(
                "Sekvence kombinuje RAW a JPG nebo jiné formáty.",
                "The sequence mixes RAW with JPG or other formats."
            ),
        );
        varuj(
            |a, b| a.cesta.parent() != b.cesta.parent(),
            jadro::t!(
                "Fotografie jsou z více složek.",
                "The photos come from multiple folders."
            ),
        );
        if let Some((_, g)) = fotky
            .iter()
            .enumerate()
            .filter(|(_, g)| je_raw(&g.cesta))
            .min_by_key(|(i, _)| i.abs_diff(fotky.len() / 2))
        {
            raw = apple::volby_raw(&g.cesta)?;
        }
    }
    let nazev = fotky
        .first()
        .and_then(|f| f.cesta.parent()?.file_name())
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_else(|| jadro::t!("Časosběr", "Timelapse").into());
    let serie = najdi_serie(&fotky.iter().map(|f| f.meta.clone()).collect::<Vec<_>>());
    Ok(Import {
        nazev,
        fotky,
        serie,
        raw,
        vadne,
        upozorneni,
    })
}
// Zdroje jsou vždy skutečné snímky. Nečekáme na úlohu souseda ve stejné frontě.
pub(super) fn dopocitej(
    p: &Projekt,
    i: usize,
    stop: &dyn Fn() -> bool,
    mut cti: impl FnMut(usize) -> Vysledek<Arc<Obraz>>,
) -> Vysledek<::dokresleni::Mezisnimek> {
    if stop() {
        return Err(Chyba::Zruseno);
    }
    let chyba = || Chyba::from(jadro::t!("Žádný čitelný snímek.", "No readable frames."));
    let sousede = p.zdroje_dopoctu(i).ok_or_else(chyba)?;
    let mut posledni = None;
    let mut zdroj = |j: Option<usize>| {
        if stop() {
            return Err(Chyba::Zruseno);
        }
        let Some(j) = j else { return Ok(None) };
        let vysledek = cti(j);
        if stop() {
            return Err(Chyba::Zruseno);
        }
        match vysledek {
            Ok(o) => Ok(Some(o)),
            Err(Chyba::Zruseno) => Err(Chyba::Zruseno),
            Err(e) => {
                posledni = Some(e);
                Ok(None)
            }
        }
    };
    let blizsi = sousede.nejblizsi();
    let zleva = blizsi == sousede.vlevo;
    let prvni = zdroj(blizsi)?;
    let druhy = if sousede.jen_nejblizsi && prvni.is_some() {
        None
    } else {
        zdroj(if zleva { sousede.vpravo } else { sousede.vlevo })?
    };
    match (prvni, druhy) {
        (Some(a), Some(b)) => {
            let (l, r) = if zleva { (a, b) } else { (b, a) };
            ::dokresleni::mezisnimek(&l, &r, sousede.t, stop).ok_or(Chyba::Zruseno)
        }
        (Some(o), _) | (_, Some(o)) => Ok(::dokresleni::Mezisnimek {
            obraz: Arc::unwrap_or_clone(o),
            metoda: Metoda::Nejblizsi,
            jistota: 0.,
        }),
        _ => Err(posledni.unwrap_or_else(chyba)),
    }
}

#[cfg(test)]
pub(super) fn nacti(p: &Projekt, i: usize, max: Option<u32>) -> Vysledek<Obraz> {
    let s = p
        .snimky
        .get(i)
        .filter(|s| s.reference < s.fotky.len())
        .ok_or(jadro::t!("Chybí fotografie.", "No photos found."))?;
    if s.dopocet.is_some() {
        return dopocitej(p, i, &|| false, |j| nacti(p, j, max).map(Arc::new)).map(|d| d.obraz);
    }
    let cti = |f: &Fotka| apple::nacti(&f.cesta, max, p.raw.as_ref());
    if !s.je_hdr() {
        return cti(s.hlavni());
    }
    let fotky = s.fotky.iter().map(cti).collect::<Vysledek<Vec<_>>>()?;
    sluc(s, fotky)
}

pub(super) fn sluc(s: &Snimek, mut fotky: Vec<Obraz>) -> Vysledek<Obraz> {
    if s.reference >= s.fotky.len() {
        return Err(jadro::t!("Chybí fotografie.", "No photos found.").into());
    }
    if !s.je_hdr() {
        return fotky
            .pop()
            .ok_or_else(|| jadro::t!("Chybí fotografie.", "No photos found.").into());
    }
    obraz::sluc_hdr(
        &fotky,
        &s.fotky.iter().map(|f| f.meta.ev()).collect::<Vec<_>>(),
        s.reference,
    )
}
