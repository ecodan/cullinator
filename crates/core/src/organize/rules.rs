//! Filing rules: an ordered list, first match wins. A rule sends a photo to a folder (or leaves
//! it); a group adds a folder prefix and holds rules of its own. Plain data, so a person, a
//! file or the Assistant can write them; the same photos and rules always give the same answer.
use crate::import::plan::{cam_code, clean_name};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Cond {
    All { of: Vec<Cond> },
    Any { of: Vec<Cond> },
    Not { cond: Box<Cond> },
    /// A time range, inclusive. One-off: `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM` at each end.
    /// `yearly`: `MM-DD` at each end (may wrap the new year). Time of day only: `HH:MM`.
    When {
        from: String,
        to: String,
        #[serde(default)]
        yearly: bool,
    },
    /// Any of these appears in the camera's make, model or short code (case ignored).
    Camera { is: Vec<String> },
    /// File extensions (`nef`, `jpg`) or kinds (`raw`, `jpeg`).
    FileType { is: Vec<String> },
    Stars {
        #[serde(default)]
        min: u8,
        #[serde(default = "five")]
        max: u8,
    },
}

fn five() -> u8 {
    5
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Node {
    pub name: String,
    /// No condition matches every photo (the "else").
    pub when: Option<Cond>,
    /// Folder pattern, relative to the archive (or to the enclosing group's folder).
    pub folder: String,
    /// Leave matching photos where they are instead of filing them.
    pub leave: bool,
    /// Not empty makes this a group: `folder` is a prefix for the rules inside.
    pub rules: Vec<Node>,
    pub off: bool,
}

/// What happens to the photos of one lane.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Stay where they are.
    #[default]
    Leave,
    /// All move into `Lane::folder`.
    Folder,
    /// Filed under `Lane::folder` by `Lane::rules`.
    Rules,
    Trash,
    /// Deleted for good.
    Delete,
}

/// One lane: every photo with one mark, and the single thing that happens to them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Lane {
    pub action: Action,
    /// For `folder` and `rules`: a full path, or a bare name for a folder beside the open one.
    pub folder: String,
    pub rules: Vec<Node>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Lanes {
    pub keep: Lane,
    pub dump: Lane,
    pub skip: Lane,
    pub unmarked: Lane,
}

impl Default for Lanes {
    /// Keepers move to a folder (to be chosen), dumps go to the Trash, the rest stay.
    fn default() -> Self {
        Lanes { keep: Lane { action: Action::Folder, ..Lane::default() }, dump: Lane { action: Action::Trash, ..Lane::default() }, skip: Lane::default(), unmarked: Lane::default() }
    }
}

impl Lanes {
    pub fn all(&self) -> [(&'static str, &Lane); 4] {
        [("keep", &self.keep), ("dump", &self.dump), ("skip", &self.skip), ("unmarked", &self.unmarked)]
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RuleSet {
    pub name: String,
    /// What happens to each mark. When absent this is the older shape: `rules` file the
    /// keepers under `root`, and the dumps follow the run's options.
    pub lanes: Option<Lanes>,
    pub root: String,
    pub rules: Vec<Node>,
}

/// What the rules look at for one photo.
#[derive(Clone, Debug, Default)]
pub struct Candidate {
    /// `YYYY-MM-DDTHH:MM:SS`.
    pub captured: String,
    pub make: Option<String>,
    pub model: Option<String>,
    pub ext: String,
    pub kind: String,
    pub stars: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Decision {
    /// Folder relative to the archive; `None` when a rule said to leave the photo.
    pub folder: Option<String>,
    /// The names of the group(s) and rule that decided, outermost first.
    pub trace: Vec<String>,
}

pub const VARIABLES: &[&str] = &["year", "month", "date", "capture_date", "name", "cam", "text"];

fn end(s: &str, last: bool) -> String {
    let s: &str = s.trim();
    match s.len() {
        10 => format!("{s}T{}", if last { "23:59:59" } else { "00:00:00" }),
        16 => format!("{}:{}", s.replace(' ', "T"), if last { "59" } else { "00" }),
        _ => s.replace(' ', "T"),
    }
}

fn in_range(v: &str, from: &str, to: &str) -> bool {
    if from <= to {
        v >= from && v <= to
    } else {
        v >= from || v <= to
    }
}

impl Cond {
    pub fn matches(&self, c: &Candidate) -> bool {
        match self {
            Cond::All { of } => of.iter().all(|x| x.matches(c)),
            Cond::Any { of } => of.iter().any(|x| x.matches(c)),
            Cond::Not { cond } => !cond.matches(c),
            Cond::When { from, to, yearly } => {
                let (from, to) = (from.trim(), to.trim());
                if *yearly {
                    c.captured.get(5..10).map(|md| in_range(md, from, to)).unwrap_or(false)
                } else if !from.contains('-') {
                    c.captured.get(11..16).map(|hm| in_range(hm, from, to)).unwrap_or(false)
                } else {
                    c.captured.len() >= 19 && c.captured.as_str() >= end(from, false).as_str() && c.captured.as_str() <= end(to, true).as_str()
                }
            }
            Cond::Camera { is } => {
                let hay: String = format!("{} {} {}", c.make.as_deref().unwrap_or(""), c.model.as_deref().unwrap_or(""), cam_code(c.make.as_deref(), c.model.as_deref())).to_lowercase();
                is.iter().any(|w| !w.trim().is_empty() && hay.contains(&w.trim().to_lowercase()))
            }
            Cond::FileType { is } => is.iter().any(|w| {
                let w: String = w.trim().trim_start_matches('.').to_lowercase();
                w == c.ext || w == c.kind || (w == "jpg" && c.ext == "jpeg") || (w == "jpeg" && c.ext == "jpg")
            }),
            Cond::Stars { min, max } => c.stars >= *min && c.stars <= *max,
        }
    }

    /// The first time range in this condition (not inside a `not`): it gives `{date}`.
    fn first_when(&self) -> Option<(&str, bool)> {
        match self {
            Cond::When { from, yearly, .. } => Some((from.as_str(), *yearly)),
            Cond::All { of } | Cond::Any { of } => of.iter().find_map(|x| x.first_when()),
            _ => None,
        }
    }

    fn problems(&self, name: &str, out: &mut Vec<String>) {
        match self {
            Cond::All { of } | Cond::Any { of } => of.iter().for_each(|x| x.problems(name, out)),
            Cond::Not { cond } => cond.problems(name, out),
            Cond::When { from, to, yearly } => {
                let (f, t) = (from.trim(), to.trim());
                let digits = |s: &str, shape: &str| s.len() == shape.len() && s.chars().zip(shape.chars()).all(|(a, b)| if b == '0' { a.is_ascii_digit() } else { a == b || (b == 'T' && a == ' ') });
                let ok: bool = if *yearly {
                    digits(f, "00-00") && digits(t, "00-00")
                } else if !f.contains('-') {
                    digits(f, "00:00") && digits(t, "00:00")
                } else {
                    [f, t].iter().all(|s| digits(s, "0000-00-00") || digits(s, "0000-00-00T00:00") || digits(s, "0000-00-00T00:00:00"))
                };
                if !ok {
                    out.push(format!("{name}: \"{f}\" to \"{t}\" is not a time range (use 2025-09-01, 2025-09-01T13:30, 13:30, or 03-21 for a yearly one)"));
                } else if !*yearly && f.contains('-') && end(f, false) > end(t, true) {
                    out.push(format!("{name}: the range ends before it starts"));
                }
            }
            Cond::Stars { min, max } => {
                if min > max || *max > 5 {
                    out.push(format!("{name}: stars {min} to {max} can never match"));
                }
            }
            Cond::Camera { is } | Cond::FileType { is } => {
                if is.iter().all(|w| w.trim().is_empty()) {
                    out.push(format!("{name}: the condition lists nothing to match"));
                }
            }
        }
    }
}

/// One folder pattern for one photo. Each `/`-separated part is cleaned on its own.
fn render(pattern: &str, node: &Node, c: &Candidate, text: &str) -> String {
    let digits: String = c.captured.chars().filter(|ch| ch.is_ascii_digit()).collect();
    let capture_date: &str = digits.get(0..8).unwrap_or("00000000");
    let year: &str = &capture_date[..4];
    let rule_date: String = match node.when.as_ref().and_then(|w| w.first_when()) {
        Some((from, true)) => format!("{year}{}", from.replace('-', "")),
        Some((from, false)) if from.contains('-') => from.chars().filter(|ch| ch.is_ascii_digit()).take(8).collect(),
        _ => capture_date.to_string(),
    };
    let fill = |seg: &str| -> String {
        let mut out: String = String::new();
        let mut rest: &str = seg;
        while let Some(a) = rest.find('{') {
            out.push_str(&rest[..a]);
            let Some(z) = rest[a..].find('}') else { break };
            let v: String = match &rest[a + 1..a + z] {
                "year" => year.to_string(),
                "month" => capture_date[4..6].to_string(),
                "date" => rule_date.clone(),
                "capture_date" => capture_date.to_string(),
                "name" => node.name.clone(),
                "cam" => cam_code(c.make.as_deref(), c.model.as_deref()),
                "text" => text.trim().to_string(),
                _ => String::new(),
            };
            out.push_str(&v.replace('/', "-"));
            rest = &rest[a + z + 1..];
        }
        out.push_str(rest);
        out
    };
    pattern.split('/').map(|s| fill(s)).filter(|s| !s.trim().is_empty()).map(|s| clean_name(&s)).collect::<Vec<String>>().join("/")
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}/{b}"),
    }
}

fn walk(nodes: &[Node], c: &Candidate, text: &str, prefix: &str, trace: &mut Vec<String>) -> Option<Decision> {
    for n in nodes {
        if n.off || !n.when.as_ref().map(|w| w.matches(c)).unwrap_or(true) {
            continue;
        }
        trace.push(n.name.clone());
        if n.leave {
            return Some(Decision { folder: None, trace: trace.clone() });
        }
        let here: String = join(prefix, &render(&n.folder, n, c, text));
        if n.rules.is_empty() {
            if !here.is_empty() {
                return Some(Decision { folder: Some(here), trace: trace.clone() });
            }
        } else if let Some(d) = walk(&n.rules, c, text, &here, trace) {
            return Some(d);
        }
        // A group none of whose rules matched (or a rule with no folder) falls through.
        trace.pop();
    }
    None
}

/// Where the rules send this photo; `None` when no rule matches.
pub fn decide(set: &RuleSet, c: &Candidate, text: &str) -> Option<Decision> {
    decide_in(&set.rules, c, text)
}

pub fn decide_in(rules: &[Node], c: &Candidate, text: &str) -> Option<Decision> {
    walk(rules, c, text, "", &mut Vec::new())
}

fn check_nodes(nodes: &[Node], path: &str, out: &mut Vec<String>) {
    let mut catch_all: Option<&str> = None;
    for n in nodes {
        let name: String = if path.is_empty() { n.name.clone() } else { format!("{path} > {}", n.name) };
        if n.off {
            continue;
        }
        if let Some(first) = catch_all {
            out.push(format!("{name}: can never be reached, because \"{first}\" above it catches every photo"));
        }
        if n.name.trim().is_empty() {
            out.push("a rule has no name".to_string());
        }
        if let Some(w) = &n.when {
            w.problems(&name, out);
        }
        let mut rest: &str = &n.folder;
        while let Some(a) = rest.find('{') {
            match rest[a..].find('}') {
                Some(z) => {
                    let v: &str = &rest[a + 1..a + z];
                    if !VARIABLES.contains(&v) {
                        out.push(format!("{name}: unknown variable {{{v}}} (use {})", VARIABLES.iter().map(|x| format!("{{{x}}}")).collect::<Vec<String>>().join(" ")));
                    }
                    rest = &rest[a + z + 1..];
                }
                None => {
                    out.push(format!("{name}: a {{ has no matching }}"));
                    break;
                }
            }
        }
        if n.folder.split('/').any(|s| s == "..") {
            out.push(format!("{name}: the folder may not contain .."));
        }
        if n.rules.is_empty() && !n.leave && n.folder.trim().is_empty() {
            out.push(format!("{name}: has no folder"));
        }
        check_nodes(&n.rules, &name, out);
        if n.when.is_none() && (n.leave || n.rules.is_empty()) {
            catch_all = catch_all.or(Some(n.name.as_str()));
        }
    }
}

/// Mistakes in a rule set, in words. Empty when it is usable.
pub fn check(set: &RuleSet) -> Vec<String> {
    match &set.lanes {
        Some(lanes) => lanes.all().iter().filter(|(_, l)| l.action == Action::Rules).flat_map(|(name, l)| check_rules(&l.rules).into_iter().map(move |p| format!("{name}: {p}"))).collect(),
        None => check_rules(&set.rules),
    }
}

pub fn check_rules(rules: &[Node]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if rules.iter().all(|n| n.off) {
        out.push("there are no rules yet".to_string());
    }
    check_nodes(rules, "", &mut out);
    out
}

fn yearly(name: &str, from: &str, to: &str) -> Node {
    Node { name: name.into(), when: Some(Cond::When { from: from.into(), to: to.into(), yearly: true }), folder: "{year}/{date} - {name}".into(), ..Node::default() }
}

/// Starting points offered when there are no rules: (id, rules).
pub fn templates() -> Vec<(&'static str, Vec<Node>)> {
    vec![
        ("one_folder", vec![Node { name: "Everything".into(), folder: "{year}/{capture_date}".into(), ..Node::default() }]),
        (
            "best_of",
            vec![
                Node { name: "Best of".into(), when: Some(Cond::Stars { min: 4, max: 5 }), folder: "Best of {year}".into(), ..Node::default() },
                Node { name: "Everything else".into(), folder: "{year}".into(), ..Node::default() },
            ],
        ),
        ("seasons", vec![yearly("winter", "01-01", "03-20"), yearly("spring", "03-21", "06-20"), yearly("summer", "06-21", "09-20"), yearly("fall", "09-21", "12-31")]),
    ]
}
