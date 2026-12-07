//! One open shoot folder: its items, marks, background thumbnail/metadata work, and images.
use crate::analysis::{self, Analysis};
use crate::events::{Event, EventBus};
use crate::model::{Counts, Filter, Item, Mark, Meta, Sort};
use crate::preview::{extract_preview, with_orientation, Preview};
use crate::state::StateDb;
use crate::{cache, exif, imaging, scan, xmp};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub struct Shoot {
    pub root: PathBuf,
    pub state_location: PathBuf,
    pub(crate) items: RwLock<Vec<Item>>,
    pub(crate) db: Mutex<StateDb>,
    pub(crate) analysis: RwLock<HashMap<String, Analysis>>,
    /// Files of the most recent import into this folder (loaded when the folder is opened).
    last_import: HashSet<String>,
    analysis_total: AtomicUsize,
    analyzing: AtomicBool,
    done: AtomicUsize,
    working: AtomicBool,
    cancel: AtomicBool,
    pub write_sidecars: AtomicBool,
    pair: bool,
    pub(crate) bus: EventBus,
    /// Drafts, undo history and render state of quick edits (see `editing.rs`).
    pub(crate) edit_state: Mutex<crate::editing::EditState>,
    pub(crate) develop: crate::develop::Developer,
    pub(crate) edit_version: std::sync::atomic::AtomicU32,
}

/// What the worker learned about one file.
struct Processed {
    id: u32,
    meta: Option<Meta>,
    sidecar_rating: Option<u8>,
    /// Rotate and crop found in a sidecar written elsewhere, read once (quick edits).
    sidecar_edit: Option<crate::edit::Edit>,
}

fn new_item(id: u32, s: scan::Scanned) -> Item {
    Item {
        id,
        pending: s.size == 0,
        rel_path: s.rel_path,
        name: s.name,
        folder: s.folder,
        kind: s.kind,
        size: s.size,
        mtime: s.mtime,
        paired: s.paired,
        motion: s.motion,
        mark: Mark::None,
        score: 0,
        hidden: false,
        gone: false,
        meta: None,
        edit: crate::edit::Edit::default(),
        edited: false,
        edit_version: 0,
    }
}

impl Shoot {
    pub fn open(root: &Path, pair: bool, write_sidecars: bool, bus: EventBus) -> Result<Arc<Shoot>> {
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        let db: StateDb = StateDb::open_for(root)?;
        let marks: HashMap<String, (Mark, u8)> = db.load_marks()?;
        let hidden_set: HashSet<String> = db.load_hidden()?;
        let last_import: HashSet<String> = db.load_last_import().unwrap_or_default();
        let metas: HashMap<String, (u64, u64, Meta)> = db.load_meta()?;
        let edits: HashMap<String, crate::edit::Edit> = db.load_edits()?;
        let items: Vec<Item> = scan::scan(root, pair)
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let mut item: Item = new_item(i as u32, s);
                item.hidden = hidden_set.contains(&item.rel_path);
                if let Some((mark, score)) = marks.get(&item.rel_path) {
                    item.mark = *mark;
                    item.score = *score;
                }
                if let Some(e) = edits.get(&item.rel_path) {
                    item.edit = e.clone();
                    item.edited = true;
                }
                if let Some((size, mtime, meta)) = metas.get(&item.rel_path) {
                    if *size == item.size && *mtime == item.mtime {
                        item.meta = Some(meta.clone());
                    }
                }
                item
            })
            .collect();
        let analyses: HashMap<String, Analysis> = db
            .load_analysis()?
            .into_iter()
            .filter(|(path, (size, mtime, _))| items.iter().any(|i| &i.rel_path == path && i.size == *size && i.mtime == *mtime))
            .map(|(path, (_, _, a))| (path, a))
            .collect();
        let shoot: Arc<Shoot> = Arc::new(Shoot {
            analysis: RwLock::new(analyses),
            last_import,
            analysis_total: AtomicUsize::new(0),
            analyzing: AtomicBool::new(true),
            root: root.to_path_buf(),
            state_location: db.location.clone(),
            items: RwLock::new(items),
            db: Mutex::new(db),
            done: AtomicUsize::new(0),
            working: AtomicBool::new(true),
            cancel: AtomicBool::new(false),
            write_sidecars: AtomicBool::new(write_sidecars),
            pair,
            bus,
            edit_state: Mutex::new(crate::editing::EditState::default()),
            develop: crate::develop::Developer::new(),
            edit_version: std::sync::atomic::AtomicU32::new(0),
        });
        let worker: Arc<Shoot> = shoot.clone();
        let known_marks: HashSet<String> = marks.into_keys().collect();
        let known_edits: HashSet<String> = edits.into_keys().collect();
        std::thread::spawn(move || worker.run_worker(known_marks, known_edits));
        Ok(shoot)
    }

    /// Stop background work (called when another folder replaces this one).
    pub fn close(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn items(&self) -> Vec<Item> {
        self.items.read().unwrap().clone()
    }

    /// (done, total, pending, working)
    pub fn progress(&self) -> (usize, usize, usize, bool) {
        let items = self.items.read().unwrap();
        let pending: usize = items.iter().filter(|i| i.pending).count();
        (self.done.load(Ordering::Relaxed).min(items.len()), items.len(), pending, self.working.load(Ordering::Relaxed))
    }

    fn emit_progress(&self) {
        let (done, total, pending, _) = self.progress();
        self.bus.emit(Event::Progress { done, total, pending });
    }

    // ---------- background work ----------

    /// Build the thumbnail and read metadata for one file. Never fails: problems become an
    /// error recorded in the metadata so the UI can show an error tile.
    fn process(&self, id: u32, rel_path: &str, size: u64, mtime: u64, have_meta: bool, read_sidecar: bool, read_edit: bool) -> Processed {
        let path: PathBuf = self.root.join(rel_path);
        let thumb: PathBuf = cache::thumb_path(&path, size, mtime);
        let have_thumb: bool = thumb.exists();
        let mut meta: Option<Meta> = None;
        if !have_thumb || !have_meta {
            match extract_preview(&path, imaging::THUMB_LONG_SIDE) {
                Ok(pv) => {
                    let mut thumb_error: Option<String> = None;
                    if !have_thumb {
                        match imaging::thumbnail(&pv) {
                            Ok(bytes) => {
                                let _ = cache::write(&thumb, &bytes);
                            }
                            Err(e) => thumb_error = Some(format!("{e:#}")),
                        }
                    }
                    if !have_meta || thumb_error.is_some() {
                        let mut m: Meta = exif::read_exif(&path);
                        m.width = pv.width;
                        m.height = pv.height;
                        m.orientation = pv.orientation;
                        m.error = thumb_error;
                        meta = Some(m);
                    }
                }
                Err(e) => meta = Some(Meta { orientation: 1, error: Some(format!("{e:#}")), ..Meta::default() }),
            }
        }
        // The sidecar is read once, when metadata is first gathered: an editor's corrected
        // capture time replaces the camera's, and an existing rating can seed the score.
        let mut sidecar_rating: Option<u8> = None;
        let mut sidecar_edit: Option<crate::edit::Edit> = None;
        if !have_meta {
            if let Ok(text) = std::fs::read_to_string(xmp::sidecar_path(&path)) {
                if read_edit {
                    let camera: u16 = meta.as_ref().map(|m| m.orientation).unwrap_or(1);
                    sidecar_edit = Some(crate::edit::from_handoff(&xmp::read_handoff(&text), camera)).filter(|e| !e.is_default());
                }
                if let (Some(m), Some(captured)) = (meta.as_mut(), xmp::read_captured(&text)) {
                    m.captured = Some(captured);
                }
                if read_sidecar {
                    sidecar_rating = xmp::read_rating(&text);
                }
            }
        }
        Processed { id, meta, sidecar_rating, sidecar_edit }
    }

    /// Apply worker results to memory and the state file.
    fn flush(&self, batch: &mut Vec<Processed>) {
        if batch.is_empty() {
            return;
        }
        let mut meta_rows: Vec<(String, u64, u64, Meta)> = Vec::new();
        let mut mark_rows: Vec<(String, Mark, u8)> = Vec::new();
        let mut edit_rows: Vec<(String, Option<crate::edit::Edit>)> = Vec::new();
        {
            let mut items = self.items.write().unwrap();
            for p in batch.iter() {
                let Some(item) = items.get_mut(p.id as usize) else { continue };
                if let Some(e) = &p.sidecar_edit {
                    if !item.edited {
                        item.edit = e.clone();
                        item.edited = true;
                        item.edit_version = self.edit_version.fetch_add(1, Ordering::Relaxed) + 1;
                        edit_rows.push((item.rel_path.clone(), Some(e.clone())));
                    }
                }
                if let Some(meta) = &p.meta {
                    item.meta = Some(meta.clone());
                    meta_rows.push((item.rel_path.clone(), item.size, item.mtime, meta.clone()));
                }
                // A rating already in the sidecar (from the editor) seeds the score once.
                if let Some(r) = p.sidecar_rating {
                    if r > 0 && item.score == 0 && item.mark == Mark::None {
                        item.score = r;
                        mark_rows.push((item.rel_path.clone(), item.mark, item.score));
                    }
                }
            }
        }
        {
            let mut db = self.db.lock().unwrap();
            if let Err(e) = db.put_meta(&meta_rows).and_then(|_| db.set_marks(&mark_rows)).and_then(|_| db.set_edits(&edit_rows)) {
                eprintln!("cullinator: could not save state: {e:#}");
            }
        }
        self.done.fetch_add(batch.len(), Ordering::Relaxed);
        let changed: bool = !meta_rows.is_empty() || !mark_rows.is_empty() || !edit_rows.is_empty();
        batch.clear();
        self.emit_progress();
        if changed {
            self.bus.emit(Event::ItemsChanged);
        }
    }

    fn run_worker(self: Arc<Self>, known_marks: HashSet<String>, known_edits: HashSet<String>) {
        let work: Vec<(u32, String, u64, u64, bool, bool, bool)> = self
            .items
            .read()
            .unwrap()
            .iter()
            .filter(|i| !i.pending)
            .map(|i| (i.id, i.rel_path.clone(), i.size, i.mtime, i.meta.is_some(), !known_marks.contains(&i.rel_path), !known_edits.contains(&i.rel_path)))
            .collect();
        let (tx, rx) = channel::<Processed>();
        let producer: Arc<Shoot> = self.clone();
        std::thread::spawn(move || {
            use rayon::prelude::*;
            let cpus: usize = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
            // Leave cores free so the UI's own image requests stay quick.
            let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(cpus.saturating_sub(3).max(2)).build() else { return };
            pool.install(|| {
                work.par_iter().for_each_with(tx, |tx: &mut Sender<Processed>, w| {
                    if producer.cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let _ = tx.send(crate::decode::background(|| producer.process(w.0, &w.1, w.2, w.3, w.4, w.5, w.6)));
                });
            });
        });
        let mut batch: Vec<Processed> = Vec::new();
        let mut last_flush: Instant = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(p) => {
                    batch.push(p);
                    if batch.len() >= 200 || last_flush.elapsed() > Duration::from_millis(300) {
                        self.flush(&mut batch);
                        last_flush = Instant::now();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.flush(&mut batch);
                    last_flush = Instant::now();
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.flush(&mut batch);
                    break;
                }
            }
        }
        self.watch_arrivals();
        self.working.store(false, Ordering::Relaxed);
        self.emit_progress();
        self.run_analysis();
        self.analyzing.store(false, Ordering::Relaxed);
        self.emit_analysis();
    }

    fn emit_analysis(&self) {
        let (done, total) = self.analysis_progress();
        self.bus.emit(Event::Analysis { done, total });
    }

    /// (analysed, total) for local recognition.
    pub fn analysis_progress(&self) -> (usize, usize) {
        (self.analysis.read().unwrap().len(), self.analysis_total.load(Ordering::Relaxed))
    }

    /// Short plain description from recognition, or None if the photo is not recognised yet.
    pub fn analysis_summary(&self, rel_path: &str) -> Option<String> {
        self.analysis.read().unwrap().get(rel_path).map(|a| a.summary()).filter(|s| !s.is_empty())
    }

    pub fn save_proposal(&self, p: &crate::assistant::session::Proposal) -> Result<i64> {
        let json: String = serde_json::to_string(p)?;
        let mut db = self.db.lock().unwrap();
        if p.id > 0 {
            db.save_proposal(Some(p.id), &json)
        } else {
            let id: i64 = db.save_proposal(None, &json)?;
            // The stored copy carries its own id.
            let mut with_id = p.clone();
            with_id.id = id;
            db.save_proposal(Some(id), &serde_json::to_string(&with_id)?)?;
            Ok(id)
        }
    }

    pub fn load_proposals(&self) -> Result<Vec<crate::assistant::session::Proposal>> {
        let rows = self.db.lock().unwrap().load_proposals()?;
        Ok(rows.into_iter().filter_map(|(id, json)| serde_json::from_str::<crate::assistant::session::Proposal>(&json).ok().map(|mut p| { p.id = id; p })).collect())
    }

    pub fn analysis_of(&self, id: u32) -> Option<Analysis> {
        let rel: String = self.items.read().unwrap().get(id as usize)?.rel_path.clone();
        self.analysis.read().unwrap().get(&rel).cloned()
    }

    /// Recognise what is in every photo that has not been done yet, from its cached thumbnail,
    /// in batches so results appear (and are saved) as they arrive.
    fn run_analysis(&self) {
        if !analysis::available() || std::env::var("CULLINATOR_NO_ANALYSIS").is_ok() {
            return;
        }
        let todo: Vec<(String, u64, u64, PathBuf)> = {
            let known = self.analysis.read().unwrap();
            self.items
                .read()
                .unwrap()
                .iter()
                .filter(|i| !i.pending && !known.contains_key(&i.rel_path) && i.meta.as_ref().map_or(false, |m| m.error.is_none()))
                .map(|i| (i.rel_path.clone(), i.size, i.mtime, cache::thumb_path(&self.root.join(&i.rel_path), i.size, i.mtime)))
                .filter(|t| analysis::thumb_exists(&t.3))
                .collect()
        };
        let total: usize = self.analysis.read().unwrap().len() + todo.len();
        self.analysis_total.store(total, Ordering::Relaxed);
        for chunk in todo.chunks(48) {
            if self.cancel.load(Ordering::Relaxed) {
                return;
            }
            let jobs: Vec<(String, PathBuf)> = chunk.iter().map(|t| (t.0.clone(), t.3.clone())).collect();
            let results: Vec<(String, Analysis)> = analysis::run(&jobs);
            let mut rows: Vec<(String, u64, u64, Analysis)> = Vec::new();
            for (key, a) in results {
                if let Some(t) = chunk.iter().find(|t| t.0 == key) {
                    rows.push((key, t.1, t.2, a));
                }
            }
            if rows.is_empty() {
                // The helper produced nothing (not allowed to run, say): stop rather than loop.
                return;
            }
            if let Err(e) = self.db.lock().unwrap().put_analysis(&rows) {
                eprintln!("cullinator: could not save recognition results: {e:#}");
            }
            {
                let mut map = self.analysis.write().unwrap();
                for (k, _, _, a) in rows {
                    map.insert(k, a);
                }
            }
            self.emit_analysis();
        }
    }

    pub fn analyzing(&self) -> bool {
        self.analyzing.load(Ordering::Relaxed)
    }

    /// While files are still arriving (zero-byte placeholders from a copy in progress), keep
    /// checking: pick up files once their size settles, and add files that appear.
    fn watch_arrivals(&self) {
        let mut last_size: HashMap<String, u64> = HashMap::new();
        loop {
            if self.cancel.load(Ordering::Relaxed) || !self.items.read().unwrap().iter().any(|i| i.pending) {
                return;
            }
            for _ in 0..10 {
                if self.cancel.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            let scanned: Vec<scan::Scanned> = scan::scan(&self.root, self.pair);
            let mut ready: Vec<(u32, String, u64, u64)> = Vec::new();
            let mut motion_changed: bool = false;
            {
                let mut items = self.items.write().unwrap();
                let index: HashMap<String, usize> = items.iter().enumerate().map(|(i, it)| (it.rel_path.clone(), i)).collect();
                for s in scanned {
                    match index.get(&s.rel_path) {
                        Some(&i) => {
                            if !items[i].pending {
                                // A Live Photo's movie may land after its photo.
                                if items[i].motion != s.motion && !items[i].gone {
                                    items[i].motion = s.motion;
                                    motion_changed = true;
                                }
                                continue;
                            }
                            // Ready once it has content and its size held still for one cycle.
                            let settled: bool = s.size > 0 && last_size.get(&s.rel_path) == Some(&s.size);
                            last_size.insert(s.rel_path.clone(), s.size);
                            if settled {
                                items[i].pending = false;
                                items[i].size = s.size;
                                items[i].mtime = s.mtime;
                                items[i].paired = s.paired;
                                items[i].motion = s.motion;
                                ready.push((items[i].id, s.rel_path, s.size, s.mtime));
                            }
                        }
                        None => {
                            let id: u32 = items.len() as u32;
                            let mut item: Item = new_item(id, s);
                            item.pending = true;
                            items.push(item);
                        }
                    }
                }
            }
            let mut batch: Vec<Processed> = ready.iter().map(|r| crate::decode::background(|| self.process(r.0, &r.1, r.2, r.3, false, true, true))).collect();
            let any: bool = !batch.is_empty() && !motion_changed;
            self.flush(&mut batch);
            if !any {
                self.emit_progress();
                self.bus.emit(Event::ItemsChanged);
            }
        }
    }

    // ---------- queries ----------

    pub fn query(&self, filter: &Filter, sort: &Sort) -> (Vec<u32>, Counts) {
        let items = self.items.read().unwrap();
        let known = self.analysis.read().unwrap();
        let in_scope = |i: &&Item| -> bool {
            if i.gone || i.score < filter.min_score {
                return false;
            }
            match filter.hidden.as_str() {
                "include" => {}
                "only" => {
                    if !i.hidden {
                        return false;
                    }
                }
                _ => {
                    if i.hidden {
                        return false;
                    }
                }
            }
            if filter.last_import && !self.last_import.contains(&i.rel_path) {
                return false;
            }
            if !filter.kinds.is_empty() && !filter.kinds.contains(&i.kind) {
                return false;
            }
            if !filter.cameras.is_empty() {
                match i.meta.as_ref().and_then(|m| m.model.as_ref()) {
                    Some(model) if filter.cameras.contains(model) => {}
                    _ => return false,
                }
            }
            if filter.folder_only {
                if i.folder != filter.folder.as_deref().unwrap_or("") {
                    return false;
                }
            } else if let Some(folder) = &filter.folder {
                if !folder.is_empty() && &i.folder != folder && !i.folder.starts_with(&format!("{folder}/")) {
                    return false;
                }
            }
            if !filter.about.trim().is_empty() {
                match known.get(&i.rel_path) {
                    Some(a) if a.matches(&filter.about) => {}
                    _ => return false,
                }
            }
            true
        };
        let scope: Vec<&Item> = items.iter().filter(in_scope).collect();
        let mut counts: Counts = Counts { all: scope.len(), hidden: items.iter().filter(|i| i.hidden && !i.gone).count(), last_import: items.iter().filter(|i| !i.gone && self.last_import.contains(&i.rel_path)).count(), ..Counts::default() };
        for i in &scope {
            match i.mark {
                Mark::None => counts.unmarked += 1,
                Mark::Keep => counts.keep += 1,
                Mark::Dump => counts.dump += 1,
                Mark::Skip => counts.skip += 1,
            }
        }
        let name = |m: Mark| -> &'static str {
            match m {
                Mark::None => "unmarked",
                Mark::Keep => "keep",
                Mark::Dump => "dump",
                Mark::Skip => "skip",
            }
        };
        let one: Option<&str> = match filter.status.as_str() {
            "" | "all" => None,
            s => Some(s),
        };
        let shown = |i: &&Item| -> bool {
            let m: &str = name(i.mark);
            one.map_or(true, |s| s == m) && (filter.marks.is_empty() || filter.marks.iter().any(|w| w == m))
        };
        let mut picked: Vec<&Item> = scope.into_iter().filter(shown).collect();
        let captured = |i: &Item| -> (bool, String) {
            // Photos with no capture time sort after those that have one.
            match i.meta.as_ref().and_then(|m| m.captured.clone()) {
                Some(c) => (false, c),
                None => (true, String::new()),
            }
        };
        match sort.by.as_str() {
            "name" => picked.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.rel_path.cmp(&b.rel_path))),
            "score" => picked.sort_by(|a, b| b.score.cmp(&a.score).then(captured(a).cmp(&captured(b))).then(a.rel_path.cmp(&b.rel_path))),
            _ => picked.sort_by(|a, b| captured(a).cmp(&captured(b)).then(a.rel_path.cmp(&b.rel_path))),
        }
        let mut ids: Vec<u32> = picked.iter().map(|i| i.id).collect();
        if sort.descending {
            ids.reverse();
        }
        (ids, counts)
    }

    // ---------- hidden ----------

    /// Hide or unhide photos. A hidden photo keeps its mark and score.
    pub fn set_hidden(&self, ids: &[u32], hidden: bool) -> Result<()> {
        let mut rows: Vec<(String, bool)> = Vec::new();
        {
            let mut items = self.items.write().unwrap();
            for id in ids {
                let Some(item) = items.get_mut(*id as usize) else { continue };
                if item.hidden != hidden {
                    item.hidden = hidden;
                    rows.push((item.rel_path.clone(), hidden));
                }
            }
        }
        self.db.lock().unwrap().set_hidden(&rows).context("saving hidden flags")?;
        if !rows.is_empty() {
            self.bus.emit(Event::ItemsChanged);
        }
        Ok(())
    }

    // ---------- marks ----------

    /// Set the mark and/or score on some items. Returns warnings (for example a sidecar that
    /// could not be written); the marks themselves are saved regardless.
    pub fn set(&self, ids: &[u32], mark: Option<Mark>, score: Option<u8>) -> Result<Vec<String>> {
        let mut rows: Vec<(String, Mark, u8)> = Vec::new();
        let mut rating_changes: Vec<(PathBuf, u8)> = Vec::new();
        let mut changed: Vec<u32> = Vec::new();
        {
            let mut items = self.items.write().unwrap();
            for id in ids {
                let Some(item) = items.get_mut(*id as usize) else { continue };
                let before: (Mark, u8) = (item.mark, item.score);
                if let Some(m) = mark {
                    item.mark = m;
                }
                if let Some(s) = score {
                    item.score = s.min(5);
                }
                if (item.mark, item.score) != before {
                    rows.push((item.rel_path.clone(), item.mark, item.score));
                    changed.push(item.id);
                    if item.score != before.1 {
                        rating_changes.push((self.root.join(&item.rel_path), item.score));
                    }
                }
            }
        }
        self.db.lock().unwrap().set_marks(&rows).context("saving marks")?;
        let mut warnings: Vec<String> = Vec::new();
        if self.write_sidecars.load(Ordering::Relaxed) {
            for (path, rating) in rating_changes {
                if let Err(e) = xmp::write_rating(&path, rating) {
                    warnings.push(format!("{}: {e:#}", path.display()));
                }
            }
        }
        if !changed.is_empty() {
            self.bus.emit(Event::MarksChanged { ids: changed });
        }
        Ok(warnings)
    }

    // ---------- images ----------

    pub(crate) fn locate(&self, id: u32) -> Result<(PathBuf, u64, u64)> {
        let items = self.items.read().unwrap();
        let item: &Item = items.get(id as usize).ok_or_else(|| anyhow!("no photo with id {id}"))?;
        if item.gone {
            bail!("{} was moved out of this folder", item.name);
        }
        if item.pending {
            bail!("{} is still being copied", item.name);
        }
        Ok((self.root.join(&item.rel_path), item.size, item.mtime))
    }

    /// Where a Live Photo's motion clip is.
    pub fn motion_path(&self, id: u32) -> Result<PathBuf> {
        let _ = self.locate(id)?;
        let items = self.items.read().unwrap();
        let item: &Item = items.get(id as usize).ok_or_else(|| anyhow!("no photo with id {id}"))?;
        let rel: &str = item.motion.as_deref().ok_or_else(|| anyhow!("{} is not a Live Photo", item.name))?;
        Ok(self.root.join(rel))
    }

    pub(crate) fn thumb_plain(&self, id: u32) -> Result<Vec<u8>> {
        let (path, size, mtime) = self.locate(id)?;
        let cached: PathBuf = cache::thumb_path(&path, size, mtime);
        if let Some(bytes) = cache::read(&cached) {
            return Ok(bytes);
        }
        let pv: Preview = extract_preview(&path, imaging::THUMB_LONG_SIDE)?;
        let bytes: Vec<u8> = imaging::thumbnail(&pv)?;
        let _ = cache::write(&cached, &bytes);
        Ok(bytes)
    }

    /// Screen-sized preview: long side at least `long` pixels, upright.
    pub(crate) fn view_plain(&self, id: u32, long: u32) -> Result<Vec<u8>> {
        let (path, _, _) = self.locate(id)?;
        let long: u32 = long.clamp(128, 12000);
        imaging::sized_preview(&extract_preview(&path, long)?, long)
    }

    /// The whole embedded preview (or, for a photo macOS decodes, the whole photo), for zooming
    /// to 100%.
    pub(crate) fn full_plain(&self, id: u32) -> Result<Vec<u8>> {
        let (path, _, _) = self.locate(id)?;
        let pv: Preview = extract_preview(&path, 0)?;
        // A plain JPEG goes out byte-for-byte (phone JPEGs hold extra images at fixed offsets).
        if crate::formats::of_path(&path).map_or(false, |f| f.kind == "jpeg") || pv.orientation == 1 {
            return Ok(pv.jpeg);
        }
        Ok(with_orientation(&pv.jpeg, pv.orientation))
    }
}
