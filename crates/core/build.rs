//! Compiles the on-device helpers (macOS only) and embeds them: `vision.swift` (local image
//! recognition) and `develop.swift` (Core Image develop for quick edits). If `swiftc` is missing
//! a helper is embedded empty and its feature is simply unavailable.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for (src, name, what) in [("helper/vision.swift", "cullinator-vision", "local image recognition"), ("helper/develop.swift", "cullinator-develop", "tonal quick edits")] {
        println!("cargo:rerun-if-changed={src}");
        let out: PathBuf = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join(name);
        let _ = std::fs::remove_file(&out);
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
            let ok: bool = Command::new("swiftc").args(["-O", "-o"]).arg(&out).arg(src).status().map(|s| s.success()).unwrap_or(false);
            if !ok {
                println!("cargo:warning=swiftc failed on {src}; {what} will be unavailable");
            }
        }
        if !out.exists() {
            std::fs::write(&out, b"").unwrap();
        }
    }
}
