use super::*;
use rayon::prelude::*;
use std::collections::HashSet;
impl Prace {
    pub(super) fn import(&self, cesty: Vec<PathBuf>) -> Vysledek<Udalost> {
        nacti_import(
            &self.s.0.bazen,
            cesty,
            || self.over(),
            |i, n| self.postup(i, n, "Čtení metadat"),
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
                Err(e) => vadne.push((c, e.to_string())),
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
            "Fotografie mají různé rozměry.",
        );
        varuj(
            |a, b| a.meta.fotoaparat != b.meta.fotoaparat,
            "Fotografie pocházejí z různých fotoaparátů.",
        );
        varuj(
            |_, b| b.meta.cas.is_none() || b.meta.ev().is_none(),
            "Některým fotografiím chybí údaje EXIF.",
        );
        varuj(
            |a, b| je_raw(&a.cesta) != je_raw(&b.cesta),
            "Sekvence kombinuje RAW a JPG nebo jiné formáty.",
        );
        varuj(
            |a, b| a.cesta.parent() != b.cesta.parent(),
            "Fotografie jsou z více složek.",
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
        .unwrap_or_else(|| "Časosběr".into());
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
pub(super) fn serad(f: &mut [Fotka]) {
    f.sort_by(|a, b| {
        prirozene(
            &a.cesta.file_name().unwrap_or_default().to_string_lossy(),
            &b.cesta.file_name().unwrap_or_default().to_string_lossy(),
        )
        .then(a.cesta.cmp(&b.cesta))
    });
    if f.iter().all(|a| a.meta.cas.is_some_and(f64::is_finite)) {
        f.sort_by(|a, b| {
            a.meta
                .cas
                .partial_cmp(&b.meta.cas)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }
}
#[cfg(test)]
pub(super) fn nacti(p: &Projekt, i: usize, max: Option<u32>) -> Vysledek<Obraz> {
    let s = p
        .snimky
        .get(i)
        .filter(|s| s.reference < s.fotky.len())
        .ok_or("Chybí fotografie.")?;
    let cti = |f: &Fotka| apple::nacti(&f.cesta, max, p.raw.as_ref());
    if !s.je_hdr() {
        return cti(s.hlavni());
    }
    let fotky = s.fotky.iter().map(cti).collect::<Vysledek<Vec<_>>>()?;
    sluc(s, fotky)
}

pub(super) fn sluc(s: &Snimek, mut fotky: Vec<Obraz>) -> Vysledek<Obraz> {
    if s.reference >= s.fotky.len() {
        return Err("Chybí fotografie.".into());
    }
    if !s.je_hdr() {
        return fotky.pop().ok_or_else(|| "Chybí fotografie.".into());
    }
    obraz::sluc_hdr(
        &fotky,
        &s.fotky.iter().map(|f| f.meta.ev()).collect::<Vec<_>>(),
        s.reference,
    )
}
