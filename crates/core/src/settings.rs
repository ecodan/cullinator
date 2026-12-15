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
    /// The culling flow: `grid` or `darkroom`. It picks which view a shoot opens in, where
    /// Escape goes, and whether the Library starts pinned. Readers must treat any value other
    /// than `darkroom` as `grid`; it is not validated here so settings files written by other
    /// versions keep loading and unknown values are kept as-is.
    pub cull_flow: String,
    /// Whether the Library starts pinned (docked) in the Grid flow. Pinning is remembered per
    /// flow because the two want opposite things: the Grid flow keeps the Library docked beside
    /// the photos, while the Darkroom flow keeps it floating so the photo gets the room.
    pub library_pinned_grid: bool,
    /// Whether the Library starts pinned in the Darkroom flow (floating by default; see
    /// `library_pinned_grid` for why this is separate).
    pub library_pinned_darkroom: bool,
    /// Whether the first-run tour has been shown. A settings file that lacks the key predates
    /// the tour, so its owner is not a new user and reads as "seen"; only a fresh install
    /// (no file, so `Default`) starts at `false`.
    #[serde(default = "seen_by_upgrade")]
    pub tour_seen: bool,
    /// Whether outside agents (MCP clients, an ACP agent) may change anything: marks, stars,
    /// the open folder, Organize runs and Imports. Off until the person turns it on; reading is
    /// always allowed.
    pub agents_may_change: bool,
    /// A command line (for example an ACP adapter for an agent) that the Assistant panel runs
    /// its turns through instead of an API model. Empty means use the API model.
    pub outside_agent: String,
    /// Whether the one-time culling hint has been shown (same upgrade rule as `tour_seen`).
    #[serde(default = "seen_by_upgrade")]
    pub cull_hint_seen: bool,
    /// Settings this version does not know about are kept, not dropped.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn seen_by_upgrade() -> bool {
    true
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
            cull_flow: "grid".into(),
            library_pinned_grid: true,
            library_pinned_darkroom: false,
            tour_seen: false,
            agents_may_change: false,
            outside_agent: String::new(),
            cull_hint_seen: false,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_settings_default_to_grid_flow() {
        let s: Settings = Settings::default();
        assert_eq!(s.cull_flow, "grid");
        assert!(s.library_pinned_grid);
        assert!(!s.library_pinned_darkroom);
    }

    #[test]
    fn older_settings_files_get_flow_defaults() {
        let s: Settings = serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.cull_flow, "grid");
        assert!(s.library_pinned_grid);
        assert!(!s.library_pinned_darkroom);
    }

    #[test]
    fn flow_settings_round_trip() {
        let mut s: Settings = Settings::default();
        s.cull_flow = "darkroom".into();
        s.library_pinned_darkroom = true;
        let text: String = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        assert!(!back.extra.contains_key("cull_flow"));
        assert!(!back.extra.contains_key("library_pinned_darkroom"));
    }

    #[test]
    fn fresh_install_has_not_seen_the_tour() {
        let s: Settings = Settings::default();
        assert!(!s.tour_seen);
        assert!(!s.cull_hint_seen);
    }

    #[test]
    fn an_older_settings_file_counts_as_seen() {
        let s: Settings = serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#).unwrap();
        assert!(s.tour_seen);
        assert!(s.cull_hint_seen);
    }

    #[test]
    fn agents_may_not_change_things_until_asked() {
        let fresh: Settings = Settings::default();
        assert!(!fresh.agents_may_change);
        assert!(fresh.outside_agent.is_empty());
        let old: Settings = serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#).unwrap();
        assert!(!old.agents_may_change);
        let mut on: Settings = Settings::default();
        on.agents_may_change = true;
        on.outside_agent = "acp-adapter --stdio".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert!(back.agents_may_change);
        assert_eq!(back.outside_agent, "acp-adapter --stdio");
        assert!(!back.extra.contains_key("agents_may_change"));
    }

    #[test]
    fn seen_flags_round_trip() {
        let mut s: Settings = Settings::default();
        s.tour_seen = true;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(back.tour_seen);
        assert!(!back.cull_hint_seen);
        assert!(!back.extra.contains_key("tour_seen"));
    }
}
