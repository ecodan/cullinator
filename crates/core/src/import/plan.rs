//! Decides, without writing anything, where every file of an import will go and what is already
//! there. The run executes exactly this plan.
use super::copy::hash_file;
use super::scan::{disk_space, Group, Scan};
use crate::media_time;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    #[default]
    Skip,
    KeepBoth,
    Overwrite,
}

impl Conflict {
    pub fn parse(s: &str) -> Option<Conflict> {
        match s {
            "skip" => Some(Conflict::Skip),
            "keep-both" | "keep_both" => Some(Conflict::KeepBoth),
            "overwrite" => Some(Conflict::Overwrite),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub dest: PathBuf,
    pub also: Option<PathBuf>,
    pub pattern: String,
    pub subfolder: String,
    /// What `{text}` stands for in the pattern and sub-folder pattern.
    pub text: String,
    pub on_conflict: Conflict,
    /// Seconds to add to the capture time, per camera body (`Body::key`).
    pub shifts: HashMap<String, i64>,
    /// Short camera names for `{cam}`, by body key or model.
    pub codes: HashMap<String, String>,
    pub creator: String,
    pub rights: String,
    pub description: String,
    pub keywords: Vec<String>,
    /// Copy files that are not photos or video, unrenamed, into `_card files`.
    pub copy_other: bool,
    pub verify_source: bool,
    pub manifest: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            dest: PathBuf::new(),
            also: None,
            pattern: DEFAULT_PATTERN.to_string(),
            subfolder: String::new(),
            text: String::new(),
            on_conflict: Conflict::Skip,
            shifts: HashMap::new(),
            codes: HashMap::new(),
            creator: String::new(),
            rights: String::new(),
            description: String::new(),
            keywords: Vec::new(),
            copy_other: true,
            verify_source: false,
            manifest: false,
        }
    }
}

pub const DEFAULT_PATTERN: &str = "{cam}_{date}_{time}";
const VARIABLES: &[&str] = &["cam", "camera", "date", "time", "year", "seq", "orig", "text"];
pub const OTHER_FOLDER: &str = "_card files";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    New,
    AlreadyThere,
    Conflict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Media,
    Companion,
    Other,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileRow {
    /// Relative to the source.
    pub from: String,
    /// Relative to the destination.
    pub to: String,
    pub status: FileStatus,
    pub role: Role,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub group: usize,
    pub files: Vec<FileRow>,
    /// The media file's status.
    pub status: FileStatus,
    pub flags: Vec<String>,
    /// The shifted capture time the name was made from.
    pub captured: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Counts {
    pub groups: usize,
    pub new: usize,
    pub already_there: usize,
    pub conflicts: usize,
    pub kept_both: usize,
    pub no_capture_time: usize,
    pub other_files: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub rows: Vec<Row>,
    pub other: Vec<FileRow>,
    pub counts: Counts,
    /// Bytes that would be copied.
    pub bytes: u64,
    /// Reasons the import cannot run; empty when it can.
    pub problems: Vec<String>,
}

/// Unknown `{variables}` and unbalanced braces in a pattern.
pub fn check_pattern(pattern: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest: &str = pattern;
    while let Some(a) = rest.find('{') {
        match rest[a..].find('}') {
            Some(z) => {
                let name: &str = &rest[a + 1..a + z];
                if !VARIABLES.contains(&name) {
                    out.push(format!("unknown variable {{{name}}} (use {})", VARIABLES.iter().map(|v| format!("{{{v}}}")).collect::<Vec<String>>().join(" ")));
                }
                rest = &rest[a + z + 1..];
            }
            None => {
                out.push("a { has no matching }".to_string());
                break;
            }
        }
    }
    if rest.contains('}') {
        out.push("a } has no matching {".to_string());
    }
    out
}

/// Characters a file name cannot hold become `-`.
pub fn clean_name(s: &str) -> String {
    let mapped: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let trimmed: &str = mapped.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() { "photo".to_string() } else { trimmed.to_string() }
}

/// First three letters or digits, lower case.
fn short(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).take(3).collect::<String>().to_lowercase()
}

/// A short camera name: `iph` for an iPhone, `nik` for a Nikon.
pub fn cam_code(make: Option<&str>, model: Option<&str>) -> String {
    let apple: bool = make.map(|m| m.to_lowercase().contains("apple")).unwrap_or(false);
    let pick: Option<String> = if apple { model.map(short) } else { make.map(short).or_else(|| model.map(short)) };
    match pick {
        Some(c) if !c.is_empty() => c,
        _ => "cam".to_string(),
    }
}

/// The file name (without extension) for `pattern`. `shifted` is `YYYY-MM-DDTHH:MM:SS`.
pub fn render(pattern: &str, g: &Group, shifted: &str, seq: u32, code: &str) -> String {
    let digits: String = shifted.chars().filter(|c| c.is_ascii_digit()).collect();
    let date: &str = digits.get(0..8).unwrap_or("00000000");
    let time: &str = digits.get(8..14).unwrap_or("000000");
    let orig: &str = Path::new(&g.media.rel).file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
    let mut out: String = String::new();
    let mut rest: &str = pattern;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        let Some(z) = rest[a..].find('}') else { break };
        let value: String = match &rest[a + 1..a + z] {
            "cam" => code.to_string(),
            "camera" => g.info.model.clone().unwrap_or_else(|| "camera".to_string()),
            "date" => date.to_string(),
            "time" => time.to_string(),
            "year" => date[..4].to_string(),
            "seq" => format!("{seq:04}"),
            "orig" => orig.to_string(),
            _ => String::new(),
        };
        out.push_str(&clean_name(&value));
        rest = &rest[a + z + 1..];
    }
    out.push_str(rest);
    clean_name(&out)
}

/// What follows the photo's own name in a companion's file name, lower case: `.xmp`, `.nef.xmp`.
fn suffix_of(media_rel: &str, file_rel: &str) -> String {
    let mname: &str = media_rel.rsplit('/').next().unwrap_or(media_rel);
    let fname: &str = file_rel.rsplit('/').next().unwrap_or(file_rel);
    let stem: &str = mname.rsplit_once('.').map(|p| p.0).unwrap_or(mname);
    let n: usize = stem.chars().count();
    let head: String = fname.chars().take(n).collect();
    if head.to_lowercase() == stem.to_lowercase() && fname.chars().count() > n {
        fname.chars().skip(n).collect::<String>().to_lowercase()
    } else {
        format!(".{}", fname.rsplit_once('.').map(|p| p.1).unwrap_or("")).to_lowercase()
    }
}

pub(crate) fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// How the file at `to` compares with the source file.
pub(crate) fn compare(from: &Path, to: &Path, size: u64) -> FileStatus {
    if !exists(to) {
        return FileStatus::New;
    }
    match (std::fs::metadata(to), size) {
        (Ok(m), s) if m.is_file() && m.len() == s => match (hash_file(from), hash_file(to)) {
            (Ok(a), Ok(b)) if a == b => FileStatus::AlreadyThere,
            _ => FileStatus::Conflict,
        },
        _ => FileStatus::Conflict,
    }
}

/// The path with symlinks resolved, even when its tail does not exist yet.
fn resolved(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur: PathBuf = p.to_path_buf();
    loop {
        if let Ok(c) = cur.canonicalize() {
            return tail.iter().rev().fold(c, |acc, t| acc.join(t));
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(|q| q.to_path_buf())) {
            (Some(n), Some(q)) => {
                tail.push(n);
                cur = q;
            }
            _ => return p.to_path_buf(),
        }
    }
}

fn nested(a: &Path, b: &Path) -> bool {
    let (a, b) = (resolved(a), resolved(b));
    a.starts_with(&b) || b.starts_with(&a)
}

/// Every file already in the destination by size, so a photo that is there under another name
/// (an older naming scheme, a hand rename) is recognised without hashing the whole folder.
fn index_dest(dest: &Path) -> HashMap<u64, Vec<PathBuf>> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for e in walkdir::WalkDir::new(dest).into_iter().filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.')).filter_map(|e| e.ok()) {
        if e.file_type().is_file() {
            if let Ok(m) = e.metadata() {
                if m.len() > 0 {
                    by_size.entry(m.len()).or_default().push(e.path().to_path_buf());
                }
            }
        }
    }
    by_size
}

/// A file in the destination with exactly this content, if there is one (checks at most a few
/// candidates of equal size).
fn find_duplicate(index: &HashMap<u64, Vec<PathBuf>>, source: &Path, size: u64, dest: &Path) -> Option<String> {
    let candidates: &Vec<PathBuf> = index.get(&size)?;
    let want: blake3::Hash = hash_file(source).ok()?;
    candidates.iter().take(8).find(|c| hash_file(c).map(|h| h == want).unwrap_or(false)).and_then(|c| c.strip_prefix(dest).ok()).map(|p| p.to_string_lossy().into_owned())
}

/// A name with `_01`, `_02`... before the extension.
fn numbered(rel: &str, n: u32) -> String {
    match rel.rsplit_once('.') {
        Some((a, e)) if !a.is_empty() && !a.ends_with('/') => format!("{a}_{n:02}.{e}"),
        _ => format!("{rel}_{n:02}"),
    }
}

pub fn plan(scan: &Scan, o: &Options) -> Plan {
    let mut plan: Plan = Plan::default();
    plan.problems.extend(check_pattern(&o.pattern));
    plan.problems.extend(check_pattern(&o.subfolder));
    if o.dest.as_os_str().is_empty() {
        plan.problems.push("choose a destination folder".to_string());
    }
    if !plan.problems.is_empty() {
        return plan;
    }
    for d in std::iter::once(&o.dest).chain(o.also.iter()) {
        if nested(&scan.source, d) {
            plan.problems.push(format!("{} and the source folder are inside one another", d.display()));
        }
    }
    if o.also.as_ref() == Some(&o.dest) {
        plan.problems.push("the second destination is the same as the first".to_string());
    }
    if !plan.problems.is_empty() {
        return plan;
    }

    // Names are assigned in capture order so that two runs agree on which burst frame is `_01`.
    let shifted_of = |g: &Group| media_time::shift(&g.info.captured, o.shifts.get(&g.body).copied().unwrap_or(0));
    let mut order: Vec<usize> = (0..scan.groups.len()).collect();
    order.sort_by_cached_key(|&i| {
        let g: &Group = &scan.groups[i];
        (shifted_of(g), g.info.subsec_ms, g.media.rel.to_lowercase())
    });

    let mut used: HashSet<String> = HashSet::new();
    let index: HashMap<u64, Vec<PathBuf>> = if o.dest.is_dir() { index_dest(&o.dest) } else { HashMap::new() };
    let mut rows: Vec<Row> = Vec::new();
    for (seq0, &gi) in order.iter().enumerate() {
        let g: &Group = &scan.groups[gi];
        let shifted: String = shifted_of(g);
        let code: String = o.codes.get(&g.body).or_else(|| g.info.model.as_ref().and_then(|m| o.codes.get(m))).cloned().unwrap_or_else(|| {
            if g.kind == "video" && g.info.model.is_none() { "vid".to_string() } else { cam_code(g.info.make.as_deref(), g.info.model.as_deref()) }
        });
        let base0: String = render(&o.with_text(&o.pattern), g, &shifted, seq0 as u32 + 1, &code);
        let dir: String = o.subfolder_dir(g, &shifted, seq0 as u32 + 1, &code);
        let prefix: String = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let mut flags: Vec<String> = Vec::new();
        if g.info.from_mtime {
            flags.push("no_capture_time".to_string());
        }
        let files_for = |base: &str| -> Vec<(String, String, Role, u64)> {
            let mut v: Vec<(String, String, Role, u64)> = g.companions.iter().map(|c| (c.rel.clone(), format!("{prefix}{base}{}", suffix_of(&g.media.rel, &c.rel)), Role::Companion, c.size)).collect();
            let ext: String = g.media.rel.rsplit_once('.').map(|p| p.1.to_lowercase()).unwrap_or_default();
            v.push((g.media.rel.clone(), if ext.is_empty() { format!("{prefix}{base}") } else { format!("{prefix}{base}.{ext}") }, Role::Media, g.media.size));
            v
        };
        // Another group of this run already has the name: `_01`, `_02`...
        let mut base: String = base0.clone();
        let mut n: u32 = 0;
        while used.contains(&format!("{prefix}{base}").to_lowercase()) {
            n += 1;
            base = format!("{base0}_{n:02}");
        }
        let build = |base: &str| -> Vec<FileRow> {
            files_for(base).into_iter().map(|(from, to, role, size)| {
                let status: FileStatus = compare(&scan.source.join(&from), &o.dest.join(&to), size);
                FileRow { from, to, status, role, size }
            }).collect()
        };
        let mut files: Vec<FileRow> = build(&base);
        // The same photo may already be in the destination under another name.
        if let Some(m) = files.iter().position(|f| f.role == Role::Media && f.status == FileStatus::New) {
            if let Some(existing) = find_duplicate(&index, &scan.source.join(&files[m].from), files[m].size, &o.dest) {
                // Anything that came with the photo goes beside the copy that is already there.
                let stem: String = existing.rsplit_once('.').map(|p| p.0.to_string()).unwrap_or_else(|| existing.clone());
                let media_rel: String = files[m].from.clone();
                for f in files.iter_mut() {
                    if f.role == Role::Media {
                        f.status = FileStatus::AlreadyThere;
                        f.to = existing.clone();
                        continue;
                    }
                    f.to = format!("{stem}{}", suffix_of(&media_rel, &f.from));
                    f.status = compare(&scan.source.join(&f.from), &o.dest.join(&f.to), f.size);
                    if f.status == FileStatus::New && find_duplicate(&index, &scan.source.join(&f.from), f.size, &o.dest).is_some() {
                        f.status = FileStatus::AlreadyThere;
                    }
                }
                flags.push("already_there_renamed".to_string());
                rows.push(Row { group: gi, files, status: FileStatus::AlreadyThere, flags, captured: shifted });
                continue;
            }
        }
        let media_conflict: bool = files.iter().any(|f| f.role == Role::Media && f.status == FileStatus::Conflict);
        if media_conflict && o.on_conflict == Conflict::KeepBoth {
            // The photo differs from the one already there: keep both under a new name.
            loop {
                n += 1;
                let cand: String = format!("{base0}_{n:02}");
                if used.contains(&format!("{prefix}{cand}").to_lowercase()) {
                    continue;
                }
                let trial: Vec<FileRow> = build(&cand);
                if trial.iter().all(|f| f.status == FileStatus::New) {
                    base = cand;
                    files = trial;
                    flags.push("kept_both".to_string());
                    break;
                }
            }
        }
        used.insert(format!("{prefix}{base}").to_lowercase());
        if o.on_conflict == Conflict::KeepBoth && !media_conflict && files.iter().any(|f| f.status == FileStatus::Conflict) {
            flags.push("sidecar_exists".to_string());
        }
        let status: FileStatus = files.iter().find(|f| f.role == Role::Media).map(|f| f.status).unwrap_or(FileStatus::New);
        rows.push(Row { group: gi, files, status, flags, captured: shifted });
    }

    let mut other: Vec<FileRow> = Vec::new();
    if o.copy_other {
        let src_name: String = clean_name(&scan.source.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "source".to_string()));
        for f in &scan.other {
            let mut to: String = format!("{OTHER_FOLDER}/{src_name}/{}", f.rel);
            let mut status: FileStatus = compare(&scan.source.join(&f.rel), &o.dest.join(&to), f.size);
            if status == FileStatus::Conflict && o.on_conflict == Conflict::KeepBoth {
                let mut n: u32 = 1;
                loop {
                    let cand: String = numbered(&to, n);
                    if !exists(&o.dest.join(&cand)) {
                        to = cand;
                        status = FileStatus::New;
                        break;
                    }
                    n += 1;
                }
            }
            other.push(FileRow { from: f.rel.clone(), to, status, role: Role::Other, size: f.size });
        }
    }

    let mut counts: Counts = Counts { groups: rows.len(), other_files: other.len(), ..Counts::default() };
    for r in &rows {
        match r.status {
            FileStatus::New => counts.new += 1,
            FileStatus::AlreadyThere => counts.already_there += 1,
            FileStatus::Conflict => counts.conflicts += 1,
        }
        if r.flags.iter().any(|f| f == "kept_both") {
            counts.kept_both += 1;
        }
        if r.flags.iter().any(|f| f == "no_capture_time") {
            counts.no_capture_time += 1;
        }
    }
    let copied = |f: &&FileRow| f.status == FileStatus::New || (f.status == FileStatus::Conflict && o.on_conflict == Conflict::Overwrite);
    plan.bytes = rows.iter().flat_map(|r| r.files.iter()).chain(other.iter()).filter(copied).map(|f| f.size).sum();
    for d in std::iter::once(&o.dest).chain(o.also.iter()) {
        let (free, _) = disk_space(d);
        let need: u64 = plan.bytes + 64 * 1024 * 1024;
        if free < need {
            plan.problems.push(format!("not enough space on {}: {} MB free, {} MB needed", d.display(), free / 1_000_000, need / 1_000_000));
        }
    }
    plan.rows = rows;
    plan.other = other;
    plan.counts = counts;
    plan
}

impl Options {
    /// `pattern` with `{text}` replaced by the user's text. Braces and `/` in the text become `-`
    /// so the text can never act as a variable or a folder.
    pub fn with_text(&self, pattern: &str) -> String {
        let text: String = self.text.trim().chars().map(|c| if matches!(c, '{' | '}' | '/') { '-' } else { c }).collect();
        pattern.replace("{text}", &text)
    }

    /// The destination sub-folder for one group (`""` for none), made of clean segments.
    fn subfolder_dir(&self, g: &Group, shifted: &str, seq: u32, code: &str) -> String {
        if self.subfolder.trim().is_empty() {
            return String::new();
        }
        render_path(&self.with_text(&self.subfolder), g, shifted, seq, code)
    }
}

fn render_path(pattern: &str, g: &Group, shifted: &str, seq: u32, code: &str) -> String {
    pattern.split('/').map(|seg| render(seg, g, shifted, seq, code)).filter(|s| !s.is_empty() && s != "photo").collect::<Vec<String>>().join("/")
}
