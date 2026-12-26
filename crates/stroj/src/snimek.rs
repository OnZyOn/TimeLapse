use super::*;
pub(super) use jadro::serad;
use rayon::prelude::*;
use std::collections::HashSet;
/// Operace s cloudem, v testech je nahrazujeme.
pub(super) trait Oblak {
    fn chybi(&self, c: &Path) -> bool {
        apple::jen_v_cloudu(c)
    }
    fn stahni(&self, c: &Path) -> bool {
        apple::stahni_z_cloudu(c)
    }
    fn volno(&self, c: &Path) -> Option<u64> {
        crate::mezipamet::volne_misto(c)
    }
    /// Jak dlouho čekat na další staženou fotku.
    fn limit(&self) -> Duration {
        Duration::from_secs(60)
    }
}
/// Nejvíc souběžně vyžádaných stahování.
const NARAZ: usize = 8;
pub(super) struct Cloud;
impl Oblak for Cloud {}
impl Prace {
    pub(super) fn import(&self, cesty: Vec<PathBuf>) -> Vysledek<Udalost> {
        nacti_import(
            &self.s.0.bazen,
            &Cloud,
            cesty,
            || self.over(),
            |i, n, text| self.postup(i, n, text),
        )
        .map(Udalost::Importovano)
    }
}
pub(super) fn nacti_import(
    bazen: &rayon::ThreadPool,
    oblak: &impl Oblak,
    cesty: Vec<PathBuf>,
    over: impl Fn() -> Vysledek<()> + Sync,
    postup: impl Fn(usize, usize, &str) + Sync,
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
    // Čtení souboru jen z cloudu může uvíznout a zablokovalo by vlákna bazénu.
    let (vzdalene, mistni): (Vec<_>, Vec<_>) = seznam.into_iter().partition(|c| oblak.chybi(c));
    let precti = |cesty: Vec<PathBuf>, text: &str| -> Vysledek<Vec<_>> {
        bazen.install(|| {
            cesty
                .into_par_iter()
                .map(|c| {
                    over()?;
                    let m = apple::metadata(&c);
                    postup(hotovo.fetch_add(1, Relaxed) + 1, n, text);
                    Ok((c, m))
                })
                .collect()
        })
    };
    let mut vysledky = precti(mistni, jadro::t!("Čtení metadat", "Reading metadata"))?;
    if !vzdalene.is_empty() {
        let velikost: u64 = vzdalene
            .iter()
            .map(|c| c.metadata().map_or(0, |m| m.len()))
            .sum();
        // Na disku musí po stažení zůstat rezerva.
        let volno = vzdalene[0].parent().and_then(|s| oblak.volno(s));
        if volno.is_some_and(|v| velikost > v.saturating_sub(2_000_000_000)) {
            let duvod = jadro::t!(
                "Fotka je jen v iCloudu a na disku pro ni není místo. Uvolněte místo a zkuste to znovu.",
                "This photo is only in iCloud and there isn’t enough disk space for it. Free up space and try again."
            );
            vadne.extend(vzdalene.into_iter().map(|c| (c, duvod.into())));
        } else {
            let text = jadro::t!(
                "Stahování fotek z iCloudu",
                "Downloading photos from iCloud"
            );
            postup(hotovo.load(Relaxed), n, text);
            // U každé cesty si pamatujeme, zda už jsme o ni požádali.
            let mut cekaji: Vec<_> = vzdalene.into_iter().map(|c| (c, false)).collect();
            let mut posledni = Instant::now();
            while !cekaji.is_empty() && posledni.elapsed() < oblak.limit() {
                over()?;
                let mut dorazene = vec![];
                // Na pomalé lince musí do limitu aspoň jedna fotka dorazit celá.
                let mut volnych = NARAZ.saturating_sub(cekaji.iter().filter(|c| c.1).count());
                cekaji.retain_mut(|(c, zadano)| {
                    if !oblak.chybi(c) {
                        dorazene.push(std::mem::take(c));
                        return false;
                    }
                    if !*zadano && volnych > 0 {
                        *zadano = oblak.stahni(c);
                        volnych = if *zadano { volnych - 1 } else { 0 };
                    }
                    true
                });
                if dorazene.is_empty() {
                    std::thread::sleep(oblak.limit().min(Duration::from_millis(250)));
                } else {
                    vysledky.extend(precti(dorazene, text)?);
                    posledni = Instant::now();
                }
            }
            vadne.extend(
                cekaji
                    .into_iter()
                    .map(|(c, _)| (c, apple::nestazeno().into())),
            );
        }
    }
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
