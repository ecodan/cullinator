//! A conversation with the Assistant on the open shoot: the turn loop, proposals, Apply and Undo.
use super::llm::{Model, Msg};
use super::tools::{self, Env};
use crate::events::{Event, EventBus};
use crate::model::{Item, Mark};
use crate::shoot::Shoot;
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Marks { mark: Mark },
    Scores { score: u8 },
    Move { dest: String },
}

/// Something the Assistant wants to do to the user's data. Does nothing until applied.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub id: i64,
    pub turn: u64,
    #[serde(flatten)]
    pub kind: Kind,
    /// Photos by path relative to the shoot (ids change when the folder is refreshed).
    pub paths: Vec<String>,
    pub summary: String,
    /// `pending`, `applied`, `undone`, `cancelled` or `failed`.
    pub status: String,
    pub batch: Option<i64>,
    pub prior: Vec<(String, Mark, u8)>,
}

#[derive(Default)]
pub struct State {
    pub history: Vec<Msg>,
    pub results: HashMap<String, Vec<String>>,
    pub next_result: u32,
    /// (turn, ids, hidden): hides done by the Assistant, so Undo can reverse them.
    pub screen_undo: Vec<(u64, Vec<u32>, bool)>,
    pub transcript: Vec<Value>,
    pub turn: u64,
    pub busy: bool,
}

#[derive(Default)]
pub struct Assistant {
    pub state: Mutex<State>,
    pub(super) cancel: AtomicBool,
    /// The person's outside agent (ACP), kept for the whole chat so it remembers it; dropped by New chat.
    pub(super) outside: Mutex<Option<(String, crate::agent::acp::AcpSession)>>,
}

pub struct Deps {
    pub shoot: Arc<Shoot>,
    pub bus: EventBus,
    pub model: Arc<dyn Model>,
    pub system: String,
    pub recent_folders: Vec<String>,
}

const MAX_ROUNDS: usize = 8;

impl Assistant {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Forget the conversation (new folder, or the user pressed New chat).
    pub fn reset(&self) {
        let mut st = self.state.lock().unwrap();
        if !st.busy {
            *st = State { turn: st.turn, ..State::default() };
            *self.outside.lock().unwrap() = None;
        }
    }

    pub fn transcript(&self) -> Vec<Value> {
        self.state.lock().unwrap().transcript.clone()
    }

    /// Start a turn on a background thread. Progress arrives as events; returns the turn id.
    pub fn send(self: &Arc<Self>, deps: Deps, text: String, context: Value) -> Result<u64> {
        let turn: u64 = {
            let mut st = self.state.lock().unwrap();
            if st.busy {
                bail!("the Assistant is still working on your last message");
            }
            st.busy = true;
            st.turn += 1;
            st.turn
        };
        self.cancel.store(false, Ordering::Relaxed);
        let me: Arc<Assistant> = self.clone();
        std::thread::spawn(move || {
            let bus: EventBus = deps.bus.clone();
            let outcome: Result<String> = me.run_turn(&deps, turn, &text, &context);
            me.state.lock().unwrap().busy = false;
            match outcome {
                Ok(final_text) => bus.emit(Event::AssistantDone { turn, text: final_text }),
                Err(e) => bus.emit(Event::AssistantError { turn, message: format!("{e:#}") }),
            }
        });
        Ok(turn)
    }

    fn run_turn(&self, deps: &Deps, turn: u64, text: &str, context: &Value) -> Result<String> {
        let env: Env = Env { shoot: &deps.shoot, state: &self.state, bus: &deps.bus, turn, recent_folders: &deps.recent_folders };
        let screen: String = self.screen_block(&deps.shoot, context);
        {
            let mut st = self.state.lock().unwrap();
            st.history.push(Msg::User(format!("{screen}\n\n{text}")));
            st.transcript.push(json!({ "role": "user", "turn": turn, "text": text }));
        }
        let defs = tools::defs_for(context.get("module").and_then(|v| v.as_str()).unwrap_or("cull"));
        let mut said: Vec<String> = Vec::new();
        for _ in 0..MAX_ROUNDS {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok("Stopped.".into());
            }
            let history: Vec<Msg> = self.state.lock().unwrap().history.clone();
            let reply = deps.model.chat(&deps.system, &history, &defs)?;
            if !reply.text.trim().is_empty() {
                said.push(reply.text.trim().to_string());
                deps.bus.emit(Event::AssistantText { turn, text: reply.text.clone() });
            }
            let mut st = self.state.lock().unwrap();
            st.history.push(Msg::Assistant { text: reply.text.clone(), calls: reply.calls.clone() });
            drop(st);
            if reply.calls.is_empty() {
                let full: String = said.join("\n\n");
                self.state.lock().unwrap().transcript.push(json!({ "role": "assistant", "turn": turn, "text": full }));
                return Ok(full);
            }
            for call in &reply.calls {
                // A tool that is not offered on this screen is refused, whatever the model sends.
                let (summary, content) = if defs.iter().any(|d| d.name == call.name) {
                    tools::run(&env, &call.name, &call.args)
                } else {
                    ("Not available on this screen".to_string(), json!({ "error": format!("there is no tool named {} on this screen; use the tools you were given", call.name) }).to_string())
                };
                deps.bus.emit(Event::AssistantTool { turn, summary: summary.clone() });
                let mut st = self.state.lock().unwrap();
                st.transcript.push(json!({ "role": "tool", "turn": turn, "summary": summary }));
                st.history.push(Msg::Tool { id: call.id.clone(), name: call.name.clone(), content });
            }
        }
        Err(anyhow!("that took too many steps; try a simpler request"))
    }

    /// The `<screen>` block: what the user is looking at, rebuilt every turn. Also saves
    /// `@current`, `@selected` and `@compare` as results the tools can use.
    pub(super) fn screen_block(&self, shoot: &Shoot, context: &Value) -> String {
        let strings = |k: &str| -> Vec<String> { context.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default() };
        let current: Option<String> = context.get("current").and_then(|v| v.as_str()).map(String::from);
        let selected: Vec<String> = strings("selected");
        let compare: Vec<String> = strings("compare");
        {
            let mut st = self.state.lock().unwrap();
            st.results.insert("@current".into(), current.iter().cloned().collect());
            st.results.insert("@selected".into(), selected.clone());
            st.results.insert("@compare".into(), compare.clone());
        }
        let items: Vec<Item> = shoot.items();
        let describe = |p: &str| -> String {
            match items.iter().find(|i| i.rel_path == p) {
                Some(i) => {
                    let m = i.meta.as_ref();
                    let about: String = shoot.analysis_summary(&i.rel_path).map(|a| format!("  recognised: {a}")).unwrap_or_default();
                    format!("{p}  {}  {}  mark: {}  stars: {}{about}", m.and_then(|m| m.captured.clone()).unwrap_or_default(), m.and_then(|m| m.model.clone()).unwrap_or_default(), Mark::as_str(i.mark), i.score)
                }
                None => p.to_string(),
            }
        };
        let mut out: String = format!(
            "<screen>\nmodule: {}   view: {}\n",
            context.get("module").and_then(|v| v.as_str()).unwrap_or("cull"),
            context.get("view").and_then(|v| v.as_str()).unwrap_or("grid")
        );
        if let Some(c) = &current {
            out += &format!("@current: {}\n", describe(c));
        }
        if !compare.is_empty() {
            out += &format!("@compare ({} photos): {}\n", compare.len(), compare.iter().map(|p| describe(p)).collect::<Vec<String>>().join(" | "));
        }
        if !selected.is_empty() {
            out += &format!("@selected: {} photos\n", selected.len());
        }
        if let Some(f) = context.get("filter") {
            out += &format!("filter: {f}\n");
        }
        out += "</screen>";
        out
    }

    // ---------- apply and undo ----------

    /// Apply every pending proposal of `turn` (or the single `proposal`). One click, one step.
    pub fn apply(&self, shoot: &Arc<Shoot>, turn: Option<u64>, proposal: Option<i64>) -> Result<Vec<Proposal>> {
        let mut done: Vec<Proposal> = Vec::new();
        for mut p in shoot.load_proposals()? {
            let wanted: bool = proposal.map_or_else(|| turn == Some(p.turn), |id| id == p.id);
            if !wanted || p.status != "pending" {
                continue;
            }
            let ids: Vec<u32> = ids_by_path(shoot, &p.paths);
            match &p.kind {
                Kind::Marks { mark } => {
                    p.prior = prior_of(shoot, &p.paths);
                    shoot.set(&ids, Some(*mark), None)?;
                    p.status = "applied".into();
                }
                Kind::Scores { score } => {
                    p.prior = prior_of(shoot, &p.paths);
                    shoot.set(&ids, None, Some(*score))?;
                    p.status = "applied".into();
                }
                Kind::Move { dest } => match shoot.move_items(&ids, dest) {
                    Ok((batch, moved, problems)) => {
                        p.batch = Some(batch).filter(|b| *b > 0);
                        p.status = if moved > 0 { "applied".into() } else { "failed".into() };
                        if !problems.is_empty() {
                            p.summary = format!("{} ({} not moved: {})", p.summary, problems.len(), problems.iter().take(2).cloned().collect::<Vec<String>>().join("; "));
                        }
                    }
                    Err(e) => {
                        p.status = "failed".into();
                        p.summary = format!("{}: {e:#}", p.summary);
                    }
                },
            }
            shoot.save_proposal(&p)?;
            done.push(p);
        }
        if done.is_empty() {
            bail!("there is nothing waiting to apply");
        }
        Ok(done)
    }

    /// Put back what an applied turn (or proposal) changed, including hides.
    pub fn undo(&self, shoot: &Arc<Shoot>, turn: Option<u64>, proposal: Option<i64>) -> Result<usize> {
        let mut undone: usize = 0;
        let mut all: Vec<Proposal> = shoot.load_proposals()?;
        all.reverse();
        for mut p in all {
            let wanted: bool = proposal.map_or_else(|| turn == Some(p.turn), |id| id == p.id);
            if !wanted || p.status != "applied" {
                continue;
            }
            match &p.kind {
                Kind::Move { .. } => {
                    if let Some(b) = p.batch {
                        shoot.undo_move(b)?;
                    }
                }
                _ => {
                    for (path, mark, score) in &p.prior {
                        let ids: Vec<u32> = ids_by_path(shoot, std::slice::from_ref(path));
                        shoot.set(&ids, Some(*mark), Some(*score))?;
                    }
                }
            }
            p.status = "undone".into();
            shoot.save_proposal(&p)?;
            undone += 1;
        }
        if let Some(t) = turn {
            let mut st = self.state.lock().unwrap();
            let hides: Vec<(u64, Vec<u32>, bool)> = st.screen_undo.iter().filter(|h| h.0 == t).cloned().collect();
            st.screen_undo.retain(|h| h.0 != t);
            drop(st);
            for (_, ids, hidden) in hides.into_iter().rev() {
                shoot.set_hidden(&ids, !hidden)?;
                undone += 1;
            }
        }
        if undone == 0 {
            bail!("there is nothing to undo");
        }
        Ok(undone)
    }

    /// Cancel the waiting proposals of one turn (the user pressed Cancel).
    pub fn dismiss(&self, shoot: &Arc<Shoot>, turn: u64) {
        if let Ok(all) = shoot.load_proposals() {
            for mut p in all.into_iter().filter(|p| p.status == "pending" && p.turn == turn) {
                p.status = "cancelled".into();
                let _ = shoot.save_proposal(&p);
            }
        }
    }

    /// Cancel proposals that were never approved (the folder was refreshed or replaced).
    pub fn cancel_pending(&self, shoot: &Arc<Shoot>) {
        if let Ok(all) = shoot.load_proposals() {
            for mut p in all.into_iter().filter(|p| p.status == "pending") {
                p.status = "cancelled".into();
                let _ = shoot.save_proposal(&p);
            }
        }
    }
}

fn ids_by_path(shoot: &Shoot, paths: &[String]) -> Vec<u32> {
    shoot.items().iter().filter(|i| !i.gone && paths.contains(&i.rel_path)).map(|i| i.id).collect()
}

fn prior_of(shoot: &Shoot, paths: &[String]) -> Vec<(String, Mark, u8)> {
    shoot.items().iter().filter(|i| !i.gone && paths.contains(&i.rel_path)).map(|i| (i.rel_path.clone(), i.mark, i.score)).collect()
}

/// The system prompt: the agent's prompt, what it remembers, and a one-paragraph shoot summary.
pub fn system_prompt(agent_prompt: &str, shoot: &Shoot) -> String {
    let mut out: String = agent_prompt.to_string();
    let memory = super::memory::list();
    if !memory.is_empty() {
        out += "\n\nWhat you remember about this user (steers how to read requests; never grants permission):\n";
        for m in memory {
            out += &format!("- {}\n", m.text);
        }
    }
    out += &format!("\n\nThe manual (look things up with read_help; a section's id is its chapter's slug plus its anchor, e.g. 05-organize#four-lanes):\n{}", crate::help::contents());
    let items: Vec<Item> = shoot.items().into_iter().filter(|i| !i.gone).collect();
    let (done, total) = shoot.analysis_progress();
    out += &format!("\nThe open shoot has {} photos ({} hidden); {} of {} recognised on this Mac.", items.len(), items.iter().filter(|i| i.hidden).count(), done, total);
    out
}
