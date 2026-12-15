//! Every file format Cullinator knows, in one table. Import, Cull, Organize, moves and previews
//! all ask here, so supporting a new format is one entry below, plus a `Reader` only if it needs
//! a new way of getting pixels.
use std::path::Path;

/// What a format is, broadly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Camera raw: sensor data plus (usually) an embedded JPEG preview.
    Raw,
    /// A finished picture: JPEG, HEIC, PNG...
    Image,
    /// Moving pictures, including a Live Photo's motion.
    Video,
}

/// A way of getting a preview out of a file. `formats::Format::readers` lists them in order of
/// preference; the first that gives a usable picture wins (see `preview::extract_preview`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// The file is itself a JPEG.
    Jpeg,
    /// The largest JPEG embedded in a TIFF-based raw (CR2, NEF, ARW, DNG).
    Tiff,
    /// The preview box of a Canon CR3.
    Cr3,
    /// Decoded by macOS (ImageIO) in the decode helper: HEIC, and anything else macOS reads.
    System,
}

#[derive(Debug)]
pub struct Format {
    pub name: &'static str,
    /// Lower-case extensions, without the dot.
    pub exts: &'static [&'static str],
    /// The file type users filter and file by: `raw`, `jpeg`, `heic`, `image` or `video`.
    pub kind: &'static str,
    pub family: Family,
    /// Shown in Cull. Formats Import knows but Cull doesn't yet are listed with `false`.
    pub cull: bool,
    pub readers: &'static [Reader],
    /// When several files share a name on a card, the lowest rank leads and the rest follow it.
    pub import_rank: u8,
}

use Family::*;
use Reader::*;

const fn raw(name: &'static str, exts: &'static [&'static str], cull: bool, readers: &'static [Reader]) -> Format {
    Format { name, exts, kind: "raw", family: Raw, cull, readers, import_rank: 0 }
}

pub static FORMATS: &[Format] = &[
    raw("Canon CR3", &["cr3"], true, &[Cr3]),
    raw("Canon CR2", &["cr2"], true, &[Tiff]),
    raw("Nikon NEF", &["nef"], true, &[Tiff]),
    raw("Sony ARW", &["arw"], true, &[Tiff]),
    // Some DNG writers embed only a small preview; macOS can decode the raw data itself.
    raw("DNG", &["dng"], true, &[Tiff, System]),
    raw("Other raw", &["crw", "nrw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw", "3fr", "iiq"], false, &[Tiff, System]),
    Format { name: "HEIC", exts: &["heic", "heif", "hif"], kind: "heic", family: Image, cull: true, readers: &[System], import_rank: 1 },
    Format { name: "JPEG", exts: &["jpg", "jpeg"], kind: "jpeg", family: Image, cull: true, readers: &[Jpeg], import_rank: 2 },
    Format { name: "Other image", exts: &["png", "tif", "tiff", "gif", "webp"], kind: "image", family: Image, cull: false, readers: &[System], import_rank: 3 },
    Format { name: "Video", exts: &["mov", "mp4", "m4v", "mts", "m2ts", "avi"], kind: "video", family: Video, cull: false, readers: &[], import_rank: 4 },
];

pub fn of_ext(ext: &str) -> Option<&'static Format> {
    let ext: String = ext.to_ascii_lowercase();
    FORMATS.iter().find(|f| f.exts.contains(&ext.as_str()))
}

pub fn of_path(path: &Path) -> Option<&'static Format> {
    of_ext(path.extension()?.to_str()?)
}

/// Shown in Cull: a photo you can mark.
pub fn cullable(ext: &str) -> bool {
    of_ext(ext).map_or(false, |f| f.cull)
}

/// `raw`, `jpeg`, `heic`, `image`, `video`, or `None` for a file that is not a photo or video.
pub fn kind_of(ext: &str) -> Option<&'static str> {
    of_ext(ext).map(|f| f.kind)
}

/// A video that can be a Live Photo's motion when it sits beside a photo of the same name.
pub fn is_motion(ext: &str) -> bool {
    // Phones write MOV (iPhone) or MP4 (some Android "motion photos" exported as pairs).
    matches!(ext.to_ascii_lowercase().as_str(), "mov" | "mp4")
}

/// The MIME type a browser needs to play a video.
pub fn video_mime(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        _ => "video/quicktime",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A format the app handles must be named somewhere in the manual, so people can tell what is
    /// supported. Extensions are matched whole-word, case-insensitively.
    #[test]
    fn every_format_extension_is_in_the_manual() {
        let dir: std::path::PathBuf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual");
        let mut text: String = String::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p: std::path::PathBuf = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "md") {
                text.push_str(&std::fs::read_to_string(p).unwrap().to_lowercase());
                text.push('\n');
            }
        }
        let words: std::collections::HashSet<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        let mut missing: Vec<String> = Vec::new();
        for f in FORMATS {
            for ext in f.exts {
                if !words.contains(ext) {
                    missing.push(format!("{ext} ({})", f.name));
                }
            }
        }
        assert!(missing.is_empty(), "formats the app knows but the manual never mentions: {missing:?}");
    }

    #[test]
    fn every_extension_belongs_to_one_format() {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for f in FORMATS {
            for e in f.exts {
                assert_eq!(*e, e.to_lowercase(), "{e} should be lower case");
                assert!(seen.insert(e), "{e} is listed twice");
            }
            assert!(f.family == Video || !f.readers.is_empty(), "{} has no reader", f.name);
        }
    }

    #[test]
    fn cull_shows_the_supported_photos_only() {
        for e in ["cr3", "CR2", "nef", "arw", "dng", "heic", "HEIF", "hif", "jpg", "JPEG"] {
            assert!(cullable(e), "{e}");
        }
        for e in ["mov", "png", "raf", "xmp", "txt", ""] {
            assert!(!cullable(e), "{e}");
        }
    }

    #[test]
    fn kinds_and_motion() {
        assert_eq!(kind_of("DNG"), Some("raw"));
        assert_eq!(kind_of("hif"), Some("heic"));
        assert_eq!(kind_of("jpeg"), Some("jpeg"));
        assert_eq!(kind_of("MP4"), Some("video"));
        assert_eq!(kind_of("xmp"), None);
        assert!(is_motion("MOV") && is_motion("mp4"));
        assert!(!is_motion("avi") && !is_motion("heic"));
        assert_eq!(video_mime("MOV"), "video/quicktime");
        assert_eq!(video_mime("mp4"), "video/mp4");
        assert_eq!(of_ext("heic").unwrap().readers, &[Reader::System]);
    }
}
