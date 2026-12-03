//! Finds the photos in a folder tree and groups a raw with its same-named JPEG.
use crate::preview::{JPEG_EXTENSIONS, RAW_EXTENSIONS};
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
}

/// Walk `root` recursively. Hidden files and folders (including `.cullinator`) are skipped.
/// With `pair`, a raw and a JPEG with the same name in the same folder become one entry.
pub fn scan(root: &Path, pair: bool) -> Vec<Scanned> {
    let mut found: Vec<Scanned> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let ext: String = e.path().extension()?.to_string_lossy().to_lowercase();
            let kind: &str = if RAW_EXTENSIONS.contains(&ext.as_str()) {
                "raw"
            } else if JPEG_EXTENSIONS.contains(&ext.as_str()) {
                "jpeg"
            } else {
                return None;
            };
            let rel: &Path = e.path().strip_prefix(root).ok()?;
            let rel_path: String = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/");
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
            })
        })
        .collect();
    found.sort_by(|a, b| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()).then(a.rel_path.cmp(&b.rel_path)));
    if !pair {
        return found;
    }
    // Key: folder + lower-cased name without extension.
    let stem_key = |s: &Scanned| -> String {
        let stem: &str = s.name.rsplit_once('.').map(|p| p.0).unwrap_or(&s.name);
        format!("{}/{}", s.folder, stem.to_lowercase())
    };
    let mut raw_at: HashMap<String, usize> = HashMap::new();
    for (i, s) in found.iter().enumerate() {
        if s.kind == "raw" {
            raw_at.entry(stem_key(s)).or_insert(i);
        }
    }
    let mut absorbed: Vec<bool> = vec![false; found.len()];
    for i in 0..found.len() {
        if found[i].kind != "jpeg" {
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
