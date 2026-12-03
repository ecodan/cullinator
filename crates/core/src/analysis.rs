//! Local image recognition: what is in each photo, found on this Mac with Apple's built-in
//! Vision framework (through a small embedded helper). No photo or result leaves the computer.
use crate::paths;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

static HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cullinator-vision"));

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Label {
    pub name: String,
    pub conf: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animal {
    pub name: String,
    /// x, y, width, height as fractions of the image; origin bottom-left (Vision's convention).
    #[serde(rename = "box")]
    pub rect: Vec<f32>,
}

/// What recognition found in one photo. Boxes are `[x, y, w, h]` fractions, origin bottom-left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Analysis {
    pub labels: Vec<Label>,
    pub people: Vec<Vec<f32>>,
    pub faces: Vec<Vec<f32>>,
    pub animals: Vec<Animal>,
    pub text: String,
    /// Apple's "this is a screenshot, document or receipt rather than a photo" flag. Noisy.
    pub utility: bool,
    /// Apple's aesthetics score, -1 to 1 (macOS 15 and later).
    pub aesthetic: Option<f32>,
    pub error: Option<String>,
}

impl Analysis {
    /// Plain words describing the photo, lower case, for matching `--about` searches.
    fn words(&self) -> String {
        let mut w: Vec<String> = self.labels.iter().map(|l| l.name.replace('_', " ").to_lowercase()).collect();
        w.extend(self.animals.iter().map(|a| a.name.to_lowercase()));
        if !self.people.is_empty() || !self.faces.is_empty() {
            w.push("person people".into());
        }
        if !self.faces.is_empty() {
            w.push("face".into());
        }
        if !self.animals.is_empty() {
            w.push("animal".into());
        }
        w.push(self.text.to_lowercase());
        w.join(" | ")
    }

    /// True when every word of `query` appears (as a whole or as a plural stem) in the description.
    pub fn matches(&self, query: &str) -> bool {
        let hay: String = self.words();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|term| hay.contains(term) || hay.contains(term.trim_end_matches('s')) || (term == "people" && hay.contains("person")))
    }

    /// The few words a person would use for this photo, for tooltips and the CLI.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = self.labels.iter().take(4).map(|l| l.name.replace('_', " ")).collect();
        if !self.people.is_empty() {
            parts.push(format!("{} people", self.people.len()));
        }
        if !self.text.is_empty() {
            parts.push(format!("text: {}", self.text.chars().take(40).collect::<String>()));
        }
        parts.join(", ")
    }
}

/// Whether the helper is built into this binary.
pub fn available() -> bool {
    !HELPER.is_empty()
}

/// Write the embedded helper beside our settings (once per build) and return its path.
fn helper_path() -> Option<PathBuf> {
    if !available() {
        return None;
    }
    let dir: PathBuf = paths::support_dir().join("bin");
    let exe: PathBuf = dir.join(format!("cullinator-vision-{:016x}", paths::stable_hash(&[HELPER])));
    if exe.exists() {
        return Some(exe);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let tmp: PathBuf = exe.with_extension("tmp");
    std::fs::write(&tmp, HELPER).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).ok()?;
    }
    std::fs::rename(&tmp, &exe).ok()?;
    Some(exe)
}

/// Analyze `(key, image path)` pairs. Returns `(key, result)` for each one that came back.
pub fn run(jobs: &[(String, PathBuf)]) -> Vec<(String, Analysis)> {
    let Some(exe) = helper_path() else { return Vec::new() };
    if jobs.is_empty() {
        return Vec::new();
    }
    let Ok(mut child) = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        return Vec::new();
    };
    let mut stdin = child.stdin.take().unwrap();
    let input: String = jobs.iter().map(|(k, p)| format!("{k}\t{}\n", p.display())).collect();
    // Feed on a thread so a full pipe in either direction cannot deadlock.
    let feeder = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut out: String = String::new();
    if let Some(mut so) = child.stdout.take() {
        let _ = so.read_to_string(&mut out);
    }
    let _ = feeder.join();
    let _ = child.wait();
    out.lines()
        .filter_map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).ok()?;
            let key: String = v.get("key")?.as_str()?.to_string();
            Some((key, serde_json::from_value::<Analysis>(v).ok()?))
        })
        .collect()
}

/// Only the file name is needed to tell callers which thumbnail was used.
pub fn thumb_exists(p: &Path) -> bool {
    p.exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Analysis {
        Analysis {
            labels: vec![Label { name: "blue_sky".into(), conf: 0.9 }, Label { name: "mountain".into(), conf: 0.7 }],
            people: vec![vec![0.2, 0.4, 0.1, 0.3]],
            text: "Welcome to Dachstein".into(),
            ..Analysis::default()
        }
    }

    #[test]
    fn about_matches_labels_people_and_text() {
        let a: Analysis = sample();
        assert!(a.matches("mountain"));
        assert!(a.matches("blue sky"));
        assert!(a.matches("people"));
        assert!(a.matches("mountains sky"));
        assert!(a.matches("dachstein"));
        assert!(!a.matches("cow"));
        assert!(!a.matches("mountain cow"));
    }

    #[test]
    fn analysis_runs_on_a_real_image_when_the_helper_is_built() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        image::RgbImage::from_pixel(64, 64, image::Rgb([30, 120, 220])).save(&path).unwrap();
        let out = run(&[("k".to_string(), path)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "k");
        assert!(out[0].1.error.is_none());
    }
}
