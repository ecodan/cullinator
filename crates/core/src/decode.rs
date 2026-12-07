//! Photos macOS decodes for us (HEIC, and raws whose embedded preview is missing or too small),
//! through the embedded ImageIO helper `helper/decode.swift`. A few helpers run side by side so
//! the background thumbnail worker isn't held to one photo at a time; a crash or a hang restarts
//! the helper on its next request.
use crate::helper_io::{self, Running};
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cullinator-decode"));

/// Helpers kept running. Each holds little memory between requests.
const POOL: usize = 3;

/// A 48-megapixel HEIC decodes in well under a second; anything near this is stuck.
const TIMEOUT: Duration = Duration::from_secs(20);

static REQUESTS: AtomicU64 = AtomicU64::new(0);

/// How many decodes have been asked for (for tests).
pub fn requests_made() -> u64 {
    REQUESTS.load(Ordering::SeqCst)
}

/// Whether the helper is built into this binary.
pub fn available() -> bool {
    !HELPER.is_empty()
}

/// A decoded photo: a JPEG of its stored pixels (not turned upright), the full stored size,
/// and the EXIF orientation that turns it upright.
pub struct Decoded {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub orientation: u16,
}

thread_local! {
    static BACKGROUND: Cell<bool> = const { Cell::new(false) };
}

/// Run `f` as background work (the thumbnail worker): its decodes leave the last helper free.
pub fn background<T>(f: impl FnOnce() -> T) -> T {
    let before: bool = BACKGROUND.with(|b| b.replace(true));
    let out: T = f();
    BACKGROUND.with(|b| b.set(before));
    out
}

pub fn in_background() -> bool {
    BACKGROUND.with(|b| b.get())
}

/// Which helpers a request may use, in order of preference: background work all but the last;
/// the screen the last first, then any.
fn slot_order(background: bool) -> Vec<usize> {
    if background { (0..POOL - 1).collect() } else { std::iter::once(POOL - 1).chain(0..POOL - 1).collect() }
}

fn slots() -> &'static [Mutex<Option<Running>>] {
    static SLOTS: OnceLock<Vec<Mutex<Option<Running>>>> = OnceLock::new();
    SLOTS.get_or_init(|| (0..POOL).map(|_| Mutex::new(None)).collect())
}

/// Decode `path` with its long side at most `long` pixels (0 = full size).
pub fn decode(path: &Path, long: u32) -> Result<Decoded> {
    if !available() {
        bail!("this computer cannot decode {} (the decode helper is not built in)", path.display());
    }
    REQUESTS.fetch_add(1, Ordering::SeqCst);
    static SEQ: AtomicU64 = AtomicU64::new(0);
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id: u64 = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let req: Value = json!({ "id": id, "path": path.to_string_lossy(), "long": long });
    // A free helper if there is one; otherwise wait in turn. The screen's own requests wait on
    // the helper background work never takes, so a photo you open is never stuck behind thumbnails.
    let all = slots();
    let order: Vec<usize> = slot_order(in_background());
    let mut guard = match order.iter().find_map(|&i| all[i].try_lock().ok()) {
        Some(g) => g,
        None => {
            let wait: usize = if in_background() { order[NEXT.fetch_add(1, Ordering::Relaxed) % order.len()] } else { order[0] };
            all[wait].lock().unwrap_or_else(|e| e.into_inner())
        }
    };
    let (h, jpeg) = helper_io::ask(&mut guard, "decode", "cullinator-decode", HELPER, &req, TIMEOUT)?;
    let orientation: u16 = h["orientation"].as_u64().unwrap_or(1) as u16;
    Ok(Decoded {
        jpeg,
        width: h["width"].as_u64().unwrap_or(0) as u32,
        height: h["height"].as_u64().unwrap_or(0) as u32,
        // Mirrored orientations are shown unmirrored, as for embedded previews.
        orientation: if matches!(orientation, 3 | 6 | 8) { orientation } else { 1 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_work_leaves_a_helper_for_the_screen() {
        assert_eq!(slot_order(true), vec![0, 1]);
        assert_eq!(slot_order(false), vec![2, 0, 1]);
        assert!(!in_background());
        assert!(background(in_background));
        assert!(!in_background());
    }

    #[test]
    fn decodes_a_heic_at_the_size_asked() {
        if !available() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("CULLINATOR_HOME", home.path());
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live.heic");
        let small: Decoded = decode(&path, 200).unwrap();
        assert_eq!((small.width, small.height, small.orientation), (640, 480, 6));
        let (w, h) = crate::preview::jpeg_dims(&small.jpeg).unwrap();
        assert_eq!((w, h), (200, 150), "stored pixels, not turned upright");
        let full: Decoded = decode(&path, 0).unwrap();
        assert_eq!(crate::preview::jpeg_dims(&full.jpeg), Some((640, 480)));
        assert!(decode(Path::new("/nonexistent/x.heic"), 0).is_err());
    }
}
