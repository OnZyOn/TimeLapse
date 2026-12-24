use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TIMELAPSE_WINDOWS_ICON");
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-gnu") {
        return;
    }
    let Some(icon) = env::var_os("TIMELAPSE_WINDOWS_ICON") else {
        return;
    };

    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/windows");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", PathBuf::from(&icon).display());
    fs::copy(icon, out.join("TimeLapse.ico")).expect("copy Windows icon");
    for name in ["TimeLapse.rc", "TimeLapse.manifest"] {
        println!("cargo:rerun-if-changed={}", resources.join(name).display());
    }

    let version = env!("CARGO_PKG_VERSION");
    let numbers = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ]
    .map(|part| part.parse::<u16>().expect("Windows version component"));
    let [major, minor, patch] = numbers;
    fs::copy(
        resources.join("TimeLapse.manifest"),
        out.join("TimeLapse.manifest"),
    )
    .expect("copy Windows manifest");
    let template =
        fs::read_to_string(resources.join("TimeLapse.rc")).expect("read Windows resource");
    fs::write(
        out.join("TimeLapse.rc"),
        format!(
            "#define TL_VERSION {major},{minor},{patch},0\n#define TL_VERSION_TEXT \"{version}\"\n{template}"
        ),
    )
    .expect("write Windows resource");
    let status = Command::new("x86_64-w64-mingw32-windres")
        .current_dir(&out)
        .args(["-O", "coff", "TimeLapse.rc", "TimeLapse-res.o"])
        .status()
        .expect("run x86_64-w64-mingw32-windres");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg-bin=TimeLapse=-static");
    println!(
        "cargo:rustc-link-arg-bin=TimeLapse={}",
        out.join("TimeLapse-res.o").display()
    );
}
