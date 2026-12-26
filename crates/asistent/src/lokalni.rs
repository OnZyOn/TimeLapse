//! Lokální AI přes Ollamu na tomto Macu.
use super::*;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::Stdio,
    sync::{Mutex, Once, atomic::Ordering::Relaxed},
    thread,
    time::{Duration, Instant},
};

pub const DOPORUCENY: &str = "gemma4:e4b";
const ADRESA: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 11434);
const LIMIT: usize = 2 * 1024 * 1024;
#[cfg(unix)]
use std::{os::unix::process::CommandExt, path::Path, process::Command};
#[cfg(unix)]
const APLIKACE: &str = "/Applications/Ollama.app";
const KROK: Duration = Duration::from_millis(75);
static MODELY: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
static START: Once = Once::new();

fn aplikace() -> bool {
    #[cfg(unix)]
    return Path::new(APLIKACE).is_dir();
    #[cfg(windows)]
    return false;
}
fn chyba() -> Chyba {
    jadro::t!(
        "Ollama neodpověděla nebo vrátila neplatnou odpověď.",
        "Ollama didn’t respond or returned an invalid response."
    )
    .into()
}

fn kontrola(stop: &AtomicBool, do_kdy: Instant) -> io::Result<()> {
    if stop.load(Relaxed) {
        return Err(io::Error::other("stop"));
    }
    if Instant::now() >= do_kdy {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(())
}

fn opakuj<T>(
    stop: &AtomicBool,
    do_kdy: Instant,
    mut f: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    loop {
        kontrola(stop, do_kdy)?;
        match f() {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            v => return v,
        }
    }
}

struct Spojeni<'a> {
    proud: TcpStream,
    stop: &'a AtomicBool,
    do_kdy: Instant,
    necinnost: Option<Duration>,
}
impl Read for Spojeni<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = opakuj(self.stop, self.do_kdy, || self.proud.read(buf))?;
        if n > 0
            && let Some(interval) = self.necinnost
        {
            self.do_kdy = Instant::now() + interval;
        }
        Ok(n)
    }
}
impl Write for Spojeni<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        opakuj(self.stop, self.do_kdy, || self.proud.write(buf))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn radek(r: &mut impl BufRead, limit: u64) -> io::Result<String> {
    let mut s = String::new();
    r.take(limit).read_line(&mut s)?;
    if !s.ends_with("\r\n") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    s.truncate(s.len() - 2);
    Ok(s)
}

fn http(
    adresa: SocketAddr,
    cesta: &str,
    data: Option<&Value>,
    stop: &AtomicBool,
    do_kdy: Instant,
    necinnost: Option<Duration>,
    prijmi: &mut dyn FnMut(&[u8]) -> Vysledek<()>,
) -> Vysledek<u16> {
    let mut proved = || -> Vysledek<u16> {
        if !adresa.ip().is_loopback() {
            return Err(chyba());
        }
        let do_pripojeni = do_kdy.min(Instant::now() + Duration::from_secs(1));
        let proud = opakuj(stop, do_pripojeni, || {
            TcpStream::connect_timeout(&adresa, KROK)
        })?;
        proud.set_read_timeout(Some(KROK))?;
        proud.set_write_timeout(Some(KROK))?;
        let mut spojeni = Spojeni {
            proud,
            stop,
            do_kdy,
            necinnost,
        };
        let telo = data.map(Value::to_string).unwrap_or_default();
        let metoda = if data.is_some() { "POST" } else { "GET" };
        write!(
            spojeni,
            "{metoda} {cesta} HTTP/1.1\r\nHost: {adresa}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            telo.len()
        )?;
        spojeni.write_all(telo.as_bytes())?;
        let mut r = BufReader::new(spojeni);
        let stav = radek(&mut r, 8192)?
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(chyba)?;
        let mut delka = None;
        let mut bloky = false;
        let mut hlavicky = 0;
        loop {
            let s = radek(&mut r, 8192)?;
            hlavicky += s.len() + 2;
            if hlavicky > 32768 {
                return Err(chyba());
            }
            if s.is_empty() {
                break;
            }
            let (k, v) = s.split_once(':').ok_or_else(chyba)?;
            if k.eq_ignore_ascii_case("content-length") {
                delka = Some(v.trim().parse::<usize>().map_err(|_| chyba())?);
            }
            if k.eq_ignore_ascii_case("transfer-encoding") {
                bloky = v.trim().eq_ignore_ascii_case("chunked");
                if !bloky {
                    return Err(chyba());
                }
            }
        }
        let mut buf = [0; 8192];
        loop {
            let mut zbyva = if bloky {
                let s = radek(&mut r, 8192)?;
                Some(
                    usize::from_str_radix(s.split(';').next().unwrap_or_default(), 16)
                        .map_err(|_| chyba())?,
                )
            } else {
                delka
            };
            if zbyva == Some(0) {
                break;
            }
            while zbyva != Some(0) {
                let max = zbyva.unwrap_or(buf.len()).min(buf.len());
                let n = r.read(&mut buf[..max])?;
                if n == 0 {
                    return if zbyva.is_some() {
                        Err(chyba())
                    } else {
                        Ok(stav)
                    };
                }
                if let Some(zbyva) = &mut zbyva {
                    *zbyva -= n;
                }
                prijmi(&buf[..n])?;
            }
            if !bloky {
                break;
            }
            if !radek(&mut r, 2)?.is_empty() {
                return Err(chyba());
            }
        }
        Ok(stav)
    };
    let v = proved();
    if stop.load(Relaxed) {
        Err(Chyba::Zruseno)
    } else {
        v
    }
}

fn json_http(
    cesta: &str,
    data: Option<&Value>,
    stop: &AtomicBool,
    do_kdy: Instant,
) -> Vysledek<(u16, Value)> {
    let mut telo = Vec::new();
    let stav = http(ADRESA, cesta, data, stop, do_kdy, None, &mut |b| {
        if telo.len() + b.len() > LIMIT {
            return Err(chyba());
        }
        telo.extend_from_slice(b);
        Ok(())
    })?;
    Ok((stav, serde_json::from_slice(&telo).map_err(|_| chyba())?))
}

fn cloudove_jmeno(jmeno: &str) -> bool {
    let jmeno = jmeno.to_ascii_lowercase();
    jmeno.ends_with("-cloud") || jmeno.ends_with(":cloud")
}

fn vzdaleny(model: &Value) -> bool {
    ["remote_host", "remote_model"]
        .iter()
        .any(|k| !model[*k].is_null() && model[*k] != "")
        || ["name", "model"]
            .iter()
            .any(|k| model[*k].as_str().is_some_and(cloudove_jmeno))
}

fn katalog(stop: &AtomicBool, do_kdy: Instant) -> Vysledek<Vec<(String, bool)>> {
    katalog_v(stop, do_kdy, |cesta, data| {
        json_http(cesta, data, stop, do_kdy)
    })
}

fn katalog_v(
    stop: &AtomicBool,
    do_kdy: Instant,
    mut dotaz: impl FnMut(&str, Option<&Value>) -> Vysledek<(u16, Value)>,
) -> Vysledek<Vec<(String, bool)>> {
    let (200, tagy) = dotaz("/api/tags", None)? else {
        return Err(chyba());
    };
    let mut seznam = Vec::new();
    for m in tagy["models"].as_array().ok_or_else(chyba)? {
        if stop.load(Relaxed) {
            return Err(Chyba::Zruseno);
        }
        if Instant::now() >= do_kdy {
            break;
        }
        let Some(jmeno) = m["name"].as_str().or_else(|| m["model"].as_str()) else {
            continue;
        };
        if vzdaleny(m) {
            continue;
        }
        if let Ok((200, v)) = dotaz("/api/show", Some(&json!({"model":jmeno})))
            && !vzdaleny(&v)
            && let Some(s) = v["capabilities"].as_array()
            && s.iter().any(|v| v == "completion")
        {
            seznam.push((jmeno.into(), s.iter().any(|v| v == "vision")));
        }
    }
    if stop.load(Relaxed) {
        return Err(Chyba::Zruseno);
    }
    Ok(seznam)
}

pub(crate) fn stav(stop: &AtomicBool) -> Stav {
    let seznam = katalog(stop, Instant::now() + Duration::from_secs(5));
    match seznam {
        Ok(s) => {
            let prazdny = s.is_empty();
            *MODELY.lock().unwrap() = s;
            if prazdny {
                Stav::BezModelu
            } else {
                Stav::Prihlasen(Sluzba::Lokalni.nazev().into())
            }
        }
        Err(_) => {
            if !stop.load(Relaxed) {
                MODELY.lock().unwrap().clear();
            }
            if aplikace() || proces::prikaz(Sluzba::Lokalni, &proces::cesty()).is_some() {
                Stav::Nebezi
            } else {
                Stav::Chybi
            }
        }
    }
}

pub(crate) fn modely() -> Vec<Model> {
    START.call_once(|| {
        thread::spawn(|| stav(&AtomicBool::new(false)));
    });
    MODELY
        .lock()
        .unwrap()
        .iter()
        .map(|(id, _)| Model {
            id: Some(id.clone()),
            nazev: id.clone(),
        })
        .collect()
}

fn model_v<'a>(s: &'a [(String, bool)], model: Option<&str>) -> Option<&'a (String, bool)> {
    if let Some(m) = model
        && let Some(nalezeny) = s.iter().find(|(id, _)| id == m)
    {
        return Some(nalezeny);
    }
    s.iter()
        .find(|(id, _)| id == DOPORUCENY)
        .or_else(|| s.iter().find(|(_, v)| *v))
        .or_else(|| s.first())
}

pub fn lokalni_vidi(model: Option<&str>) -> Option<bool> {
    schopnost_videt(&MODELY.lock().unwrap(), model)
}

fn schopnost_videt(seznam: &[(String, bool)], model: Option<&str>) -> Option<bool> {
    model_v(seznam, model).map(|(_, v)| *v)
}

pub fn spust_lokalni(stop: &AtomicBool) -> Vysledek<()> {
    let do_kdy = Instant::now() + Duration::from_secs(20);
    let bezi = || {
        matches!(
            json_http(
                "/api/tags",
                None,
                stop,
                do_kdy.min(Instant::now() + Duration::from_secs(1))
            ),
            Ok((200, _))
        )
    };
    let uz_bezi = bezi();
    if stop.load(Relaxed) {
        return Err(Chyba::Zruseno);
    }
    if uz_bezi {
        return Ok(());
    }
    let prikaz = || {
        let mut c = proces::prikaz(Sluzba::Lokalni, &proces::cesty()).ok_or_else(chyba)?;
        c.arg("serve");
        if let Some(v) = std::env::var_os("OLLAMA_MODELS") {
            c.env("OLLAMA_MODELS", v);
        }
        Ok::<_, Chyba>(c)
    };
    #[cfg(unix)]
    let mut c = if aplikace() {
        let mut c = Command::new("/usr/bin/open");
        c.env_clear().args(["-g", "-a", "Ollama"]);
        c
    } else {
        prikaz()?
    };
    #[cfg(unix)]
    c.process_group(0);
    #[cfg(windows)]
    let mut c = prikaz()?;
    let mut dite = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    docekej_startu(&mut dite, stop, do_kdy, bezi)?;
    thread::spawn(move || {
        let _ = dite.wait();
    });
    Ok(())
}

fn docekej_startu(
    dite: &mut std::process::Child,
    stop: &AtomicBool,
    do_kdy: Instant,
    bezi: impl Fn() -> bool,
) -> Vysledek<()> {
    while !stop.load(Relaxed) && Instant::now() < do_kdy {
        if bezi() && !stop.load(Relaxed) && Instant::now() < do_kdy {
            return Ok(());
        }
        if !stop.load(Relaxed) {
            thread::sleep(KROK.min(do_kdy.saturating_duration_since(Instant::now())));
        }
    }
    #[cfg(windows)]
    windows::ukonci(dite);
    #[cfg(unix)]
    let _ = dite.kill();
    let _ = dite.wait();
    if stop.load(Relaxed) {
        Err(Chyba::Zruseno)
    } else {
        Err(chyba())
    }
}

fn radky_ndjson(
    radek: &mut Vec<u8>,
    data: &[u8],
    zpracuj: &mut impl FnMut(&[u8]) -> Vysledek<()>,
) -> Vysledek<()> {
    for cast in data.split_inclusive(|&b| b == b'\n') {
        let ukoncen = cast.ends_with(b"\n");
        let text = cast.strip_suffix(b"\n").unwrap_or(cast);
        if radek.len() + text.len() > 64 * 1024 {
            return Err(chyba());
        }
        radek.extend_from_slice(text);
        if ukoncen {
            zpracuj(radek)?;
            radek.clear();
        }
    }
    Ok(())
}

fn ndjson(
    adresa: SocketAddr,
    cesta: &str,
    data: &Value,
    stop: &AtomicBool,
    necinnost: Duration,
    mut prijmi: impl FnMut(Value) -> Vysledek<()>,
) -> Vysledek<()> {
    let mut radek = Vec::new();
    let mut zpracuj = |r: &[u8]| {
        if r.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        prijmi(serde_json::from_slice(r).map_err(|_| chyba())?)
    };
    let stav = http(
        adresa,
        cesta,
        Some(data),
        stop,
        Instant::now() + necinnost,
        Some(necinnost),
        &mut |b| radky_ndjson(&mut radek, b, &mut zpracuj),
    )?;
    zpracuj(&radek)?;
    if stav != 200 {
        return Err(chyba());
    }
    Ok(())
}

pub fn stahni_model(model: &str, stop: &AtomicBool, postup: &dyn Fn(f32)) -> Vysledek<()> {
    if cloudove_jmeno(model) {
        return Err(chyba());
    }
    let mut vrstvy = BTreeMap::new();
    let mut posledni = 0_f32;
    let mut hotovo = false;
    ndjson(
        ADRESA,
        "/api/pull",
        &json!({"model":model,"stream":true}),
        stop,
        Duration::from_secs(120),
        |v| {
            if let Some(e) = v["error"].as_str() {
                return Err(e.into());
            }
            if let (Some(d), Some(t)) = (v["digest"].as_str(), v["total"].as_u64()) {
                let p = vrstvy.entry(d.to_owned()).or_insert((0, 0));
                p.0 = t;
                p.1 = p.1.max(v["completed"].as_u64().unwrap_or(0)).min(t);
            }
            let (celkem, stazeno) = vrstvy
                .values()
                .fold((0., 0.), |(a, b), &(t, c)| (a + t as f64, b + c as f64));
            hotovo |= v["status"] == "success";
            posledni = if hotovo {
                1.
            } else {
                posledni.max((stazeno / celkem.max(1.)) as f32).min(0.99)
            };
            postup(posledni);
            Ok(())
        },
    )?;
    if !hotovo {
        return Err(chyba());
    }
    stav(stop);
    if stop.load(Relaxed) {
        Err(Chyba::Zruseno)
    } else {
        Ok(())
    }
}

/// Anglické názvy malé modely chápou spolehlivěji.
const POSUVNIKY: [&str; 14] = [
    "exposure",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
    "warmth",
    "tint",
    "vibrance",
    "saturation",
    "clarity",
    "dehaze",
    "texture",
    "vignette",
];

/// Nejvíc změn u jednoho snímku. Bez meze malý model opakuje posuvníky, až odpověď přeteče strop.
const ZMEN: usize = 8;

/// Přičte relativní změnu −100 až 100 k jednomu posuvníku.
fn pricti(u: &mut Upravy, posuvnik: &str, zmena: f32) {
    let cil = match posuvnik {
        "exposure" => {
            u.expozice += zmena / 50.;
            return;
        }
        "warmth" => {
            u.teplota = 1e6 / (1e6 / u.teplota - zmena * 0.9).clamp(1e6 / 12000., 500.);
            return;
        }
        "contrast" => &mut u.kontrast,
        "highlights" => &mut u.svetla,
        "shadows" => &mut u.stiny,
        "whites" => &mut u.bila,
        "blacks" => &mut u.cerna,
        "tint" => &mut u.odstin,
        "vibrance" => &mut u.zivost,
        "saturation" => &mut u.sytost,
        "clarity" => &mut u.zretelnost,
        "dehaze" => &mut u.opar,
        "texture" => &mut u.detail.textura,
        "vignette" => &mut u.vinetace,
        _ => return,
    };
    *cil = (*cil + zmena).clamp(-100., 100.);
}

/// Snímky, které má návrh upravit. Model posuzuje jen vzorek, viz `cile_dotazu`.
fn kandidati(d: &Dotaz) -> Vec<usize> {
    let mut k: Vec<_> = if !d.oznacene.is_empty() {
        d.oznacene.clone()
    } else if d.prehled.klice.is_empty() {
        vec![0]
    } else {
        d.prehled.klice.clone()
    };
    k.retain(|&i| i < d.prehled.snimku);
    k.truncate(50);
    k
}

fn cile_dotazu(d: &Dotaz) -> Vec<usize> {
    let k = kandidati(d);
    // Celá sekvence má mít jeden vzhled. Malý model by jinak mezi klíči vymýšlel posun.
    if d.oznacene.is_empty() {
        return k.get(k.len() / 2).copied().into_iter().collect();
    }
    let (n, m) = (k.len(), k.len().min(8));
    if m == n {
        return k;
    }
    (0..m).map(|i| k[i * (n - 1) / (m - 1)]).collect()
}

fn preved(v: &Value, cile: &[usize], d: &Dotaz) -> Vysledek<Navrh> {
    let mut zmeny: BTreeMap<usize, Vec<(&str, f32)>> = BTreeMap::new();
    for r in v["frames"].as_array().ok_or_else(chyba)? {
        let Some(i) = r["frame"].as_u64().and_then(|i| usize::try_from(i).ok()) else {
            continue;
        };
        if !cile.contains(&i) || zmeny.contains_key(&i) {
            continue;
        }
        let mut z: Vec<(&str, f32)> = vec![];
        for p in r["changes"].as_array().ok_or_else(chyba)? {
            if let (Some(s), Some(h)) = (p["slider"].as_str(), p["value"].as_f64())
                && POSUVNIKY.contains(&s)
                && !z.iter().any(|(jmeno, _)| *jmeno == s)
            {
                z.push((s, h.clamp(-100., 100.).round() as f32));
            }
        }
        if !z.is_empty() {
            zmeny.insert(i, z);
        }
    }
    // Bez jediné použitelné změny by se úprava tvářila hotová a nic neudělala.
    if zmeny.is_empty() {
        return Err(chyba());
    }
    // Neposouzené snímky převezmou změnu nejbližšího, aby se jejich vzhled neodlišoval.
    let mut klice = BTreeMap::new();
    for i in kandidati(d) {
        let Some((_, z)) = zmeny.iter().min_by_key(|(j, _)| j.abs_diff(i)) else {
            break;
        };
        let mut u = d
            .prehled
            .upravy_oznacenych
            .iter()
            .find(|(j, _)| *j == i)
            .map_or(&d.prehled.upravy, |(_, u)| u)
            .clone();
        // Malý model přepaly podceňuje. Přepálenou fotku proto nezesvětlí.
        let stat = &d.prehled.statistiky;
        let prepaly = if d.oznacene.is_empty() {
            stat.iter().any(|s| s.prepaly > 0.02)
        } else {
            stat.iter()
                .min_by_key(|s| s.snimek.abs_diff(i))
                .is_some_and(|s| s.prepaly > 0.02)
        };
        for &(s, h) in z {
            let h = if prepaly && matches!(s, "exposure" | "highlights" | "whites") {
                h.min(0.)
            } else {
                h
            };
            pricti(&mut u, s, h);
        }
        klice.insert(i, u);
    }
    Navrh {
        vysvetleni: v["explanation"].as_str().ok_or_else(chyba)?.into(),
        klice: (!klice.is_empty()).then_some(klice),
        jen_klice: true,
        ..Default::default()
    }
    .over(d.prehled.snimku)
}

pub(crate) fn zeptej(model: Option<&str>, d: &Dotaz, stop: &AtomicBool) -> Vysledek<Navrh> {
    let do_kdy = Instant::now() + Duration::from_secs(300);
    let seznam = katalog(stop, Instant::now() + Duration::from_secs(5))?;
    let (model, vidi) = model_v(&seznam, model).ok_or_else(chyba)?;
    let cile = cile_dotazu(d);
    if cile.is_empty() {
        return Err(jadro::t!("Chybí snímky k úpravě.", "No frames to edit.").into());
    }
    nebo_jeden(&cile, |cile| zeptej_na(model, *vidi, cile, d, stop, do_kdy))
}

/// Když malý model u více fotek selže, posoudí jen prostřední. Vzhled převezmou i ostatní.
fn nebo_jeden<T>(cile: &[usize], mut f: impl FnMut(&[usize]) -> Vysledek<T>) -> Vysledek<T> {
    match f(cile) {
        Err(e) if cile.len() > 1 && !matches!(e, Chyba::Zruseno) => f(&cile[cile.len() / 2..][..1])
            .map_err(|e2| match e2 {
                Chyba::Zruseno => e2,
                _ => e,
            }),
        v => v,
    }
}

fn zeptej_na(
    model: &str,
    vidi: bool,
    cile: &[usize],
    d: &Dotaz,
    stop: &AtomicBool,
    do_kdy: Instant,
) -> Vysledek<Navrh> {
    // Vypisuje jen to, co mění. U úplného seznamu posuvníků se malé modely zacyklí.
    let zmena = objekt(json!({"slider":{"type":"string","enum":POSUVNIKY},
        "value":{"type":"integer","minimum":-100,"maximum":100}}));
    let mezi = |p: Value, max: usize| json!({"type":"array","minItems":1,"maxItems":max,"items":p});
    let snimek = objekt(json!({"frame":{"type":"integer","enum":cile},
        "changes":mezi(zmena, ZMEN)}));
    let schema = json!({"type":"object","additionalProperties":false,
        "required":["explanation","frames"],
        "properties":{"explanation":{"type":"string","maxLength":400},"frames":mezi(snimek, cile.len().min(50))}});
    let mut dotaz = d.clone();
    if cile.len() == 1 {
        let vzdalenost = |i: usize| i.abs_diff(cile[0]);
        dotaz.nahledy.sort_by_key(|(i, _)| vzdalenost(*i));
    }
    dotaz.nahledy.truncate(if vidi { 4 } else { 0 });
    let nahledy = proces::priprav_nahledy(&dotaz)?;
    let indexy: Vec<_> = if vidi {
        dotaz.nahledy.iter().map(|(i, _)| *i).collect()
    } else {
        vec![]
    };
    let jazyk = jadro::t!("Czech", "English");
    let prompt = format!(
        r#"You are a professional photo retoucher. Choose slider changes for the photos at frame indexes {cile:?}. List only sliders you change, each once, and every frame once.
Scale: 10 subtle, 20 visible, 40 strong, 70 extreme. Positive = more, negative = less.
exposure 50 = one stop brighter. warmth + warm, - cool. tint + magenta, - green. shadows, highlights, whites, blacks: + brighter, - darker. vignette negative = darker edges. dehaze + clearer.
Example for "warm sunset, lift shadows": {{"slider":"warmth","value":35}},{{"slider":"shadows","value":25}},{{"slider":"highlights","value":-20}},{{"slider":"vibrance","value":15}}
Explain in {jazyk} in one or two short sentences what you changed. Compact JSON without line breaks.
Night, moody or dramatic means darker: exposure negative. When prepaly (clipped share) is above 0.02, never brighten exposure, highlights or whites.
Preview frame indexes in order: {indexy:?}. Frame brightness: {}.
Request: {}"#,
        json!(d.prehled.statistiky),
        d.zadani
    );
    let mut zprava = json!({"role":"user","content":prompt});
    if vidi {
        zprava["images"] = json!(
            nahledy
                .iter()
                .map(|b| proces::base64(b))
                .collect::<Vec<_>>()
        );
    }
    // Malé modely se občas zacyklí, proto má odpověď strop a jeden nový pokus.
    let strop = 300 + 150 * cile.len().min(50);
    preved(&chat(model, schema, zprava, strop, stop, do_kdy)?, cile, d)
}

pub(super) fn rozpocet(
    model: Option<&str>,
    schema: Value,
    prompt: String,
    stop: &AtomicBool,
) -> Vysledek<Value> {
    let do_kdy = Instant::now() + proces::CEKANI;
    let seznam = katalog(stop, Instant::now() + Duration::from_secs(5))?;
    let (model, _) = model_v(&seznam, model).ok_or_else(chyba)?;
    chat(
        model,
        schema,
        json!({"role":"user","content":prompt}),
        2400,
        stop,
        do_kdy,
    )
}

fn chat(
    model: &str,
    schema: Value,
    zprava: Value,
    strop: usize,
    stop: &AtomicBool,
    do_kdy: Instant,
) -> Vysledek<Value> {
    let mut data = json!({"model":model,"stream":false,"think":false,"format":schema,
        "options":{"temperature":0.2,"num_ctx":8192,"num_predict":strop},"messages":[zprava]});
    let mut obsah = None;
    for pokus in 0..2 {
        data["options"]["seed"] = json!(pokus + 1);
        let (mut stav, mut v) = json_http("/api/chat", Some(&data), stop, do_kdy)?;
        if v["error"]
            .as_str()
            .is_some_and(|e| e.to_ascii_lowercase().contains("think"))
        {
            data.as_object_mut().unwrap().remove("think");
            (stav, v) = json_http("/api/chat", Some(&data), stop, do_kdy)?;
        }
        if let Some(e) = v["error"].as_str() {
            return Err(e.into());
        }
        if stav != 200 {
            return Err(chyba());
        }
        obsah = v["message"]["content"]
            .as_str()
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        if obsah.is_some() {
            break;
        }
    }
    obsah.ok_or_else(chyba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn ramovani_http() {
        for odpoved in [
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhe\r\n3;foo=bar\r\nllo\r\n0\r\n\r\n",
        ] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let adresa = server.local_addr().unwrap();
            thread::scope(|t| {
                t.spawn(|| {
                    let (mut socket, _) = server.accept().unwrap();
                    let mut r = BufReader::new(&mut socket);
                    assert_eq!(radek(&mut r, 1024).unwrap(), "GET /api/tags HTTP/1.1");
                    while !radek(&mut r, 1024).unwrap().is_empty() {}
                    socket.write_all(odpoved.as_bytes()).unwrap();
                });
                let mut telo = Vec::new();
                let stav = http(
                    adresa,
                    "/api/tags",
                    None,
                    &AtomicBool::new(false),
                    Instant::now() + Duration::from_secs(2),
                    None,
                    &mut |b| {
                        telo.extend_from_slice(b);
                        Ok(())
                    },
                )
                .unwrap();
                assert_eq!(stav, 200);
                assert_eq!(telo, b"hello");
            });
        }
    }

    #[test]
    fn stop_pri_cteni() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = server.local_addr().unwrap();
        let stop = AtomicBool::new(false);
        thread::scope(|t| {
            t.spawn(|| {
                let (mut socket, _) = server.accept().unwrap();
                let mut r = BufReader::new(&mut socket);
                while !radek(&mut r, 1024).unwrap().is_empty() {}
                stop.store(true, Relaxed);
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut b = [0];
                assert_eq!(socket.read(&mut b).unwrap(), 0);
            });
            assert!(matches!(
                http(
                    adresa,
                    "/api/tags",
                    None,
                    &stop,
                    Instant::now() + Duration::from_secs(2),
                    None,
                    &mut |_| Ok(())
                ),
                Err(Chyba::Zruseno)
            ));
        });
    }

    #[test]
    fn katalog_nepousti_cloud_a_neoverene_modely() {
        let seznam = katalog_v(
            &AtomicBool::new(false),
            Instant::now() + Duration::from_secs(2),
            |cesta, data| {
                if cesta == "/api/tags" {
                    return Ok((
                        200,
                        json!({"models":[
                            {"name":"qwen:120b-CLOUD"},
                            {"name":"qwen:cloud"},
                            {"name":"qwen-cloud"},
                            {"name":"alias", "model":"qwen:cloud"},
                            {"name":"host", "remote_host":"https://ollama.com"},
                            {"name":"jmeno", "remote_model":"qwen"},
                            {"name":"skryty-host"},
                            {"name":"skryte-jmeno"},
                            {"name":"nedostupny"},
                            {"name":"mistni", "remote_model":""}
                        ]}),
                    ));
                }
                let mut model = json!({"capabilities":["completion","vision"]});
                match data.unwrap()["model"].as_str().unwrap() {
                    "skryty-host" => model["remote_host"] = json!("https://ollama.com"),
                    "skryte-jmeno" => model["remote_model"] = json!("qwen"),
                    "nedostupny" => return Err(chyba()),
                    "mistni" => (),
                    jmeno => panic!("Nečekaný požadavek /api/show pro {jmeno}"),
                }
                Ok((200, model))
            },
        )
        .unwrap();
        assert_eq!(seznam, [("mistni".into(), true)]);
        assert_eq!(model_v(&seznam, Some("skryty-host")).unwrap().0, "mistni");
    }

    #[test]
    fn schopnost_videt_muze_byt_neznama() {
        assert_eq!(schopnost_videt(&[], None), None);
        let seznam = [("text".into(), false), ("vision".into(), true)];
        assert_eq!(schopnost_videt(&seznam, Some("text")), Some(false));
        assert_eq!(schopnost_videt(&seznam, Some("vision")), Some(true));
    }

    #[test]
    #[cfg(unix)]
    fn start_ukonci_dite_pri_zruseni_i_vyprseni() {
        for zruseno in [true, false] {
            let mut dite = Command::new("/bin/sleep").arg("30").spawn().unwrap();
            let vysledek =
                docekej_startu(&mut dite, &AtomicBool::new(zruseno), Instant::now(), || {
                    false
                });
            assert!(vysledek.is_err());
            assert_eq!(matches!(vysledek, Err(Chyba::Zruseno)), zruseno);
            assert!(dite.try_wait().unwrap().is_some());
        }
    }

    #[test]
    fn ndjson_omezi_i_radek_rozdeleny_mezi_cteni() {
        let mut radek = Vec::new();
        let data = vec![b' '; 32 * 1024];
        let mut zpracuj = |_: &[u8]| Ok(());
        radky_ndjson(&mut radek, &data, &mut zpracuj).unwrap();
        radky_ndjson(&mut radek, &data, &mut zpracuj).unwrap();
        assert!(radky_ndjson(&mut radek, b" ", &mut zpracuj).is_err());
        radky_ndjson(&mut radek, b"\n", &mut zpracuj).unwrap();
        assert!(radek.is_empty());
    }

    #[test]
    fn data_obnovuji_cas_necinnosti() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = server.local_addr().unwrap();
        let stop = AtomicBool::new(false);
        thread::scope(|t| {
            t.spawn(|| {
                let (mut socket, _) = server.accept().unwrap();
                let mut r = BufReader::new(&mut socket);
                while !radek(&mut r, 1024).unwrap().is_empty() {}
                socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
                for _ in 0..5 {
                    thread::sleep(Duration::from_millis(100));
                    socket.write_all(b"x").unwrap();
                }
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                assert_eq!(socket.read(&mut [0]).unwrap(), 0);
            });
            let pauza = Duration::from_millis(350);
            let mut dat = 0;
            let v = http(
                adresa,
                "/api/pull",
                None,
                &stop,
                Instant::now() + pauza,
                Some(pauza),
                &mut |b| {
                    dat += b.len();
                    Ok(())
                },
            );
            assert_eq!(dat, 5);
            assert!(v.is_err());
        });
    }

    #[test]
    fn stahovani_omezuje_radek_misto_proudu() {
        for dlouhy in [false, true] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let adresa = server.local_addr().unwrap();
            let telo = if dlouhy {
                " ".repeat(64 * 1024 + 1) + "\n"
            } else {
                "{}\n".repeat(LIMIT / 3 + 1)
            };
            thread::scope(|t| {
                t.spawn(|| {
                    let (mut socket, _) = server.accept().unwrap();
                    let mut r = BufReader::new(&mut socket);
                    while !radek(&mut r, 1024).unwrap().is_empty() {}
                    r.read_exact(&mut [0; 2]).unwrap();
                    write!(
                        socket,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                        telo.len()
                    )
                    .unwrap();
                    let _ = socket.write_all(telo.as_bytes());
                });
                let mut n = 0;
                let v = ndjson(
                    adresa,
                    "/api/pull",
                    &json!({}),
                    &AtomicBool::new(false),
                    Duration::from_secs(2),
                    |_| {
                        n += 1;
                        Ok(())
                    },
                );
                if dlouhy {
                    assert!(v.is_err());
                } else {
                    v.unwrap();
                    assert_eq!(n, LIMIT / 3 + 1);
                }
            });
        }
    }

    #[test]
    fn po_selhani_posoudi_jen_prostredni() {
        let mut volani = vec![];
        let v = nebo_jeden(&[0, 5, 9], |c| {
            volani.push(c.to_vec());
            if c.len() > 1 { Err(chyba()) } else { Ok(c[0]) }
        });
        assert_eq!(v.unwrap(), 5);
        assert_eq!(volani, [vec![0, 5, 9], vec![5]]);
        let mut n = 0;
        let v = nebo_jeden(&[0, 5], |_| {
            n += 1;
            Err::<(), _>(Chyba::Zruseno)
        });
        assert!(matches!(v, Err(Chyba::Zruseno)) && n == 1);
        assert!(nebo_jeden(&[3], |_| Err::<(), _>(chyba())).is_err());
    }

    #[test]
    fn automaticky_model() {
        let mut seznam = vec![("text".into(), false), ("vision".into(), true)];
        assert_eq!(model_v(&seznam, None).unwrap().0, "vision");
        seznam.push((DOPORUCENY.into(), true));
        assert_eq!(model_v(&seznam, None).unwrap().0, DOPORUCENY);
        assert!(!model_v(&seznam, Some("text")).unwrap().1);
        assert_eq!(model_v(&seznam, Some("odebrany")).unwrap().0, DOPORUCENY);
    }

    #[test]
    fn mistni_navrh_zachova_klice_a_jediny_upravi_na_miste() {
        let v = |i| {
            json!({"explanation":"Zesvětlení","frames":[
                {"frame":i,"changes":[{"slider":"shadows","value":20}]}
            ]})
        };
        for klice in [vec![], vec![2], vec![0, 2, 4]] {
            let mut p = Projekt::novy("Test", vec![]);
            p.klice = klice.iter().map(|&i| (i, Upravy::default())).collect();
            let d = Dotaz {
                zadani: String::new(),
                prehled: Prehled {
                    snimku: 5,
                    klice: klice.clone(),
                    ..Default::default()
                },
                nahledy: vec![],
                oznacene: vec![],
            };
            let i = klice.first().copied().unwrap_or(0);
            let cile = cile_dotazu(&d);
            assert_eq!(cile, [klice.get(klice.len() / 2).copied().unwrap_or(0)]);
            let n = preved(&v(cile[0]), &cile, &d).unwrap();
            assert!(n.jen_klice);
            n.pouzij(&mut p);
            assert_eq!(p.klice.len(), klice.len().max(1));
            assert_eq!(p.klice[&i].stiny, 20.);
            // Klíče, které model vynechal, převezmou změnu nejbližšího.
            assert!((0..5).all(|i| p.upravy(i).stiny == 20.));
        }
    }

    #[test]
    fn mistni_odpoved_bez_pouzitelne_zmeny_je_chyba() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 3,
                ..Default::default()
            },
            nahledy: vec![],
            oznacene: vec![1],
        };
        for frames in [
            json!([]),
            json!([{"frame":2,"changes":[{"slider":"shadows","value":20}]}]),
            json!([{"frame":1,"changes":[]}]),
            json!([{"frame":1,"changes":[{"slider":"neznamy","value":20}]}]),
            json!([{"frame":1,"changes":[{"slider":"shadows","value":null}]}]),
        ] {
            let v = json!({"explanation":"Zesvětlení","frames":frames});
            assert!(preved(&v, &[1], &d).is_err(), "{v}");
        }
        // Ze dvou záznamů téhož snímku platí první.
        let stiny = |v| json!({"frame":1,"changes":[{"slider":"shadows","value":v}]});
        let n = |frames: Value| {
            preved(&json!({"explanation":"x","frames":frames}), &[1], &d)
                .map(|n| json!(n))
                .unwrap()
        };
        assert_eq!(n(json!([stiny(20), stiny(90)])), n(json!([stiny(20)])));
    }

    #[test]
    fn relativni_upravy() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 3,
                upravy_oznacenych: vec![(
                    1,
                    Upravy {
                        stiny: 40.,
                        ..Default::default()
                    },
                )],
                ..Default::default()
            },
            nahledy: vec![],
            oznacene: vec![1],
        };
        let v = json!({"explanation":"Zesvětlení","frames":[
            {"frame":0,"changes":[{"slider":"shadows","value":98}]},
            {"frame":1,"changes":[{"slider":"shadows","value":20},{"slider":"warmth","value":20}]},
            {"frame":1,"changes":[{"slider":"shadows","value":-100}]}
        ]});
        let navrh = preved(&v, &[1], &d).unwrap();
        assert!(navrh.jen_klice);
        let k = navrh.klice.unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[&1].stiny, 60.);
        assert!(k[&1].teplota > 6500.);
    }

    #[test]
    fn zbyle_klice_prevezmou_zmenu_a_prepaly_brani_zesvetleni() {
        let d = Dotaz {
            zadani: String::new(),
            prehled: Prehled {
                snimku: 200,
                klice: (0..20).map(|i| i * 10).collect(),
                statistiky: vec![
                    crate::Statistika {
                        snimek: 0,
                        jas_ev: -2.,
                        prepaly: 0.,
                    },
                    crate::Statistika {
                        snimek: 190,
                        jas_ev: 0.,
                        prepaly: 0.2,
                    },
                ],
                ..Default::default()
            },
            nahledy: vec![],
            oznacene: (0..20).map(|i| i * 10).collect(),
        };
        let cile = cile_dotazu(&d);
        assert_eq!((cile.len(), cile[0], cile[7]), (8, 0, 190));
        let v = json!({"explanation":"Zesvětlení","frames":[
            {"frame":0,"changes":[{"slider":"exposure","value":50}]},
            {"frame":190,"changes":[{"slider":"exposure","value":50},{"slider":"shadows","value":30}]}
        ]});
        let k = preved(&v, &cile, &d).unwrap().klice.unwrap();
        assert_eq!(k.len(), 20);
        assert_eq!((k[&40].expozice, k[&40].stiny), (1., 0.));
        assert_eq!((k[&150].expozice, k[&150].stiny), (0., 30.));
        let cela = Dotaz {
            oznacene: vec![],
            ..d
        };
        let v = json!({"explanation":"Zesvětlení","frames":[{"frame":100,"changes":[
            {"slider":"exposure","value":50},{"slider":"shadows","value":30}]}]});
        let k = preved(&v, &cile_dotazu(&cela), &cela)
            .unwrap()
            .klice
            .unwrap();
        assert_eq!(k.len(), 20);
        assert!(k.values().all(|u| (u.expozice, u.stiny) == (0., 30.)));
    }
}
