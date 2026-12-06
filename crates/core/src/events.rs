use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// A folder was opened (or reopened).
    Opened,
    /// Thumbnail and metadata progress for the open folder.
    Progress { done: usize, total: usize, pending: usize },
    /// Items gained metadata, arrived, or stopped being pending: re-list.
    ItemsChanged,
    /// Local recognition progress for the open folder.
    Analysis { done: usize, total: usize },
    AssistantText { turn: u64, text: String },
    AssistantTool { turn: u64, summary: String },
    AssistantProposal { turn: u64, proposal: serde_json::Value },
    /// Change what is on screen: `{ filter?, view?, open?, compare? }`; the UI applies it.
    AssistantView { turn: u64, view: serde_json::Value },
    AssistantRemembered { turn: u64, id: u32, text: String },
    AssistantDone { turn: u64, text: String },
    AssistantError { turn: u64, message: String },
    /// Files seen so far while scanning an import source.
    ImportScan { done: usize },
    ImportScanDone { summary: Option<serde_json::Value>, error: Option<String> },
    ImportProgress { done: usize, total: usize, bytes_done: u64, bytes_total: u64, name: String },
    ImportDone { outcome: Option<serde_json::Value>, error: Option<String> },
    OrganizeProgress { done: usize, total: usize, name: String },
    /// The Assistant drafted filing rules: the Organize screen shows them for review.
    OrganizeRules { rules: serde_json::Value, options: serde_json::Value },
    OrganizeDone { outcome: Option<serde_json::Value>, error: Option<String> },
    MarksChanged { ids: Vec<u32> },
    /// Photos' quick edits (or drafts) changed; image URLs should carry the new `version`.
    /// `draft`: only shown, not saved (front ends need not re-read the photo list).
    Edited { ids: Vec<u32>, version: u32, draft: bool },
    SettingsChanged,
}

/// Fan-out of core events to every front end that subscribed.
#[derive(Clone, Default)]
pub struct EventBus {
    subscribers: Arc<Mutex<Vec<Sender<Event>>>>,
}

impl EventBus {
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = channel::<Event>();
        self.subscribers.lock().unwrap().push(tx);
        rx
    }

    pub fn emit(&self, event: Event) {
        self.subscribers.lock().unwrap().retain(|tx| tx.send(event.clone()).is_ok());
    }
}
