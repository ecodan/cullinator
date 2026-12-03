//! User settings: one readable JSON file under Application Support.
use crate::paths;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A saved naming template: a file name pattern, a sub-folder pattern and the `{text}` to use.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NameTemplate {
    pub name: String,
    pub pattern: String,
    pub subfolder: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `dark`, `light` or `system`.
    pub theme: String,
    /// Background behind photos: `neutral`, `black`, `white` or `theme`.
    pub photo_background: String,
    pub language: String,
    /// `system` or `iso`.
    pub date_format: String,
    pub text_scale: f32,
    pub thumb_size: u32,
    pub right_panel_open: bool,
    pub thumb_cache_limit_mb: u64,
    /// Write star ratings to `.xmp` sidecars (on by default since 2026-11-29; can be turned off).
    pub write_sidecars: bool,
    pub pair_raw_jpeg: bool,
    /// `trash` or `permanent` (used by the finishing stage).
    pub delete_mode: String,
    /// Key overrides: action id -> keys. Actions not listed use their defaults.
    pub keymap: BTreeMap<String, Vec<String>>,
    pub recent_folders: Vec<String>,
    /// Import: where photos go (the last destination used), and an optional second copy.
    pub import_dest: String,
    pub import_also: String,
    pub import_pattern: String,
    pub import_subfolder: String,
    /// What `{text}` stood for in the last import.
    pub import_text: String,
    /// Saved naming templates for quick selection.
    pub import_templates: Vec<NameTemplate>,
    /// Short camera names for `{cam}`, by body (`model|serial`) or model.
    pub camera_codes: BTreeMap<String, String>,
    pub copyright_creator: String,
    pub copyright_rights: String,
    pub import_copy_other: bool,
    pub import_verify_source: bool,
    pub import_manifest: bool,
    /// Organize: the rule set being worked on (ephemeral), and those saved by name for reuse.
    pub organize_draft: crate::organize::rules::RuleSet,
    pub organize_saved: Vec<crate::organize::rules::RuleSet>,
    pub enabled_plugins: Vec<String>,
    /// Settings this version does not know about are kept, not dropped.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            photo_background: "neutral".into(),
            language: "en".into(),
            date_format: "system".into(),
            text_scale: 1.0,
            thumb_size: 220,
            right_panel_open: true,
            thumb_cache_limit_mb: 2048,
            write_sidecars: true,
            pair_raw_jpeg: true,
            delete_mode: "trash".into(),
            keymap: BTreeMap::new(),
            recent_folders: Vec::new(),
            import_dest: String::new(),
            import_also: String::new(),
            import_pattern: crate::import::plan::DEFAULT_PATTERN.into(),
            import_subfolder: String::new(),
            import_text: String::new(),
            import_templates: Vec::new(),
            camera_codes: BTreeMap::new(),
            copyright_creator: String::new(),
            copyright_rights: String::new(),
            import_copy_other: true,
            import_verify_source: false,
            import_manifest: false,
            organize_draft: Default::default(),
            organize_saved: Vec::new(),
            enabled_plugins: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

pub fn settings_path() -> PathBuf {
    paths::support_dir().join("settings.json")
}

impl Settings {
    /// A missing or unreadable file gives defaults rather than an error.
    pub fn load() -> Settings {
        std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path: PathBuf = settings_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn remember_folder(&mut self, folder: &str) {
        self.recent_folders.retain(|f| f != folder);
        self.recent_folders.insert(0, folder.to_string());
        self.recent_folders.truncate(10);
    }
}
