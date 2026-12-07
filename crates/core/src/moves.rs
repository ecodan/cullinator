//! Moving photos to another folder: the raw, its paired JPEG and sidecars move together or not
//! at all, nothing is overwritten, and every move is logged so it can be undone.
use crate::events::Event;
use crate::model::Item;
use crate::shoot::Shoot;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct PhotoMove {
    pub id: u32,
    pub rel_path: String,
    /// Every file that travels with the photo: (from, to), absolute.
    pub files: Vec<(PathBuf, PathBuf)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MovePlan {
    pub dest: PathBuf,
    /// True when the destination is inside the shoot folder (the photos stay in the shoot).
    pub inside: bool,
    pub moves: Vec<PhotoMove>,
    /// Photos left out, with the reason (a name clash, still copying, not found).
    pub clashes: Vec<String>,
}

/// Move one file without overwriting: an exclusive rename, or across disks a copy that is read
/// back and compared before the original is removed.
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<()> {
    crate::import::copy::move_verified(from, to, false)
}

/// Move all files; if any step fails, put back the ones already moved.
pub(crate) fn move_all(files: &[(PathBuf, PathBuf)]) -> Result<()> {
    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for pair in files {
        if let Err(e) = move_file(&pair.0, &pair.1) {
            for (from, to) in done.into_iter().rev() {
                let _ = move_file(to, from);
            }
            return Err(e);
        }
        done.push(pair);
    }
    Ok(())
}

/// The files of a folder as (lower-case name, path), sorted by name.
pub(crate) fn listing(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter_map(|e| Some((e.file_name().to_str()?.to_lowercase(), e.path())))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    v.sort();
    v
}

impl Shoot {
    fn absolute_dest(&self, dest: &str) -> PathBuf {
        let p: PathBuf = PathBuf::from(dest);
        if p.is_absolute() {
            p
        } else {
            self.root.join(p)
        }
    }

    /// What moving these photos to `dest` would do, without doing it.
    pub fn plan_move(&self, ids: &[u32], dest: &str) -> Result<MovePlan> {
        let dest: PathBuf = self.absolute_dest(dest);
        if dest.exists() && !dest.is_dir() {
            bail!("{} is not a folder", dest.display());
        }
        if dest.components().any(|c| c.as_os_str() == "..") {
            bail!("the destination may not contain ..");
        }
        let root: PathBuf = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        // Resolve the existing part of the path so a symlink cannot hide an inside/outside change.
        let mut probe: PathBuf = dest.clone();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        while !probe.exists() {
            let Some(name) = probe.file_name().map(|n| n.to_os_string()) else { break };
            tail.push(name);
            if !probe.pop() {
                break;
            }
        }
        let mut resolved: PathBuf = probe.canonicalize().unwrap_or(probe);
        for t in tail.iter().rev() {
            resolved.push(t);
        }
        let inside: bool = resolved.starts_with(&root);
        let items = self.items.read().unwrap();
        let mut plan: MovePlan = MovePlan { dest: resolved.clone(), inside, moves: Vec::new(), clashes: Vec::new() };
        let mut taken: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        for id in ids {
            let Some(item) = items.get(*id as usize) else {
                plan.clashes.push(format!("no photo with id {id}"));
                continue;
            };
            if item.gone {
                plan.clashes.push(format!("{}: already moved out of this folder", item.name));
                continue;
            }
            if item.pending {
                plan.clashes.push(format!("{}: still being copied", item.name));
                continue;
            }
            let files: Vec<(PathBuf, PathBuf)> = self.files_of(item, &resolved);
            if files.iter().any(|(from, _)| from.parent() == Some(resolved.as_path())) {
                plan.clashes.push(format!("{}: already in that folder", item.name));
                continue;
            }
            let clash: Option<&(PathBuf, PathBuf)> = files.iter().find(|(_, to)| to.exists() || taken.contains(to));
            if let Some((_, to)) = clash {
                plan.clashes.push(format!("{}: {} already exists", item.name, to.display()));
                continue;
            }
            for (_, to) in &files {
                taken.insert(to.clone());
            }
            plan.moves.push(PhotoMove { id: *id, rel_path: item.rel_path.clone(), files });
        }
        Ok(plan)
    }

    /// The photo, its paired JPEG and the sidecars that go with them.
    pub(crate) fn files_of(&self, item: &Item, dest: &Path) -> Vec<(PathBuf, PathBuf)> {
        let main: PathBuf = self.root.join(&item.rel_path);
        let listing: Vec<(String, PathBuf)> = main.parent().map(listing).unwrap_or_default();
        self.files_of_in(item, dest, &listing)
    }

    /// As `files_of`, with the photo's folder already listed (see `listing`): for many photos.
    /// Every file that shares the photo's name travels with it (`a.xmp`, `a.on1`, `a.nef.xmp`,
    /// whatever editor wrote it), except other photos.
    pub(crate) fn files_of_in(&self, item: &Item, dest: &Path, listing: &[(String, PathBuf)]) -> Vec<(PathBuf, PathBuf)> {
        let main: PathBuf = self.root.join(&item.rel_path);
        let mut sources: Vec<PathBuf> = vec![main.clone()];
        if let Some(j) = &item.paired {
            sources.push(self.root.join(j));
        }
        let stem: String = main.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if !stem.is_empty() {
            let prefix: String = format!("{stem}.");
            let start: usize = listing.partition_point(|(n, _)| n.as_str() < prefix.as_str());
            for (name, path) in listing[start..].iter().take_while(|(n, _)| n.starts_with(&prefix)) {
                let ext: &str = name.rsplit('.').next().unwrap_or("");
                let photo: bool = crate::formats::cullable(ext);
                let rest: &str = &name[prefix.len()..];
                let main_name: String = format!("{}.", main.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase());
                // `a.on1` and `a.nef.xmp` belong to `a.nef`; `a.v2.xmp` belongs to another photo.
                let ours: bool = !rest.contains('.') || name.starts_with(&main_name);
                // A Live Photo's movie goes only with the photo that owns it (see `scan`).
                if crate::formats::is_motion(ext) && item.motion.as_deref().map_or(true, |m| self.root.join(m) != *path) {
                    continue;
                }
                if ours && !photo && !sources.contains(path) {
                    sources.push(path.clone());
                }
            }
        }
        sources
            .into_iter()
            .map(|from| {
                let to: PathBuf = dest.join(from.file_name().unwrap_or_default());
                (from, to)
            })
            .collect()
    }

    /// Do the move. Returns the batch number for `undo_move`, the photos moved and those refused.
    pub fn move_items(&self, ids: &[u32], dest: &str) -> Result<(i64, usize, Vec<String>)> {
        let plan: MovePlan = self.plan_move(ids, dest)?;
        if plan.moves.is_empty() {
            return Ok((0, 0, plan.clashes));
        }
        std::fs::create_dir_all(&plan.dest).with_context(|| format!("create {}", plan.dest.display()))?;
        let batch: i64 = self.db.lock().unwrap().next_batch()?;
        let mut moved: usize = 0;
        let mut problems: Vec<String> = plan.clashes.clone();
        let root: PathBuf = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        for m in &plan.moves {
            if let Err(e) = move_all(&m.files) {
                problems.push(format!("{}: {e:#}", m.rel_path));
                continue;
            }
            let new_rel: Option<String> = if plan.inside {
                let main_to: &PathBuf = &m.files[0].1;
                main_to.strip_prefix(&root).ok().map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/"))
            } else {
                None
            };
            self.db.lock().unwrap().record_move(batch, &m.files, &m.rel_path, new_rel.as_deref())?;
            self.update_after_move(m.id, new_rel.as_deref(), &root, &m.files);
            moved += 1;
        }
        self.bus.emit(Event::ItemsChanged);
        Ok((batch, moved, problems))
    }

    /// Point the in-memory entry at its new place (or leave a tombstone), keeping ids stable.
    pub(crate) fn update_after_move(&self, id: u32, new_rel: Option<&str>, root: &Path, files: &[(PathBuf, PathBuf)]) {
        let mut items = self.items.write().unwrap();
        let Some(item) = items.get_mut(id as usize) else { return };
        let old_rel: String = item.rel_path.clone();
        self.analysis.write().unwrap().remove(&old_rel);
        match new_rel {
            Some(rel) => {
                item.rel_path = rel.to_string();
                item.folder = rel.rfind('/').map(|i| rel[..i].to_string()).unwrap_or_default();
                item.paired = item.paired.as_ref().and_then(|_| {
                    files.get(1).and_then(|f| f.1.strip_prefix(root).ok()).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/"))
                });
                // A Live Photo's motion clip went with it (`files_of`); follow it.
                if let Some(m) = item.motion.clone() {
                    item.motion = followed(&m, &self.root, root, files.iter().map(|(a, b)| (a.as_path(), b.as_path())));
                }
            }
            None => {
                // The keep/skip/dump mark does not follow the photo; stars live on in its sidecar.
                item.gone = true;
                item.hidden = false;
                item.mark = crate::model::Mark::None;
                // The saved edit travels with the move record (Undo gives it back).
                item.edit = crate::edit::Edit::default();
                item.edited = false;
                drop(items);
                self.forget_edit(id);
            }
        }
    }

    /// Put a batch back where it came from. Returns how many photos were restored.
    pub fn undo_move(&self, batch: i64) -> Result<usize> {
        let rows = self.db.lock().unwrap().batch_moves(batch)?;
        if rows.is_empty() {
            bail!("nothing to undo for move {batch}");
        }
        let root: PathBuf = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        let mut pairs: Vec<(String, Option<String>)> = Vec::new();
        let mut restored: usize = 0;
        // Rows come newest first; a photo's files are restored together.
        for (from, to, from_rel, to_rel) in &rows {
            move_file(to, from).with_context(|| format!("put back {}", from.display()))?;
            if let Some(fr) = from_rel {
                pairs.push((fr.clone(), to_rel.clone()));
                restored += 1;
                let mut items = self.items.write().unwrap();
                let at = items.iter().position(|i| Some(&i.rel_path) == to_rel.as_ref() || (i.gone && &i.rel_path == fr));
                if let Some(i) = at {
                    let item = &mut items[i];
                    item.rel_path = fr.clone();
                    item.folder = fr.rfind('/').map(|k| fr[..k].to_string()).unwrap_or_default();
                    item.gone = false;
                    let back = || rows.iter().map(|(f, t, _, _)| (t.as_path(), f.as_path()));
                    for rel in [&mut item.paired, &mut item.motion] {
                        if let Some(r) = rel.clone() {
                            if let Some(now) = followed(&r, &self.root, &root, back()) {
                                *rel = Some(now);
                            }
                        }
                    }
                }
            }
        }
        let (back, edits_back) = self.db.lock().unwrap().finish_undo(batch, &pairs)?;
        {
            let mut items = self.items.write().unwrap();
            for (rel, mark, score) in back {
                if let Some(item) = items.iter_mut().find(|i| !i.gone && i.rel_path == rel) {
                    item.mark = mark;
                    item.score = score;
                }
            }
        }
        self.restore_edits(&edits_back);
        self.bus.emit(Event::ItemsChanged);
        Ok(restored)
    }
}

/// Where the file at `rel` (relative to the shoot at `shoot_root`, which canonicalises to `root`)
/// ended up, given the (from, to) of the files moved; `None` if it was not among them or left
/// the shoot.
fn followed<'a>(rel: &str, shoot_root: &Path, root: &Path, moved: impl Iterator<Item = (&'a Path, &'a Path)>) -> Option<String> {
    let (plain, canonical): (PathBuf, PathBuf) = (shoot_root.join(rel), root.join(rel));
    let (_, to) = moved.into_iter().find(|(from, _)| *from == plain || *from == canonical)?;
    let inside: &Path = to.strip_prefix(root).or_else(|_| to.strip_prefix(shoot_root)).ok()?;
    Some(inside.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<String>>().join("/"))
}
