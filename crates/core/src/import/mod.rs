//! Import: bring photos from a card or folder into a working folder, renamed by pattern and
//! verified. `scan` reads the source, `plan` decides every name and conflict without writing,
//! `run` executes that plan.
pub mod copy;
pub mod plan;
pub mod run;
pub mod scan;

use crate::events::{Event, EventBus};
use anyhow::{anyhow, bail, Result};
use plan::Options;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    scan: Option<Arc<scan::Scan>>,
    scanning: bool,
    running: bool,
    scan_cancel: Arc<AtomicBool>,
    run_cancel: Arc<AtomicBool>,
    last: Option<Value>,
}

/// The import jobs of one running core: at most one scan and one run at a time.
#[derive(Default)]
pub struct Jobs {
    inner: Mutex<Inner>,
}

pub fn summary(s: &scan::Scan) -> Value {
    let mut kinds: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for g in &s.groups {
        *kinds.entry(g.kind).or_default() += 1;
    }
    json!({
        "source": s.source.to_string_lossy(),
        "groups": s.groups.len(), "other": s.other.len(), "bytes": s.bytes,
        "kinds": kinds, "bodies": s.bodies,
        "no_capture_time": s.groups.iter().filter(|g| g.info.from_mtime).count(),
    })
}

impl Jobs {
    /// Scan in the background; progress and the result arrive as events.
    pub fn start_scan(self: &Arc<Self>, bus: EventBus, source: PathBuf) -> Result<()> {
        if !source.is_dir() {
            bail!("{} is not a folder", source.display());
        }
        let cancel: Arc<AtomicBool> = {
            let mut i = self.inner.lock().unwrap();
            if i.scanning {
                bail!("a scan is already running");
            }
            i.scanning = true;
            i.scan = None;
            i.scan_cancel = Arc::new(AtomicBool::new(false));
            i.scan_cancel.clone()
        };
        let me: Arc<Jobs> = self.clone();
        std::thread::spawn(move || {
            let progress = |done: usize| bus.emit(Event::ImportScan { done });
            let result = scan::scan(&source, &progress, &cancel);
            let mut i = me.inner.lock().unwrap();
            i.scanning = false;
            match result {
                Ok(s) => {
                    let summary: Value = summary(&s);
                    i.scan = Some(Arc::new(s));
                    bus.emit(Event::ImportScanDone { summary: Some(summary), error: None });
                }
                Err(e) => bus.emit(Event::ImportScanDone { summary: None, error: Some(format!("{e:#}")) }),
            }
        });
        Ok(())
    }

    pub fn scan(&self) -> Result<Arc<scan::Scan>> {
        self.inner.lock().unwrap().scan.clone().ok_or_else(|| anyhow!("choose a source and wait for the scan first"))
    }

    /// The plan for the finished scan: counts, problems and the first `limit` rows (optionally
    /// only those with a status or flag).
    pub fn plan(&self, o: &Options, limit: usize, only: Option<&str>) -> Result<Value> {
        let s: Arc<scan::Scan> = self.scan()?;
        let p: plan::Plan = plan::plan(&s, o);
        let status = |r: &plan::Row| serde_json::to_value(r.status).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        let rows: Vec<Value> = p
            .rows
            .iter()
            .filter(|r| only.map(|w| status(r) == w || r.flags.iter().any(|f| f == w)).unwrap_or(true))
            .take(limit)
            .map(|r| {
                let media = r.files.iter().find(|f| f.role == plan::Role::Media);
                json!({
                    "from": media.map(|f| f.from.as_str()), "to": media.map(|f| f.to.as_str()),
                    "status": status(r), "flags": r.flags, "captured": r.captured,
                    "files": r.files.len(),
                    "sidecar_conflict": r.files.iter().any(|f| f.role == plan::Role::Companion && f.status == plan::FileStatus::Conflict),
                })
            })
            .collect();
        Ok(json!({ "rows": rows, "counts": p.counts, "bytes": p.bytes, "problems": p.problems, "shown": rows.len() }))
    }

    /// Run in the background; progress and the outcome arrive as events.
    pub fn start_run(self: &Arc<Self>, bus: EventBus, o: Options) -> Result<()> {
        let s: Arc<scan::Scan> = self.scan()?;
        let p: plan::Plan = plan::plan(&s, &o);
        if !p.problems.is_empty() {
            bail!("{}", p.problems.join("; "));
        }
        let cancel: Arc<AtomicBool> = {
            let mut i = self.inner.lock().unwrap();
            if i.running {
                bail!("an import is already running");
            }
            i.running = true;
            i.last = None;
            i.run_cancel = Arc::new(AtomicBool::new(false));
            i.run_cancel.clone()
        };
        let me: Arc<Jobs> = self.clone();
        std::thread::spawn(move || {
            let progress = |p: run::Progress| bus.emit(Event::ImportProgress { done: p.done, total: p.total, bytes_done: p.bytes_done, bytes_total: p.bytes_total, name: p.name });
            let result = run::run(&s, &p, &o, &progress, &cancel);
            let mut i = me.inner.lock().unwrap();
            i.running = false;
            match result {
                Ok(out) => {
                    let v: Value = serde_json::to_value(&out).unwrap_or_default();
                    i.last = Some(v.clone());
                    bus.emit(Event::ImportDone { outcome: Some(v), error: None });
                }
                Err(e) => bus.emit(Event::ImportDone { outcome: None, error: Some(format!("{e:#}")) }),
            }
        });
        Ok(())
    }

    pub fn cancel(&self) {
        let i = self.inner.lock().unwrap();
        i.scan_cancel.store(true, Ordering::Relaxed);
        i.run_cancel.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> Value {
        let i = self.inner.lock().unwrap();
        json!({ "scanning": i.scanning, "running": i.running, "summary": i.scan.as_ref().map(|s| summary(s)), "last": i.last })
    }
}

/// Eject a card that `scan::sources` listed.
pub fn eject(path: &Path) -> Result<()> {
    let p: String = path.to_string_lossy().into_owned();
    if !scan::sources().iter().any(|s| s.path == p) {
        bail!("{p} is not a card");
    }
    let out = std::process::Command::new("/usr/sbin/diskutil").args(["eject", &p]).output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}
