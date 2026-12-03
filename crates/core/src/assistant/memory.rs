//! What the Assistant remembers about the user: short facts, saved visibly and deletable.
//! Memory can steer how a request is understood; it never grants permission to change anything.
use crate::paths;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub id: u32,
    pub text: String,
    /// `YYYY-MM-DD`.
    pub saved: String,
}

fn file() -> PathBuf {
    paths::support_dir().join("assistant").join("memory.json")
}

pub fn list() -> Vec<Entry> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(entries: &[Entry]) -> Result<()> {
    let path: PathBuf = file();
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(path, serde_json::to_string_pretty(entries)?)?;
    Ok(())
}

fn today() -> String {
    let days: i64 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| (d.as_secs() / 86400) as i64).unwrap_or(0);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z: i64 = days + 719468;
    let era: i64 = z.div_euclid(146097);
    let doe: i64 = z.rem_euclid(146097);
    let yoe: i64 = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy: i64 = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp: i64 = (5 * doy + 2) / 153;
    let d: i64 = doy - (153 * mp + 2) / 5 + 1;
    let m: i64 = if mp < 10 { mp + 3 } else { mp - 9 };
    let y: i64 = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn add(text: &str) -> Result<Entry> {
    let mut all: Vec<Entry> = list();
    let text: String = text.trim().chars().take(300).collect();
    if let Some(existing) = all.iter().find(|e| e.text.eq_ignore_ascii_case(&text)) {
        return Ok(existing.clone());
    }
    let entry: Entry = Entry { id: all.iter().map(|e| e.id).max().unwrap_or(0) + 1, text, saved: today() };
    all.push(entry.clone());
    save(&all)?;
    Ok(entry)
}

pub fn forget(id: u32) -> Result<bool> {
    let mut all: Vec<Entry> = list();
    let before: usize = all.len();
    all.retain(|e| e.id != id);
    save(&all)?;
    Ok(all.len() != before)
}
