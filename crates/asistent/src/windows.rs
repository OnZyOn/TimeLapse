use std::{
    env,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command},
    sync::mpsc,
    thread,
};
const BEZ_OKNA: u32 = 0x08000000;
pub fn dopln(cesty: &mut Vec<PathBuf>) {
    for (k, s) in [
        ("USERPROFILE", ".local/bin"),
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", "Programs"),
        ("LOCALAPPDATA", "Programs/Ollama"),
        ("LOCALAPPDATA", "Programs/Claude"),
        ("LOCALAPPDATA", "Programs/Codex"),
    ] {
        if let Some(p) = env::var_os(k) {
            cesty.push(PathBuf::from(p).join(s));
        }
    }
}
pub fn prostredi(c: &mut Command) {
    c.creation_flags(BEZ_OKNA);
    for k in [
        "SystemRoot",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
        "PATHEXT",
        "USERNAME",
        "COMSPEC",
        "ProgramFiles",
        "ProgramData",
    ] {
        if let Some(v) = env::var_os(k) {
            c.env(k, v);
        }
    }
}
pub fn ukonci(dite: &mut Child) {
    let _ = Command::new(r"C:\Windows\System32\taskkill.exe")
        .creation_flags(BEZ_OKNA)
        .args(["/F", "/T", "/PID", &dite.id().to_string()])
        .output();
    let _ = dite.kill();
}
// Omezená fronta zachová zpětný tlak i při dlouhém výstupu.
struct Roura {
    prijem: mpsc::Receiver<io::Result<Vec<u8>>>,
    zbytek: io::Cursor<Vec<u8>>,
}
impl Read for Roura {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.zbytek.read(buf)?;
        if n > 0 || buf.is_empty() {
            return Ok(n);
        }
        match self.prijem.try_recv() {
            Ok(data) => {
                self.zbytek = io::Cursor::new(data?);
                self.zbytek.read(buf)
            }
            Err(mpsc::TryRecvError::Empty) => Err(io::ErrorKind::WouldBlock.into()),
            Err(mpsc::TryRecvError::Disconnected) => Ok(0),
        }
    }
}
pub fn roura(mut r: impl Read + Send + 'static) -> impl Read {
    let (tx, rx) = mpsc::sync_channel(8);
    thread::spawn(move || {
        loop {
            let mut buf = [0; 8192];
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(Ok(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    break;
                }
            }
        }
    });
    Roura {
        prijem: rx,
        zbytek: io::Cursor::default(),
    }
}

// U npm spustíme skript přímo, aby cmd.exe nezměnil uvozovky ve schématu JSON.
pub fn prikaz(cesta: PathBuf, cesty: &[PathBuf]) -> Command {
    if cesta.extension().is_some_and(|e| e == "cmd")
        && let Some(slozka) = cesta.parent()
    {
        let soubor = match cesta.file_stem().and_then(|n| n.to_str()) {
            Some("claude") => "@anthropic-ai/claude-code/cli.js",
            Some("codex") => "@openai/codex/bin/codex.js",
            _ => return Command::new(cesta),
        };
        let js = slozka.join("node_modules").join(soubor);
        if js.is_file()
            && let Some(node) = std::iter::once(slozka.join("node.exe"))
                .chain(cesty.iter().map(|p| p.join("node.exe")))
                .find(|p| p.is_file())
        {
            let mut c = Command::new(node);
            c.arg(js);
            return c;
        }
    }
    Command::new(cesta)
}
