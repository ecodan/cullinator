//! Tonal quick edits: photos are developed by an embedded Swift helper using Apple Core Image
//! (`helper/develop.swift`). One long-lived helper per `Developer`; it keeps the last photo open
//! so slider changes are fast. A crash or a hang restarts it on the next request.
use crate::edit::Edit;
use crate::paths;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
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

type Reply = Result<(Value, Vec<u8>)>;

struct Running {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    replies: Receiver<Reply>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Developer {
    running: Mutex<Option<Running>>,
    seq: AtomicU64,
    latest: Mutex<HashMap<String, u64>>,
}

fn spawn() -> Result<Running> {
    let exe: PathBuf = paths::install_helper("cullinator-develop", HELPER).ok_or_else(|| anyhow!("the develop helper is not available on this computer"))?;
    let mut child: Child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("start the develop helper")?;
    let stdin: ChildStdin = child.stdin.take().ok_or_else(|| anyhow!("no helper stdin"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("no helper stdout"))?;
    let (tx, rx) = std::sync::mpsc::channel::<Reply>();
    // Replies are read on their own thread so a hang can be timed out.
    std::thread::spawn(move || loop {
        let mut len: [u8; 4] = [0; 4];
        if stdout.read_exact(&mut len).is_err() {
            let _ = tx.send(Err(anyhow!("the develop helper stopped")));
            return;
        }
        let mut head: Vec<u8> = vec![0; u32::from_le_bytes(len) as usize];
        let parsed: Reply = (|| {
            stdout.read_exact(&mut head)?;
            let h: Value = serde_json::from_slice(&head)?;
            let mut body: Vec<u8> = vec![0; h["len"].as_u64().unwrap_or(0) as usize];
            stdout.read_exact(&mut body)?;
            Ok((h, body))
        })();
        let failed: bool = parsed.is_err();
        if tx.send(parsed).is_err() || failed {
            return;
        }
    });
    Ok(Running { child, stdin: BufWriter::new(stdin), replies: rx })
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
        if guard.is_none() {
            *guard = Some(spawn()?);
        }
        let id: u64 = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let req: String = json!({ "id": id, "path": path.to_string_lossy(), "long": long, "edit": e, "orientation": orientation }).to_string();
        let r: &mut Running = guard.as_mut().unwrap();
        let sent: std::io::Result<()> = writeln!(r.stdin, "{req}").and_then(|_| r.stdin.flush());
        if let Err(err) = sent {
            *guard = None;
            return Err(err).context("send to the develop helper");
        }
        loop {
            match r.replies.recv_timeout(TIMEOUT) {
                Ok(Ok((h, body))) => {
                    if h["id"].as_u64() != Some(id) {
                        continue; // a reply to a request that timed out earlier
                    }
                    if h["ok"].as_bool() != Some(true) {
                        bail!("{}", h["error"].as_str().unwrap_or("the photo could not be developed"));
                    }
                    let as_shot: Option<AsShot> = serde_json::from_value(h["as_shot"].clone()).ok();
                    return Ok((body, as_shot));
                }
                Ok(Err(err)) => {
                    *guard = None;
                    return Err(err);
                }
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                    *guard = None;
                    bail!("the develop helper did not answer in time");
                }
            }
        }
    }
}
