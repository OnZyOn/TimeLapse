use std::{
    fs, io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::{Storage::FileSystem::*, System::SystemInformation::*};

fn dlouha_cesta(p: &Path) -> std::io::Result<Vec<u16>> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };

    let p = std::path::absolute(p)?;
    let mut cesta = p.as_os_str().encode_wide();
    let mut v: Vec<_> = match p.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => r"\\?\".encode_utf16().collect(),
            Prefix::UNC(..) => {
                cesta.next();
                cesta.next();
                r"\\?\UNC\".encode_utf16().collect()
            }
            _ => Vec::new(),
        },
        _ => return Err(std::io::ErrorKind::InvalidInput.into()),
    };
    v.extend(cesta);
    if v.contains(&0) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    v.push(0);
    Ok(v)
}
pub fn vydat(od: &Path, kam: &Path) -> jadro::Vysledek<()> {
    let (a, b) = (dlouha_cesta(od)?, dlouha_cesta(kam)?);
    // Bez MOVEFILE_REPLACE_EXISTING nesmí přepsat ani souběžně vytvořený cíl.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
pub fn volne_misto(p: &Path) -> Option<u64> {
    let p = dlouha_cesta(p).ok()?;
    let mut n = 0;
    (unsafe {
        GetDiskFreeSpaceExW(
            p.as_ptr(),
            &mut n,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0)
        .then_some(n)
}
pub fn ram() -> u64 {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
        m.ullTotalPhys
    } else {
        8 << 30
    }
}
pub fn identita(p: &Path) -> io::Result<(u64, u64)> {
    let f = fs::OpenOptions::new()
        .read(true)
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(p)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        info.dwVolumeSerialNumber.into(),
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}
