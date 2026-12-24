use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let vystup = PathBuf::from(env::var_os("OUT_DIR").expect("Chybí OUT_DIR"));
    println!("cargo:rerun-if-changed=swift");
    let mut zdroje: Vec<_> = fs::read_dir("swift")
        .expect("Chybí zdroje Swift")
        .map(|p| p.expect("Nelze číst složku Swift").path())
        .filter(|p| p.extension().is_some_and(|e| e == "swift"))
        .collect();
    zdroje.sort();
    let stav = Command::new("xcrun")
        .args([
            "swiftc",
            "-emit-library",
            "-static",
            "-parse-as-library",
            "-O",
            "-target",
            "arm64-apple-macosx26.0",
            "-module-name",
            "TimeLapseApple",
            "-o",
        ])
        .arg(vystup.join("libtimelapse_apple.a"))
        .arg("-module-cache-path")
        .arg(vystup.join("moduly"))
        .args(&zdroje)
        .status()
        .expect("Nelze spustit překladač Swift");
    assert!(stav.success(), "Překlad Swift selhal");
    let swift = Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .expect("Nelze najít překladač Swift");
    assert!(swift.status.success());
    let swift = PathBuf::from(String::from_utf8_lossy(&swift.stdout).trim());
    let runtime = swift
        .parent()
        .and_then(|p| p.parent())
        .expect("Neplatná cesta Swift")
        .join("lib/swift/macosx");
    let sdk = Command::new("xcrun")
        .arg("--show-sdk-path")
        .output()
        .expect("Chybí SDK");
    assert!(sdk.status.success());
    println!("cargo:rustc-link-search=native={}", vystup.display());
    println!("cargo:rustc-link-search=native={}", runtime.display());
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        String::from_utf8_lossy(&sdk.stdout).trim()
    );
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=timelapse_apple");
    for knihovna in [
        "swiftCore",
        "swiftFoundation",
        "swiftDispatch",
        "swiftCoreImage",
        "swiftCoreGraphics",
        "swiftCoreMedia",
        "swiftAVFoundation",
        "swiftUniformTypeIdentifiers",
        "swiftObjectiveC",
        "swiftDarwin",
        "swiftMetal",
    ] {
        println!("cargo:rustc-link-lib=dylib={knihovna}");
    }
    for ramec in [
        "Foundation",
        "CoreGraphics",
        "CoreImage",
        "ImageIO",
        "AVFoundation",
        "VideoToolbox",
        "CoreVideo",
        "CoreMedia",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={ramec}");
    }
}
