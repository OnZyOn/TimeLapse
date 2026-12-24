use std::{os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

pub fn otevri(p: &Path) {
    let mut cesta: Vec<_> = p.as_os_str().encode_wide().collect();
    if cesta.contains(&0) {
        return;
    }
    cesta.push(0);
    // Soubor nebo URL předáme přímo systému, bez příkazového interpretu.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            cesta.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
pub fn ukaz_ve_finderu(p: &Path) {
    let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
        .arg("/select,")
        .arg(p)
        .spawn();
}
pub fn slozka(k: &str) -> std::path::PathBuf {
    std::env::var_os(k)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("TimeLapse")
}

pub fn nazev(s: &str) -> String {
    let zaklad = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(zaklad.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            zaklad.as_bytes(),
            [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
        )
    {
        format!("_{s}")
    } else {
        s.into()
    }
}
