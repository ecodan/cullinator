//! The Assistant's tools. Read tools answer from the shoot; `show` and `hide` change only what
//! is on screen; `propose_*` store a proposal that does nothing until the user approves it.
use super::llm::ToolDef;
use super::memory;
use super::session::{Kind, Proposal, State};
use crate::events::{Event, EventBus};
use crate::model::{Filter, Item, Mark, Sort};
use crate::shoot::Shoot;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Env<'a> {
    pub shoot: &'a Arc<Shoot>,
    pub state: &'a std::sync::Mutex<State>,
    pub bus: &'a EventBus,
    pub turn: u64,
    pub recent_folders: &'a [String],
}

/// The tools offered on a screen. On Organize nothing is moved from the chat: the Assistant
/// writes rules and settings, and the person runs the plan.
pub fn defs_for(module: &str) -> Vec<ToolDef> {
    defs().into_iter().filter(|d| module != "organize" || d.name != "propose_move").collect()
}

pub fn defs() -> Vec<ToolDef> {
    let t = |name: &str, description: &str, schema: Value| ToolDef { name: name.into(), description: description.into(), schema };
    let marks: Value = json!({ "type": "string", "enum": ["unmarked", "keep", "dump", "skip"] });
    let result: Value = json!({ "type": "string", "description": "A saved result such as r1, or @current / @selected" });
    vec![
        t("find_photos", "Find photos in the open shoot. Returns a saved result id (r1, r2...) to act on, the total, and the first few matches. All filters are optional and combine.", json!({
            "type": "object", "properties": {
                "mark": marks, "min_score": { "type": "integer", "minimum": 0, "maximum": 5 },
                "camera": { "type": "string", "description": "part of the camera model" },
                "kind": { "type": "string", "enum": ["raw", "jpeg", "heic"] },
                "folder": { "type": "string", "description": "folder relative to the shoot" },
                "about": { "type": "string", "description": "words describing what is in the photo (recognised on this Mac): people, screenshot, cow, mountain, text in the photo" },
                "name_contains": { "type": "string" },
                "captured_from": { "type": "string", "description": "ISO prefix, e.g. 2025-09-03 or 2025-09-03T10:15" },
                "captured_to": { "type": "string", "description": "ISO prefix, inclusive" },
                "within": result,
                "hidden": { "type": "string", "enum": ["include", "only"], "description": "hidden photos are left out unless asked" },
                "limit": { "type": "integer", "description": "how many matches to list (default 20); the result always holds all" }
            } })),
        t("shoot_summary", "Counts of the open shoot by mark, camera, day and folder, hidden photos, and how many are recognised.", json!({ "type": "object", "properties": {} })),
        t("list_folders", "Folders inside the shoot and recently opened folders (full paths).", json!({ "type": "object", "properties": {} })),
        t("show", "Change what the user sees: filter the grid, open a photo, or compare photos. Applied at once.", json!({
            "type": "object", "properties": {
                "marks": { "type": "array", "items": marks }, "about": { "type": "string" }, "min_score": { "type": "integer" },
                "folder": { "type": "string" }, "hidden": { "type": "string", "enum": ["leave_out", "include", "only"] },
                "open": { "type": "string", "description": "path of a photo to open" },
                "compare": { "type": "array", "items": { "type": "string" }, "description": "2 to 4 photo paths" }
            } })),
        t("filing_overview", "For the Organize screen: what there is to organize. Returns how many photos have each mark, what each lane is set to now, the photos marked keep grouped by day with time clusters (a new cluster starts after a 90 minute gap), cameras, star counts, and the folders already inside the keep lane's folder (reuse their names). Call this before writing rules; it is not needed just to change a lane's action.", json!({ "type": "object", "properties": {} })),
        t("set_filing_rules", "Set what the Organize screen will do with the photos of each mark. This moves nothing: the screen shows the plan and the user runs it. There are four lanes: keep, dump, skip, unmarked. Each lane has one action: \"folder\" (all its photos move into one folder), \"rules\" (its photos are filed under a folder by rules), \"trash\", or \"leave\". Give only the lanes you want to change; the others stay as they are on screen. `folder` is a full path, or just a name to make that folder beside the open folder (a peer of it, never inside it); leave it out if the person has not said where, and they will choose it on screen. For \"rules\": an ordered list, the first match wins. A rule: {name, when?, folder} or {name, when?, leave:true}. A group: {name, when?, folder (a prefix), rules:[...]}; a photo that matches a group but none of its rules falls through to the next rule. A rule without `when` matches everything (put it last as the else). Conditions (`when`): {type:\"when\", from, to} with dates 2025-09-01, date-times 2025-06-14T13:30, or times of day 13:30 at both ends; {type:\"when\", from:\"03-21\", to:\"06-20\", yearly:true} for every year; {type:\"camera\", is:[\"nikon\"]}; {type:\"file_type\", is:[\"raw\"]} (kinds raw, jpeg, heic, or extensions like dng); {type:\"stars\", min:4, max:5}; {type:\"all\"|\"any\", of:[...]}; {type:\"not\", cond:{...}}. Rule folder patterns are relative to the lane's folder and may use {year} {month} {date} (the rule's start date, or the season start in the photo's year) {capture_date} {name} (the rule's name) {cam} {text} (words the user types on the screen). Example for year/date - name folders: \"{year}/{date} - {name}\".", json!({
            "type": "object", "properties": {
                "lanes": { "type": "object", "properties": {
                    "keep": { "$ref": "#/$defs/lane" }, "dump": { "$ref": "#/$defs/lane" }, "skip": { "$ref": "#/$defs/lane" }, "unmarked": { "$ref": "#/$defs/lane" } } },
                "name": { "type": "string", "description": "a short name for this setup" }
            }, "required": ["lanes"],
            "$defs": { "lane": { "type": "object", "properties": {
                "action": { "type": "string", "enum": ["folder", "rules", "trash", "leave"] },
                "folder": { "type": "string" },
                "rules": { "type": "array", "items": { "type": "object" } } }, "required": ["action"] } } })),
        t("hide", "Hide (or unhide) the photos of a result. They stay in the folder with their marks. Applied at once; the user can undo.", json!({
            "type": "object", "properties": { "result": result, "hidden": { "type": "boolean" } }, "required": ["result", "hidden"] })),
        t("propose_marks", "Propose setting the keep/dump/skip mark of a result's photos. Nothing changes until the user approves.", json!({
            "type": "object", "properties": { "result": result, "mark": { "type": "string", "enum": ["keep", "dump", "skip", "none"] } }, "required": ["result", "mark"] })),
        t("propose_scores", "Propose setting the star rating (0 to 5) of a result's photos.", json!({
            "type": "object", "properties": { "result": result, "score": { "type": "integer", "minimum": 0, "maximum": 5 } }, "required": ["result", "score"] })),
        t("propose_move", "Propose moving a result's photos (with paired JPEGs and sidecars) into a folder. Files move on disk.", json!({
            "type": "object", "properties": { "result": result, "dest": { "type": "string", "description": "folder path. A relative path is INSIDE the open folder; for a folder beside the open folder (a peer of it) give the full path, built from the shoot path that list_folders returns" } }, "required": ["result", "dest"] })),
        t("read_help", "Look something up in Cullinator's user manual: how to do a task, what a feature, screen, shortcut, setting or command does. Give `query` (a few words) to get matching sections, or `id` (from the contents list or a query hit) to read one section or a whole chapter. Read-only.", json!({
            "type": "object", "properties": {
                "query": { "type": "string", "description": "a few words, e.g. four lanes" },
                "id": { "type": "string", "description": "a section id from the contents list, such as 05-organize#four-lanes; a chapter id such as 05-organize gives its opening and its section ids" }
            } })),
        t("remember", "Save one short fact about how this user wants things done, after they told you or chose it. It is shown to them and they can delete it.", json!({
            "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] })),
    ]
}

fn line(i: &Item, about: Option<String>) -> Value {
    let m = i.meta.as_ref();
    let mut v: Value = json!({
        "path": i.rel_path,
        "captured": m.and_then(|m| m.captured.clone()),
        "camera": m.and_then(|m| m.model.clone()),
        "mark": crate::model::Mark::as_str(i.mark), "stars": i.score,
    });
    if let Some(a) = about {
        v["recognised"] = json!(a);
    }
    if i.hidden {
        v["hidden"] = json!(true);
    }
    v
}

fn s<'v>(a: &'v Value, k: &str) -> Option<&'v str> {
    a.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty())
}

fn resolve(env: &Env, name: &str) -> Result<Vec<String>, String> {
    env.state.lock().unwrap().results.get(name).cloned().ok_or_else(|| format!("there is no saved result named {name}; call find_photos first"))
}

fn save_result(env: &Env, paths: Vec<String>) -> String {
    let mut st = env.state.lock().unwrap();
    st.next_result += 1;
    let name: String = format!("r{}", st.next_result);
    st.results.insert(name.clone(), paths);
    name
}

fn plural(n: usize) -> String {
    format!("{n} photo{}", if n == 1 { "" } else { "s" })
}

/// Run one tool. Returns (one-line summary for the chat, result text for the model).
pub fn run(env: &Env, name: &str, args: &Value) -> (String, String) {
    match run_inner(env, name, args) {
        Ok(r) => r,
        Err(e) => (format!("{name}: {e}"), json!({ "error": e }).to_string()),
    }
}

fn run_inner(env: &Env, name: &str, a: &Value) -> Result<(String, String), String> {
    match name {
        "find_photos" => {
            let items: Vec<Item> = env.shoot.items();
            let filter: Filter = Filter {
                status: s(a, "mark").unwrap_or("").to_string(),
                min_score: a.get("min_score").and_then(|v| v.as_u64()).unwrap_or(0).min(5) as u8,
                kinds: s(a, "kind").map(|k| vec![k.to_string()]).unwrap_or_default(),
                folder: s(a, "folder").map(String::from),
                about: s(a, "about").unwrap_or("").to_string(),
                hidden: s(a, "hidden").unwrap_or("leave_out").to_string(),
                ..Filter::default()
            };
            let (ids, _) = env.shoot.query(&filter, &Sort::default());
            let within: Option<Vec<String>> = match s(a, "within") {
                Some(w) => Some(resolve(env, w)?),
                None => None,
            };
            let camera: Option<String> = s(a, "camera").map(|c| c.to_lowercase());
            let name_has: Option<String> = s(a, "name_contains").map(|c| c.to_lowercase());
            let from: Option<&str> = s(a, "captured_from");
            let to: Option<&str> = s(a, "captured_to");
            let picked: Vec<&Item> = ids
                .iter()
                .filter_map(|id| items.get(*id as usize))
                .filter(|i| within.as_ref().map_or(true, |w| w.contains(&i.rel_path)))
                .filter(|i| camera.as_ref().map_or(true, |c| i.meta.as_ref().and_then(|m| m.model.as_ref()).map_or(false, |m| m.to_lowercase().contains(c))))
                .filter(|i| name_has.as_ref().map_or(true, |n| i.name.to_lowercase().contains(n)))
                .filter(|i| {
                    let cap: &str = i.meta.as_ref().and_then(|m| m.captured.as_deref()).unwrap_or("");
                    (from.is_none() || (!cap.is_empty() && cap >= from.unwrap())) && (to.is_none() || (!cap.is_empty() && cap <= format!("{}~", to.unwrap()).as_str()))
                })
                .collect();
            let limit: usize = a.get("limit").and_then(|v| v.as_u64()).unwrap_or(20).min(60) as usize;
            let shown: Vec<Value> = picked.iter().take(limit).map(|i| line(i, env.shoot.analysis_summary(&i.rel_path))).collect();
            let total: usize = picked.len();
            let result: String = save_result(env, picked.iter().map(|i| i.rel_path.clone()).collect());
            let (done, all) = env.shoot.analysis_progress();
            let mut out: Value = json!({ "result": result, "total": total, "shown": shown });
            if filter.about.is_empty() == false && done < all {
                out["not_yet_recognised"] = json!(all - done);
            }
            if !filter.about.is_empty() && all == 0 {
                out["note"] = json!("on-device recognition is not available or has not run, so content searches find nothing");
            }
            Ok((format!("Found {} ({result})", plural(total)), out.to_string()))
        }
        "shoot_summary" => {
            let items: Vec<Item> = env.shoot.items().into_iter().filter(|i| !i.gone).collect();
            let by = |f: &dyn Fn(&Item) -> String| -> BTreeMap<String, usize> {
                let mut m: BTreeMap<String, usize> = BTreeMap::new();
                for i in &items {
                    *m.entry(f(i)).or_default() += 1;
                }
                m
            };
            let (done, total) = env.shoot.analysis_progress();
            let out: Value = json!({
                "photos": items.len(),
                "by_mark": by(&|i| Mark::as_str(i.mark).to_string()),
                "by_camera": by(&|i| i.meta.as_ref().and_then(|m| m.model.clone()).unwrap_or_else(|| "unknown".into())),
                "by_day": by(&|i| i.meta.as_ref().and_then(|m| m.captured.clone()).map(|c| c.chars().take(10).collect()).unwrap_or_else(|| "unknown".into())),
                "by_folder": by(&|i| if i.folder.is_empty() { ".".into() } else { i.folder.clone() }),
                "hidden": items.iter().filter(|i| i.hidden).count(),
                "recognised": done, "recognition_total": total,
            });
            Ok(("Looked at the shoot summary".into(), out.to_string()))
        }
        "filing_overview" => {
            let draft = crate::settings::Settings::load().organize_draft;
            let mut days: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut cameras: BTreeMap<String, usize> = BTreeMap::new();
            let mut stars: BTreeMap<u8, usize> = BTreeMap::new();
            let (mut keep, mut no_time) = (0usize, 0usize);
            for i in env.shoot.items().iter().filter(|i| !i.gone && i.mark == Mark::Keep) {
                keep += 1;
                *stars.entry(i.score).or_default() += 1;
                *cameras.entry(i.meta.as_ref().and_then(|m| m.model.clone()).unwrap_or_else(|| "unknown".into())).or_default() += 1;
                match i.meta.as_ref().and_then(|m| m.captured.clone()).filter(|c| c.len() >= 19) {
                    Some(c) => days.entry(c[..10].to_string()).or_default().push(c),
                    None => no_time += 1,
                }
            }
            let by_day: Vec<Value> = days
                .into_iter()
                .map(|(day, mut times)| {
                    times.sort();
                    let mut clusters: Vec<(String, String, usize)> = Vec::new();
                    for t in &times {
                        let gap: i64 = clusters.last().and_then(|c| Some(crate::media_time::parse_naive(t)? - crate::media_time::parse_naive(&c.1)?)).unwrap_or(i64::MAX);
                        match clusters.last_mut() {
                            Some(c) if gap <= 90 * 60 => {
                                c.1 = t.clone();
                                c.2 += 1;
                            }
                            _ => clusters.push((t.clone(), t.clone(), 1)),
                        }
                    }
                    json!({ "day": day, "photos": times.len(), "clusters": clusters.iter().map(|c| json!({ "from": &c.0[11..16], "to": &c.1[11..16], "photos": c.2 })).collect::<Vec<Value>>() })
                })
                .collect();
            let lanes = crate::organize::plan::lanes_of(&draft, &crate::organize::plan::Options::default());
            let root_s: String = lanes.keep.folder.trim().to_string();
            let mut by_mark: BTreeMap<&str, usize> = BTreeMap::new();
            for i in env.shoot.items().iter().filter(|i| !i.gone) {
                *by_mark.entry(if i.mark == Mark::None { "unmarked" } else { i.mark.as_str() }).or_default() += 1;
            }
            let mut archive: Vec<String> = Vec::new();
            if std::path::Path::new(&root_s).is_absolute() {
                let root: std::path::PathBuf = std::path::PathBuf::from(&root_s);
                let dirs = |p: &std::path::Path| -> Vec<String> {
                    let mut v: Vec<String> = std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().map(String::from)).filter(|n| !n.starts_with('.')).collect();
                    v.sort();
                    v
                };
                for top in dirs(&root).into_iter().rev().take(6) {
                    let inner: Vec<String> = dirs(&root.join(&top));
                    archive.push(top.clone());
                    archive.extend(inner.into_iter().rev().take(40).map(|n| format!("{top}/{n}")));
                }
            }
            let out: Value = json!({
                "keepers": keep, "keepers_without_capture_time": no_time, "by_day": by_day, "by_camera": cameras, "by_stars": stars,
                "photos_by_mark": by_mark, "lanes_on_screen": lanes, "keep_folder": root_s, "keep_folder_contents_newest_first": archive,
                "note": "each mark is a lane with one action (folder, rules, trash, leave); set them with set_filing_rules",
            });
            Ok(("Looked at what would be filed".into(), out.to_string()))
        }
        "set_filing_rules" => {
            use crate::organize::plan::{lanes_of, plan, Options};
            use crate::organize::rules::{Action, Lane};
            let mut set = crate::settings::Settings::load().organize_draft;
            let mut lanes = lanes_of(&set, &Options::default());
            if set.lanes.is_none() && set.rules.is_empty() {
                lanes = Default::default();
            }
            let given = a.get("lanes").and_then(|l| l.as_object()).filter(|l| !l.is_empty()).ok_or("give at least one lane: keep, dump, skip or unmarked")?;
            let mut changed: Vec<String> = Vec::new();
            for (name, v) in given {
                let slot: &mut Lane = match name.as_str() {
                    "keep" => &mut lanes.keep,
                    "dump" => &mut lanes.dump,
                    "skip" => &mut lanes.skip,
                    "unmarked" => &mut lanes.unmarked,
                    other => return Err(format!("there is no lane named {other}; the lanes are keep, dump, skip and unmarked")),
                };
                let new: Lane = serde_json::from_value(v.clone()).map_err(|e| format!("{name} is not in the right shape: {e}"))?;
                if new.action == Action::Delete {
                    return Err("only the person can choose to delete for good; use trash".into());
                }
                // A folder already chosen on screen is kept unless a new one is given.
                let folder: String = if new.folder.trim().is_empty() { slot.folder.clone() } else { new.folder.clone() };
                *slot = Lane { folder, ..new };
                changed.push(name.clone());
            }
            if let Some(n) = s(a, "name") {
                set.name = n.to_string();
            }
            set.lanes = Some(lanes);
            set.root.clear();
            set.rules.clear();
            let problems: Vec<String> = crate::organize::rules::check(&set);
            if !problems.is_empty() {
                return Err(format!("fix these and call again: {}", problems.join("; ")));
            }
            let p = plan(&env.shoot, &set, &Options::default());
            let folders: Vec<Value> = p.folders.iter().map(|f| json!({ "lane": f.lane, "under": f.root, "folder": f.folder, "photos": f.photos, "new_folder": !f.exists, "first": f.first, "last": f.last })).collect();
            env.shoot.bus.emit(crate::events::Event::OrganizeRules { rules: serde_json::to_value(&set).unwrap_or_default(), options: json!({}) });
            let out: Value = json!({ "shown_on_screen": true, "plan": { "lanes": p.lanes, "folders": folders, "lanes_waiting_for_the_person_to_choose_a_folder": p.needs, "already_there": p.already_filed, "clashes": p.conflicts, "no_rule": p.no_rule.len(), "no_capture_time": p.no_time.len(), "unused_rules": p.unused_rules, "problems": p.problems }, "note": "nothing has moved; the person presses Organize on the screen to run this" });
            Ok((format!("Set up {} on the Organize screen (nothing moved yet)", changed.join(", ")), out.to_string()))
        }
        "list_folders" => {
            let mut folders: Vec<String> = env.shoot.items().iter().filter(|i| !i.gone && !i.folder.is_empty()).map(|i| i.folder.clone()).collect();
            folders.sort();
            folders.dedup();
            let out: Value = json!({ "shoot": env.shoot.root.to_string_lossy(), "folders_in_shoot": folders, "recent_folders": env.recent_folders });
            Ok(("Looked at the folders".into(), out.to_string()))
        }
        "show" => {
            let mut view: Value = json!({});
            let mut filter: Value = json!({});
            for k in ["marks", "about", "min_score", "folder", "hidden"] {
                if let Some(v) = a.get(k) {
                    filter[k] = v.clone();
                }
            }
            if filter.as_object().map_or(false, |o| !o.is_empty()) {
                view["filter"] = filter;
            }
            let items: Vec<Item> = env.shoot.items();
            let exists = |p: &str| items.iter().any(|i| i.rel_path == p && !i.gone);
            if let Some(p) = s(a, "open") {
                if !exists(p) {
                    return Err(format!("no photo at {p}"));
                }
                view["open"] = json!(p);
            }
            if let Some(list) = a.get("compare").and_then(|v| v.as_array()) {
                let paths: Vec<String> = list.iter().filter_map(|v| v.as_str().map(String::from)).filter(|p| exists(p)).collect();
                if paths.len() < 2 {
                    return Err("compare needs at least two photos that exist in the shoot".into());
                }
                view["compare"] = json!(paths.into_iter().take(4).collect::<Vec<String>>());
            }
            env.bus.emit(Event::AssistantView { turn: env.turn, view });
            Ok(("Changed the view".into(), json!({ "ok": true }).to_string()))
        }
        "hide" => {
            let paths: Vec<String> = resolve(env, s(a, "result").unwrap_or(""))?;
            let hidden: bool = a.get("hidden").and_then(|v| v.as_bool()).unwrap_or(true);
            let items: Vec<Item> = env.shoot.items();
            let ids: Vec<u32> = items.iter().filter(|i| !i.gone && paths.contains(&i.rel_path) && i.hidden != hidden).map(|i| i.id).collect();
            env.shoot.set_hidden(&ids, hidden).map_err(|e| format!("{e:#}"))?;
            env.state.lock().unwrap().screen_undo.push((env.turn, ids.clone(), hidden));
            let verb: &str = if hidden { "Hid" } else { "Unhid" };
            Ok((format!("{verb} {}", plural(ids.len())), json!({ "changed": ids.len() }).to_string()))
        }
        "propose_marks" | "propose_scores" | "propose_move" => {
            let paths: Vec<String> = resolve(env, s(a, "result").unwrap_or(""))?;
            if paths.is_empty() {
                return Err("that result has no photos, so there is nothing to propose. To act on photos by name, call find_photos (name_contains) first and use the result it returns".into());
            }
            let n: usize = paths.len();
            let (kind, summary): (Kind, String) = match name {
                "propose_marks" => {
                    let mark: Mark = Mark::parse(s(a, "mark").unwrap_or("")).ok_or("mark must be keep, dump, skip or none")?;
                    let text: String = if mark == Mark::None { format!("Clear the mark on {}", plural(n)) } else { format!("Mark {} as {}", plural(n), mark.as_str()) };
                    (Kind::Marks { mark }, text)
                }
                "propose_scores" => {
                    let score: u8 = a.get("score").and_then(|v| v.as_u64()).ok_or("score must be 0 to 5")?.min(5) as u8;
                    (Kind::Scores { score }, format!("Give {} {} star{}", plural(n), score, if score == 1 { "" } else { "s" }))
                }
                _ => {
                    let dest: String = s(a, "dest").ok_or("dest is needed")?.to_string();
                    let ids: Vec<u32> = ids_of(env, &paths);
                    let plan = env.shoot.plan_move(&ids, &dest).map_err(|e| format!("{e:#}"))?;
                    let mut text: String = format!("Move {} to {} (files move on disk)", plural(plan.moves.len()), plan.dest.display());
                    if !plan.clashes.is_empty() {
                        text += &format!("; {} left out: {}", plan.clashes.len(), plan.clashes.iter().take(3).cloned().collect::<Vec<String>>().join("; "));
                    }
                    if plan.moves.is_empty() {
                        return Err(format!("nothing could be moved: {}", plan.clashes.join("; ")));
                    }
                    (Kind::Move { dest }, text)
                }
            };
            let mut p: Proposal = Proposal { id: 0, turn: env.turn, kind, paths, summary: summary.clone(), status: "pending".into(), batch: None, prior: Vec::new() };
            p.id = env.shoot.save_proposal(&p).map_err(|e| format!("{e:#}"))?;
            let pv: Value = serde_json::to_value(&p).unwrap();
            env.state.lock().unwrap().transcript.push(json!({ "role": "proposal", "turn": env.turn, "proposal": pv }));
            env.bus.emit(Event::AssistantProposal { turn: env.turn, proposal: pv });
            Ok(("Prepared a proposal".into(), json!({ "proposal": p.id, "status": "waiting for the user to press Apply" }).to_string()))
        }
        "read_help" => {
            let query: Option<&str> = s(a, "query");
            let id: Option<&str> = s(a, "id");
            let text: String = crate::help::read(query, id)?;
            let what: String = id.filter(|i| !i.trim().is_empty()).map(String::from).or_else(|| query.map(String::from)).unwrap_or_default();
            Ok((format!("Looked up the manual: {what}"), text))
        }
        "remember" => {
            let text: &str = s(a, "text").ok_or("text is needed")?;
            let e = memory::add(text).map_err(|e| format!("{e:#}"))?;
            env.bus.emit(Event::AssistantRemembered { turn: env.turn, id: e.id, text: e.text.clone() });
            Ok((format!("Remembered: {}", e.text), json!({ "saved": true }).to_string()))
        }
        other => Err(format!("there is no tool named {other}")),
    }
}

pub fn ids_of(env: &Env, paths: &[String]) -> Vec<u32> {
    env.shoot.items().iter().filter(|i| !i.gone && paths.contains(&i.rel_path)).map(|i| i.id).collect()
}
