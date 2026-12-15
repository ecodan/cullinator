//! A turn run by the person's outside agent (ACP) instead of an API model. It shares the chat's
//! transcript, busy flag and events, so the panel behaves the same.
use super::session::Assistant;
use crate::agent::acp::{AcpSession, McpCommand, Update};
use crate::events::{Event, EventBus};
use crate::shoot::Shoot;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Said once, when an agent's session begins.
const BRIEF: &str = "You are helping someone cull photos in Cullinator. Use the cullinator tools to look at and change their photos. Call read_help before describing how a feature works. Changes only work if the person allowed outside agents to change things.";

fn mcp_command() -> McpCommand {
    McpCommand {
        command: std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "cullinator".into()),
        args: vec!["mcp".into()],
        home: std::env::var("CULLINATOR_HOME").ok(),
    }
}

impl Assistant {
    /// Start a turn on a background thread; progress arrives as events. Returns the turn id.
    pub fn send_outside(self: &Arc<Self>, shoot: Arc<Shoot>, bus: EventBus, command: String, text: String, context: Value) -> Result<u64> {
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
            let outcome: Result<String> = me.run_outside(&shoot, &bus, turn, &command, &text, &context);
            me.state.lock().unwrap().busy = false;
            match outcome {
                Ok(full) => bus.emit(Event::AssistantDone { turn, text: full }),
                Err(e) => bus.emit(Event::AssistantError { turn, message: format!("{e:#}") }),
            }
        });
        Ok(turn)
    }

    fn run_outside(&self, shoot: &Arc<Shoot>, bus: &EventBus, turn: u64, command: &str, text: &str, context: &Value) -> Result<String> {
        let screen: String = self.screen_block(shoot, context);
        self.state.lock().unwrap().transcript.push(json!({ "role": "user", "turn": turn, "text": text }));
        let mut slot: std::sync::MutexGuard<Option<(String, AcpSession)>> = self.outside.lock().unwrap();
        let mut fresh: bool = false;
        if slot.as_ref().map(|(c, _)| c != command).unwrap_or(true) {
            *slot = None;
            let session: AcpSession = AcpSession::start(command, &shoot.root, &mcp_command(), &self.cancel)?;
            *slot = Some((command.to_string(), session));
            fresh = true;
        }
        let session: &mut AcpSession = &mut slot.as_mut().ok_or_else(|| anyhow!("the outside agent is not running"))?.1;
        let message: String = if fresh { format!("{BRIEF}\n\n{screen}\n\n{text}") } else { format!("{screen}\n\n{text}") };
        let mut pending: String = String::new();
        let mut said: Vec<String> = Vec::new();
        let flush = |pending: &mut String, said: &mut Vec<String>| {
            let t: String = pending.trim().to_string();
            pending.clear();
            if !t.is_empty() {
                bus.emit(Event::AssistantText { turn, text: t.clone() });
                said.push(t);
            }
        };
        let result: Result<String> = session.prompt(&message, &mut |u: Update| match u {
            Update::Text(t) => pending.push_str(&t),
            Update::Tool(title) => {
                flush(&mut pending, &mut said);
                self.step(bus, turn, title);
            }
            Update::Declined(title) => self.step(bus, turn, format!("Declined: {title}")),
        }, &self.cancel);
        if result.is_err() {
            // A session that failed may be half-dead: the next message starts a new one.
            *slot = None;
        }
        result?;
        flush(&mut pending, &mut said);
        let full: String = said.join("\n\n");
        if !full.is_empty() {
            self.state.lock().unwrap().transcript.push(json!({ "role": "assistant", "turn": turn, "text": full }));
        }
        Ok(full)
    }

    fn step(&self, bus: &EventBus, turn: u64, summary: String) {
        bus.emit(Event::AssistantTool { turn, summary: summary.clone() });
        self.state.lock().unwrap().transcript.push(json!({ "role": "tool", "turn": turn, "summary": summary }));
    }
}
