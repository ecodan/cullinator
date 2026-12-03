//! The filing plan: where every keeper would go, what would be removed and what stays. Nothing
//! is written here; `run` executes exactly this.
use super::rules::{check_rules, decide_in, Action, Candidate, Lane, Lanes, RuleSet};
use crate::import::plan::{compare, exists, Conflict, FileStatus};
use crate::import::scan::disk_space;
use crate::model::{Item, Mark};
use crate::shoot::Shoot;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dumps {
    #[default]
    Trash,
    Permanent,
    Leave,
    /// Move them into `Options::dumps_folder`.
    Folder,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub on_conflict: Conflict,
    pub dumps: Dumps,
    /// Where dumps go when `dumps` is `Folder`: a full path, or a name beside the folder being organized.
    pub dumps_folder: String,
    /// What `{text}` stands for in folder patterns.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    New,
    /// The same file is already in the archive: nothing to copy, the working copy is removed.
    AlreadyFiled,
    /// A different file has that name and the choice was Skip: left where it is.
    Conflict,
    KeptBoth,
    Overwrite,
}

#[derive(Clone, Debug, Serialize)]
pub struct PhotoPlan {
    pub id: u32,
    pub name: String,
    pub folder: String,
    /// keep, dump, skip or unmarked.
    pub lane: String,
    pub status: Status,
    pub trace: Vec<String>,
    pub bytes: u64,
    /// Files to move: (from, to). The photo itself is first.
    #[serde(skip)]
    pub files: Vec<(PathBuf, PathBuf)>,
    /// Working copies whose identical twin is already in the archive: (from, twin).
    #[serde(skip)]
    pub twins: Vec<(PathBuf, PathBuf)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct FolderPlan {
    /// Folder relative to `root` (empty for the root itself).
    pub folder: String,
    /// The lane's folder this is under (full path).
    pub root: String,
    pub lane: String,
    pub exists: bool,
    pub photos: usize,
    pub bytes: u64,
    pub rules: Vec<String>,
    /// A few photo ids in capture order, the first and the last included.
    pub samples: Vec<u32>,
    pub first: String,
    pub last: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct LanePlan {
    pub action: Action,
    /// The folder as a full path (empty when the lane moves nothing or none is chosen).
    pub folder: String,
    pub photos: usize,
    pub to_file: usize,
    pub remove: usize,
    pub stay: usize,
    pub needs_folder: bool,
}

/// The lanes a rule set means. The older shape (no `lanes`) files keepers by `rules` under
/// `root` and treats dumps as the options say.
pub fn lanes_of(set: &RuleSet, o: &Options) -> Lanes {
    if let Some(l) = &set.lanes {
        return l.clone();
    }
    let keep: Lane = if set.rules.iter().any(|n| !n.off) { Lane { action: Action::Rules, folder: set.root.clone(), rules: set.rules.clone() } } else { Lane::default() };
    let dump: Lane = match o.dumps {
        Dumps::Trash => Lane { action: Action::Trash, ..Lane::default() },
        Dumps::Permanent => Lane { action: Action::Delete, ..Lane::default() },
        Dumps::Leave => Lane::default(),
        Dumps::Folder => Lane { action: Action::Folder, folder: o.dumps_folder.clone(), ..Lane::default() },
    };
    Lanes { keep, dump, skip: Lane::default(), unmarked: Lane::default() }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub root: String,
    pub folders: Vec<FolderPlan>,
    pub moves: Vec<PhotoPlan>,
    pub keepers: usize,
    pub to_file: usize,
    pub already_filed: usize,
    pub conflicts: usize,
    /// Photos to remove: (id, true = delete for good, false = to the Trash).
    #[serde(skip)]
    pub removals: Vec<(u32, bool)>,
    /// How many photos are removed (Trash or deleted).
    pub dumps: usize,
    pub dump_bytes: u64,
    /// One entry per mark: what happens to its photos.
    pub lanes: BTreeMap<String, LanePlan>,
    /// Lanes that move photos but have no folder chosen yet: their photos stay.
    pub needs: Vec<String>,
    /// Skipped and unmarked photos: they stay.
    pub left: usize,
    /// Keepers no rule matched, or a rule said to leave.
    pub no_rule: Vec<String>,
    /// Keepers with no capture time: left in place rather than filed by a guess.
    pub no_time: Vec<String>,
    pub unused_rules: Vec<String>,
    pub same_disk: bool,
    pub needed: u64,
    pub free: u64,
    /// Reasons the plan cannot run; empty when it can.
    pub problems: Vec<String>,
}

fn device(p: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let mut cur: &Path = p;
    loop {
        if let Ok(m) = std::fs::metadata(cur) {
            return Some(m.dev());
        }
        cur = cur.parent()?;
    }
}

/// `rel` under `root`, reusing folders that are already there: same name ignoring case, or for
/// `YYYYMMDD - name` the same year and name whatever its day.
pub fn resolve_folder(root: &Path, rel: &str) -> (PathBuf, bool) {
    let mut cur: PathBuf = root.to_path_buf();
    let mut all: bool = true;
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        let want: String = part.to_lowercase();
        let dated: Option<(&str, String)> = part.split_once(" - ").filter(|(d, _)| d.len() == 8 && d.chars().all(|c| c.is_ascii_digit())).map(|(d, n)| (&d[..4], n.trim().to_lowercase()));
        let mut found: Option<String> = None;
        if all {
            if let Ok(rd) = std::fs::read_dir(&cur) {
                let mut names: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().map(String::from)).collect();
                names.sort();
                found = names.iter().find(|n| n.to_lowercase() == want).cloned().or_else(|| {
                    let (year, name) = dated.as_ref()?;
                    names.iter().find(|n| n.split_once(" - ").map(|(d, m)| d.len() == 8 && d.starts_with(year) && m.trim().to_lowercase() == *name).unwrap_or(false)).cloned()
                });
            }
        }
        match found {
            Some(n) => cur.push(n),
            None => {
                all = false;
                cur.push(part);
            }
        }
    }
    (cur, all)
}

fn candidate(item: &Item) -> Option<Candidate> {
    let meta = item.meta.as_ref()?;
    Some(Candidate {
        captured: meta.captured.clone()?,
        make: meta.make.clone(),
        model: meta.model.clone(),
        ext: item.name.rsplit_once('.').map(|p| p.1.to_lowercase()).unwrap_or_default(),
        kind: item.kind.clone(),
        stars: item.score,
    })
}

/// `name` with `suffix` put after the photo's own stem: `a.nef.xmp` + `_01` = `a_01.nef.xmp`.
fn with_suffix(name: &str, stem: &str, suffix: &str) -> String {
    if name.len() >= stem.len() && name.is_char_boundary(stem.len()) && name[..stem.len()].eq_ignore_ascii_case(stem) {
        format!("{}{}{}", &name[..stem.len()], suffix, &name[stem.len()..])
    } else {
        match name.rsplit_once('.') {
            Some((a, b)) => format!("{a}{suffix}.{b}"),
            None => format!("{name}{suffix}"),
        }
    }
}

/// A lane's folder as a full path, and why it cannot be used (if so).
fn lane_folder(shoot: &Shoot, lane: &Lane) -> (PathBuf, Option<String>) {
    let name: &str = lane.folder.trim();
    let dest: PathBuf = if Path::new(name).is_absolute() { PathBuf::from(name) } else { shoot.root.parent().unwrap_or(&shoot.root).join(name) };
    let here: PathBuf = shoot.root.canonicalize().unwrap_or(shoot.root.clone());
    let real: PathBuf = dest.canonicalize().unwrap_or(dest.clone());
    let problem: Option<String> = if dest.components().any(|c| c.as_os_str() == "..") {
        Some("the folder may not contain ..".to_string())
    } else if dest.starts_with(&shoot.root) || real.starts_with(&here) {
        Some(format!("{} is inside the folder being organized; choose one outside it", dest.display()))
    } else if dest.exists() && !dest.is_dir() {
        Some(format!("{} is not a folder", dest.display()))
    } else if lane.action == Action::Rules && !dest.is_dir() {
        Some(format!("{} is not a folder (is the disk connected?)", dest.display()))
    } else if !dest.exists() && !dest.parent().map_or(false, |d| d.is_dir() && d != Path::new("/Volumes")) {
        // A new folder is made only inside one that exists, and never where a disk should be.
        Some(format!("{} cannot be made: the folder it would be in does not exist (is the disk connected?)", dest.display()))
    } else {
        None
    };
    (dest, problem)
}

pub fn plan(shoot: &Shoot, set: &RuleSet, o: &Options) -> Plan {
    let lanes: Lanes = lanes_of(set, o);
    let mut p: Plan = Plan::default();
    // Each lane's folder (when it moves photos) and whether it can be used.
    let mut roots: BTreeMap<&'static str, PathBuf> = BTreeMap::new();
    for (name, lane) in lanes.all() {
        let mut lp: LanePlan = LanePlan { action: lane.action, ..LanePlan::default() };
        if matches!(lane.action, Action::Folder | Action::Rules) {
            if lane.folder.trim().is_empty() {
                lp.needs_folder = true;
                p.needs.push(name.to_string());
            } else {
                let (dest, problem) = lane_folder(shoot, lane);
                lp.folder = dest.to_string_lossy().to_string();
                if let Some(why) = problem {
                    p.problems.push(format!("{name}: {why}"));
                }
                roots.insert(name, dest);
            }
            if lane.action == Action::Rules {
                p.problems.extend(check_rules(&lane.rules).into_iter().map(|x| format!("{name}: {x}")));
            }
        }
        p.lanes.insert(name.to_string(), lp);
    }
    p.root = roots.get("keep").or_else(|| roots.values().next()).map(|r| r.to_string_lossy().to_string()).unwrap_or_default();

    let items = shoot.items.read().unwrap();
    let mut taken: HashSet<String> = HashSet::new();
    // (lane, full folder path) -> rows of (captured, id, bytes, rule).
    let mut by_folder: BTreeMap<(String, PathBuf), Vec<(String, u32, u64, String)>> = BTreeMap::new();
    let mut folder_exists: BTreeMap<PathBuf, bool> = BTreeMap::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut needed: BTreeMap<PathBuf, u64> = BTreeMap::new();
    let mut listings: std::collections::HashMap<PathBuf, Vec<(String, PathBuf)>> = std::collections::HashMap::new();
    let mut of = |item: &Item, dest: &Path| -> Vec<(PathBuf, PathBuf)> {
        let dir: PathBuf = shoot.root.join(&item.rel_path).parent().map(|d| d.to_path_buf()).unwrap_or_default();
        let l = listings.entry(dir.clone()).or_insert_with(|| crate::moves::listing(&dir));
        shoot.files_of_in(item, dest, l)
    };
    let here: Option<u64> = device(&shoot.root);
    for item in items.iter().filter(|i| !i.gone && !i.pending) {
        let (name, lane): (&'static str, &Lane) = match item.mark {
            Mark::Keep => ("keep", &lanes.keep),
            Mark::Dump => ("dump", &lanes.dump),
            Mark::Skip => ("skip", &lanes.skip),
            Mark::None => ("unmarked", &lanes.unmarked),
        };
        if item.mark == Mark::Keep {
            p.keepers += 1;
        }
        macro_rules! lane_plan {
            () => {
                p.lanes.get_mut(name).unwrap()
            };
        }
        lane_plan!().photos += 1;
        macro_rules! stays {
            () => {{
                lane_plan!().stay += 1;
                p.left += 1;
                continue;
            }};
        }
        let (folder, trace, captured): (String, Vec<String>, String) = match lane.action {
            Action::Leave => stays!(),
            Action::Trash | Action::Delete => {
                p.dumps += 1;
                lane_plan!().remove += 1;
                p.removals.push((item.id, lane.action == Action::Delete));
                p.dump_bytes += of(item, Path::new("/")).iter().filter_map(|(f, _)| std::fs::metadata(f).ok()).map(|m| m.len()).sum::<u64>();
                continue;
            }
            Action::Folder => (String::new(), Vec::new(), item.meta.as_ref().and_then(|m| m.captured.clone()).unwrap_or_default()),
            Action::Rules => {
                let Some(c) = candidate(item) else {
                    p.no_time.push(item.rel_path.clone());
                    stays!()
                };
                let Some(d) = decide_in(&lane.rules, &c, &o.text) else {
                    p.no_rule.push(item.rel_path.clone());
                    stays!()
                };
                used.extend(d.trace.iter().cloned());
                let Some(folder) = d.folder else {
                    p.no_rule.push(item.rel_path.clone());
                    stays!()
                };
                (folder, d.trace, c.captured)
            }
        };
        let Some(root) = roots.get(name) else { stays!() };
        if !p.problems.is_empty() {
            continue;
        }
        let (dir, there) = resolve_folder(root, &folder);
        let shown: String = dir.strip_prefix(root).map(|r| r.to_string_lossy().into_owned()).unwrap_or(folder.clone());
        let stem: String = item.name.rsplit_once('.').map(|x| x.0.to_string()).unwrap_or(item.name.clone());
        let mut files: Vec<(PathBuf, PathBuf)> = of(item, &dir);
        let size = |f: &Path| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
        let bytes: u64 = files.iter().map(|(f, _)| size(f)).sum();
        let state = |from: &Path, to: &Path| -> FileStatus {
            if taken.contains(&to.to_string_lossy().to_lowercase()) {
                FileStatus::Conflict
            } else if there && dir.is_dir() {
                compare(from, to, size(from))
            } else {
                FileStatus::New
            }
        };
        let states: Vec<FileStatus> = files.iter().map(|(f, t)| state(f, t)).collect();
        let clash: bool = states.iter().any(|s| *s == FileStatus::Conflict);
        let mut twins: Vec<(PathBuf, PathBuf)> = Vec::new();
        let status: Status = if clash {
            match o.on_conflict {
                Conflict::Skip => Status::Conflict,
                Conflict::Overwrite => Status::Overwrite,
                Conflict::KeepBoth => {
                    let mut n: u32 = 1;
                    loop {
                        let suffix: String = format!("_{n:02}");
                        let renamed: Vec<PathBuf> = files.iter().map(|(_, t)| dir.join(with_suffix(t.file_name().and_then(|x| x.to_str()).unwrap_or(""), &stem, &suffix))).collect();
                        if renamed.iter().all(|t| !exists(t) && !taken.contains(&t.to_string_lossy().to_lowercase())) || n > 98 {
                            for (f, t) in files.iter_mut().zip(renamed) {
                                f.1 = t;
                            }
                            break;
                        }
                        n += 1;
                    }
                    Status::KeptBoth
                }
            }
        } else {
            let main_there: bool = states[0] == FileStatus::AlreadyThere;
            let mut keep: Vec<(PathBuf, PathBuf)> = Vec::new();
            for (pair, s) in files.drain(..).zip(states.iter()) {
                if *s == FileStatus::AlreadyThere {
                    twins.push(pair);
                } else {
                    keep.push(pair);
                }
            }
            files = keep;
            if main_there { Status::AlreadyFiled } else { Status::New }
        };
        match status {
            Status::Conflict => {
                p.conflicts += 1;
                lane_plan!().stay += 1;
            }
            Status::AlreadyFiled => {
                p.already_filed += 1;
                lane_plan!().to_file += 1;
            }
            _ => {
                p.to_file += 1;
                lane_plan!().to_file += 1;
            }
        }
        if status != Status::Conflict {
            for (_, t) in &files {
                taken.insert(t.to_string_lossy().to_lowercase());
            }
            if device(root) != here {
                let n: u64 = files.iter().map(|(f, _)| size(f)).sum::<u64>();
                p.needed += n;
                *needed.entry(root.clone()).or_default() += n;
            }
            by_folder.entry((name.to_string(), dir.clone())).or_default().push((captured, item.id, bytes, trace.last().cloned().unwrap_or_default()));
            folder_exists.insert(dir.clone(), there && dir.is_dir());
        }
        p.moves.push(PhotoPlan { id: item.id, name: item.name.clone(), folder: shown, lane: name.to_string(), status, trace, bytes, files, twins });
    }
    for ((lane, dir), mut rows) in by_folder {
        rows.sort();
        let n: usize = rows.len();
        let picks: Vec<usize> = if n <= 6 { (0..n).collect() } else { (0..6).map(|i| i * (n - 1) / 5).collect() };
        let mut rules: Vec<String> = rows.iter().map(|r| r.3.clone()).filter(|r| !r.is_empty()).collect();
        rules.sort();
        rules.dedup();
        let root: PathBuf = roots.get(lane.as_str()).cloned().unwrap_or_default();
        p.folders.push(FolderPlan {
            exists: folder_exists.get(&dir).copied().unwrap_or(false),
            photos: n,
            bytes: rows.iter().map(|r| r.2).sum(),
            rules,
            samples: picks.iter().map(|&i| rows[i].1).collect(),
            first: rows[0].0.clone(),
            last: rows[n - 1].0.clone(),
            folder: dir.strip_prefix(&root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default(),
            root: root.to_string_lossy().to_string(),
            lane,
        });
    }
    fn names(nodes: &[super::rules::Node], used: &HashSet<String>, out: &mut Vec<String>) {
        for n in nodes.iter().filter(|n| !n.off) {
            if !used.contains(&n.name) {
                out.push(n.name.clone());
            }
            names(&n.rules, used, out);
        }
    }
    for (_, lane) in lanes.all().iter().filter(|(_, l)| l.action == Action::Rules) {
        names(&lane.rules, &used, &mut p.unused_rules);
    }
    p.same_disk = roots.values().all(|r| device(r) == here);
    p.free = roots.values().map(|r| disk_space(r).0).min().unwrap_or(0);
    if p.problems.is_empty() {
        for (root, n) in &needed {
            if *n > 0 && n + (64 << 20) > disk_space(root).0 {
                p.problems.push(format!("the disk of {} does not have enough free space for these photos", root.display()));
            }
        }
    }
    p
}
