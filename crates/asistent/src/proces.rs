use super::*;
#[cfg(unix)]
use std::os::{
    fd::AsRawFd,
    unix::{fs::PermissionsExt, process::CommandExt},
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    sync::atomic::Ordering::Relaxed,
    thread,
    time::{Duration, Instant},
};

const LIMIT: usize = 2 * 1024 * 1024;
pub(super) const CEKANI: Duration = Duration::from_secs(300);

pub(super) fn cesty() -> Vec<PathBuf> {
    let mut cesty: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    #[cfg(windows)]
    windows::dopln(&mut cesty);
    #[cfg(unix)]
    if let Some(domov) = env::var_os("HOME").map(PathBuf::from) {
        cesty.extend([domov.join(".local/bin"), domov.join(".npm-global/bin")]);
    }
    #[cfg(unix)]
    cesty.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    cesty.retain(|p| p.is_absolute());
    cesty
}

pub(super) fn prikaz(s: Sluzba, cesty: &[PathBuf]) -> Option<Command> {
    let jmeno = match s {
        Sluzba::Claude => "claude",
        Sluzba::ChatGpt => "codex",
        Sluzba::Lokalni => "ollama",
    };
    #[cfg(windows)]
    let cesta = cesty
        .iter()
        .flat_map(|p| ["exe", "cmd"].map(|pripona| p.join(jmeno).with_extension(pripona)))
        .find(|p| p.is_file())?;
    #[cfg(unix)]
    let cesta = cesty.iter().map(|p| p.join(jmeno)).find(|p| {
        fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })?;
    #[cfg(windows)]
    let mut c = windows::prikaz(cesta, cesty);
    #[cfg(unix)]
    let mut c = Command::new(cesta);
    c.env_clear();
    #[cfg(windows)]
    windows::prostredi(&mut c);
    for k in [
        "HOME", "USER", "LOGNAME", "TMPDIR", "LANG", "LC_ALL", "TERM",
    ] {
        if let Some(v) = env::var_os(k) {
            c.env(k, v);
        }
    }
    c.env("PATH", env::join_paths(cesty).ok()?);
    Some(c)
}

fn docasna() -> io::Result<tempfile::TempDir> {
    #[cfg(windows)]
    return tempfile::tempdir();
    #[cfg(unix)]
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
}

#[cfg(unix)]
fn nastav_neblokujici(fd: &impl AsRawFd) -> io::Result<()> {
    // Mění se pouze příznaky otevřeného konce roury v rodiči.
    let fd = fd.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn cti(mut r: impl Read, data: &mut Vec<u8>, zbyva: usize) -> Vysledek<bool> {
    let mut buf = [0; 8192];
    let mut nacteno = 0;
    while nacteno < 64 * 1024 {
        match r.read(&mut buf) {
            Ok(0) => return Ok(true),
            Ok(n) if nacteno + n <= zbyva => {
                data.extend_from_slice(&buf[..n]);
                nacteno += n;
            }
            Ok(_) => {
                return Err(jadro::t!(
                    "Odpověď asistenta překročila 2 MB.",
                    "The assistant response exceeded 2 MB."
                )
                .into());
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

struct Vystup {
    stav: ExitStatus,
    ven: Vec<u8>,
    chyby: Vec<u8>,
}

fn spust(c: &mut Command, vstup: &[u8], stop: &AtomicBool, cas: Duration) -> Vysledek<Vystup> {
    spust_v(c, vstup, stop, cas, false)
}

fn spust_v(
    c: &mut Command,
    vstup: &[u8],
    stop: &AtomicBool,
    cas: Duration,
    prihlasovani: bool,
) -> Vysledek<Vystup> {
    if stop.load(Relaxed) {
        return Err(Chyba::Zruseno);
    }
    let zacatek = Instant::now();
    #[cfg(unix)]
    c.process_group(0);
    let mut proces = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let vysledek = (|| {
        let chyba = || {
            Chyba::from(jadro::t!(
                "Nepodařilo se připojit k asistentovi.",
                "Couldn’t connect to the assistant."
            ))
        };
        let dovnitr = proces.stdin.take().ok_or_else(chyba)?;
        #[cfg(windows)]
        let (mut ven, mut chyby) = {
            let vstup = vstup.to_vec();
            thread::spawn(move || {
                let mut w = dovnitr;
                let _ = w.write_all(&vstup);
            });
            (
                windows::roura(proces.stdout.take().ok_or_else(chyba)?),
                windows::roura(proces.stderr.take().ok_or_else(chyba)?),
            )
        };
        #[cfg(unix)]
        let (mut ven, mut chyby, mut roura, mut vstup) = {
            let ven = proces.stdout.take().ok_or_else(chyba)?;
            let chyby = proces.stderr.take().ok_or_else(chyba)?;
            nastav_neblokujici(&dovnitr)?;
            nastav_neblokujici(&ven)?;
            nastav_neblokujici(&chyby)?;
            (ven, chyby, Some(dovnitr), vstup)
        };
        let mut data = Vec::new();
        let mut err = Vec::new();
        loop {
            if stop.load(Relaxed) {
                return Err(Chyba::Zruseno);
            }
            if zacatek.elapsed() >= cas {
                return Err(jadro::t!(
                    "Asistent neodpověděl v časovém limitu.",
                    "The assistant didn’t respond in time."
                )
                .into());
            }
            #[cfg(unix)]
            if vstup.is_empty() {
                roura = None;
            }
            #[cfg(unix)]
            if let Some(w) = &mut roura {
                let cast = &vstup[..vstup.len().min(64 * 1024)];
                match w.write(cast) {
                    Ok(n) => vstup = &vstup[n..],
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => roura = None,
                    Err(e) => return Err(e.into()),
                }
            }
            let zbyva = LIMIT - data.len() - err.len();
            let konec = cti(&mut ven, &mut data, zbyva)?;
            let zbyva = LIMIT - data.len() - err.len();
            let konec_err = cti(&mut chyby, &mut err, zbyva)?;
            if prihlasovani && ODKAZ.lock().unwrap().is_none() {
                let novy = odkaz_z(&data, konec).or_else(|| odkaz_z(&err, konec_err));
                if novy.is_some() {
                    *ODKAZ.lock().unwrap() = novy;
                }
            }
            if konec
                && konec_err
                && let Some(stav) = proces.try_wait()?
            {
                return Ok(Vystup {
                    stav,
                    ven: data,
                    chyby: err,
                });
            }
            thread::sleep(Duration::from_millis(100));
        }
    })();
    if vysledek.is_err() {
        #[cfg(windows)]
        windows::ukonci(&mut proces);
        #[cfg(unix)]
        // Záporné PID označuje novou procesní skupinu založenou při spuštění.
        unsafe {
            libc::kill(-(proces.id() as i32), libc::SIGKILL);
        }
        let _ = proces.wait();
    }
    vysledek
}

fn prihlasen(s: Sluzba, v: &Vystup) -> bool {
    if !v.stav.success() {
        return false;
    }
    match s {
        Sluzba::Claude => serde_json::from_slice::<Value>(&v.ven)
            .is_ok_and(|v| v["loggedIn"] == true && v["authMethod"] == "claude.ai"),
        Sluzba::ChatGpt => [&v.ven, &v.chyby].iter().any(|b| {
            String::from_utf8_lossy(b)
                .lines()
                .any(|l| l.trim() == "Logged in using ChatGPT")
        }),
        Sluzba::Lokalni => false,
    }
}

fn stav_v(s: Sluzba, cesty: &[PathBuf], stop: &AtomicBool) -> Vysledek<Stav> {
    if s == Sluzba::Lokalni {
        return Ok(lokalni::stav(stop));
    }
    let Some(mut c) = prikaz(s, cesty) else {
        return Ok(Stav::Chybi);
    };
    let d = docasna()?;
    c.current_dir(d.path());
    match s {
        Sluzba::Claude => c.args(["--safe-mode", "auth", "status", "--json"]),
        Sluzba::ChatGpt => c.args(["login", "status"]),
        Sluzba::Lokalni => return Ok(Stav::Nebezi),
    };
    let v = spust(&mut c, b"", stop, Duration::from_secs(10))?;
    Ok(if prihlasen(s, &v) {
        Stav::Prihlasen(s.nazev().into())
    } else {
        Stav::Neprihlasen
    })
}

pub fn stav(s: Sluzba) -> Stav {
    stav_v(s, &cesty(), &AtomicBool::new(false)).unwrap_or(Stav::Neprihlasen)
}

/// Modely nabízené v oficiálním nástroji ChatGPT. Čte místní katalog, dotaz nikam neposílá.
pub(crate) fn modely_chatgpt() -> Option<Vec<Model>> {
    let mut c = prikaz(Sluzba::ChatGpt, &cesty())?;
    let d = docasna().ok()?;
    c.current_dir(d.path()).args(["debug", "models"]);
    let v = spust(
        &mut c,
        b"",
        &AtomicBool::new(false),
        Duration::from_secs(10),
    )
    .ok()?;
    seznam_modelu(&v.ven)
}
fn seznam_modelu(json: &[u8]) -> Option<Vec<Model>> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let m = v["models"]
        .as_array()?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            Some(Model {
                id: Some(m["slug"].as_str()?.into()),
                nazev: m["display_name"]
                    .as_str()?
                    .replace('-', " ")
                    .replacen(' ', "-", 1),
            })
        })
        .collect();
    Some(m)
}
#[test]
fn katalog_modelu() {
    let m = seznam_modelu(
        br#"{"models":[{"slug":"gpt-6-sol","display_name":"GPT-6-Sol","visibility":"list"},{"slug":"x","display_name":"X","visibility":"hide"}]}"#,
    )
    .unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].nazev, "GPT-6 Sol");
    assert!(seznam_modelu(b"nesmysl").is_none());
}

fn chybi(s: Sluzba) -> Chyba {
    jadro::tf!(
        "Nástroj {} není nainstalovaný.",
        "{} isn’t installed.",
        s.nazev()
    )
    .into()
}
fn neprihlasen(s: Sluzba) -> Chyba {
    jadro::tf!(
        "Přihlaste se k předplatnému služby {}.",
        "Sign in to your {} subscription.",
        s.nazev()
    )
    .into()
}

static ODKAZ: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static PRIHLASOVANI: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn odkaz_prihlaseni() -> Option<String> {
    ODKAZ.lock().unwrap().clone()
}

struct UklidOdkazu;
impl Drop for UklidOdkazu {
    fn drop(&mut self) {
        *ODKAZ.lock().unwrap() = None;
    }
}

fn odkaz_z(data: &[u8], konec: bool) -> Option<String> {
    let text = String::from_utf8_lossy(data);
    for (_, cast) in text.match_indices("https://").map(|(i, s)| (s, &text[i..])) {
        let hranice = cast.find(|c: char| {
            c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\'')
        });
        if hranice.is_none() && !konec {
            continue;
        }
        let url = cast[..hranice.unwrap_or(cast.len())].trim_end_matches([')', ']', '.', ',']);
        let host = url["https://".len()..]
            .split(['/', '?', '#'])
            .next()?
            .to_ascii_lowercase();
        if !url.contains('\\')
            && host
                .split('.')
                .all(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            && [
                "claude.ai",
                "claude.com",
                "platform.claude.com",
                "console.anthropic.com",
                "auth.openai.com",
                "chatgpt.com",
            ]
            .iter()
            .any(|h| host == *h || host.strip_suffix(h).is_some_and(|p| p.ends_with('.')))
        {
            return Some(url.into());
        }
    }
    None
}

pub fn prihlas(s: Sluzba, stop: &AtomicBool) -> Vysledek<()> {
    if s == Sluzba::Lokalni {
        return spust_lokalni(stop);
    }
    let _soubeh = PRIHLASOVANI
        .try_lock()
        .map_err(|_| jadro::t!("Přihlášení už probíhá.", "Sign-in is already in progress."))?;
    let _uklid = UklidOdkazu;
    let cesty = cesty();
    let mut c = prikaz(s, &cesty).ok_or_else(|| chybi(s))?;
    let d = docasna()?;
    c.current_dir(d.path());
    match s {
        Sluzba::Claude => c.args(["--safe-mode", "auth", "login", "--claudeai"]),
        Sluzba::ChatGpt => c.arg("login"),
        Sluzba::Lokalni => return Ok(()),
    };
    if spust_v(&mut c, b"", stop, Duration::from_secs(600), true)?
        .stav
        .success()
        && matches!(stav_v(s, &cesty, stop)?, Stav::Prihlasen(_))
    {
        Ok(())
    } else {
        Err(neprihlasen(s))
    }
}

pub(super) fn base64(data: &[u8]) -> String {
    const ABECEDA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut ven = String::with_capacity(data.len().div_ceil(3) * 4);
    for b in data.chunks(3) {
        let a = b[0];
        let druhy = b.get(1).copied().unwrap_or(0);
        let treti = b.get(2).copied().unwrap_or(0);
        ven.push(ABECEDA[(a >> 2) as usize] as char);
        ven.push(ABECEDA[(((a & 3) << 4) | (druhy >> 4)) as usize] as char);
        ven.push(if b.len() > 1 {
            ABECEDA[(((druhy & 15) << 2) | (treti >> 6)) as usize] as char
        } else {
            '='
        });
        ven.push(if b.len() > 2 {
            ABECEDA[(treti & 63) as usize] as char
        } else {
            '='
        });
    }
    ven
}

pub(super) fn priprav_nahledy(d: &Dotaz) -> Vysledek<Vec<Vec<u8>>> {
    use image::{ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder};
    if d.nahledy.len() > 8 {
        return Err(jadro::t!(
            "Asistent může dostat nejvýše osm náhledů.",
            "The assistant can receive up to eight previews."
        )
        .into());
    }
    d.nahledy
        .iter()
        .map(|(i, data)| {
            let chyba = || {
                Chyba::from(jadro::t!(
                    "Asistent dostal neplatný náhled.",
                    "The assistant received an invalid preview."
                ))
            };
            if *i >= d.prehled.snimku || data.len() > LIMIT {
                return Err(chyba());
            }
            let mut ctecka = ImageReader::with_format(io::Cursor::new(data), ImageFormat::Jpeg);
            let mut meze = Limits::default();
            meze.max_image_width = Some(4096);
            meze.max_image_height = Some(4096);
            meze.max_alloc = Some(64 * 1024 * 1024);
            ctecka.limits(meze);
            let obraz = ctecka.decode().map_err(|_| chyba())?.thumbnail(768, 768);
            let mut data = Vec::new();
            JpegEncoder::new_with_quality(&mut data, 85)
                .encode_image(&obraz)
                .map_err(|_| chyba())?;
            Ok(data)
        })
        .collect()
}

pub fn zeptej(s: Sluzba, model: Option<&str>, d: &Dotaz, stop: &AtomicBool) -> Vysledek<Navrh> {
    zeptej_v(s, model, d, stop, &cesty(), CEKANI)
}

fn zeptej_v(
    s: Sluzba,
    model: Option<&str>,
    d: &Dotaz,
    stop: &AtomicBool,
    cesty: &[PathBuf],
    cas: Duration,
) -> Vysledek<Navrh> {
    if s == Sluzba::Lokalni {
        return lokalni::zeptej(model, d, stop);
    }
    let schema = schema().to_string();
    let mut prehled = d.prehled.clone();
    if prehled.krivka.len() > 200 {
        let n = prehled.krivka.len();
        prehled.krivka = (0..200)
            .map(|i| prehled.krivka[i * (n - 1) / 199])
            .collect();
    }
    let jazyk = jadro::t!("Vysvětlení piš česky.", "Write the explanation in English.");
    let rozsah = if d.oznacene.is_empty() {
        String::new()
    } else {
        format!(
            "Uprav pouze označené snímky {:?}. Klíče smí obsahovat jen tyto indexy nebo jejich podmnožinu. Zbytek dopočítá aplikace. Ostatní sekce nastav na null.",
            d.oznacene
        )
    };
    let prompt = format!(
        "{POPIS}\n{jazyk}\n{rozsah}\nSchéma: {schema}\nZadání: {}\nPřehled: {}\nIndexy náhledů v pořadí: {}",
        d.zadani,
        serde_json::to_string(&prehled)?,
        json!(d.nahledy.iter().map(|(i, _)| i).collect::<Vec<_>>())
    );
    let nahledy = priprav_nahledy(d)?;
    odpoved(
        vzdalene(
            s,
            model,
            stop,
            cesty,
            cas,
            Zprava {
                prompt,
                schema,
                nahledy,
            },
        )?,
        d,
    )
}

pub(super) struct Zprava {
    pub prompt: String,
    pub schema: String,
    pub nahledy: Vec<Vec<u8>>,
}

pub(super) fn vzdalene(
    s: Sluzba,
    model: Option<&str>,
    stop: &AtomicBool,
    cesty: &[PathBuf],
    cas: Duration,
    zprava: Zprava,
) -> Vysledek<Value> {
    let Zprava {
        prompt,
        schema,
        nahledy,
    } = zprava;
    match stav_v(s, cesty, stop)? {
        Stav::Chybi => return Err(chybi(s)),
        Stav::Neprihlasen | Stav::Nebezi | Stav::BezModelu => return Err(neprihlasen(s)),
        Stav::Prihlasen(_) => (),
    }
    let mut c = prikaz(s, cesty).ok_or_else(|| chybi(s))?;
    let t = docasna()?;
    let pracovni = t.path().join("prace");
    fs::create_dir(&pracovni)?;
    #[cfg(unix)]
    fs::set_permissions(&pracovni, fs::Permissions::from_mode(0o700))?;
    c.current_dir(&pracovni);
    let vstup = match s {
        Sluzba::Claude => {
            c.args([
                "--print",
                "--safe-mode",
                "--restricted",
                "--tools",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                r#"{"mcpServers":{}}"#,
                "--setting-sources",
                "",
                "--no-session-persistence",
                "--no-chrome",
                "--disable-slash-commands",
                "--permission-mode",
                "dontAsk",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--json-schema",
                &schema,
            ]);
            let mut obsah = vec![json!({"type":"text","text":prompt})];
            obsah.extend(nahledy.iter().map(|b| {
                json!({"type":"image","source":{
                "type":"base64","media_type":"image/jpeg","data":base64(b)}})
            }));
            format!(
                "{}\n",
                json!({"type":"user","message":{"role":"user","content":obsah},
                "parent_tool_use_id":null,"session_id":""})
            )
        }
        Sluzba::ChatGpt => {
            let cesta = t.path().join("schema.json");
            fs::write(&cesta, &schema)?;
            c.args([
                "--no-daemon",
                "--ask-for-approval",
                "never",
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--no-subagents",
                "--disable",
                "shell_tool",
                "--disable",
                "plugins",
                "--disable",
                "hooks",
                "--disable",
                "multi_agent_v2",
                "--enable",
                "skip_host_skill_discovery",
                "-c",
                "forced_login_method=\"chatgpt\"",
                "-c",
                "model_provider=\"openai\"",
                "-c",
                "mcp_servers={}",
                "-c",
                "web_search=\"disabled\"",
                "--color",
                "never",
                "--output-schema",
            ])
            .arg(cesta);
            for (i, b) in nahledy.iter().enumerate() {
                let cesta = t.path().join(format!("{i}.jpg"));
                fs::write(&cesta, b)?;
                c.arg("--image").arg(cesta);
            }
            prompt
        }
        Sluzba::Lokalni => unreachable!(),
    };
    if let Some(m) = model.filter(|v| !v.is_empty()) {
        c.arg(format!("--model={m}"));
    }
    let v = spust(&mut c, vstup.as_bytes(), stop, cas)?;
    if s == Sluzba::Claude {
        let mut vysledek = None;
        for radek in v.ven.split(|b| *b == b'\n') {
            if let Ok(o) = serde_json::from_slice::<Value>(radek)
                && o["type"] == "result"
            {
                vysledek = Some(o);
            }
        }
        if let Some(mut o) = vysledek
            && v.stav.success()
            && o["is_error"] != true
        {
            return Ok(o["structured_output"].take());
        }
    } else if v.stav.success() {
        return Ok(serde_json::from_slice(&v.ven).map_err(|_| {
            jadro::t!(
                "Asistent vrátil neplatnou odpověď.",
                "The assistant returned an invalid response."
            )
        })?);
    }
    Err(chyba_odpovedi(s, &v))
}

fn chyba_odpovedi(s: Sluzba, v: &Vystup) -> Chyba {
    let zprava = [v.chyby.as_slice(), v.ven.as_slice()]
        .map(|b| String::from_utf8_lossy(b).to_ascii_lowercase());
    let obsahuje = |slova: &[&str]| zprava.iter().any(|z| slova.iter().any(|w| z.contains(w)));
    // Stavový kód jen samostatně. V popisu selhání jsou i časy a ceny s týmiž číslicemi.
    let kod = |kod: &str| {
        let oddelovac = |c: char| !c.is_ascii_alphanumeric() && c != '.';
        let mut slova = zprava.iter().flat_map(|z| z.split(oddelovac));
        slova.any(|s| s.trim_matches('.') == kod)
    };
    if obsahuje(&[
        "rate limit",
        "usage limit",
        "hit your limit",
        "too many requests",
        "rate_limit",
    ]) || kod("429")
    {
        jadro::t!(
            "Asistent dosáhl limitu předplatného. Zkuste to později.",
            "The assistant reached the subscription limit. Try again later."
        )
        .into()
    } else if obsahuje(&[
        "not logged in",
        "please login",
        "please run /login",
        "unauthorized",
    ]) || kod("401")
    {
        neprihlasen(s)
    } else if v.stav.success() {
        jadro::t!(
            "Asistent vrátil neplatnou odpověď.",
            "The assistant returned an invalid response."
        )
        .into()
    } else {
        jadro::t!(
            "Asistent dotaz nedokončil.",
            "The assistant didn’t complete the request."
        )
        .into()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    const JSON: &str = r#"{"vysvetleni":"Platný návrh","oblasti":null,"deflicker":null,"klice":null,"geometrie":null,"export":null,"hdr_delka":null}"#;

    fn soubor(cesta: &std::path::Path, obsah: &str) {
        fs::write(cesta, format!("#!/bin/sh\n{obsah}\n")).unwrap();
        fs::set_permissions(cesta, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fn dotaz() -> Dotaz {
        Dotaz {
            zadani: "SOUKROMYZAZNAM".into(),
            prehled: Prehled::default(),
            nahledy: vec![],
            oznacene: vec![],
        }
    }
    fn nastroj(d: &tempfile::TempDir, s: Sluzba, telo: &str) -> Vec<PathBuf> {
        let (jmeno, stav, over) = match s {
            Sluzba::Claude => (
                "claude",
                r#"echo '{"loggedIn":true,"authMethod":"claude.ai"}'"#,
                r#"[ "$1" = "--print" ] || exit 5
                for flag in '--tools' '--strict-mcp-config' '--setting-sources' '--no-session-persistence' '--json-schema'; do
                    printf '%s\n' "$@" | /usr/bin/grep -Fxq -- "$flag" || exit 6
                done
                [ "$4" = "--tools" ] && [ -z "$5" ] || exit 7"#,
            ),
            Sluzba::ChatGpt => (
                "codex",
                "echo 'Logged in using ChatGPT'",
                r#"for flag in '--ephemeral' '--ignore-user-config' 'read-only' 'shell_tool' 'mcp_servers={}' 'web_search="disabled"' '--output-schema'; do
                    printf '%s\n' "$@" | /usr/bin/grep -Fxq -- "$flag" || exit 6
                done"#,
            ),
            Sluzba::Lokalni => ("ollama", "", ""),
        };
        soubor(
            &d.path().join(jmeno),
            &format!(
                r#"
            for arg in "$@"; do case "$arg" in *SOUKROMYZAZNAM*) exit 4;; esac; done
            [ -z "${{OPENAI_API_KEY+x}}${{ANTHROPIC_API_KEY+x}}${{ANTHROPIC_AUTH_TOKEN+x}}" ] || exit 3
            case " $* " in *" status "*) {stav}; exit;; esac
            {over}
            /usr/bin/grep -q SOUKROMYZAZNAM || exit 8
            {telo}
        "#
            ),
        );
        vec![d.path().into(), "/usr/bin".into(), "/bin".into()]
    }

    #[test]
    fn obe_sluzby() {
        for s in [Sluzba::Claude, Sluzba::ChatGpt] {
            let d = docasna().unwrap();
            let text = if s == Sluzba::Claude {
                format!(r#"{{"type":"result","is_error":false,"structured_output":{JSON}}}"#)
            } else {
                JSON.to_owned()
            };
            let mut dotaz = dotaz();
            dotaz.prehled.snimku = 1;
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
                .encode_image(&image::RgbImage::new(4, 4))
                .unwrap();
            dotaz.nahledy.push((0, jpeg));
            let obraz = match s {
                Sluzba::Claude => "",
                Sluzba::ChatGpt => {
                    r#"for arg in "$@"; do case "$arg" in *.jpg) [ -s "$arg" ] || exit 9; obraz=ano;; esac; done
                    [ "$obraz" = ano ] || exit 10"#
                }
                Sluzba::Lokalni => "",
            };
            let cesty = nastroj(&d, s, &format!("{obraz}\nprintf '%s\\n' '{text}'"));
            assert_eq!(
                zeptej_v(
                    s,
                    Some("model"),
                    &dotaz,
                    &AtomicBool::new(false),
                    &cesty,
                    Duration::from_secs(3)
                )
                .unwrap()
                .vysvetleni,
                "Platný návrh"
            );
        }
    }

    #[test]
    fn nenainstalovany_nastroj() {
        let d = tempfile::tempdir().unwrap();
        for s in [Sluzba::Claude, Sluzba::ChatGpt] {
            let chyba = zeptej_v(
                s,
                None,
                &dotaz(),
                &AtomicBool::new(false),
                &[d.path().into()],
                CEKANI,
            )
            .unwrap_err();
            assert!(chyba.to_string().contains("není nainstalovaný"), "{chyba}");
        }
    }

    #[test]
    fn chybne_odpovedi() {
        for (telo, zprava) in [
            ("echo poruseno", "neplatnou odpověď"),
            ("exit 0", "neplatnou odpověď"),
            ("printf '{\"vysvetleni\":\"u'", "neplatnou odpověď"),
            (
                "echo '{\"duration_ms\":4290,\"cost\":0.0401429,\"id\":\"a429\"}'; exit 1",
                "nedokončil",
            ),
            ("echo 'HTTP 429.' >&2; exit 1", "limitu předplatného"),
            ("echo '{\"status\":401}'; exit 1", "Přihlaste se"),
            ("exit 23", "nedokončil"),
            ("echo 'rate limit' >&2; exit 1", "limitu předplatného"),
            (
                "/bin/dd if=/dev/zero bs=1024 count=2050 2>/dev/null",
                "2 MB",
            ),
        ] {
            let d = docasna().unwrap();
            let cesty = nastroj(&d, Sluzba::ChatGpt, telo);
            let e = zeptej_v(
                Sluzba::ChatGpt,
                None,
                &dotaz(),
                &AtomicBool::new(false),
                &cesty,
                Duration::from_secs(10),
            )
            .unwrap_err();
            assert!(e.to_string().contains(zprava), "{e}");
        }
    }

    #[test]
    fn zastavi_skupinu() {
        for zrusit in [false, true] {
            let d = docasna().unwrap();
            let pid = d.path().join("pid");
            let mut c = Command::new("/bin/sh");
            c.current_dir(d.path())
                .args(["-c", "/bin/sleep 30 & echo $! > pid; wait"]);
            let stop = AtomicBool::new(false);
            thread::scope(|t| {
                if zrusit {
                    t.spawn(|| {
                        let zacatek = Instant::now();
                        while !pid.exists() && zacatek.elapsed() < Duration::from_secs(1) {
                            thread::sleep(Duration::from_millis(10));
                        }
                        stop.store(true, Relaxed);
                    });
                }
                let e = spust(&mut c, b"", &stop, Duration::from_millis(400))
                    .err()
                    .unwrap();
                assert_eq!(matches!(e, Chyba::Zruseno), zrusit);
            });
            let pid: libc::pid_t = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
            let zacatek = Instant::now();
            loop {
                // Signál nula ověří, zda má potomek stále přidělené PID.
                if unsafe { libc::kill(pid, 0) } == -1
                    && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
                {
                    break;
                }
                assert!(
                    zacatek.elapsed() < Duration::from_secs(2),
                    "Potomek stále běží."
                );
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

#[test]
fn prihlasovaci_url() {
    assert_eq!(
        odkaz_z(b"Open https://auth.openai.com/oauth?x=1\n", false).as_deref(),
        Some("https://auth.openai.com/oauth?x=1")
    );
    for url in [
        "https://claude.ai.evil.test/",
        "https://claude.ai@evil.test/",
        "https://evil.test\\@claude.ai/",
        "http://claude.ai/",
    ] {
        assert_eq!(odkaz_z(url.as_bytes(), true), None);
    }
    assert_eq!(odkaz_z(b"https://claude.ai/unfinished", false), None);
}
