//! Tonal quick edits: photos are developed by an embedded Swift helper using Apple Core Image
//! (`helper/develop.swift`). One long-lived helper per `Developer`; it keeps the last photo open
//! so slider changes are fast. A crash or a hang restarts it on the next request.
use crate::edit::Edit;
use crate::helper_io::{self, Running};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cullinator-develop"));

/// Longest a single develop may take before the helper is restarted.
const TIMEOUT: Duration = Duration::from_secs(10);

/// How many develops have been asked of a helper (for tests).
static REQUESTS: AtomicU64 = AtomicU64::new(0);

pub fn requests_made() -> u64 {
    REQUESTS.load(Ordering::SeqCst)
}

/// Whether the helper is built into this binary.
pub fn available() -> bool {
    !HELPER.is_empty()
}

/// The camera's own white balance, which temperature and tint offsets start from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AsShot {
    pub temperature: f32,
    pub tint: f32,
}

#[derive(Default)]
pub struct Developer {
    running: Mutex<Option<Running>>,
    seq: AtomicU64,
    latest: Mutex<HashMap<String, u64>>,
}

impl Developer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Develop `path` with `e` applied, long side `long` (0 = full size). Returns the JPEG and,
    /// for raws, the camera's white balance.
    pub fn render(&self, path: &Path, orientation: u16, e: &Edit, long: u32) -> Result<(Vec<u8>, Option<AsShot>)> {
        let mut guard = self.running.lock().unwrap();
        self.render_locked(&mut guard, path, orientation, e, long)
    }

    /// Like `render`, for drafts while a slider moves: when a newer request for the same `slot`
    /// arrives before this one starts, this one is skipped (`None`). The newest always runs.
    pub fn render_latest(&self, slot: &str, path: &Path, orientation: u16, e: &Edit, long: u32) -> Result<Option<Vec<u8>>> {
        let me: u64 = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.latest.lock().unwrap().insert(slot.to_string(), me);
        let mut guard = self.running.lock().unwrap();
        if self.latest.lock().unwrap().get(slot) != Some(&me) {
            return Ok(None);
        }
        Ok(Some(self.render_locked(&mut guard, path, orientation, e, long)?.0))
    }

    fn render_locked(&self, guard: &mut Option<Running>, path: &Path, orientation: u16, e: &Edit, long: u32) -> Result<(Vec<u8>, Option<AsShot>)> {
        if !available() {
            bail!("the develop helper is not available on this computer");
        }
        REQUESTS.fetch_add(1, Ordering::SeqCst);
        let id: u64 = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let req: Value = json!({ "id": id, "path": path.to_string_lossy(), "long": long, "edit": e, "orientation": orientation });
        let (h, body) = helper_io::ask(guard, "develop", "cullinator-develop", HELPER, &req, TIMEOUT)?;
        let as_shot: Option<AsShot> = serde_json::from_value(h["as_shot"].clone()).ok();
        Ok((body, as_shot))
    }
}
