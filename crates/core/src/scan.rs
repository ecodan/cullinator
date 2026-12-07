//! Finds the photos in a folder tree, groups a raw with its same-named JPEG or HEIF, and notices
//! a Live Photo's motion: a video with the photo's name beside it.
use crate::formats::{self, Family};
use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, PartialEq)]
pub struct Scanned {
    pub rel_path: String,
    pub name: String,
    pub folder: String,
    pub kind: String,
    pub size: u64,
    pub mtime: u64,
    pub paired: Option<String>,
    /// A Live Photo's motion clip (relative path), when a same-named video sits beside it.
    pub motion: Option<String>,
}

/// Walk `root` recursively. Hidden files and folders (including `.cullinator`) are skipped.
/// With `pair`, a raw and a JPEG or HEIF with the same name in the same folder become one entry.
pub fn scan(root: &Path, pair: bool) -> Vec<Scanned> {
    let mut videos: Vec<String> = Vec::new();
    let mut found: Vec<Scanned> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let ext: String = e.path().extension()?.to_string_lossy().to_lowercase();
            let rel: &Path = e.path().strip_prefix(root).ok()?;
            let rel_path: String = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/");
            if formats::is_motion(&ext) {
                videos.push(rel_path);
                return None;
            }
            let kind: &str = formats::of_ext(&ext).filter(|f| f.cull)?.kind;
            let folder: String = match rel_path.rfind('/') {
                Some(i) => rel_path[..i].to_string(),
                None => String::new(),
            };
            let md = e.metadata().ok()?;
            let mtime: u64 = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            Some(Scanned {
                name: e.file_name().to_string_lossy().into_owned(),
                rel_path,
                folder,
                kind: kind.to_string(),
                size: md.len(),
                mtime,
                paired: None,
                motion: None,
            })
        })
        .collect();
    found.sort_by(|a, b| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()).then(a.rel_path.cmp(&b.rel_path)));
    // Key: folder + lower-cased name without extension.
    let key_of = |rel: &str| -> String {
        let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let stem: &str = name.rsplit_once('.').map(|p| p.0).unwrap_or(name);
        format!("{folder}/{}", stem.to_lowercase())
    };
    let stem_key = |s: &Scanned| -> String { key_of(&s.rel_path) };
    videos.sort();
    let motion_of: HashMap<String, String> = videos.into_iter().rev().map(|v| (key_of(&v), v)).collect();
    // One owner per movie, even when a raw and its JPEG are listed separately: the raw, then a
    // HEIF, then a JPEG (Import's order). Moves take the movie only with its owner.
    let rank = |s: &Scanned| -> u8 { formats::of_ext(s.name.rsplit('.').next().unwrap_or("")).map_or(u8::MAX, |f| f.import_rank) };
    let mut owner: HashMap<String, usize> = HashMap::new();
    for (i, s) in found.iter().enumerate() {
        let k: String = stem_key(s);
        if motion_of.contains_key(&k) && owner.get(&k).map_or(true, |&j| rank(s) < rank(&found[j])) {
            owner.insert(k, i);
        }
    }
    for (k, i) in owner {
        found[i].motion = motion_of.get(&k).cloned();
    }
    if !pair {
        return found;
    }
    let mut raw_at: HashMap<String, usize> = HashMap::new();
    for (i, s) in found.iter().enumerate() {
        if s.kind == "raw" {
            raw_at.entry(stem_key(s)).or_insert(i);
        }
    }
    let mut absorbed: Vec<bool> = vec![false; found.len()];
    for i in 0..found.len() {
        // The raw leads; a finished picture (JPEG, HEIF) of the same frame rides along.
        if formats::of_ext(found[i].name.rsplit('.').next().unwrap_or("")).map_or(true, |f| f.family != Family::Image) {
            continue;
        }
        if let Some(&r) = raw_at.get(&stem_key(&found[i])) {
            if found[r].paired.is_none() {
                found[r].paired = Some(found[i].rel_path.clone());
                absorbed[i] = true;
            }
        }
    }
    found.into_iter().zip(absorbed).filter(|(_, gone)| !gone).map(|(s, _)| s).collect()
}
