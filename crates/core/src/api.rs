//! The one door into the core. Every front end sends `Request`s and gets JSON back; images
//! come from `Core::image`; changes are announced on the event bus.
use crate::assistant::{config, llm::{GenaiModel, Model}, memory, session::{self, Assistant, Deps}};
use crate::events::{Event, EventBus};
use crate::model::{Filter, Mark, Sort};
use crate::settings::Settings;
use crate::shoot::Shoot;
use crate::{cache, plugins};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, RwLock};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    OpenFolder { path: String },
    /// Re-read the open folder from disk (new files, finished copies).
    Rescan,
    Status,
    /// The manual, compiled in: chapter list, pane topics and the overview video address.
    HelpIndex,
    /// One manual page by id (`03-culling` or `03-culling#compare`).
    HelpPage { id: String },
    HelpSearch { query: String },
    List,
    Query {
        #[serde(default)]
        filter: Filter,
        #[serde(default)]
        sort: Sort,
    },
    /// What local recognition found in one photo (null until it has been analysed).
    Analysis { id: u32 },
    /// Preview or perform a move. `dest` is a folder path (relative paths start at the shoot).
    MoveItems { ids: Vec<u32>, dest: String, #[serde(default)] dry_run: bool },
    UndoMove { batch: i64 },
    AssistantSend { text: String, #[serde(default)] context: Value },
    AssistantCancel,
    AssistantReset,
    /// Apply every waiting proposal of a turn, or one proposal.
    AssistantApply { #[serde(default)] turn: Option<u64>, #[serde(default)] proposal: Option<i64> },
    AssistantUndo { #[serde(default)] turn: Option<u64>, #[serde(default)] proposal: Option<i64> },
    AssistantModels,
    AssistantSetModel { id: String },
    AssistantDismiss { turn: u64 },
    AssistantStatus,
    AssistantTranscript,
    /// Write-only: the key is saved to `agents.json` and never returned.
    AssistantConfigure { provider: String, api_key: String, model: String },
    /// `list`, `add` (with `text`) or `forget` (with `id`).
    AssistantMemory { action: String, #[serde(default)] text: Option<String>, #[serde(default)] id: Option<u32> },
    AssistantProposals,
    /// Mounted cards (volumes with a DCIM folder).
    ImportSources,
    /// Read a source folder in the background; watch `import_scan` and `import_scan_done`.
    ImportScan { source: String },
    /// What an import would do with the scanned source. Writes nothing.
    ImportPlan { options: crate::import::plan::Options, #[serde(default = "default_rows")] limit: usize, #[serde(default)] only: Option<String> },
    /// Do it, in the background; watch `import_progress` and `import_done`.
    ImportRun { options: crate::import::plan::Options },
    ImportCancel,
    ImportStatus,
    /// Eject a card listed by `import_sources`.
    Eject { path: String },
    /// The filing plan for the open folder under these rules. Writes nothing.
    OrganizePlan {
        rules: crate::organize::rules::RuleSet,
        #[serde(default)]
        options: crate::organize::plan::Options,
    },
    /// Run it. `to_file` and `dumps` are the counts of the plan the user confirmed.
    OrganizeRun {
        rules: crate::organize::rules::RuleSet,
        #[serde(default)]
        options: crate::organize::plan::Options,
        to_file: usize,
        dumps: usize,
    },
    OrganizeCancel,
    OrganizeStatus,
    /// Where the rules send one made-up photo (for trying rules out).
    OrganizeTry {
        rules: crate::organize::rules::RuleSet,
        captured: String,
        #[serde(default)]
        camera: String,
        #[serde(default)]
        stars: u8,
        #[serde(default)]
        ext: String,
        #[serde(default)]
        text: String,
    },
    OrganizeTemplates,
    SetHidden { ids: Vec<u32>, hidden: bool },
    SetMark { ids: Vec<u32>, mark: Mark },
    /// A photo's quick edit (the draft if one is on screen), the camera's white balance once
    /// known, and whether tonal edits are possible for it.
    EditGet { id: u32 },
    /// Change the quick edit of photos. A draft is drawn but not saved.
    EditSet { ids: Vec<u32>, change: crate::edit::Partial, #[serde(default)] draft: bool },
    EditReset { ids: Vec<u32> },
    EditUndo,
    EditRedo,
    SetScore { ids: Vec<u32>, score: u8 },
    GetSettings,
    SaveSettings { settings: Settings },
    ListPlugins,
    CacheInfo,
    ClearCache,
    /// Sub-folders of `path` (home folder when omitted), for a folder chooser.
    ListDir {
        #[serde(default)]
        path: Option<String>,
    },
}

fn default_rows() -> usize {
    300
}

pub struct Core {
    shoot: RwLock<Option<Arc<Shoot>>>,
    settings: RwLock<Settings>,
    bus: EventBus,
    assist: Arc<Assistant>,
    import: Arc<crate::import::Jobs>,
    organize: Arc<crate::organize::Jobs>,
    /// A stand-in model (tests); when set, no provider is contacted.
    model_override: std::sync::Mutex<Option<Arc<dyn Model>>>,
    /// The filter of the most recent `query`: what the grid shows, so outside agents can ask for "the photos in scope".
    scope: std::sync::Mutex<(Filter, Sort)>,
}

impl Core {
    pub fn new() -> Arc<Core> {
        Arc::new(Core { shoot: RwLock::new(None), settings: RwLock::new(Settings::load()), bus: EventBus::default(), assist: Arc::new(Assistant::default()), import: Arc::new(crate::import::Jobs::default()), organize: Arc::new(crate::organize::Jobs::default()), model_override: std::sync::Mutex::new(None), scope: std::sync::Mutex::new((Filter::default(), Sort::default())) })
    }

    #[doc(hidden)]
    pub fn set_model_for_tests(&self, model: Arc<dyn Model>) {
        *self.model_override.lock().unwrap() = Some(model);
    }

    fn assistant_deps(&self) -> Result<Deps, String> {
        let shoot: Arc<Shoot> = self.need_shoot()?;
        let (model, prompt): (Arc<dyn Model>, String) = match self.model_override.lock().unwrap().clone() {
            Some(m) => (m, config::load_prompt("assistant", "latest").map_err(|e| format!("{e:#}"))?),
            None if std::env::var("CULLINATOR_FAKE_MODEL").is_ok() => {
                let path: String = std::env::var("CULLINATOR_FAKE_MODEL").unwrap_or_default();
                let m: Arc<dyn Model> = Arc::new(crate::assistant::llm::ScriptModel::from_file(&path).map_err(|e| format!("{e:#}"))?);
                (m, config::load_prompt("assistant", "latest").map_err(|e| format!("{e:#}"))?)
            }
            None => {
                let agent = config::load_agent("assistant").map_err(|e| format!("{e:#}"))?;
                if agent.api_key.is_none() && agent.provider != "ollama" {
                    return Err("The Assistant is not set up yet: add a provider key in Settings.".into());
                }
                (Arc::new(GenaiModel::new(&agent).map_err(|e| format!("{e:#}"))?), agent.prompt.clone())
            }
        };
        let system: String = session::system_prompt(&prompt, &shoot);
        let recent: Vec<String> = self.settings.read().unwrap().recent_folders.clone();
        Ok(Deps { shoot, bus: self.bus.clone(), model, system, recent_folders: recent })
    }

    /// The filter the grid last asked for (everything until a folder has been queried).
    pub fn scope(&self) -> (Filter, Sort) {
        self.scope.lock().unwrap().clone()
    }

    /// Whether outside agents may change things (the person's Settings switch).
    /// Read from the settings file each time, so turning it off in the app stops an agent that
    /// started earlier, and a stale copy in memory is never saved back over the person's choice.
    pub fn agents_may_change(&self) -> bool {
        let on: bool = Settings::load().agents_may_change;
        self.settings.write().unwrap().agents_may_change = on;
        on
    }

    /// The command that starts the person's outside agent, empty when none is set.
    pub fn outside_agent(&self) -> String {
        self.settings.read().unwrap().outside_agent.trim().to_string()
    }

    pub(crate) fn announce(&self, event: Event) {
        self.bus.emit(event);
    }

    /// Keep the rules being worked on, as the Organize screen does when it asks for a plan.
    pub(crate) fn keep_organize_draft(&self, rules: &crate::organize::rules::RuleSet) {
        let mut s = self.settings.write().unwrap();
        if s.organize_draft != *rules {
            s.organize_draft = rules.clone();
            let _ = s.save();
        }
    }

    pub fn subscribe(&self) -> Receiver<Event> {
        self.bus.subscribe()
    }

    pub fn shoot(&self) -> Option<Arc<Shoot>> {
        self.shoot.read().unwrap().clone()
    }

    fn need_shoot(&self) -> Result<Arc<Shoot>, String> {
        self.shoot().ok_or_else(|| "no folder is open".to_string())
    }

    fn open(&self, path: &str) -> Result<Value, String> {
        let root: PathBuf = PathBuf::from(path);
        let (pair, sidecars) = {
            let s = self.settings.read().unwrap();
            (s.pair_raw_jpeg, s.write_sidecars)
        };
        let shoot: Arc<Shoot> = Shoot::open(&root, pair, sidecars, self.bus.clone()).map_err(|e| format!("{e:#}"))?;
        if let Some(old) = self.shoot.write().unwrap().replace(shoot) {
            // Refreshing or switching folders ends the conversation and its unapproved proposals.
            self.assist.cancel_pending(&old);
            self.assist.reset();
            old.close();
        }
        let limit: u64 = {
            let mut s = self.settings.write().unwrap();
            s.remember_folder(path);
            let _ = s.save();
            s.thumb_cache_limit_mb * 1024 * 1024
        };
        std::thread::spawn(move || {
            cache::enforce_limit(limit);
        });
        *self.scope.lock().unwrap() = (Filter::default(), Sort::default());
        self.bus.emit(Event::Opened);
        self.status()
    }

    fn status(&self) -> Result<Value, String> {
        Ok(match self.shoot() {
            None => json!({ "open": false }),
            Some(s) => {
                let (done, total, pending, working) = s.progress();
                json!({
                    "open": true,
                    "root": s.root.to_string_lossy(),
                    "state_location": s.state_location.to_string_lossy(),
                    "done": done, "total": total, "pending": pending, "working": working,
                    "analysis_done": s.analysis_progress().0, "analysis_total": s.analysis_progress().1,
                    "analyzing": s.analyzing(), "analysis_available": crate::analysis::available(),
                })
            }
        })
    }

    pub fn handle(&self, request: Request) -> Result<Value, String> {
        match request {
            Request::OpenFolder { path } => self.open(&path),
            Request::Rescan => {
                let root: String = self.need_shoot()?.root.to_string_lossy().into_owned();
                self.open(&root)
            }
            Request::Status => self.status(),
            Request::HelpIndex => Ok(crate::help::index()),
            Request::HelpPage { id } => crate::help::page(&id),
            Request::HelpSearch { query } => Ok(json!(crate::help::search(&query))),
            Request::List => Ok(json!({ "items": self.need_shoot()?.items() })),
            Request::Query { filter, sort } => {
                *self.scope.lock().unwrap() = (filter.clone(), sort.clone());
                let (ids, counts) = self.need_shoot()?.query(&filter, &sort);
                Ok(json!({ "ids": ids, "counts": counts }))
            }
            Request::Analysis { id } => {
                let shoot: Arc<Shoot> = self.need_shoot()?;
                let a = shoot.analysis_of(id);
                Ok(json!({ "analysis": a, "summary": a.as_ref().map(|a| a.summary()) }))
            }
            Request::MoveItems { ids, dest, dry_run } => {
                let shoot: Arc<Shoot> = self.need_shoot()?;
                if dry_run {
                    let plan = shoot.plan_move(&ids, &dest).map_err(|e| format!("{e:#}"))?;
                    return Ok(json!({ "plan": plan }));
                }
                let (batch, moved, problems) = shoot.move_items(&ids, &dest).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "batch": batch, "moved": moved, "problems": problems }))
            }
            Request::UndoMove { batch } => {
                let restored = self.need_shoot()?.undo_move(batch).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "restored": restored }))
            }
            Request::AssistantSend { text, context } => {
                let command: String = self.outside_agent();
                if !command.is_empty() {
                    let turn: u64 = self.assist.send_outside(self.need_shoot()?, self.bus.clone(), command, text, context).map_err(|e| format!("{e:#}"))?;
                    return Ok(json!({ "turn": turn }));
                }
                let deps: Deps = self.assistant_deps()?;
                let turn: u64 = self.assist.send(deps, text, context).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "turn": turn }))
            }
            Request::AssistantCancel => {
                self.assist.cancel();
                Ok(json!({}))
            }
            Request::AssistantReset => {
                if let Some(s) = self.shoot() {
                    self.assist.cancel_pending(&s);
                }
                self.assist.reset();
                Ok(json!({}))
            }
            Request::AssistantApply { turn, proposal } => {
                let done = self.assist.apply(&self.need_shoot()?, turn, proposal).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "applied": done }))
            }
            Request::AssistantUndo { turn, proposal } => {
                let n = self.assist.undo(&self.need_shoot()?, turn, proposal).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "undone": n }))
            }
            Request::AssistantModels => {
                let (models, current) = config::list_models().map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "models": models, "current": current }))
            }
            Request::AssistantSetModel { id } => {
                config::set_model(&id).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::AssistantDismiss { turn } => {
                self.assist.dismiss(&self.need_shoot()?, turn);
                Ok(json!({}))
            }
            Request::AssistantStatus => {
                let (configured, model) = config::status();
                let outside: String = self.outside_agent();
                let model: String = if outside.is_empty() { model } else { "outside agent".to_string() };
                let configured: bool = configured || !outside.is_empty() || self.model_override.lock().unwrap().is_some() || std::env::var("CULLINATOR_FAKE_MODEL").is_ok();
                Ok(json!({ "configured": configured, "model": model, "busy": self.assist.state.lock().unwrap().busy }))
            }
            Request::AssistantTranscript => {
                let proposals = match self.shoot() {
                    Some(s) => s.load_proposals().map_err(|e| format!("{e:#}"))?,
                    None => Vec::new(),
                };
                Ok(json!({ "transcript": self.assist.transcript(), "proposals": proposals }))
            }
            Request::AssistantConfigure { provider, api_key, model } => {
                config::configure(&provider, &api_key, &model).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::AssistantMemory { action, text, id } => match action.as_str() {
                "list" => Ok(json!({ "memory": memory::list() })),
                "add" => Ok(json!({ "entry": memory::add(text.as_deref().unwrap_or("")).map_err(|e| format!("{e:#}"))? })),
                "forget" => Ok(json!({ "forgot": memory::forget(id.unwrap_or(0)).map_err(|e| format!("{e:#}"))? })),
                other => Err(format!("unknown memory action {other}")),
            },
            Request::AssistantProposals => Ok(json!({ "proposals": self.need_shoot()?.load_proposals().map_err(|e| format!("{e:#}"))? })),
            Request::ImportSources => Ok(json!({ "sources": crate::import::scan::sources() })),
            Request::ImportScan { source } => {
                self.import.start_scan(self.bus.clone(), PathBuf::from(source)).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::ImportPlan { options, limit, only } => self.import.plan(&options, limit, only.as_deref()).map_err(|e| format!("{e:#}")),
            Request::ImportRun { options } => {
                {
                    // What was used is what is offered next time.
                    let mut s = self.settings.write().unwrap();
                    s.import_dest = options.dest.to_string_lossy().into_owned();
                    s.import_also = options.also.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    s.import_pattern = options.pattern.clone();
                    s.import_subfolder = options.subfolder.clone();
                    s.import_text = options.text.clone();
                    s.copyright_creator = options.creator.clone();
                    s.copyright_rights = options.rights.clone();
                    s.import_copy_other = options.copy_other;
                    s.import_verify_source = options.verify_source;
                    s.import_manifest = options.manifest;
                    let _ = s.save();
                }
                self.import.start_run(self.bus.clone(), options).map_err(|e| format!("{e:#}"))?;
                self.bus.emit(Event::SettingsChanged);
                Ok(json!({}))
            }
            Request::ImportCancel => {
                self.import.cancel();
                Ok(json!({}))
            }
            Request::ImportStatus => Ok(self.import.status()),
            Request::OrganizePlan { rules, options } => {
                let shoot = self.need_shoot()?;
                let p = crate::organize::plan::plan(&shoot, &rules, &options);
                {
                    // The rules being worked on are kept so the screen comes back as it was.
                    let mut s = self.settings.write().unwrap();
                    if s.organize_draft != rules {
                        s.organize_draft = rules;
                        let _ = s.save();
                    }
                }
                Ok(crate::organize::plan_json(&p, 500))
            }
            Request::OrganizeRun { rules, options, to_file, dumps } => {
                self.organize.start(self.need_shoot()?, self.bus.clone(), rules, options, (to_file, dumps)).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::OrganizeCancel => {
                self.organize.cancel();
                Ok(json!({}))
            }
            Request::OrganizeStatus => Ok(self.organize.status()),
            Request::OrganizeTry { rules, captured, camera, stars, ext, text } => {
                let c = crate::organize::rules::Candidate { captured: if captured.len() == 16 { format!("{}:00", captured.replace(' ', "T")) } else { captured.replace(' ', "T") }, make: None, model: Some(camera).filter(|m| !m.is_empty()), kind: if ext.is_empty() { "jpeg".into() } else { crate::formats::kind_of(&ext).unwrap_or("raw").into() }, ext, stars };
                Ok(json!({ "decision": crate::organize::rules::decide(&rules, &c, &text), "problems": crate::organize::rules::check(&rules) }))
            }
            Request::OrganizeTemplates => Ok(json!({ "templates": crate::organize::rules::templates().into_iter().map(|(id, rules)| json!({ "id": id, "rules": rules })).collect::<Vec<_>>() })),
            Request::Eject { path } => {
                crate::import::eject(std::path::Path::new(&path)).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::SetHidden { ids, hidden } => {
                self.need_shoot()?.set_hidden(&ids, hidden).map_err(|e| format!("{e:#}"))?;
                Ok(json!({}))
            }
            Request::SetMark { ids, mark } => {
                let warnings: Vec<String> = self.need_shoot()?.set(&ids, Some(mark), None).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::EditGet { id } => self.need_shoot()?.edit_get(id).map_err(|e| format!("{e:#}")),
            Request::EditSet { ids, change, draft } => {
                let warnings: Vec<String> = self.need_shoot()?.edit_set(&ids, &change, draft).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::EditReset { ids } => {
                let warnings: Vec<String> = self.need_shoot()?.edit_reset(&ids).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::EditUndo => {
                let warnings: Vec<String> = self.need_shoot()?.edit_undo().map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::EditRedo => {
                let warnings: Vec<String> = self.need_shoot()?.edit_redo().map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::SetScore { ids, score } => {
                let warnings: Vec<String> = self.need_shoot()?.set(&ids, None, Some(score)).map_err(|e| format!("{e:#}"))?;
                Ok(json!({ "warnings": warnings }))
            }
            Request::GetSettings => Ok(json!({ "settings": *self.settings.read().unwrap() })),
            Request::SaveSettings { settings } => {
                settings.save().map_err(|e| format!("{e:#}"))?;
                if let Some(s) = self.shoot() {
                    s.write_sidecars.store(settings.write_sidecars, Ordering::Relaxed);
                }
                *self.settings.write().unwrap() = settings;
                self.bus.emit(Event::SettingsChanged);
                Ok(json!({}))
            }
            Request::ListPlugins => {
                let enabled: Vec<String> = self.settings.read().unwrap().enabled_plugins.clone();
                Ok(json!({ "plugins": plugins::list(&enabled), "folder": plugins::plugins_dir().to_string_lossy() }))
            }
            Request::CacheInfo => Ok(json!({ "bytes": cache::usage() })),
            Request::ClearCache => {
                cache::clear();
                Ok(json!({}))
            }
            Request::ListDir { path } => {
                let dir: PathBuf = match path {
                    Some(p) if !p.is_empty() => PathBuf::from(p),
                    _ => PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())),
                };
                let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                let mut dirs: Vec<String> = entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| !n.starts_with('.'))
                    .collect();
                dirs.sort_by_key(|n| n.to_lowercase());
                Ok(json!({
                    "path": dir.to_string_lossy(),
                    "parent": dir.parent().map(|p| p.to_string_lossy().into_owned()),
                    "dirs": dirs,
                }))
            }
        }
    }

    /// JPEG bytes for a photo. `kind`: `thumb`, `view` (needs `long`) or `full`.
    pub fn image(&self, kind: &str, id: u32, long: Option<u32>) -> Result<Vec<u8>, String> {
        let shoot: Arc<Shoot> = self.need_shoot()?;
        let result = match kind {
            "thumb" => shoot.thumb(id),
            "view" => shoot.view(id, long.unwrap_or(2560)),
            "full" => shoot.full(id),
            other => return Err(format!("unknown image kind {other}")),
        };
        result.map_err(|e| format!("{e:#}"))
    }

    /// A Live Photo's motion clip, or the part of it an HTTP `Range` header asks for.
    pub fn motion(&self, id: u32, range: Option<&str>) -> Result<crate::clip::Clip, String> {
        let path: std::path::PathBuf = self.need_shoot()?.motion_path(id).map_err(|e| format!("{e:#}"))?;
        crate::clip::read(&path, range).map_err(|e| format!("{e:#}"))
    }

    /// A file from an enabled plugin's folder.
    pub fn plugin_file(&self, id: &str, rel: &str) -> Result<Vec<u8>, String> {
        if !self.settings.read().unwrap().enabled_plugins.iter().any(|p| p == id) {
            return Err(format!("plugin {id} is not enabled"));
        }
        plugins::read_file(id, rel).map_err(|e| format!("{e:#}"))
    }
}
