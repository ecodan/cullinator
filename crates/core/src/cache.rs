//! Disk cache of thumbnails, keyed by absolute path + size + modified time so a changed file
//! never shows a stale thumbnail. Safe to delete at any time.
use crate::paths;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub fn thumb_path(photo: &Path, size: u64, mtime: u64) -> PathBuf {
    let h: u64 = paths::stable_hash(&[photo.to_string_lossy().as_bytes(), &size.to_le_bytes(), &mtime.to_le_bytes()]);
    let hex: String = format!("{h:016x}");
    paths::cache_dir().join("thumbs").join(&hex[..2]).join(format!("{hex}.jpg"))
}

/// Thumbnail of an edited photo: its own entry, so the unedited one stays for when the edit is reset.
pub fn thumb_path_edited(photo: &Path, size: u64, mtime: u64, edit_key: u64) -> PathBuf {
    let h: u64 = paths::stable_hash(&[photo.to_string_lossy().as_bytes(), &size.to_le_bytes(), &mtime.to_le_bytes(), b"edit", &edit_key.to_le_bytes()]);
    let hex: String = format!("{h:016x}");
    paths::cache_dir().join("thumbs").join(&hex[..2]).join(format!("{hex}.jpg"))
}

pub fn read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok().filter(|b| !b.is_empty())
}

/// Atomic write: a reader never sees a half-written thumbnail.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp: PathBuf = path.with_extension(format!("tmp{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Total bytes used by the cache.
pub fn usage() -> u64 {
    walkdir::WalkDir::new(paths::cache_dir())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Delete least-recently-written thumbnails until the cache is under 90% of `limit_bytes`.
/// Returns how many files were removed.
pub fn enforce_limit(limit_bytes: u64) -> usize {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = walkdir::WalkDir::new(paths::cache_dir().join("thumbs"))
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path().to_path_buf()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= limit_bytes {
        return 0;
    }
    files.sort();
    let target: u64 = limit_bytes / 10 * 9;
    let mut removed: usize = 0;
    for (_, len, path) in files {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
            removed += 1;
        }
    }
    removed
}

pub fn clear() {
    let _ = std::fs::remove_dir_all(paths::cache_dir().join("thumbs"));
}
