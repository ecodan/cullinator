//! Reads a source (card or folder) once: which files are photos or video, which files belong to
//! which photo, and when and with what each was made. Writes nothing.
use crate::media_time::{self, MediaInfo};
use crate::preview::extension;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

const RAW: &[&str] = &["cr3", "cr2", "crw", "nef", "nrw", "arw", "srf", "sr2", "dng", "raf", "orf", "rw2", "pef", "srw", "3fr", "iiq"];
const JPEG: &[&str] = &["jpg", "jpeg"];
const HEIC: &[&str] = &["heic", "heif", "hif"];
const IMAGE: &[&str] = &["png", "tif", "tiff", "gif", "webp"];
/// Files that travel with a photo and take its name.
const COMPANION: &[&str] = &["xmp", "on1", "onphoto", "aae", "thm", "dop", "pp3", "pp2", "acr", "cos", "lrdata"];
/// Folders whose layout cameras depend on: copied as they are, never renamed.
const PROTECTED: &[&str] = &["private", "avchd", "m4root", "bdmv", "clip", "xdroot", "mp_root", "contents", "misc", "canonmsc"];
const JUNK_NAMES: &[&str] = &[".ds_store", "thumbs.db", "desktop.ini", ".trashes", ".spotlight-v100", ".fseventsd", "system volume information", "$recycle.bin", ".temporaryitems", ".documentrevisions-v100", ".volumeicon.icns"];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SourceFile {
    /// Path relative to the source, `/` separated.
    pub rel: String,
    pub size: u64,
    pub mtime: u64,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub media: SourceFile,
    pub companions: Vec<SourceFile>,
    pub info: MediaInfo,
    /// `raw`, `jpeg`, `heic`, `image` or `video`.
    pub kind: &'static str,
    /// Which camera body: `model|serial`, `model`, or `unknown`.
    pub body: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Body {
    pub key: String,
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub count: usize,
}

#[derive(Clone, Debug)]
pub struct Scan {
    pub source: PathBuf,
    pub groups: Vec<Group>,
    /// Everything else: copied unrenamed under `_card files`.
    pub other: Vec<SourceFile>,
    pub bodies: Vec<Body>,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub path: String,
    pub name: String,
    pub is_card: bool,
    pub free: u64,
    pub total: u64,
}

struct Entry {
    file: SourceFile,
    folder: String,
    stem: String,
    ext: String,
}

fn kind_of(ext: &str) -> Option<(&'static str, u8)> {
    if RAW.contains(&ext) { Some(("raw", 0)) }
    else if HEIC.contains(&ext) { Some(("heic", 1)) }
    else if JPEG.contains(&ext) { Some(("jpeg", 2)) }
    else if IMAGE.contains(&ext) { Some(("image", 3)) }
    else if media_time::is_video(ext) { Some(("video", 4)) }
    else { None }
}

fn is_junk(name: &str) -> bool {
    let l: String = name.to_lowercase();
    name.starts_with("._") || JUNK_NAMES.contains(&l.as_str())
}

/// Mounted volumes that hold a `DCIM` folder.
pub fn sources() -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let Ok(rd) = std::fs::read_dir("/Volumes") else { return out };
    for e in rd.filter_map(|e| e.ok()) {
        let path: PathBuf = e.path();
        if std::fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(true) || !path.join("DCIM").is_dir() {
            continue;
        }
        let (free, total) = disk_space(&path);
        out.push(Source { path: path.to_string_lossy().into_owned(), name: e.file_name().to_string_lossy().into_owned(), is_card: true, free, total });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// (free, total) bytes of the volume holding `path`, or of its nearest existing parent.
pub fn disk_space(path: &Path) -> (u64, u64) {
    use std::os::unix::ffi::OsStrExt;
    let mut p: &Path = path;
    while !p.exists() {
        match p.parent() {
            Some(q) => p = q,
            None => return (0, 0),
        }
    }
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return (0, 0) };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return (0, 0);
    }
    (st.f_bavail as u64 * st.f_frsize as u64, st.f_blocks as u64 * st.f_frsize as u64)
}

fn body_key(info: &MediaInfo) -> String {
    match (&info.model, &info.serial) {
        (Some(m), Some(s)) => format!("{m}|{s}"),
        (Some(m), None) => m.clone(),
        _ => "unknown".to_string(),
    }
}

/// `progress` gets the number of files seen so far; `cancel` stops the scan early (an error).
pub fn scan(source: &Path, progress: &(dyn Fn(usize) + Sync), cancel: &AtomicBool) -> anyhow::Result<Scan> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut other: Vec<SourceFile> = Vec::new();
    for e in walkdir::WalkDir::new(source).follow_links(false).into_iter().filter_entry(|e| e.depth() == 0 || !is_junk(&e.file_name().to_string_lossy())).filter_map(|e| e.ok()) {
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("scan cancelled");
        }
        if !e.file_type().is_file() {
            continue;
        }
        let Ok(rel_p) = e.path().strip_prefix(source) else { continue };
        let rel: String = rel_p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/");
        // The app's own folder and hidden files are not part of a card.
        if rel.split('/').any(|c| c.starts_with('.')) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        let mtime: u64 = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let file: SourceFile = SourceFile { rel: rel.clone(), size: md.len(), mtime };
        let first: String = rel.split('/').next().unwrap_or("").to_lowercase();
        if rel.contains('/') && PROTECTED.contains(&first.as_str()) {
            other.push(file);
            continue;
        }
        let name: String = e.file_name().to_string_lossy().into_owned();
        let (stem, ext): (String, String) = match name.rsplit_once('.') {
            Some((s, x)) => (s.to_lowercase(), x.to_lowercase()),
            None => (name.to_lowercase(), String::new()),
        };
        let folder: String = rel.rsplit_once('/').map(|p| p.0.to_string()).unwrap_or_default();
        entries.push(Entry { file, folder, stem, ext });
        if entries.len() % 50 == 0 {
            progress(entries.len());
        }
    }
    progress(entries.len());

    // One primary per (folder, stem): the most photographic file; its same-named siblings follow it.
    let key = |folder: &str, stem: &str| format!("{}\u{1}{}", folder.to_lowercase(), stem);
    let mut best: HashMap<String, usize> = HashMap::new();
    for (i, en) in entries.iter().enumerate() {
        if let Some((_, rank)) = kind_of(&en.ext) {
            let k: String = key(&en.folder, &en.stem);
            match best.get(&k) {
                Some(&j) if kind_of(&entries[j].ext).map(|x| x.1).unwrap_or(9) <= rank => {}
                _ => { best.insert(k, i); }
            }
        }
    }
    let mut members: HashMap<usize, Vec<SourceFile>> = HashMap::new();
    for (i, en) in entries.iter().enumerate() {
        let k: String = key(&en.folder, &en.stem);
        if best.get(&k) == Some(&i) {
            continue; // a primary
        }
        let target: Option<usize> = if kind_of(&en.ext).is_some() {
            best.get(&k).copied()
        } else if COMPANION.contains(&en.ext.as_str()) {
            // `name.xmp` beside `name.nef`, or `name.nef.xmp`.
            best.get(&k).copied().or_else(|| {
                let (inner, inner_ext) = en.stem.rsplit_once('.')?;
                kind_of(inner_ext)?;
                best.get(&key(&en.folder, inner)).copied()
            })
        } else {
            None
        };
        match target {
            Some(j) => members.entry(j).or_default().push(en.file.clone()),
            None => other.push(en.file.clone()),
        }
    }
    let primaries: Vec<(usize, Vec<SourceFile>)> = {
        let mut v: Vec<(usize, Vec<SourceFile>)> = best.values().map(|&i| (i, members.remove(&i).unwrap_or_default())).collect();
        v.sort_by(|a, b| entries[a.0].file.rel.to_lowercase().cmp(&entries[b.0].file.rel.to_lowercase()));
        v
    };
    let seen: AtomicUsize = AtomicUsize::new(0);
    let groups: Vec<Option<Group>> = primaries
        .par_iter()
        .map(|(i, companions)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let en: &Entry = &entries[*i];
            let sidecar: Option<String> = companions.iter().find(|c| extension(Path::new(&c.rel)) == "xmp").and_then(|c| std::fs::read_to_string(source.join(&c.rel)).ok());
            let info: MediaInfo = media_time::read(&source.join(&en.file.rel), sidecar.as_deref());
            let n: usize = seen.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 25 == 0 {
                progress(n);
            }
            let mut companions: Vec<SourceFile> = companions.clone();
            companions.sort_by(|a, b| a.rel.cmp(&b.rel));
            Some(Group { body: body_key(&info), kind: kind_of(&en.ext).map(|k| k.0).unwrap_or("image"), media: en.file.clone(), companions, info })
        })
        .collect();
    if cancel.load(Ordering::Relaxed) {
        anyhow::bail!("scan cancelled");
    }
    let mut groups: Vec<Group> = groups.into_iter().flatten().collect();
    groups.sort_by(|a, b| a.media.rel.to_lowercase().cmp(&b.media.rel.to_lowercase()));
    other.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut bodies: Vec<Body> = Vec::new();
    for g in &groups {
        match bodies.iter_mut().find(|b| b.key == g.body) {
            Some(b) => b.count += 1,
            None => bodies.push(Body { key: g.body.clone(), make: g.info.make.clone(), model: g.info.model.clone(), serial: g.info.serial.clone(), count: 1 }),
        }
    }
    bodies.sort_by(|a, b| b.count.cmp(&a.count));
    let bytes: u64 = groups.iter().map(|g| g.media.size + g.companions.iter().map(|c| c.size).sum::<u64>()).sum::<u64>() + other.iter().map(|o| o.size).sum::<u64>();
    Ok(Scan { source: source.to_path_buf(), groups, other, bodies, bytes })
}
