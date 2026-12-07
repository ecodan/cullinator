//! Compiles the on-device helpers (macOS only) and embeds them: `vision.swift` (local image
//! recognition), `develop.swift` (Core Image develop for quick edits) and `decode.swift` (ImageIO
//! decode of HEIC and other photos without an embedded preview). If `swiftc` is missing
//! a helper is embedded empty and its feature is simply unavailable.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for (src, name, what) in [("helper/vision.swift", "cullinator-vision", "local image recognition"), ("helper/develop.swift", "cullinator-develop", "tonal quick edits"), ("helper/decode.swift", "cullinator-decode", "HEIC and other system-decoded photos")] {
        println!("cargo:rerun-if-changed={src}");
        let out: PathBuf = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join(name);
        let _ = std::fs::remove_file(&out);
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
            let ok: bool = Command::new("swiftc").args(["-O", "-target", &swift_target(), "-o"]).arg(&out).arg(src).status().map(|s| s.success()).unwrap_or(false);
            if !ok {
                println!("cargo:warning=swiftc failed on {src}; {what} will be unavailable");
            }
        }
        if !out.exists() {
            std::fs::write(&out, b"").unwrap();
        }
    }
}

/// Build the helpers for the oldest macOS the app supports (tauri.conf.json `minimumSystemVersion`),
/// not for the macOS of the machine building it.
fn swift_target() -> String {
    let arch: String = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x86_64".into(),
        _ => "arm64".into(),
    };
    format!("{arch}-apple-macos13.0")
}
