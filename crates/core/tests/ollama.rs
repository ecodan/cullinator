//! Optional: the Assistant against a real local model through Ollama, end to end (config,
//! `genai`, the prompt, the tools). Skipped by default; run with
//!   cargo test -p cullinator-core --test ollama -- --ignored
//! It needs Ollama running on localhost:11434 with a model that can call tools. The model is
//! `CULLINATOR_OLLAMA_MODEL`, or else the first installed model that lists the "tools" ability.
//! Small local models are not always right, so a failure here is about the model as much as
//! the code: read the reply it prints.
use cullinator_core::{Core, Event, Mark, Request};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

fn model() -> String {
    if let Ok(m) = std::env::var("CULLINATOR_OLLAMA_MODEL") {
        return m;
    }
    let out = std::process::Command::new("curl").args(["-s", "-m", "3", "http://localhost:11434/api/tags"]).output().expect("curl is needed to find the Ollama models");
    let tags: Value = serde_json::from_slice(&out.stdout).expect("Ollama is not running on localhost:11434 (start it, or skip this suite)");
    tags["models"]
        .as_array()
        .and_then(|ms| ms.iter().find(|m| m["capabilities"].as_array().map_or(false, |c| c.iter().any(|x| x == "tools"))))
        .and_then(|m| m["name"].as_str())
        .expect("no installed Ollama model can call tools; `ollama pull` one, or set CULLINATOR_OLLAMA_MODEL")
        .to_string()
}

fn jpeg() -> Vec<u8> {
    let (w, h): (usize, usize) = (64, 48);
    let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 255) as u8, 90, 160, 255]).collect();
    turbojpeg::compress(turbojpeg::Image { pixels: px.as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA }, 85, turbojpeg::Subsamp::Sub2x2).unwrap().to_vec()
}

/// A shoot of a.jpg (keep), b.jpg (dump) and c.jpg (unmarked), with the Assistant set to Ollama.
struct Setup {
    _guard: MutexGuard<'static, ()>,
    _home: tempfile::TempDir,
    parent: tempfile::TempDir,
    core: Arc<Core>,
}

fn setup() -> Setup {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("CULLINATOR_HOME", home.path());
    std::env::set_var("CULLINATOR_NO_ANALYSIS", "1");
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("shoot");
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in ["a.jpg", "b.jpg", "c.jpg"].iter().enumerate() {
        let mut bytes: Vec<u8> = jpeg();
        bytes.push(i as u8);
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let core = Core::new();
    core.handle(Request::AssistantConfigure { provider: "ollama".into(), api_key: String::new(), model: model() }).unwrap();
    core.handle(Request::OpenFolder { path: dir.to_string_lossy().into_owned() }).unwrap();
    let items: Vec<Value> = core.handle(Request::List).unwrap()["items"].as_array().unwrap().clone();
    let id = |n: &str| items.iter().find(|i| i["name"] == n).unwrap()["id"].as_u64().unwrap() as u32;
    core.handle(Request::SetMark { ids: vec![id("a.jpg")], mark: Mark::Keep }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("b.jpg")], mark: Mark::Dump }).unwrap();
    Setup { _guard: guard, _home: home, parent, core }
}

/// One turn: the reply, and every event it caused.
fn ask(core: &Arc<Core>, text: &str, module: &str) -> (u64, String, Vec<Event>) {
    let rx = core.subscribe();
    let turn: u64 = core.handle(Request::AssistantSend { text: text.into(), context: json!({ "module": module, "view": "grid" }) }).unwrap()["turn"].as_u64().unwrap();
    let mut events: Vec<Event> = Vec::new();
    loop {
        let e: Event = rx.recv_timeout(Duration::from_secs(300)).expect("the local model did not answer within 5 minutes");
        match &e {
            Event::AssistantDone { turn: t, text } if *t == turn => {
                eprintln!("model said: {text}");
                return (turn, text.clone(), events);
            }
            Event::AssistantError { turn: t, message } if *t == turn => panic!("assistant error: {message}"),
            Event::AssistantTool { summary, .. } => eprintln!("  . {summary}"),
            _ => {}
        }
        events.push(e);
    }
}

fn mark_of(core: &Arc<Core>, name: &str) -> String {
    let items: Vec<Value> = core.handle(Request::List).unwrap()["items"].as_array().unwrap().clone();
    items.iter().find(|i| i["name"] == name).unwrap()["mark"].as_str().unwrap().to_string()
}

#[test]
#[ignore = "needs a local Ollama: cargo test -p cullinator-core --test ollama -- --ignored"]
fn a_mark_request_becomes_a_proposal_that_changes_nothing_until_applied() {
    let s = setup();
    let (turn, _, _) = ask(&s.core, "Mark c.jpg as skip.", "cull");
    assert_eq!(mark_of(&s.core, "c.jpg"), "none", "nothing changes before Apply");
    let proposals: Value = s.core.handle(Request::AssistantProposals).unwrap();
    assert!(proposals.to_string().contains("c.jpg"), "expected a proposal for c.jpg: {proposals}");
    s.core.handle(Request::AssistantApply { turn: Some(turn), proposal: None }).unwrap();
    assert_eq!(mark_of(&s.core, "c.jpg"), "skip");
}

#[test]
#[ignore = "needs a local Ollama: cargo test -p cullinator-core --test ollama -- --ignored"]
fn show_me_the_keepers_filters_the_grid() {
    let s = setup();
    let (_, _, events) = ask(&s.core, "Show me only the photos marked keep.", "cull");
    let view: Value = events.iter().find_map(|e| if let Event::AssistantView { view, .. } = e { Some(view.clone()) } else { None }).expect("the view should change");
    assert!(view.to_string().contains("keep"), "{view}");
}

#[test]
#[ignore = "needs a local Ollama: cargo test -p cullinator-core --test ollama -- --ignored"]
fn on_organize_dumps_to_a_folder_sets_the_dump_lane_and_moves_nothing() {
    let s = setup();
    let (_, _, events) = ask(&s.core, "Send the photos marked dump to a folder called Dump next to this folder.", "organize");
    let set: Value = events.iter().rev().find_map(|e| if let Event::OrganizeRules { rules, .. } = e { Some(rules.clone()) } else { None }).expect("the lanes should be set on screen");
    let dump: &Value = &set["lanes"]["dump"];
    assert_eq!(dump["action"], "folder", "{set}");
    assert!(dump["folder"].as_str().unwrap_or("").ends_with("Dump"), "{set}");
    let shoot: &Path = &s.parent.path().join("shoot");
    assert!(shoot.join("b.jpg").exists() && !s.parent.path().join("Dump").exists(), "setting a lane moves nothing");
}

#[test]
#[ignore = "needs a local Ollama: cargo test -p cullinator-core --test ollama -- --ignored"]
fn on_organize_keepers_to_a_named_folder_sets_the_keep_lane() {
    let s = setup();
    let (_, _, events) = ask(&s.core, "Move the keepers to a folder called Kept beside this one, and leave everything else alone.", "organize");
    let set: Value = events.iter().rev().find_map(|e| if let Event::OrganizeRules { rules, .. } = e { Some(rules.clone()) } else { None }).expect("the lanes should be set on screen");
    assert_eq!(set["lanes"]["keep"]["action"], "folder", "{set}");
    assert!(set["lanes"]["keep"]["folder"].as_str().unwrap_or("").ends_with("Kept"), "{set}");
    assert_ne!(set["lanes"]["dump"]["action"], "delete");
}
