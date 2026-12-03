//! Executes a plan. One import per destination at a time; every file is copied to a hidden
//! partial name, proven, and only then moved into place.
use super::copy::{copy_verified, hash_file, place, write_verified};
use super::plan::{compare, exists, Conflict, FileRow, FileStatus, Options, Plan, Role};
use super::scan::Scan;
use crate::media_time;
use crate::state::StateDb;
use crate::xmp::{self, Fields};
use anyhow::{bail, Result};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

const PARTIAL: &str = ".cullinator-partial-";

#[derive(Clone, Debug, Default, Serialize)]
pub struct Tally {
    pub imported: u32,
    pub already_there: u32,
    pub skipped: u32,
    pub kept_both: u32,
    pub overwritten: u32,
    /// Files written, of every kind.
    pub files: u32,
    pub bytes: u64,
    pub failed: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Outcome {
    pub main: Tally,
    pub also: Option<Tally>,
    /// Every file is in the destination and proven. Only then is a card safe to erase.
    pub complete: bool,
    pub cancelled: bool,
    pub stopped: Option<String>,
    pub manifest: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub name: String,
}

/// Stops a second import into the same folder. Removed when dropped.
struct Lock(PathBuf);

impl Lock {
    fn acquire(dest: &Path) -> Result<Lock> {
        let dir: PathBuf = dest.join(".cullinator");
        std::fs::create_dir_all(&dir)?;
        let path: PathBuf = dir.join("import.lock");
        for _ in 0..2 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Lock(path));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let pid: i32 = std::fs::read_to_string(&path).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
                    let alive: bool = pid > 0 && (unsafe { libc::kill(pid, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM));
                    if alive {
                        bail!("another import into {} is running", dest.display());
                    }
                    let _ = std::fs::remove_file(&path);
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("could not lock {}", dest.display())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

enum Src<'a> {
    Path(&'a Path),
    Bytes(&'a [u8]),
}

enum Put {
    Placed(PathBuf),
    Replaced(PathBuf),
    Already,
    Skipped,
    Failed(String),
}

impl Put {
    fn written(&self) -> bool {
        matches!(self, Put::Placed(_) | Put::Replaced(_))
    }
}

struct Ctx<'a> {
    o: &'a Options,
    run_id: String,
    n: u32,
    manifest: Vec<(String, String)>,
}

fn clear_partials(dirs: &BTreeSet<PathBuf>) {
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.filter_map(|e| e.ok()) {
                if e.file_name().to_string_lossy().starts_with(PARTIAL) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

impl<'a> Ctx<'a> {
    /// Put one file into `root/to`. `trusted` is the plan's verdict for a file copied as it is
    /// (not for one we generate, and not for a second destination).
    fn put(&mut self, root: &Path, to: &str, src: Src, mtime: Option<SystemTime>, trusted: Option<FileStatus>) -> Put {
        let dest: PathBuf = root.join(to);
        let mut status: FileStatus = match (&src, trusted) {
            (Src::Path(_), Some(FileStatus::AlreadyThere)) => FileStatus::AlreadyThere,
            (Src::Path(_), Some(FileStatus::Conflict)) => FileStatus::Conflict,
            (Src::Path(p), _) => compare(p, &dest, std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)),
            (Src::Bytes(b), _) => {
                if !exists(&dest) {
                    FileStatus::New
                } else if std::fs::metadata(&dest).map(|m| m.len() == b.len() as u64).unwrap_or(false) && hash_file(&dest).map(|h| h == blake3::hash(b)).unwrap_or(false) {
                    FileStatus::AlreadyThere
                } else {
                    FileStatus::Conflict
                }
            }
        };
        // Somebody may have put a file there since the plan was made.
        if status == FileStatus::New && exists(&dest) {
            status = FileStatus::Conflict;
        }
        let replace: bool = match status {
            FileStatus::AlreadyThere => return Put::Already,
            FileStatus::Conflict if self.o.on_conflict == Conflict::Overwrite => true,
            FileStatus::Conflict => return Put::Skipped,
            FileStatus::New => false,
        };
        let parent: &Path = dest.parent().unwrap_or(root);
        if let Err(e) = std::fs::create_dir_all(parent) {
            return Put::Failed(format!("{e}"));
        }
        self.n += 1;
        let partial: PathBuf = parent.join(format!("{PARTIAL}{}-{}", self.run_id, self.n));
        let hash = match &src {
            Src::Path(p) => copy_verified(p, &partial, self.o.verify_source),
            Src::Bytes(b) => write_verified(b, &partial, mtime),
        };
        let hash = match hash {
            Ok(h) => h,
            Err(e) => return Put::Failed(format!("{e:#}")),
        };
        if let Err(e) = place(&partial, &dest, replace) {
            let _ = std::fs::remove_file(&partial);
            return Put::Failed(format!("{e:#}"));
        }
        self.manifest.push((hash.to_hex().to_string(), to.to_string()));
        if replace { Put::Replaced(dest) } else { Put::Placed(dest) }
    }
}

fn tally(t: &mut Tally, r: &Put, media: bool, kept_both: bool, from: &str, size: u64) {
    if r.written() {
        t.files += 1;
        t.bytes += size;
    }
    match r {
        Put::Placed(_) if media => {
            t.imported += 1;
            if kept_both {
                t.kept_both += 1;
            }
        }
        Put::Replaced(_) if media => t.overwritten += 1,
        Put::Already if media => t.already_there += 1,
        Put::Skipped => t.skipped += 1,
        Put::Failed(e) => t.failed.push((from.to_string(), e.clone())),
        _ => {}
    }
}

pub fn run(scan: &Scan, plan: &Plan, o: &Options, progress: &(dyn Fn(Progress) + Sync), cancel: &AtomicBool) -> Result<Outcome> {
    if !plan.problems.is_empty() {
        bail!("{}", plan.problems.join("; "));
    }
    let mut roots: Vec<PathBuf> = vec![o.dest.clone()];
    roots.extend(o.also.iter().cloned());
    for r in &roots {
        std::fs::create_dir_all(r)?;
    }
    let _locks: Vec<Lock> = roots.iter().map(|r| Lock::acquire(r)).collect::<Result<Vec<Lock>>>()?;
    let mut awake: Option<std::process::Child> = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn().ok();

    // Partials left by a run that died: we hold the lock, so nobody else is writing.
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for r in &roots {
        dirs.insert(r.clone());
        for f in plan.rows.iter().flat_map(|r| r.files.iter()).chain(plan.other.iter()) {
            if let Some(p) = r.join(&f.to).parent() {
                dirs.insert(p.to_path_buf());
            }
        }
    }
    clear_partials(&dirs);

    let nanos: u32 = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let mut ctx: Ctx = Ctx { o, run_id: format!("{:x}{:x}", std::process::id(), nanos), n: 0, manifest: Vec::new() };
    let mut out: Outcome = Outcome::default();
    let mut also: Option<Tally> = o.also.as_ref().map(|_| Tally::default());
    let total: usize = plan.rows.iter().map(|r| r.files.len()).sum::<usize>() + plan.other.len();
    let mut done: usize = 0;
    let mut bytes_done: u64 = 0;
    let mut last: Vec<String> = Vec::new();
    let stopped = |out: &mut Outcome| -> bool {
        if cancel.load(Ordering::Relaxed) {
            out.cancelled = true;
            return true;
        }
        if !scan.source.exists() {
            out.stopped = Some("the source went away (was the card removed?)".to_string());
            return true;
        }
        false
    };

    'groups: for row in &plan.rows {
        let g = &scan.groups[row.group];
        let shift: i64 = o.shifts.get(&g.body).copied().unwrap_or(0);
        let nonempty = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        let fields: Fields = Fields {
            captured: (shift != 0).then(|| media_time::shift(&g.info.captured, shift)),
            creator: nonempty(&o.creator),
            rights: nonempty(&o.rights),
            description: nonempty(&o.description),
            keywords: o.keywords.iter().filter_map(|k| nonempty(k)).collect(),
        };
        let ext: String = g.media.rel.rsplit_once('.').map(|p| p.1.to_lowercase()).unwrap_or_default();
        let kept_both: bool = row.flags.iter().any(|f| f == "kept_both");
        // Companions first, the photo last: a photo never shows up without its sidecar.
        let mut ordered: Vec<&FileRow> = row.files.iter().filter(|f| f.role == Role::Companion).collect();
        ordered.extend(row.files.iter().filter(|f| f.role == Role::Media));
        let mut media_placed: Option<(String, Option<SystemTime>, bool)> = None;
        let mut has_xmp: bool = false;
        for f in ordered {
            if stopped(&mut out) {
                break 'groups;
            }
            let from_path: PathBuf = scan.source.join(&f.from);
            let mtime: Option<SystemTime> = std::fs::metadata(&from_path).ok().and_then(|m| m.modified().ok());
            let is_media: bool = f.role == Role::Media;
            let is_xmp: bool = !is_media && f.to.to_lowercase().ends_with(".xmp");
            has_xmp |= is_xmp;
            let mut merged: Option<Vec<u8>> = None;
            if is_xmp && !fields.is_empty() {
                let text: Option<String> = std::fs::read_to_string(&from_path).ok();
                match xmp::merge_fields(text.as_deref(), &fields, &ext) {
                    Ok(t) => merged = Some(t.into_bytes()),
                    Err(e) => out.notes.push(format!("{}: sidecar copied unchanged ({e:#})", f.from)),
                }
            }
            let (src, trusted): (Src, Option<FileStatus>) = match &merged {
                Some(b) => (Src::Bytes(b), None),
                None => (Src::Path(&from_path), Some(f.status)),
            };
            let r: Put = ctx.put(&o.dest, &f.to, src, mtime, trusted);
            tally(&mut out.main, &r, is_media, kept_both, &f.from, f.size);
            if is_media && r.written() {
                last.push(f.to.clone());
                media_placed = Some((f.to.clone(), mtime, matches!(r, Put::Replaced(_))));
            }
            if let (Some(root), Some(t)) = (o.also.as_ref(), also.as_mut()) {
                // Read the card once: the second copy comes from the first, which is proven.
                let r2: Put = match (&merged, &r) {
                    (Some(b), _) => ctx.put(root, &f.to, Src::Bytes(b), mtime, None),
                    (None, Put::Placed(p)) | (None, Put::Replaced(p)) => ctx.put(root, &f.to, Src::Path(p), mtime, None),
                    (None, _) => ctx.put(root, &f.to, Src::Path(&from_path), mtime, None),
                };
                tally(t, &r2, is_media, false, &f.from, f.size);
            }
            done += 1;
            bytes_done += f.size;
            progress(Progress { done, total, bytes_done, bytes_total: plan.bytes, name: f.from.clone() });
        }
        // A photo with no sidecar of its own still gets one when there is something to write.
        if let (Some((to, mtime, replaced)), false, false) = (&media_placed, has_xmp, fields.is_empty()) {
            let side: String = Path::new(to).with_extension("xmp").to_string_lossy().into_owned();
            if let Ok(text) = xmp::merge_fields(None, &fields, &ext) {
                for (i, root) in roots.iter().enumerate() {
                    if exists(&root.join(&side)) && !*replaced {
                        continue;
                    }
                    let r: Put = ctx.put(root, &side, Src::Bytes(text.as_bytes()), *mtime, None);
                    let t: &mut Tally = if i == 0 { &mut out.main } else { also.as_mut().unwrap() };
                    tally(t, &r, false, false, &side, 0);
                }
            }
        }
    }

    if !out.cancelled && out.stopped.is_none() {
        for f in &plan.other {
            if stopped(&mut out) {
                break;
            }
            let from_path: PathBuf = scan.source.join(&f.from);
            let r: Put = ctx.put(&o.dest, &f.to, Src::Path(&from_path), None, Some(f.status));
            tally(&mut out.main, &r, false, false, &f.from, f.size);
            if let (Some(root), Some(t)) = (o.also.as_ref(), also.as_mut()) {
                let r2: Put = match &r {
                    Put::Placed(p) | Put::Replaced(p) => ctx.put(root, &f.to, Src::Path(p), None, None),
                    _ => ctx.put(root, &f.to, Src::Path(&from_path), None, None),
                };
                tally(t, &r2, false, false, &f.from, f.size);
            }
            done += 1;
            bytes_done += f.size;
            progress(Progress { done, total, bytes_done, bytes_total: plan.bytes, name: f.from.clone() });
        }
    }

    clear_partials(&dirs);
    out.complete = !out.cancelled
        && out.stopped.is_none()
        && out.main.failed.is_empty()
        && out.main.skipped == 0
        && also.as_ref().map(|t| t.failed.is_empty() && t.skipped == 0).unwrap_or(true);
    out.also = also;

    if o.manifest && !ctx.manifest.is_empty() {
        let now: i64 = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let stamp: String = media_time::format_epoch(now).replace(['-', ':'], "").replace('T', "-");
        let name: String = format!("import-{stamp}.blake3");
        let text: String = ctx.manifest.iter().map(|(h, p)| format!("{h}  {p}\n")).collect();
        let tmp: PathBuf = o.dest.join(format!("{PARTIAL}{}-manifest", ctx.run_id));
        match write_verified(text.as_bytes(), &tmp, None).and_then(|_| place(&tmp, &o.dest.join(&name), false)) {
            Ok(()) => out.manifest = Some(name),
            Err(e) => out.notes.push(format!("manifest not written: {e:#}")),
        }
    }
    if let Ok(mut db) = StateDb::open_for(&o.dest) {
        let _ = db.set_last_import(&last);
    }
    if let Some(c) = awake.as_mut() {
        let _ = c.kill();
    }
    Ok(out)
}
