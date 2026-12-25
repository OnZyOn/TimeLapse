use super::*;
use ::dokresleni::{Okraj, Sit, Zdroj, dopln};

fn okraje(w: u32, h: u32, podily: [f32; 4]) -> [u32; 4] {
    std::array::from_fn(|j| (podily[j] * [w, h][j % 2] as f32).ceil() as u32)
}
fn vejde(w: u32, h: u32, podily: [f32; 4], (strana, bajty): (u32, u64)) -> bool {
    let [l, t, r, b] = okraje(w, h, podily);
    let w = w.saturating_add(l).saturating_add(r);
    let h = h.saturating_add(t).saturating_add(b);
    w.max(h) <= strana
        && (u64::from(w) * 8)
            .next_multiple_of(256)
            .saturating_mul(h.into())
            <= bajty
}

pub(super) fn plan_pro_gpu(p: &Projekt, limity: (u32, u64)) -> Option<Plan> {
    let plan = p.plan_stabilizace()?;
    // Přiblížení musí zůstat stejné pro celou sekvenci.
    if plan
        .okraje
        .iter()
        .zip(&p.snimky)
        .enumerate()
        .any(|(i, (&o, s))| {
            if o == [0.; 4] || s.fotky.is_empty() {
                return false;
            }
            let m = &p.snimky[p.predloha(i)].hlavni().meta;
            !vejde(m.sirka, m.vyska, o, limity)
        })
    {
        return plan.bez_okraju.map(|p| *p);
    }
    Some(plan)
}

#[test]
fn hranice_gpu() {
    assert!(vejde(16384, 10, [0.; 4], (16384, u64::MAX)));
    assert!(!vejde(16384, 10, [0.001, 0., 0., 0.], (16384, u64::MAX)));
    assert!(!vejde(32, 10, [0.01, 0., 0., 0.], (16384, 2560)));
}

pub(super) fn chybi(plan: Option<&Plan>, i: usize) -> bool {
    plan.and_then(|p| p.okraje.get(i))
        .is_some_and(|o| *o != [0.; 4])
}

impl Verze {
    pub(super) fn nastav_okraj(&self, q: &mut Parametry, i: usize, okraj: [u32; 4]) {
        q.okraj = okraj;
        if okraj == [0; 4]
            && let Some(p) = self.plan.as_ref().filter(|p| chybi(Some(p), i))
        {
            q.zobrazeni = p.bez_okraju.as_ref().map(|b| b.zobrazeni[i]);
        }
    }
}

pub(super) fn pripravi_zdroj(
    obraz: Obraz,
    plan: Option<(&Plan, &Geometrie)>,
    limity: (u32, u64),
    i: usize,
    sousedni: impl Fn(usize) -> Vysledek<Arc<Obraz>>,
    sit: Option<&Sit>,
    over: impl Fn() -> Vysledek<()> + Sync,
) -> Vysledek<(Obraz, [u32; 4], bool)> {
    over()?;
    let Some((p, g)) = plan.filter(|(p, _)| chybi(Some(p), i)) else {
        return Ok((obraz, [0; 4], false));
    };
    let (w, h) = (obraz.sirka, obraz.vyska);
    // Dekodér může vrátit jiné rozměry než metadata.
    if !vejde(w, h, p.okraje[i], limity) {
        return Ok((obraz, [0; 4], false));
    }
    let okraj = okraje(w, h, p.okraje[i]);
    let [vlevo, nahore, vpravo, dole] = okraj;
    let mut fotky = Vec::new();
    let mut vadne = Vec::new();
    let mut nabidka = p.sousede(i, 3);
    while let Some(&(j, m)) = nabidka.get(fotky.len()) {
        over()?;
        match sousedni(j) {
            Ok(o) if (o.sirka, o.vyska) == (w, h) => fotky.push((o, m)),
            Err(Chyba::Zruseno) => return Err(Chyba::Zruseno),
            _ => {
                vadne.push(j);
                // Již vybraní sousedé mají stále přednost.
                nabidka = p.vyber(i, 3, &vadne).0;
            }
        }
    }
    over()?;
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
    let dira = (!vadne.is_empty() || sit.is_some())
        && d.jistota
            .iter()
            .enumerate()
            .any(|(k, &j)| j == 0 && viditelny(k));
    if dira && let Some(sit) = sit {
        sit.dokresli(&mut d, &over)?;
    }
    Ok((d.obraz, okraj, dira && !vadne.is_empty()))
}
