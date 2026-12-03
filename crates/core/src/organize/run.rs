//! Carry out a filing plan: move keepers (sidecars first, the photo last, whole or not at all),
//! then remove dumps. Every move is logged so it can be undone.
use super::plan::{Options, PhotoPlan, Plan, Status};
use crate::import::copy::{hash_file, move_verified};
use crate::shoot::Shoot;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Outcome {
    pub moved: usize,
    pub already_filed: usize,
    pub kept_both: usize,
    pub overwritten: usize,
    pub skipped: usize,
    pub trashed: usize,
    pub deleted: usize,
    pub failed: Vec<String>,
    /// The number to give `undo` to put the moved photos back (0 when nothing moved).
    pub batch: i64,
    pub cancelled: bool,
    pub root: String,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub name: String,
}

/// Send files to the Trash. `CULLINATOR_TRASH_DIR` redirects to a folder (tests only).
fn to_trash(paths: &[PathBuf]) -> Result<()> {
    if let Some(dir) = std::env::var_os("CULLINATOR_TRASH_DIR") {
        let dir: PathBuf = PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        for p in paths {
            move_verified(p, &dir.join(p.file_name().unwrap_or_default()), false)?;
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx: trash::TrashContext = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete_all(paths).map_err(|e| anyhow::anyhow!("move to the Trash: {e}"))?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        trash::delete_all(paths).map_err(|e| anyhow::anyhow!("move to the Trash: {e}"))
    }
}

fn file_one(m: &PhotoPlan) -> Result<()> {
    let replace: bool = m.status == Status::Overwrite;
    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    // Sidecars and the paired JPEG first, the photo itself last.
    for pair in m.files.iter().rev() {
        if let Some(dir) = pair.1.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        if let Err(e) = move_verified(&pair.0, &pair.1, replace) {
            for (from, to) in done.into_iter().rev() {
                let _ = move_verified(to, from, false);
            }
            return Err(e);
        }
        done.push(pair);
    }
    // A working copy whose twin is in the archive goes only after the two are compared again.
    for (from, twin) in &m.twins {
        if !from.exists() {
            continue;
        }
        if hash_file(from)? != hash_file(twin)? {
            bail!("{} changed since the plan was made", twin.display());
        }
        std::fs::remove_file(from).with_context(|| format!("remove {}", from.display()))?;
    }
    Ok(())
}

pub fn run(shoot: &Shoot, plan: &Plan, _o: &Options, progress: &dyn Fn(Progress), cancel: &AtomicBool) -> Result<Outcome> {
    if !plan.problems.is_empty() {
        bail!("{}", plan.problems.join("; "));
    }
    let mut out: Outcome = Outcome { root: plan.root.clone(), ..Outcome::default() };
    let mut awake: Option<std::process::Child> = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn().ok();
    let root: PathBuf = shoot.root.canonicalize().unwrap_or_else(|_| shoot.root.clone());
    let total: usize = plan.moves.len() + plan.removals.len();
    let mut done: usize = 0;
    let batch: i64 = shoot.db.lock().unwrap().next_batch()?;
    for m in &plan.moves {
        if cancel.load(Ordering::Relaxed) {
            out.cancelled = true;
            break;
        }
        done += 1;
        progress(Progress { done, total, name: m.name.clone() });
        if m.status == Status::Conflict {
            out.skipped += 1;
            continue;
        }
        match file_one(m) {
            Ok(()) => {
                let rel: String = shoot.items.read().unwrap().get(m.id as usize).map(|i| i.rel_path.clone()).unwrap_or_default();
                if !m.files.is_empty() {
                    shoot.db.lock().unwrap().record_move(batch, &m.files, &rel, None)?;
                    out.batch = batch;
                }
                let all: Vec<(PathBuf, PathBuf)> = m.files.iter().chain(m.twins.iter()).cloned().collect();
                shoot.update_after_move(m.id, None, &root, &all);
                match m.status {
                    Status::AlreadyFiled => out.already_filed += 1,
                    Status::KeptBoth => out.kept_both += 1,
                    Status::Overwrite => out.overwritten += 1,
                    _ => out.moved += 1,
                }
            }
            Err(e) => out.failed.push(format!("{}: {e:#}", m.name)),
        }
    }
    if !out.cancelled {
        for (id, for_good) in &plan.removals {
            if cancel.load(Ordering::Relaxed) {
                out.cancelled = true;
                break;
            }
            let Some(item) = shoot.items.read().unwrap().get(*id as usize).cloned() else { continue };
            done += 1;
            progress(Progress { done, total, name: item.name.clone() });
            let files: Vec<(PathBuf, PathBuf)> = shoot.files_of(&item, Path::new("/"));
            let paths: Vec<PathBuf> = files.iter().map(|f| f.0.clone()).filter(|f| f.exists()).collect();
            let result: Result<()> = if *for_good { paths.iter().try_for_each(|f| std::fs::remove_file(f).with_context(|| format!("delete {}", f.display()))) } else { to_trash(&paths) };
            match result {
                Ok(()) => {
                    shoot.update_after_move(*id, None, &root, &files);
                    if *for_good { out.deleted += 1 } else { out.trashed += 1 }
                }
                Err(e) => out.failed.push(format!("{}: {e:#}", item.name)),
            }
        }
    }
    if let Some(c) = awake.as_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }
    shoot.bus.emit(crate::events::Event::ItemsChanged);
    Ok(out)
}
