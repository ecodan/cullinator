//! Organize: file culled keepers from the working folder into an archive by rules, and remove
//! dumps. `rules` decides a folder for one photo, `plan` builds the whole plan without writing,
//! `run` carries it out.
pub mod plan;
pub mod rules;
pub mod run;

use crate::events::{Event, EventBus};
use crate::shoot::Shoot;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    running: bool,
    cancel: Arc<AtomicBool>,
    last: Option<Value>,
}

/// At most one organize run at a time.
#[derive(Default)]
pub struct Jobs {
    inner: Mutex<Inner>,
}

/// The plan as the UI and CLI see it: everything but the per-file detail, and at most `limit`
/// photo rows.
pub fn plan_json(p: &plan::Plan, limit: usize) -> Value {
    let mut v: Value = serde_json::to_value(p).unwrap_or_default();
    if let Some(rows) = v.get_mut("moves").and_then(|m| m.as_array_mut()) {
        rows.truncate(limit);
    }
    v
}

impl Jobs {
    /// Run in the background; progress and the outcome arrive as events. `expect` is the
    /// (photos to file, dumps) the user confirmed: a plan that no longer matches is refused.
    pub fn start(self: &Arc<Self>, shoot: Arc<Shoot>, bus: EventBus, set: rules::RuleSet, o: plan::Options, expect: (usize, usize)) -> Result<()> {
        let p: plan::Plan = plan::plan(&shoot, &set, &o);
        if !p.problems.is_empty() {
            bail!("{}", p.problems.join("; "));
        }
        if (p.to_file + p.already_filed, p.dumps) != expect {
            bail!("the folder changed since the plan was shown; look at the new plan first");
        }
        let cancel: Arc<AtomicBool> = {
            let mut i = self.inner.lock().unwrap();
            if i.running {
                bail!("organizing is already running");
            }
            i.running = true;
            i.last = None;
            i.cancel = Arc::new(AtomicBool::new(false));
            i.cancel.clone()
        };
        let me: Arc<Jobs> = self.clone();
        std::thread::spawn(move || {
            let progress = |g: run::Progress| bus.emit(Event::OrganizeProgress { done: g.done, total: g.total, name: g.name });
            let result = run::run(&shoot, &p, &o, &progress, &cancel);
            let mut i = me.inner.lock().unwrap();
            i.running = false;
            match result {
                Ok(out) => {
                    let v: Value = serde_json::to_value(&out).unwrap_or_default();
                    i.last = Some(v.clone());
                    bus.emit(Event::OrganizeDone { outcome: Some(v), error: None });
                }
                Err(e) => bus.emit(Event::OrganizeDone { outcome: None, error: Some(format!("{e:#}")) }),
            }
        });
        Ok(())
    }

    pub fn cancel(&self) {
        self.inner.lock().unwrap().cancel.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> Value {
        let i = self.inner.lock().unwrap();
        json!({ "running": i.running, "last": i.last })
    }
}
