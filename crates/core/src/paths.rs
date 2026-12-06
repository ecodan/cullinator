//! Where Cullinator keeps its own files. `CULLINATOR_HOME` redirects everything (used by tests).
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

/// Settings, plugins and fallback state files.
pub fn support_dir() -> PathBuf {
    match std::env::var("CULLINATOR_HOME") {
        Ok(h) => PathBuf::from(h).join("support"),
        Err(_) => home().join("Library/Application Support/cullinator"),
    }
}

/// Thumbnail cache; safe to delete at any time.
pub fn cache_dir() -> PathBuf {
    match std::env::var("CULLINATOR_HOME") {
        Ok(h) => PathBuf::from(h).join("cache"),
        Err(_) => home().join("Library/Caches/cullinator"),
    }
}

/// FNV-1a: a hash that stays the same across runs and compiler versions (cache keys depend on it).
pub fn stable_hash(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for part in parts {
        for b in part.iter().chain(&[0xFFu8]) {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// True when the folder is on a local disk (not network storage).
pub fn is_local_volume(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        (st.f_flags & libc::MNT_LOCAL as u32) != 0
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Write an embedded helper program beside our settings (once per build) and return its path.
/// `None` when the helper is empty (not built for this platform) or cannot be written.
pub fn install_helper(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    if bytes.is_empty() {
        return None;
    }
    let dir: PathBuf = support_dir().join("bin");
    let exe: PathBuf = dir.join(format!("{name}-{:016x}", stable_hash(&[bytes])));
    if exe.exists() {
        return Some(exe);
    }
    std::fs::create_dir_all(&dir).ok()?;
    // A unique temporary name: several threads may install the same helper at once.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp: PathBuf = exe.with_extension(format!("tmp{}-{}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let written: bool = std::fs::write(&tmp, bytes).is_ok() && {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).is_ok()
        }
        #[cfg(not(unix))]
        {
            true
        }
    } && std::fs::rename(&tmp, &exe).is_ok();
    let _ = std::fs::remove_file(&tmp);
    (written || exe.exists()).then_some(exe)
}
