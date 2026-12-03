//! Compiles the on-device image-recognition helper (macOS only) and embeds it. If `swiftc` is
//! missing the embedded helper is empty and local recognition is simply unavailable.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=helper/vision.swift");
    println!("cargo:rerun-if-changed=build.rs");
    let out: PathBuf = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("cullinator-vision");
    let _ = std::fs::remove_file(&out);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let ok: bool = Command::new("swiftc")
            .args(["-O", "-o"])
            .arg(&out)
            .arg("helper/vision.swift")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            println!("cargo:warning=swiftc failed; local image recognition will be unavailable");
        }
    }
    if !out.exists() {
        std::fs::write(&out, b"").unwrap();
    }
}
