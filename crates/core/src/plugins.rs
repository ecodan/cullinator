//! Plugin discovery. A plugin is a folder under `<support>/plugins/<id>/` holding a
//! `plugin.json` manifest and a JS entry file that the UI loads when the plugin is enabled.
use crate::paths;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Entry file relative to the plugin folder.
    pub main: String,
    /// What it contributes: any of `module`, `editor`, `automation`.
    pub kinds: Vec<String>,
    pub enabled: bool,
}

pub fn plugins_dir() -> PathBuf {
    paths::support_dir().join("plugins")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn list(enabled: &[String]) -> Vec<PluginInfo> {
    let Ok(entries) = std::fs::read_dir(plugins_dir()) else { return Vec::new() };
    let mut out: Vec<PluginInfo> = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let id: String = entry.file_name().to_string_lossy().into_owned();
        if !valid_id(&id) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path().join("plugin.json")) else { continue };
        let Ok(mut info) = serde_json::from_str::<PluginInfo>(&text) else { continue };
        // The folder name is the identity; a manifest cannot claim another plugin's id.
        info.id = id;
        if info.main.is_empty() {
            info.main = "main.js".into();
        }
        if info.name.is_empty() {
            info.name = info.id.clone();
        }
        info.enabled = enabled.contains(&info.id);
        out.push(info);
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// A file from inside one plugin's folder. Paths that escape the folder are refused.
pub fn read_file(id: &str, rel: &str) -> Result<Vec<u8>> {
    if !valid_id(id) {
        bail!("bad plugin id");
    }
    let base: PathBuf = plugins_dir().join(id).canonicalize().context("plugin not found")?;
    let target: PathBuf = base.join(rel).canonicalize().context("plugin file not found")?;
    if !target.starts_with(&base) {
        bail!("path escapes the plugin folder");
    }
    Ok(std::fs::read(target)?)
}
