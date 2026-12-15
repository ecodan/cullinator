//! The user manual, compiled into the app.
//!
//! One source for the Help overlay, `cull docs` and (later) the Assistant: `docs/manual/*.md` is
//! embedded at build time, split at headings into sections, and rendered once. Raw HTML in the
//! markdown is escaped and only `https://` links leave the app, so the text can be shown as HTML.
use pulldown_cmark::{html, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The published overview video (unlisted).
pub const OVERVIEW_VIDEO_URL: &str = "https://youtu.be/1miKDW8XsaU";

/// Which part of the manual each screen's "?" opens. The UI asks for these by key.
pub const PANE_TOPICS: [(&str, &str); 10] = [
    ("import", "02-import"),
    ("cull", "03-culling"),
    ("compare", "03-culling#compare"),
    ("superimpose", "03-culling#superimpose"),
    ("edits", "04-quick-edits"),
    ("organize", "05-organize"),
    ("assistant", "06-assistant"),
    ("settings", "01-getting-started#settings"),
    ("shortcuts", "08-keyboard-shortcuts"),
    ("default", "01-getting-started"),
];

/// (slug, markdown) in reading order. A new chapter file must be added here.
const CHAPTERS: [(&str, &str); 12] = [
    ("01-getting-started", include_str!("../../../docs/manual/01-getting-started.md")),
    ("02-import", include_str!("../../../docs/manual/02-import.md")),
    ("03-culling", include_str!("../../../docs/manual/03-culling.md")),
    ("04-quick-edits", include_str!("../../../docs/manual/04-quick-edits.md")),
    ("05-organize", include_str!("../../../docs/manual/05-organize.md")),
    ("06-assistant", include_str!("../../../docs/manual/06-assistant.md")),
    ("07-sidecars", include_str!("../../../docs/manual/07-sidecars.md")),
    ("08-keyboard-shortcuts", include_str!("../../../docs/manual/08-keyboard-shortcuts.md")),
    ("09-command-line", include_str!("../../../docs/manual/09-command-line.md")),
    ("10-troubleshooting", include_str!("../../../docs/manual/10-troubleshooting.md")),
    ("11-extending", include_str!("../../../docs/manual/11-extending.md")),
    ("12-agents", include_str!("../../../docs/manual/12-agents.md")),
];

pub struct Section {
    /// `<chapter>` for a chapter's opening, else `<chapter>#<heading id>`.
    pub id: String,
    pub chapter: String,
    pub title: String,
    pub level: u8,
    pub html: String,
    /// Plain text, for search and for the Assistant.
    pub text: String,
}

/// GitHub's heading id rule, so the manual's own links also work when read on GitHub.
pub fn heading_id(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// A link target the app may show: another help page, or an `https://` address. Anything else
/// (scripts, files, relative paths) is dropped and only its text remains.
fn rewrite_link(dest: &str, this_chapter: &str) -> Option<String> {
    if let Some(anchor) = dest.strip_prefix('#') {
        return (!anchor.is_empty()).then(|| format!("help:{this_chapter}#{anchor}"));
    }
    if dest.starts_with("https://") {
        return Some(dest.to_string());
    }
    let (file, anchor): (&str, Option<&str>) = match dest.split_once('#') {
        Some((f, a)) => (f, Some(a)),
        None => (dest, None),
    };
    let slug: &str = file.strip_suffix(".md")?;
    if !CHAPTERS.iter().any(|(s, _)| *s == slug) {
        return None;
    }
    Some(match anchor {
        Some(a) if !a.is_empty() => format!("help:{slug}#{a}"),
        _ => format!("help:{slug}"),
    })
}

fn plain(events: &[Event]) -> String {
    let mut out: String = String::new();
    for e in events {
        match e {
            Event::Text(t) | Event::Code(t) => out.push_str(t),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            Event::End(TagEnd::TableCell) => out.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_) | TagEnd::TableRow | TagEnd::TableHead | TagEnd::CodeBlock) => out.push('\n'),
            _ => {}
        }
    }
    out
}

fn split_chapter(slug: &str, md: &str) -> Vec<Section> {
    let mut opts: Options = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    // Pass 1: make the events safe (no raw HTML, no foreign links).
    let mut events: Vec<Event> = Vec::new();
    let mut dropping: bool = false;
    let mut skipping_image: bool = false;
    for e in Parser::new_ext(md, opts) {
        match e {
            Event::Html(t) | Event::InlineHtml(t) => events.push(Event::Text(t)),
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => match rewrite_link(&dest_url, slug) {
                Some(d) => events.push(Event::Start(Tag::Link { link_type, dest_url: d.into(), title, id })),
                None => dropping = true,
            },
            Event::End(TagEnd::Link) if dropping => dropping = false,
            // Only https:// pictures may load; anything else is shown as its alt text.
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                if dest_url.starts_with("https://") {
                    events.push(Event::Start(Tag::Image { link_type, dest_url, title, id }));
                } else {
                    skipping_image = true;
                }
            }
            Event::End(TagEnd::Image) if skipping_image => skipping_image = false,
            other => events.push(other),
        }
    }
    // Pass 2: cut at headings.
    let mut sections: Vec<Section> = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut cur: Vec<Event> = Vec::new();
    let mut meta: Option<(String, String, u8)> = None; // (id, title, level)
    let mut i: usize = 0;
    let flush = |meta: &mut Option<(String, String, u8)>, cur: &mut Vec<Event>, sections: &mut Vec<Section>| {
        if let Some((id, title, level)) = meta.take() {
            let mut h: String = String::new();
            html::push_html(&mut h, cur.iter().cloned());
            // Skip the whole heading, however much inline markup its title has.
            let skip: usize = cur.iter().position(|e| matches!(e, Event::End(TagEnd::Heading(_)))).map(|p| p + 1).unwrap_or(cur.len());
            let body: &[Event] = &cur[skip..];
            sections.push(Section { id, chapter: slug.to_string(), title, level, html: h, text: plain(body) });
        }
        cur.clear();
    };
    while i < events.len() {
        if let Event::Start(Tag::Heading { level, .. }) = &events[i] {
            let lvl: u8 = match level { HeadingLevel::H1 => 1, HeadingLevel::H2 => 2, HeadingLevel::H3 => 3, _ => 0 };
            if lvl > 0 {
                let end: usize = events[i..].iter().position(|e| matches!(e, Event::End(TagEnd::Heading(_)))).map(|p| p + i).unwrap_or(i);
                let title: String = plain(&events[i + 1..end]).trim().to_string();
                flush(&mut meta, &mut cur, &mut sections);
                let id: String = if lvl == 1 {
                    slug.to_string()
                } else {
                    let base: String = heading_id(&title);
                    let n: &mut usize = used.entry(base.clone()).or_insert(0);
                    let id: String = if *n == 0 { format!("{slug}#{base}") } else { format!("{slug}#{base}-{n}") };
                    *n += 1;
                    id
                };
                meta = Some((id, title, lvl));
            }
        }
        cur.push(events[i].clone());
        i += 1;
    }
    flush(&mut meta, &mut cur, &mut sections);
    sections
}

pub fn sections() -> &'static [Section] {
    static ALL: OnceLock<Vec<Section>> = OnceLock::new();
    ALL.get_or_init(|| CHAPTERS.iter().flat_map(|(slug, md)| split_chapter(slug, md)).collect())
}

fn chapter_title(slug: &str) -> &'static str {
    sections().iter().find(|s| s.id == slug).map(|s| s.title.as_str()).unwrap_or("")
}

/// Lowercase hex SHA-256 of every chapter's bytes in chapter order: the same value as
/// `cat docs/manual/[0-9]*.md | shasum -a 256`. Release checks compare it with the files, to prove
/// the manual inside a build is the one in the repository.
pub fn manual_hash() -> String {
    let mut h: Sha256 = Sha256::new();
    for (_, md) in CHAPTERS.iter() {
        h.update(md.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn index() -> Value {
    let chapters: Vec<Value> = CHAPTERS
        .iter()
        .map(|(slug, _)| {
            let secs: Vec<Value> = sections()
                .iter()
                .filter(|s| s.chapter == *slug && s.level > 1)
                .map(|s| json!({ "id": s.id, "title": s.title, "level": s.level }))
                .collect();
            json!({ "slug": slug, "title": chapter_title(slug), "sections": secs })
        })
        .collect();
    let panes: serde_json::Map<String, Value> = PANE_TOPICS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    json!({ "video_url": OVERVIEW_VIDEO_URL, "manual_hash": manual_hash(), "panes": panes, "chapters": chapters })
}

fn neighbour(s: Option<&Section>) -> Value {
    s.map(|s| json!({ "id": s.id, "title": s.title })).unwrap_or(Value::Null)
}

/// One page: a chapter slug gives the whole chapter, a section id gives just that section.
pub fn page(id: &str) -> Result<Value, String> {
    let all: &[Section] = sections();
    let pos: usize = all.iter().position(|s| s.id == id).ok_or_else(|| format!("no help page named {id}"))?;
    let s: &Section = &all[pos];
    if !id.contains('#') {
        let html: String = all.iter().filter(|x| x.chapter == s.chapter).map(|x| x.html.as_str()).collect();
        let chapters: Vec<&Section> = all.iter().filter(|x| !x.id.contains('#')).collect();
        let at: usize = chapters.iter().position(|c| c.id == id).unwrap_or(0);
        let prev: Option<&Section> = at.checked_sub(1).map(|i| chapters[i]);
        return Ok(json!({ "id": s.id, "title": s.title, "chapter": s.chapter, "chapter_title": s.title, "html": html,
            "prev": neighbour(prev), "next": neighbour(chapters.get(at + 1).copied()) }));
    }
    Ok(json!({ "id": s.id, "title": s.title, "chapter": s.chapter, "chapter_title": chapter_title(&s.chapter), "html": s.html,
        "prev": neighbour(pos.checked_sub(1).map(|i| &all[i])), "next": neighbour(all.get(pos + 1)) }))
}

/// Only a plain `https://host/...` address may be opened in the browser: no other scheme, no
/// spaces or control characters that could smuggle in a second argument.
pub fn is_openable_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host: &str = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A page as plain text (a chapter slug gives the whole chapter), for the command line.
pub fn text(id: &str) -> Result<String, String> {
    let all: &[Section] = sections();
    let s: &Section = all.iter().find(|s| s.id == id).ok_or_else(|| format!("no help page named {id}"))?;
    if id.contains('#') {
        return Ok(format!("{}\n\n{}", s.title, s.text.trim()));
    }
    Ok(all.iter().filter(|x| x.chapter == s.chapter).map(|x| format!("{}\n\n{}", x.title, x.text.trim())).collect::<Vec<String>>().join("\n\n"))
}

/// Every word must appear; a word in the title outweighs any number of mentions in the body.
pub fn search(query: &str) -> Vec<Value> {
    let mut words: Vec<String> = Vec::new();
    for w in query.split_whitespace() {
        let w: String = w.to_lowercase();
        if !words.contains(&w) && words.len() < 10 {
            words.push(w);
        }
    }
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(usize, usize, &Section)> = Vec::new();
    for (order, s) in sections().iter().enumerate() {
        let title: String = s.title.to_lowercase();
        let text: String = s.text.to_lowercase();
        let mut score: usize = 0;
        let mut all: bool = true;
        for w in &words {
            let in_title: bool = title.contains(w.as_str());
            let n: usize = text.matches(w.as_str()).count();
            if !in_title && n == 0 {
                all = false;
                break;
            }
            score += if in_title { 10 } else { 0 } + n.min(5);
        }
        if all {
            hits.push((score, order, s));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter()
        .take(20)
        .map(|(_, _, s)| {
            let line: &str = s.text.lines().find(|l| l.to_lowercase().contains(words[0].as_str())).or_else(|| s.text.lines().next()).unwrap_or("").trim();
            let snippet: String = if line.chars().count() > 160 { format!("{}…", line.chars().take(160).collect::<String>()) } else { line.to_string() };
            json!({ "id": s.id, "title": s.title, "chapter": s.chapter, "chapter_title": chapter_title(&s.chapter), "snippet": snippet })
        })
        .collect()
}

/// Most characters one `read` returns: a whole chapter would crowd out the conversation.
const READ_LIMIT: usize = 8000;
const READ_CUT_NOTE: &str = "[cut] Ask for one section by id to read the rest.";
/// Hits a query returns to the Assistant; it can narrow the query or read one.
const READ_HITS: usize = 5;

/// The manual's table of contents for the Assistant's prompt: chapter and section ids and titles
/// only. It is built from the compiled-in manual so it cannot drift from it.
pub fn contents() -> String {
    let mut out: String = String::new();
    for (slug, _) in CHAPTERS.iter() {
        out += &format!("- {slug}: {}\n", chapter_title(slug));
        for s in sections().iter().filter(|s| s.chapter == *slug && s.level > 1) {
            // The id is the chapter's slug plus this anchor, so the slug is written once.
            out += &format!("  #{}: {}\n", s.id.split_once('#').map_or("", |p| p.1), s.title);
        }
    }
    out
}

/// Cuts `s` to `READ_LIMIT` characters (never inside one) and says so.
fn cut(s: &str) -> String {
    match s.char_indices().nth(READ_LIMIT) {
        Some((at, _)) => format!("{}\n{READ_CUT_NOTE}", &s[..at]),
        None => s.to_string(),
    }
}

/// A chapter as its opening text and the ids of its sections. Whole chapters are long and the
/// conversation keeps every tool result, so the model is steered to read one section at a time.
fn chapter_overview(id: &str) -> Result<String, String> {
    let lead: &Section = sections().iter().find(|s| s.id == id).ok_or_else(|| format!("no help page named {id}"))?;
    let mut out: String = format!("{}\n\n{}\n\nSections (read one by its id):\n", lead.title, lead.text.trim());
    for s in sections().iter().filter(|s| s.chapter == lead.chapter && s.level > 1) {
        out += &format!("- {}: {}\n", s.id, s.title);
    }
    Ok(cut(&out))
}

/// What the Assistant's `read_help` tool returns: hits for a query, or one page as plain text.
pub fn read(query: Option<&str>, id: Option<&str>) -> Result<String, String> {
    let id: &str = id.map(str::trim).unwrap_or("");
    let query: &str = query.map(str::trim).unwrap_or("");
    if !id.is_empty() {
        if !id.contains('#') {
            return chapter_overview(id);
        }
        return text(id).map(|t| cut(&t));
    }
    if query.is_empty() {
        return Err("give a query or an id".into());
    }
    let hits: Vec<Value> = search(query).into_iter().take(READ_HITS).collect();
    if hits.is_empty() {
        return Ok(format!("No manual page matches \"{query}\". Try fewer or different words."));
    }
    Ok(hits
        .iter()
        .map(|h| format!("{} — {}: {}", h["id"].as_str().unwrap_or(""), h["title"].as_str().unwrap_or(""), h["snippet"].as_str().unwrap_or("")))
        .collect::<Vec<String>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_id_follows_github() {
        assert_eq!(heading_id("Proposals: nothing changes until you press Apply"), "proposals-nothing-changes-until-you-press-apply");
        assert_eq!(heading_id("Advanced: agents.json and prompts"), "advanced-agentsjson-and-prompts");
        assert_eq!(heading_id("Compare"), "compare");
    }

    #[test]
    fn repeated_headings_get_suffixes_and_ids_are_unique() {
        let secs: Vec<Section> = split_chapter("x", "# X\n\nlead\n\n## Same\n\na\n\n## Same\n\nb\n\n### Same\n\nc\n");
        let ids: Vec<&str> = secs.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["x", "x#same", "x#same-1", "x#same-2"]);
    }

    #[test]
    fn contents_lists_every_chapter_and_section_anchors_but_no_body() {
        let c: String = contents();
        for (slug, _) in CHAPTERS.iter() {
            assert!(c.contains(&format!("- {slug}: ")), "missing chapter {slug}");
        }
        let sec: &Section = sections().iter().find(|s| s.id.contains('#') && s.text.trim().lines().count() > 1).unwrap();
        let anchor: &str = sec.id.split_once('#').unwrap().1;
        assert!(c.contains(&format!("#{anchor}: {}", sec.title)), "missing section {anchor}");
        let body_line: &str = sec.text.trim().lines().find(|l| l.trim().len() > 40).unwrap().trim();
        assert!(!c.contains(body_line), "body text leaked into contents");
    }

    #[test]
    fn contents_is_compact() {
        // It rides in every model call; each chapter slug is written once, not on every line.
        let n: usize = contents().len();
        assert!(n < 6000, "contents is {n} bytes");
    }

    #[test]
    fn read_by_query_returns_titled_hits() {
        let r: String = read(Some("organize lanes"), None).unwrap();
        assert!(r.contains("05-organize"), "{r}");
        assert!(r.lines().count() <= 5, "{r}");
    }

    #[test]
    fn read_with_no_hits_says_so() {
        let r: String = read(Some("zzzqqqxxx"), None).unwrap();
        assert!(r.contains("No manual page matches"), "{r}");
    }

    #[test]
    fn read_by_id_returns_section_text() {
        let id: &str = "05-organize";
        let r: String = read(None, Some(id)).unwrap();
        assert!(r.contains(text(id).unwrap().lines().nth(2).unwrap()), "{r}");
    }

    #[test]
    fn read_unknown_id_is_an_error() {
        assert_eq!(read(None, Some("nope#x")).unwrap_err(), "no help page named nope#x");
    }

    #[test]
    fn read_needs_query_or_id() {
        assert_eq!(read(None, None).unwrap_err(), "give a query or an id");
        assert_eq!(read(Some("  "), Some("")).unwrap_err(), "give a query or an id");
    }

    #[test]
    fn reading_a_chapter_gives_its_lead_and_section_ids_not_the_whole_chapter() {
        let r: String = read(None, Some("05-organize")).unwrap();
        for sec in sections().iter().filter(|s| s.chapter == "05-organize" && s.level > 1) {
            assert!(r.contains(&sec.id), "missing {}", sec.id);
        }
        assert!(r.chars().count() < READ_LIMIT, "a chapter read must stay small: it is kept in the conversation");
    }

    #[test]
    fn read_tool_examples_name_real_pages() {
        // The tool's own description is copied by models; its examples must resolve.
        let def = crate::assistant::tools::defs().into_iter().find(|d| d.name == "read_help").unwrap();
        let d: String = format!("{} {}", def.description, def.schema);
        let ids: Vec<&str> = d.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '#')).filter(|w| w.len() > 3 && w.as_bytes()[0].is_ascii_digit() && w.contains('-')).collect();
        assert!(!ids.is_empty(), "the description should show an example id");
        for id in ids {
            assert!(text(id).is_ok(), "example id {id} does not exist");
        }
    }

    #[test]
    fn cut_never_splits_a_multibyte_char() {
        let s: String = "é".repeat(READ_LIMIT + 10);
        let c: String = cut(&s);
        assert!(c.ends_with(READ_CUT_NOTE));
        assert_eq!(c.chars().filter(|x| *x == 'é').count(), READ_LIMIT);
    }

    #[test]
    fn heading_with_code_leaves_no_stray_text() {
        let secs: Vec<Section> = split_chapter("x", "# 9. The command line (`cull`)\n\nbody words\n");
        assert_eq!(secs[0].text.trim(), "body words");
    }

    #[test]
    fn only_https_images_survive() {
        let secs: Vec<Section> = split_chapter("x", "# X\n\n![a](file:///etc/passwd) ![b](https://example.com/b.png) ![c](http://t.example/c.png)\n");
        let html: &str = &secs[0].html;
        assert!(!html.contains("file:///"), "{html}");
        assert!(!html.contains("http://t.example"), "{html}");
        assert!(html.contains("https://example.com/b.png"), "{html}");
    }

    #[test]
    fn raw_html_is_escaped() {
        let secs: Vec<Section> = split_chapter("x", "# X\n\n<script>alert(1)</script>\n\ntext <b>bold</b> end\n");
        assert!(!secs[0].html.contains("<script"), "{}", secs[0].html);
        assert!(!secs[0].html.contains("<b>"), "{}", secs[0].html);
        assert!(secs[0].html.contains("&lt;script&gt;"));
    }

    #[test]
    fn links_are_rewritten_or_dropped() {
        let md: &str = "# X\n\n[a](07-sidecars.md#sidecars-follow-the-photo) [b](07-sidecars.md) [c](https://youtu.be/x) [d](javascript:alert\\(1\\)) [e](../x.md) [f](mailto:a@b.c)\n";
        let html: String = split_chapter("x", md).remove(0).html;
        assert!(html.contains(r#"href="help:07-sidecars#sidecars-follow-the-photo""#), "{html}");
        assert!(html.contains(r#"href="help:07-sidecars""#), "{html}");
        assert!(html.contains(r#"href="https://youtu.be/x""#), "{html}");
        let same: String = split_chapter("x", "# X\n\n[g](#compare)\n").remove(0).html;
        assert!(same.contains(r#"href="help:x#compare""#), "{same}");
        for bad in ["javascript", "../x", "mailto"] {
            assert!(!html.contains(&format!("href=\"{bad}")), "{html}");
        }
        assert!(html.contains(">d<") || html.contains(">d ") || html.contains(" d "), "link text must survive: {html}");
    }

    #[test]
    fn search_ranks_titles_first_and_requires_every_word() {
        let hits = search("superimpose");
        assert!(!hits.is_empty());
        assert_eq!(hits[0]["id"], "03-culling#superimpose", "{:?}", hits.iter().map(|h| h["id"].clone()).collect::<Vec<_>>());
        assert!(search("superimpose zzzzqqqq").is_empty());
        assert!(hits.len() <= 20);
    }

    #[test]
    fn search_survives_odd_input() {
        assert!(search("").is_empty());
        assert!(search("   ").is_empty());
        for q in ["(", "a", ".*", "[", "\\", "%", "\u{0}"] {
            let _ = search(q);
        }
        let long: String = "word ".repeat(2000);
        let started = std::time::Instant::now();
        let _ = search(&long);
        assert!(started.elapsed().as_secs() < 2);
    }

    #[test]
    fn openable_urls() {
        assert!(is_openable_url("https://youtu.be/1miKDW8XsaU"));
        for bad in ["http://x.com", "file:///etc/passwd", "javascript:alert(1)", "https://", "https:// ", "https://a b", "https://a.com/\nx", "", "HTTPS://x.com ", "ftp://x.com", "//x.com"] {
            assert!(!is_openable_url(bad), "{bad:?}");
        }
    }

    fn manual_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual")
    }

    #[test]
    fn every_chapter_file_on_disk_is_compiled_in() {
        for entry in std::fs::read_dir(manual_dir()).unwrap() {
            let name: String = entry.unwrap().file_name().to_string_lossy().to_string();
            let numbered: bool = name.ends_with(".md") && name.chars().next().is_some_and(|c| c.is_ascii_digit());
            if numbered {
                let stem: &str = name.trim_end_matches(".md");
                assert!(CHAPTERS.iter().any(|(slug, _)| *slug == stem), "docs/manual/{name} is not in CHAPTERS in help.rs, so it would not ship in the app");
            }
        }
    }

    #[test]
    fn manual_hash_matches_the_files() {
        let mut names: Vec<String> = std::fs::read_dir(manual_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".md") && n.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .collect();
        names.sort();
        let mut all: Vec<u8> = Vec::new();
        for n in &names {
            all.extend(std::fs::read(manual_dir().join(n)).unwrap());
        }
        let want: String = Sha256::digest(&all).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(manual_hash(), want);
        assert_eq!(index()["manual_hash"], want);
    }

    #[test]
    fn manual_integrity() {
        let idx = index();
        assert_eq!(idx["chapters"].as_array().unwrap().len(), 12);
        let mut seen = std::collections::HashSet::new();
        for s in sections() {
            assert!(seen.insert(s.id.clone()), "duplicate id {}", s.id);
            assert!(!s.html.trim().is_empty(), "empty section {}", s.id);
            assert!(!s.html.contains("<script"), "{}", s.id);
        }
        for ch in idx["chapters"].as_array().unwrap() {
            assert!(!ch["sections"].as_array().unwrap().is_empty(), "{}", ch["slug"]);
        }
        for (key, id) in PANE_TOPICS {
            assert!(page(id).is_ok(), "pane {key} points at missing {id}");
        }
        for s in sections() {
            let mut rest: &str = &s.html;
            while let Some(i) = rest.find("href=\"help:") {
                rest = &rest[i + 11..];
                let id: &str = &rest[..rest.find('"').unwrap()];
                assert!(page(id).is_ok(), "{} links to missing help:{id}", s.id);
            }
        }
    }
}
