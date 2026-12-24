//! Lokální AI přes Ollamu na tomto Macu.
use super::*;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, Once, atomic::Ordering::Relaxed},
    thread,
    time::{Duration, Instant},
};

pub const DOPORUCENY: &str = "gemma4:e4b";
const ADRESA: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 11434);
const LIMIT: usize = 2 * 1024 * 1024;
const APLIKACE: &str = "/Applications/Ollama.app";
const KROK: Duration = Duration::from_millis(75);
static MODELY: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
static START: Once = Once::new();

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
}
impl Read for Spojeni<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        opakuj(self.stop, self.do_kdy, || self.proud.read(buf))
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
        let mut celkem = 0;
        let mut buf = [0; 8192];
        loop {
            let mut zbyva = if bloky {
                let s = radek(&mut r, 8192)?;
                usize::from_str_radix(s.split(';').next().unwrap_or_default(), 16)
                    .map_err(|_| chyba())?
            } else {
                delka.unwrap_or(LIMIT + 1)
            };
            if (bloky || delka.is_some()) && zbyva > LIMIT - celkem {
                return Err(chyba());
            }
            if zbyva == 0 {
                break;
            }
            while zbyva > 0 {
                let max = zbyva.min(buf.len());
                let n = r.read(&mut buf[..max])?;
                if n == 0 {
                    return if bloky || delka.is_some() {
                        Err(chyba())
                    } else {
                        Ok(stav)
                    };
                }
                zbyva -= n;
                celkem += n;
                if celkem > LIMIT {
                    return Err(chyba());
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
    let stav = http(ADRESA, cesta, data, stop, do_kdy, &mut |b| {
        telo.extend_from_slice(b);
        Ok(())
    })?;
    Ok((stav, serde_json::from_slice(&telo).map_err(|_| chyba())?))
}

fn katalog(stop: &AtomicBool, do_kdy: Instant) -> Vysledek<Vec<(String, bool)>> {
    let (200, tagy) = json_http("/api/tags", None, stop, do_kdy)? else {
        return Err(chyba());
    };
    let mut seznam = Vec::new();
    for m in tagy["models"].as_array().ok_or_else(chyba)? {
        let Some(jmeno) = m["name"].as_str().or_else(|| m["model"].as_str()) else {
            continue;
        };
        if let Ok((200, v)) = json_http("/api/show", Some(&json!({"model":jmeno})), stop, do_kdy)
            && let Some(s) = v["capabilities"].as_array()
            && s.iter().any(|v| v == "completion")
        {
            seznam.push((jmeno.into(), s.iter().any(|v| v == "vision")));
        }
        if stop.load(Relaxed) {
            return Err(Chyba::Zruseno);
        }
        if Instant::now() >= do_kdy {
            break;
        }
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
            if Path::new(APLIKACE).is_dir()
                || proces::prikaz(Sluzba::Lokalni, &proces::cesty()).is_some()
            {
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
    if let Some(m) = model.filter(|m| !m.is_empty()) {
        return s.iter().find(|(id, _)| id == m);
    }
    s.iter()
        .find(|(id, _)| id == DOPORUCENY)
        .or_else(|| s.iter().find(|(_, v)| *v))
        .or_else(|| s.first())
}

pub fn lokalni_vidi(model: Option<&str>) -> bool {
    model_v(&MODELY.lock().unwrap(), model).is_some_and(|(_, v)| *v)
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
    if bezi() {
        return Ok(());
    }
    if stop.load(Relaxed) {
        return Err(Chyba::Zruseno);
    }
    let mut c = if Path::new(APLIKACE).is_dir() {
        let mut c = Command::new("/usr/bin/open");
        c.env_clear().args(["-g", "-a", "Ollama"]);
        c
    } else {
        let mut c = proces::prikaz(Sluzba::Lokalni, &proces::cesty()).ok_or_else(chyba)?;
        c.arg("serve");
        c
    };
    let mut dite = c
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::spawn(move || {
        let _ = dite.wait();
    });
    while Instant::now() < do_kdy {
        if stop.load(Relaxed) {
            return Err(Chyba::Zruseno);
        }
        if bezi() {
            return Ok(());
        }
        thread::sleep(KROK);
    }
    Err(chyba())
}

fn ndjson(
    cesta: &str,
    data: &Value,
    stop: &AtomicBool,
    do_kdy: Instant,
    mut prijmi: impl FnMut(Value) -> Vysledek<()>,
) -> Vysledek<()> {
    let mut radek = Vec::new();
    let mut zpracuj = |r: &[u8]| {
        if r.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        prijmi(serde_json::from_slice(r).map_err(|_| chyba())?)
    };
    let stav = http(ADRESA, cesta, Some(data), stop, do_kdy, &mut |b| {
        for cast in b.split_inclusive(|&b| b == b'\n') {
            radek.extend_from_slice(cast);
            if cast.ends_with(b"\n") {
                zpracuj(&radek)?;
                radek.clear();
            }
        }
        Ok(())
    })?;
    zpracuj(&radek)?;
    if stav != 200 {
        return Err(chyba());
    }
    Ok(())
}

pub fn stahni_model(model: &str, stop: &AtomicBool, postup: &dyn Fn(f32)) -> Vysledek<()> {
    let mut vrstvy = BTreeMap::new();
    let mut posledni = 0_f32;
    let mut hotovo = false;
    ndjson(
        "/api/pull",
        &json!({"model":model,"stream":true}),
        stop,
        Instant::now() + Duration::from_secs(3600),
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

const POSUVNIKY: &[&str] = &[
    "kontrast",
    "svetla",
    "stiny",
    "bila",
    "cerna",
    "teplejsi",
    "purpurovejsi",
    "zivost",
    "sytost",
    "zretelnost",
    "opar",
    "textura",
    "vinetace",
];

fn preved(v: &Value, cile: &[usize], d: &Dotaz) -> Vysledek<Navrh> {
    let mut klice = BTreeMap::new();
    for r in v["upravy"].as_array().ok_or_else(chyba)? {
        if klice.len() == 50 {
            break;
        }
        let Some(i) = r["snimek"].as_u64().and_then(|i| usize::try_from(i).ok()) else {
            continue;
        };
        if !cile.contains(&i) || klice.contains_key(&i) {
            continue;
        }
        let mut u = d
            .prehled
            .upravy_oznacenych
            .iter()
            .find(|(j, _)| *j == i)
            .map(|(_, u)| u)
            .unwrap_or(&d.prehled.upravy)
            .clone();
        let zmena = |k: &str| r[k].as_f64().unwrap_or_default().clamp(-100., 100.).round() as f32;
        u.expozice += r["expozice_ev"].as_f64().unwrap_or_default().clamp(-3., 3.) as f32;
        let teplejsi = zmena("teplejsi");
        if teplejsi != 0. {
            u.teplota = 1e6 / (1e6 / u.teplota - teplejsi * 0.9).clamp(1e6 / 12000., 500.);
        }
        for (k, v) in POSUVNIKY.iter().zip([
            &mut u.kontrast,
            &mut u.svetla,
            &mut u.stiny,
            &mut u.bila,
            &mut u.cerna,
            &mut u.teplota,
            &mut u.odstin,
            &mut u.zivost,
            &mut u.sytost,
            &mut u.zretelnost,
            &mut u.opar,
            &mut u.detail.textura,
            &mut u.vinetace,
        ]) {
            if *k != "teplejsi" {
                *v += zmena(k);
            }
        }
        u.detail.textura = u.detail.textura.clamp(-100., 100.);
        klice.insert(i, u);
    }
    Navrh {
        vysvetleni: v["vysvetleni"].as_str().ok_or_else(chyba)?.into(),
        klice: (!klice.is_empty()).then_some(klice),
        jen_klice: !d.oznacene.is_empty(),
        ..Default::default()
    }
    .over(d.prehled.snimku)
}

pub(crate) fn zeptej(model: Option<&str>, d: &Dotaz, stop: &AtomicBool) -> Vysledek<Navrh> {
    let do_kdy = Instant::now() + Duration::from_secs(300);
    let seznam = katalog(stop, Instant::now() + Duration::from_secs(5))?;
    let (model, vidi) = model_v(&seznam, model).ok_or_else(chyba)?;
    let cile: Vec<_> = if !d.oznacene.is_empty() {
        d.oznacene
            .iter()
            .copied()
            .filter(|&i| i < d.prehled.snimku)
            .collect()
    } else if d.prehled.klice.len() > 1 {
        let n = d.prehled.klice.len();
        let m = n.min(8);
        (0..m)
            .map(|i| d.prehled.klice[i * (n - 1) / (m - 1)])
            .collect()
    } else {
        (d.prehled.snimku > 0)
            .then_some(d.prehled.klice.first().copied().unwrap_or(0))
            .into_iter()
            .collect()
    };
    if cile.is_empty() {
        return Err(jadro::t!("Chybí snímky k úpravě.", "No frames to edit.").into());
    }
    let mut vlastnosti = json!({"snimek":{"type":"integer","enum":cile},"expozice_ev":{"type":"number","minimum":-3,"maximum":3}});
    for k in POSUVNIKY {
        vlastnosti[k] = json!({"type":"integer","minimum":-100,"maximum":100});
    }
    let schema = objekt(json!({"vysvetleni":{"type":"string"},"upravy":pole(objekt(vlastnosti))}));
    let mut dotaz = d.clone();
    dotaz.nahledy.truncate(if *vidi { 4 } else { 0 });
    let nahledy = proces::priprav_nahledy(&dotaz)?;
    let indexy: Vec<_> = if *vidi {
        dotaz.nahledy.iter().map(|(i, _)| *i).collect()
    } else {
        vec![]
    };
    let jazyk = jadro::t!("Czech", "English");
    let prompt = format!(
        "Suggest relative photo edits only at these frame indexes: {cile:?}. Use each index once, at most 50 edits. The app interpolates the rest. Sliders: 20 is visible, 50 is strong, 0 means no change. Use whole numbers except EV. Positive teplejsi warms. Example: warmer with lifted shadows = teplejsi 20, stiny 20, other sliders 0. Explain in {jazyk}. Preview indexes in order: {indexy:?}. Frame statistics: {}. Request: {}",
        json!(d.prehled.statistiky),
        d.zadani
    );
    let mut zprava = json!({"role":"user","content":prompt});
    if *vidi {
        zprava["images"] = json!(
            nahledy
                .iter()
                .map(|b| proces::base64(b))
                .collect::<Vec<_>>()
        );
    }
    let mut data = json!({"model":model,"stream":false,"think":false,"format":schema,
        "options":{"temperature":0.2,"num_ctx":8192},"messages":[zprava]});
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
    preved(
        &serde_json::from_str(v["message"]["content"].as_str().ok_or_else(chyba)?)
            .map_err(|_| chyba())?,
        &cile,
        d,
    )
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
                    &mut |_| Ok(())
                ),
                Err(Chyba::Zruseno)
            ));
        });
    }

    #[test]
    fn automaticky_model() {
        let mut seznam = vec![("text".into(), false), ("vision".into(), true)];
        assert_eq!(model_v(&seznam, None).unwrap().0, "vision");
        seznam.push((DOPORUCENY.into(), true));
        assert_eq!(model_v(&seznam, None).unwrap().0, DOPORUCENY);
        assert!(!model_v(&seznam, Some("text")).unwrap().1);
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
        let v = json!({"vysvetleni":"Zesvětlení","upravy":[
            {"snimek":0,"stiny":98},{"snimek":1,"stiny":20,"teplejsi":20},
            {"snimek":1,"stiny":-100}
        ]});
        let navrh = preved(&v, &[1], &d).unwrap();
        assert!(navrh.jen_klice);
        let k = navrh.klice.unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[&1].stiny, 60.);
        assert!(k[&1].teplota > 6500.);
    }
}
