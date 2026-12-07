use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    #[default]
    None,
    Keep,
    Dump,
    Skip,
}

impl Mark {
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::None => "none",
            Mark::Keep => "keep",
            Mark::Dump => "dump",
            Mark::Skip => "skip",
        }
    }

    pub fn parse(s: &str) -> Option<Mark> {
        match s {
            "none" | "clear" | "unmarked" => Some(Mark::None),
            "keep" => Some(Mark::Keep),
            "dump" => Some(Mark::Dump),
            "skip" => Some(Mark::Skip),
            _ => None,
        }
    }
}

/// What the camera recorded about a photo. Every field is optional: files vary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    /// Capture time as `YYYY-MM-DDTHH:MM:SS` (camera local time).
    pub captured: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    /// Shutter time as written by convention, e.g. `1/640` or `2.5`.
    pub exposure: Option<String>,
    pub f_number: Option<f32>,
    pub iso: Option<u32>,
    pub focal_mm: Option<f32>,
    /// Size of the embedded preview used for viewing.
    pub width: u32,
    pub height: u32,
    pub orientation: u16,
    /// Milliseconds of the capture time (EXIF SubSecTimeOriginal), when recorded.
    pub subsec: Option<u16>,
    /// Camera body serial number, when recorded.
    pub serial: Option<String>,
    /// Set when no preview could be read; the UI shows an error tile.
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    /// Path relative to the shoot root, with `/` separators. This is the item's durable identity.
    pub rel_path: String,
    pub name: String,
    /// Folder relative to the shoot root (`""` for the root itself).
    pub folder: String,
    /// `raw`, `jpeg` or `heic` (see `formats`).
    pub kind: String,
    pub size: u64,
    pub mtime: u64,
    /// When a raw has a same-named JPEG beside it, the JPEG rides along as part of this item.
    pub paired: Option<String>,
    /// A Live Photo's motion clip, relative to the shoot root, when one sits beside the photo.
    pub motion: Option<String>,
    /// True while the file is still arriving (zero bytes).
    pub pending: bool,
    pub mark: Mark,
    pub score: u8,
    /// Hidden by the user or the Assistant: kept in the folder, left out of the grid by default.
    pub hidden: bool,
    /// Moved out of the shoot. The entry stays so other photos keep their ids.
    pub gone: bool,
    pub meta: Option<Meta>,
    /// The saved quick edit (absent when unedited).
    #[serde(default, skip_serializing_if = "crate::edit::Edit::is_default")]
    pub edit: crate::edit::Edit,
    /// The photo has a saved edit or a draft on screen.
    #[serde(default)]
    pub edited: bool,
    /// Changes whenever the photo's edit (or draft) does; image URLs carry it.
    #[serde(default)]
    pub edit_version: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Shorthand for one mark: `all` (or empty), `unmarked`, `keep`, `dump` or `skip`.
    pub status: String,
    /// Marks to show, any of `unmarked`, `keep`, `dump`, `skip`. Empty means every mark.
    pub marks: Vec<String>,
    pub min_score: u8,
    /// Camera models to show, exactly as in `Meta::model`. Empty means every camera.
    pub cameras: Vec<String>,
    /// File types to show, any of `raw`, `jpeg`. Empty means both.
    pub kinds: Vec<String>,
    /// Folder prefix relative to the shoot root.
    pub folder: Option<String>,
    /// With `folder`: only photos directly in it, not in its sub-folders. (No `folder` means the shoot root.)
    pub folder_only: bool,
    /// Words that must all describe the photo (labels, people, animals, text found in it).
    /// Photos not yet recognised never match.
    pub about: String,
    /// `leave_out` (default), `include` or `only`.
    pub hidden: String,
    /// Only the photos of the most recent import into this folder.
    pub last_import: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sort {
    /// `captured` (default), `name` or `score`.
    pub by: String,
    pub descending: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub all: usize,
    pub unmarked: usize,
    pub keep: usize,
    pub dump: usize,
    pub skip: usize,
    /// Hidden photos in the whole shoot (they are not in the other counts unless included).
    pub hidden: usize,
    /// Photos from the most recent import.
    pub last_import: usize,
}
