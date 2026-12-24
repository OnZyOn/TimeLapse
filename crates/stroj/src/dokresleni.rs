use super::*;
use ::dokresleni::{Okraj, Sit, Zdroj, dopln};

pub(super) fn chybi(plan: Option<&Plan>, i: usize) -> bool {
    plan.and_then(|p| p.okraje.get(i))
        .is_some_and(|o| *o != [0.; 4])
}

pub(super) fn pripravi_zdroj(
    obraz: Obraz,
    plan: Option<(&Plan, &Geometrie)>,
    i: usize,
    sousedni: impl Fn(usize) -> Vysledek<Arc<Obraz>>,
    sit: Option<&Sit>,
    over: impl Fn() -> Vysledek<()> + Sync,
) -> Vysledek<(Obraz, [u32; 4])> {
    over()?;
    let Some((p, g)) = plan.filter(|(p, _)| chybi(Some(p), i)) else {
        return Ok((obraz, [0; 4]));
    };
    let (w, h) = (obraz.sirka, obraz.vyska);
    let okraj = std::array::from_fn(|j| (p.okraje[i][j] * [w, h][j % 2] as f32).ceil() as u32);
    let [vlevo, nahore, vpravo, dole] = okraj;
    let mut fotky = Vec::new();
    for (j, m) in p.sousede(i, 3) {
        over()?;
        if let Ok(o) = sousedni(j)
            && (o.sirka, o.vyska) == (w, h)
        {
            fotky.push((o, m));
        }
    }
    let zdroje: Vec<_> = fotky
        .iter()
        .map(|(o, m)| Zdroj {
            obraz: o,
            matice: *m,
        })
        .collect();
    let mut d = dopln(
        &obraz,
        Okraj {
            vlevo,
            nahore,
            vpravo,
            dole,
        },
        p.zobrazeni[i].k,
        &zdroje,
        &over,
    )?;
    drop(fotky);
    drop(obraz);
    // Rohy opsaného obdélníku mohou ležet celé mimo výřez.
    let viditelny = |k: usize| {
        let radek = d.obraz.sirka as usize;
        let r = [w as f32, h as f32];
        let b = [
            (k % radek) as f32 + 0.5 - vlevo as f32,
            (k / radek) as f32 + 0.5 - nahore as f32,
        ];
        let bod = p.zobrazeni[i].z_podilu(r, [b[0] / r[0], b[1] / r[1]]);
        ze_zdroje(g, r, bod).iter().all(|x| (0. ..=1.).contains(x))
    };
    if let Some(sit) = sit
        && d.jistota
            .iter()
            .enumerate()
            .any(|(k, &j)| j == 0 && viditelny(k))
    {
        sit.dokresli(&mut d, &over)?;
    }
    Ok((d.obraz, okraj))
}
