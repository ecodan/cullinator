//! Quick edits on an open shoot: drafts, saving (state file and sidecar), undo, and drawing
//! edited photos. Unedited photos take the plain embedded-preview path (`Shoot::*_plain`).
use crate::develop::AsShot;
use crate::edit::{to_handoff, Edit, Partial};
use crate::events::Event;
use crate::imaging;
use crate::preview::{extract_preview, Preview};
use crate::shoot::Shoot;
use crate::{cache, develop, xmp};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// One undoable step: every photo it changed, with its edit before and after.
type Step = Vec<(u32, Edit, Edit)>;

#[derive(Default)]
pub struct EditState {
    /// Unsaved edits shown while a slider moves, by item id.
    drafts: HashMap<u32, Edit>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Why a photo could not be developed (its tone controls are then disabled).
    tone_errors: HashMap<u32, String>,
    as_shot: HashMap<u32, AsShot>,
    /// The last tonal screen render, shown again when a newer draft replaced a request.
    last_view: Option<(u32, Vec<u8>)>,
}

impl Shoot {
    /// The edit on screen: the draft if there is one, else the saved edit.
    pub fn effective_edit(&self, id: u32) -> Edit {
        if let Some(d) = self.edit_state.lock().unwrap().drafts.get(&id) {
            return d.clone();
        }
        self.items.read().unwrap().get(id as usize).map(|i| i.edit.clone()).unwrap_or_default()
    }

    fn camera_orientation(&self, id: u32) -> u16 {
        self.items.read().unwrap().get(id as usize).and_then(|i| i.meta.as_ref().map(|m| m.orientation)).filter(|o| *o != 0).unwrap_or(1)
    }

    fn bump(&self, ids: &[u32]) -> u32 {
        let v: u32 = self.edit_version.fetch_add(1, Ordering::Relaxed) + 1;
        let drafts: Vec<u32> = self.edit_state.lock().unwrap().drafts.keys().copied().collect();
        let mut items = self.items.write().unwrap();
        for id in ids {
            if let Some(item) = items.get_mut(*id as usize) {
                item.edit_version = v;
                item.edited = !item.edit.is_default() || drafts.contains(id);
            }
        }
        v
    }

    pub fn edit_get(&self, id: u32) -> Result<Value> {
        self.locate(id)?;
        let e: Edit = self.effective_edit(id);
        let st = self.edit_state.lock().unwrap();
        let reason: Option<String> = if !develop::available() { Some("tonal edits need macOS Core Image, which is not available here".into()) } else { st.tone_errors.get(&id).cloned() };
        Ok(json!({ "edit": e, "as_shot": st.as_shot.get(&id), "tone": { "ok": reason.is_none(), "reason": reason } }))
    }

    /// Apply `change` to each photo. A draft is only shown; otherwise the edit is saved, written
    /// to the sidecar (when sidecars are on) and becomes one undo step. Returns warnings.
    pub fn edit_set(&self, ids: &[u32], change: &Partial, draft: bool) -> Result<Vec<String>> {
        let mut changes: Vec<(u32, Edit)> = Vec::new();
        for id in ids {
            if self.locate(*id).is_err() {
                continue;
            }
            // A draft is relative to the saved edit, so repeated drafts never accumulate.
            let saved: Edit = self.items.read().unwrap()[*id as usize].edit.clone();
            changes.push((*id, change.apply(&saved)));
        }
        if changes.is_empty() {
            bail!("none of those photos can be edited");
        }
        if draft {
            {
                let mut st = self.edit_state.lock().unwrap();
                for (id, e) in &changes {
                    st.drafts.insert(*id, e.clone());
                }
            }
            let touched: Vec<u32> = changes.iter().map(|c| c.0).collect();
            let version: u32 = self.bump(&touched);
            self.bus.emit(Event::Edited { ids: touched, version, draft: true });
            return Ok(Vec::new());
        }
        self.commit(changes, true)
    }

    pub fn edit_reset(&self, ids: &[u32]) -> Result<Vec<String>> {
        let changes: Vec<(u32, Edit)> = ids.iter().filter(|id| self.locate(**id).is_ok()).map(|id| (*id, Edit::default())).collect();
        self.commit(changes, true)
    }

    pub fn edit_undo(&self) -> Result<Vec<String>> {
        let step: Step = self.edit_state.lock().unwrap().undo.pop().ok_or_else(|| anyhow!("nothing to undo"))?;
        let back: Vec<(u32, Edit)> = step.iter().filter(|s| self.locate(s.0).is_ok()).map(|s| (s.0, s.1.clone())).collect();
        let w = self.commit(back, false)?;
        self.edit_state.lock().unwrap().redo.push(step);
        Ok(w)
    }

    pub fn edit_redo(&self) -> Result<Vec<String>> {
        let step: Step = self.edit_state.lock().unwrap().redo.pop().ok_or_else(|| anyhow!("nothing to redo"))?;
        let again: Vec<(u32, Edit)> = step.iter().filter(|s| self.locate(s.0).is_ok()).map(|s| (s.0, s.2.clone())).collect();
        let w = self.commit(again, false)?;
        self.edit_state.lock().unwrap().undo.push(step);
        Ok(w)
    }

    /// Save edits: memory, state file, sidecars. `record` adds an undo step (and clears redo).
    fn commit(&self, changes: Vec<(u32, Edit)>, record: bool) -> Result<Vec<String>> {
        let mut step: Step = Vec::new();
        let mut rows: Vec<(String, Option<Edit>)> = Vec::new();
        let mut sidecars: Vec<(PathBuf, Edit, Edit, u16)> = Vec::new();
        {
            let mut st = self.edit_state.lock().unwrap();
            for (id, _) in &changes {
                st.drafts.remove(id);
            }
        }
        {
            let mut items = self.items.write().unwrap();
            for (id, e) in &changes {
                let Some(item) = items.get_mut(*id as usize) else { continue };
                if item.edit == *e {
                    continue;
                }
                step.push((*id, item.edit.clone(), e.clone()));
                item.edit = e.clone();
                rows.push((item.rel_path.clone(), Some(e.clone())));
                let camera: u16 = item.meta.as_ref().map(|m| m.orientation).filter(|o| *o != 0).unwrap_or(1);
                sidecars.push((self.root.join(&item.rel_path), step.last().map(|s| s.1.clone()).unwrap_or_default(), e.clone(), camera));
            }
        }
        self.db.lock().unwrap().set_edits(&rows)?;
        let mut warnings: Vec<String> = Vec::new();
        if self.write_sidecars.load(Ordering::Relaxed) {
            for (path, old, e, camera) in sidecars {
                if let Err(err) = xmp::write_handoff(&path, &to_handoff(&old, camera), &to_handoff(&e, camera)) {
                    warnings.push(format!("{}: the edit is saved here but could not be handed on: {err:#}", path.display()));
                }
            }
        }
        if record && !step.is_empty() {
            let mut st = self.edit_state.lock().unwrap();
            st.undo.push(step);
            st.redo.clear();
        }
        let touched: Vec<u32> = changes.iter().map(|c| c.0).collect();
        let version: u32 = self.bump(&touched);
        self.bus.emit(Event::Edited { ids: touched, version, draft: false });
        Ok(warnings)
    }

    /// A photo left the folder: forget its draft. (Its saved edit travels with the move record.)
    pub(crate) fn forget_edit(&self, id: u32) {
        self.edit_state.lock().unwrap().drafts.remove(&id);
    }

    /// Edits given back by an Undo of a move.
    pub(crate) fn restore_edits(&self, back: &[(String, Edit)]) {
        let ids: Vec<u32> = {
            let mut items = self.items.write().unwrap();
            back.iter()
                .filter_map(|(rel, e)| {
                    let item = items.iter_mut().find(|i| !i.gone && &i.rel_path == rel)?;
                    item.edit = e.clone();
                    Some(item.id)
                })
                .collect()
        };
        if !ids.is_empty() {
            let version: u32 = self.bump(&ids);
            self.bus.emit(Event::Edited { ids, version, draft: false });
        }
    }

    // ---------- drawing ----------

    /// A tonal develop, or `None` (with the reason recorded) when the photo cannot be developed.
    fn develop(&self, id: u32, e: &Edit, long: u32, draft_slot: bool) -> Option<Vec<u8>> {
        // A photo Core Image failed on is not tried again while the folder is open (a hang
        // would otherwise cost the timeout on every picture of it).
        if self.edit_state.lock().unwrap().tone_errors.contains_key(&id) {
            return None;
        }
        let (path, _, _) = self.locate(id).ok()?;
        let camera: u16 = self.camera_orientation(id);
        let result: Result<Option<(Vec<u8>, Option<AsShot>)>> = if draft_slot {
            self.develop.render_latest("view", &path, camera, e, long).map(|o| o.map(|b| (b, None)))
        } else {
            self.develop.render(&path, camera, e, long).map(Some)
        };
        let mut st = self.edit_state.lock().unwrap();
        match result {
            Ok(Some((bytes, as_shot))) => {
                st.tone_errors.remove(&id);
                if let Some(a) = as_shot {
                    st.as_shot.insert(id, a);
                }
                if draft_slot {
                    st.last_view = Some((id, bytes.clone()));
                }
                Some(bytes)
            }
            // A newer draft took over: show the last picture of this photo meanwhile.
            Ok(None) => st.last_view.as_ref().filter(|(i, _)| *i == id).map(|(_, b)| b.clone()),
            Err(err) => {
                st.tone_errors.insert(id, format!("{err:#}"));
                None
            }
        }
    }

    /// The picture geometry-only edits are drawn on, with enough pixels for an edited long side
    /// of `min_long` (0 = all there are).
    fn preview(&self, id: u32, e: &Edit, min_long: u32) -> Result<Preview> {
        let (path, _, _) = self.locate(id)?;
        extract_preview(&path, imaging::source_long(e, min_long))
    }

    pub fn thumb(&self, id: u32) -> Result<Vec<u8>> {
        let e: Edit = self.effective_edit(id);
        if e.is_default() {
            return self.thumb_plain(id);
        }
        let (path, size, mtime) = self.locate(id)?;
        let cached: PathBuf = cache::thumb_path_edited(&path, size, mtime, e.key());
        if let Some(bytes) = cache::read(&cached) {
            return Ok(bytes);
        }
        if e.has_tone() {
            if let Some(b) = self.develop(id, &e, imaging::THUMB_LONG_SIDE, false) {
                let _ = cache::write(&cached, &b);
                return Ok(b);
            }
            // Not developed: show geometry only, and don't cache it as the edited thumbnail.
            return imaging::thumbnail_edited(&self.preview(id, &e, imaging::THUMB_LONG_SIDE)?, &e);
        }
        let bytes: Vec<u8> = imaging::thumbnail_edited(&self.preview(id, &e, imaging::THUMB_LONG_SIDE)?, &e)?;
        let _ = cache::write(&cached, &bytes);
        Ok(bytes)
    }

    pub fn view(&self, id: u32, long: u32) -> Result<Vec<u8>> {
        let e: Edit = self.effective_edit(id);
        if e.is_default() {
            return self.view_plain(id, long);
        }
        let long: u32 = long.clamp(128, 12000);
        if e.has_tone() {
            let drafting: bool = self.edit_state.lock().unwrap().drafts.contains_key(&id);
            if let Some(b) = self.develop(id, &e, long, drafting) {
                return Ok(b);
            }
        }
        imaging::sized_edited(&self.preview(id, &e, long)?, &e, long)
    }

    pub fn full(&self, id: u32) -> Result<Vec<u8>> {
        let e: Edit = self.effective_edit(id);
        if e.is_default() {
            return self.full_plain(id);
        }
        if let Some(b) = e.has_tone().then(|| self.develop(id, &e, 0, false)).flatten() {
            return Ok(b);
        }
        imaging::sized_edited(&self.preview(id, &e, 0)?, &e, u32::MAX / 4)
    }
}
