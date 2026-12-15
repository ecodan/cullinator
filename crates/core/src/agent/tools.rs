//! The tools an outside agent gets. Each is a thin mapping onto a core `Request`, so an agent
//! can do exactly what a front end can and nothing more. Tools are classed `read` or `change`
//! in `defs()`, and `call` checks that class once: reading is always allowed, changing needs the
//! person's Settings switch. Deleting for good and overwriting files are never offered.
use crate::api::{Core, Request};
use crate::events::Event;
use crate::import::plan::Conflict;
use crate::model::{Filter, Item, Mark, Meta, Sort};
use crate::shoot::Shoot;
use crate::organize::{plan::{lanes_of, Options as OrganizeOptions}, rules::{Action, Lanes, RuleSet}};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// Most photos one `list_photos` call returns.
const MAX_ROWS: usize = 200;
const DEFAULT_ROWS: usize = 50;

pub const SWITCH_OFF: &str = "Changing things is switched off. In Cullinator open Settings, then Outside agents, and turn on \"Let outside agents change things\"; then try again. Looking at photos still works.";

#[derive(Clone, Debug)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    /// JSON Schema of the arguments.
    pub schema: Value,
    /// Whether the tool changes a photo, a file, the screen or settings.
    pub changes: bool,
}

fn t(name: &str, description: &str, changes: bool, schema: Value) -> ToolDef {
    ToolDef { name: name.into(), description: description.into(), schema, changes }
}

fn photos_arg() -> Value {
    json!({
        "paths": { "type": "array", "items": { "type": "string" }, "description": "photo paths relative to the open folder, as list_photos returns them" },
        "ids": { "type": "array", "items": { "type": "integer" }, "description": "photo ids, as list_photos returns them (use paths or ids)" }
    })
}

pub fn defs() -> Vec<ToolDef> {
    let filter: Value = json!({ "type": "object", "description": "optional; default is the photos in scope (what the grid shows)", "properties": {
        "status": { "type": "string", "description": "all, unmarked, keep, dump or skip" },
        "min_score": { "type": "integer", "description": "at least this many stars" },
        "cameras": { "type": "array", "items": { "type": "string" } },
        "kinds": { "type": "array", "items": { "type": "string" }, "description": "raw, jpeg, heic ..." },
        "folder": { "type": "string" },
        "about": { "type": "string", "description": "words local recognition found in the photo" },
        "hidden": { "type": "string", "description": "leave_out (default), include or only" } } });
    let rules: Value = json!({ "type": "object", "description": "a filing rule set exactly as the Organize screen keeps it: {name, lanes:{keep,dump,skip,unmarked}} where a lane is {action: folder|rules|trash|leave, folder, rules:[...]}. read_help('05-organize') explains the lanes and rules." });
    let options: Value = json!({ "type": "object", "description": "optional: {on_conflict: skip|keep_both, text}" });
    vec![
        t("get_status", "Which folder is open and how far its thumbnails and recognition have got.", false, json!({ "type": "object", "properties": {} })),
        t("get_scope", "The photos in scope: the filter the grid is showing right now (everything until a folder has been browsed), with how many photos match and the counts per mark.", false, json!({ "type": "object", "properties": {} })),
        t("list_photos", "List photos with id, path, mark (none, keep, dump, skip), stars (0 to 5), camera, capture time and kind. By default the photos in scope; give `filter` to look at others. Pages of up to 200: `more` says how many remain after this page.", false, json!({ "type": "object", "properties": {
            "filter": filter, "sort": { "type": "object", "description": "optional: {by, descending}" },
            "limit": { "type": "integer", "description": "default 50, at most 200" }, "offset": { "type": "integer" } } })),
        t("get_photo", "One photo in full: mark, stars, camera, lens, exposure, size, hidden, and what local recognition found in it.", false, json!({ "type": "object", "properties": { "path": { "type": "string" }, "id": { "type": "integer" } } })),
        t("read_help", "Look something up in Cullinator's user manual. Give `query` (a few words) or `id` (a section or chapter id). Read-only.", false, json!({ "type": "object", "properties": { "query": { "type": "string" }, "id": { "type": "string" } } })),
        t("organize_templates", "Example filing rule sets to start from.", false, json!({ "type": "object", "properties": {} })),
        t("organize_try", "Where a rule set would file one made-up photo. Nothing is touched.", false, json!({ "type": "object", "properties": { "rules": rules, "captured": { "type": "string", "description": "2025-06-14T13:30" }, "camera": { "type": "string" }, "stars": { "type": "integer" }, "ext": { "type": "string" }, "text": { "type": "string" } }, "required": ["rules", "captured"] })),
        t("organize_plan", "The filing plan for the open folder under a rule set: counts per lane, folders, clashes. Nothing moves. Its `to_file` and `dumps` counts are what organize_run needs.", false, json!({ "type": "object", "properties": { "rules": rules, "options": options }, "required": ["rules"] })),
        t("organize_status", "Progress of a running Organize, or how the last one ended.", false, json!({ "type": "object", "properties": {} })),
        t("import_sources", "Cards that are plugged in (volumes with a DCIM folder).", false, json!({ "type": "object", "properties": {} })),
        t("import_scan", "Read a card or folder once in the background (it becomes the scan the Import screen shows). Nothing is written. Then poll import_status.", true, json!({ "type": "object", "properties": { "source": { "type": "string" } }, "required": ["source"] })),
        t("import_plan", "What an import would do with the scanned source: names, folders, duplicates. Nothing is written.", false, json!({ "type": "object", "properties": { "options": { "type": "object", "description": "{dest, also, pattern, subfolder, text, on_conflict: skip|keep_both, shifts, codes, creator, rights, copy_other, verify_source, manifest}; read_help('02-import')" }, "limit": { "type": "integer" }, "only": { "type": "string" } }, "required": ["options"] })),
        t("import_status", "Progress of a running scan or import, or how the last one ended.", false, json!({ "type": "object", "properties": {} })),
        t("open_folder", "Open a folder of photos (this changes what the person sees).", true, json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] })),
        t("set_marks", "Set the keep, dump, skip or none mark of photos.", true, json!({ "type": "object", "properties": { "paths": photos_arg()["paths"], "ids": photos_arg()["ids"], "mark": { "type": "string", "enum": ["keep", "dump", "skip", "none"] } }, "required": ["mark"] })),
        t("set_stars", "Set the star rating (0 to 5) of photos. It goes to the .xmp sidecars when the person has that setting on.", true, json!({ "type": "object", "properties": { "paths": photos_arg()["paths"], "ids": photos_arg()["ids"], "stars": { "type": "integer", "minimum": 0, "maximum": 5 } }, "required": ["stars"] })),
        t("organize_set_rules", "Put a rule set on the Organize screen for the person to review. Moves nothing.", true, json!({ "type": "object", "properties": { "rules": rules }, "required": ["rules"] })),
        t("organize_run", "Run a filing plan in the background; poll organize_status. Pass the `to_file` and `dumps` counts from the organize_plan you just looked at: it is refused if the photos changed since. Keepers move, dumps go to the Trash; deleting for good is not available.", true, json!({ "type": "object", "properties": { "rules": rules, "options": options, "to_file": { "type": "integer" }, "dumps": { "type": "integer" } }, "required": ["rules", "to_file", "dumps"] })),
        t("organize_cancel", "Stop a running Organize.", true, json!({ "type": "object", "properties": {} })),
        t("import_run", "Run an import in the background (verified copies, renaming per the pattern); poll import_status. Existing files are never overwritten.", true, json!({ "type": "object", "properties": { "options": { "type": "object", "description": "as for import_plan" } }, "required": ["options"] })),
        t("import_cancel", "Stop a running import.", true, json!({ "type": "object", "properties": {} })),
    ]
}

fn request(op: &str, args: &Value) -> Result<Request, String> {
    let mut v: Value = if args.is_object() { args.clone() } else { json!({}) };
    v["op"] = json!(op);
    serde_json::from_value(v).map_err(|e| format!("those arguments do not fit {op}: {e}"))
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).filter(|v| !v.is_empty())
}

fn number(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(|v| v.as_u64()).map(|n| n as usize)
}

/// The photos an argument names, by path or id; an unknown one is named in the error.
fn photo_ids(core: &Core, args: &Value) -> Result<Vec<u32>, String> {
    let shoot: Arc<Shoot> = core.shoot().ok_or("no folder is open")?;
    let items: Vec<Item> = shoot.items();
    let mut ids: Vec<u32> = Vec::new();
    for p in args.get("paths").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
        let item: &Item = items.iter().find(|i| i.rel_path == p && !i.gone).ok_or_else(|| format!("there is no photo at {p}; use the paths list_photos returns"))?;
        ids.push(item.id);
    }
    for id in args.get("ids").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_u64()) {
        let item: &Item = items.iter().find(|i| i.id as u64 == id && !i.gone).ok_or_else(|| format!("there is no photo with id {id}"))?;
        ids.push(item.id);
    }
    if ids.is_empty() {
        return Err("name the photos with `paths` (or `ids`)".into());
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn row(i: &Item) -> Value {
    let m: Option<&Meta> = i.meta.as_ref();
    json!({
        "id": i.id, "path": i.rel_path, "mark": Mark::as_str(i.mark), "stars": i.score, "kind": i.kind,
        "camera": m.and_then(|m| m.model.clone()), "captured": m.and_then(|m| m.captured.clone()), "hidden": i.hidden,
    })
}

/// Rules that would delete for good are never run or shown by an agent.
fn refuse_delete(rules: &RuleSet, options: &OrganizeOptions) -> Result<(), String> {
    let lanes: Lanes = lanes_of(rules, options);
    if [&lanes.keep, &lanes.dump, &lanes.skip, &lanes.unmarked].iter().any(|l| l.action == Action::Delete) {
        return Err("Deleting for good is only for the person to choose. Use the trash action for dumps.".into());
    }
    Ok(())
}

pub fn call(core: &Core, name: &str, args: &Value) -> Result<Value, String> {
    let def: ToolDef = defs().into_iter().find(|d| d.name == name).ok_or_else(|| format!("there is no tool named {name}"))?;
    if def.changes && !core.agents_may_change() {
        return Err(SWITCH_OFF.into());
    }
    match name {
        "get_status" => core.handle(Request::Status),
        "get_scope" => {
            let (filter, sort): (Filter, Sort) = core.scope();
            let shoot: Arc<Shoot> = core.shoot().ok_or("no folder is open")?;
            let (ids, counts) = shoot.query(&filter, &sort);
            Ok(json!({ "filter": filter, "sort": sort, "photos_in_scope": ids.len(), "counts": counts }))
        }
        "list_photos" => {
            let shoot: Arc<Shoot> = core.shoot().ok_or("no folder is open")?;
            let scope: (Filter, Sort) = core.scope();
            let filter: Filter = match args.get("filter") {
                Some(f) if !f.is_null() => serde_json::from_value(f.clone()).map_err(|e| format!("filter is not in the right shape: {e}"))?,
                _ => scope.0.clone(),
            };
            let sort: Sort = match args.get("sort") {
                Some(s) if !s.is_null() => serde_json::from_value(s.clone()).map_err(|e| format!("sort is not in the right shape: {e}"))?,
                _ => scope.1.clone(),
            };
            let (ids, counts) = shoot.query(&filter, &sort);
            let limit: usize = number(args, "limit").unwrap_or(DEFAULT_ROWS).clamp(1, MAX_ROWS);
            let offset: usize = number(args, "offset").unwrap_or(0).min(ids.len());
            let by_id: HashMap<u32, Item> = shoot.items().into_iter().map(|i| (i.id, i)).collect();
            let page: Vec<Value> = ids.iter().skip(offset).take(limit).filter_map(|id| by_id.get(id)).map(row).collect();
            let more: usize = ids.len().saturating_sub(offset + page.len());
            Ok(json!({ "total": ids.len(), "offset": offset, "photos": page, "more": more, "counts": counts }))
        }
        "get_photo" => {
            let shoot: Arc<Shoot> = core.shoot().ok_or("no folder is open")?;
            let items: Vec<Item> = shoot.items();
            let item: &Item = match (text(args, "path"), args.get("id").and_then(|v| v.as_u64())) {
                (Some(p), _) => items.iter().find(|i| i.rel_path == p && !i.gone).ok_or_else(|| format!("there is no photo at {p}; use the paths list_photos returns"))?,
                (None, Some(id)) => items.iter().find(|i| i.id as u64 == id && !i.gone).ok_or_else(|| format!("there is no photo with id {id}"))?,
                _ => return Err("give the photo's `path` (or `id`)".into()),
            };
            let mut out: Value = row(item);
            if let Some(m) = &item.meta {
                out["lens"] = json!(m.lens);
                out["exposure"] = json!(m.exposure);
                out["f_number"] = json!(m.f_number);
                out["iso"] = json!(m.iso);
                out["width"] = json!(m.width);
                out["height"] = json!(m.height);
            }
            out["size"] = json!(item.size);
            out["recognised"] = json!(shoot.analysis_summary(&item.rel_path));
            Ok(out)
        }
        "read_help" => crate::help::read(text(args, "query"), text(args, "id")).map(|body| json!({ "text": body })),
        "organize_templates" => core.handle(Request::OrganizeTemplates),
        "organize_try" => core.handle(request("organize_try", args)?),
        "organize_plan" => {
            // Worked out here, not through the screen's own request, which would also save these
            // rules as the person's draft.
            if let Request::OrganizePlan { rules, options } = request("organize_plan", args)? {
                let shoot: Arc<Shoot> = core.shoot().ok_or("no folder is open")?;
                Ok(crate::organize::plan_json(&crate::organize::plan::plan(&shoot, &rules, &options), 500))
            } else {
                Err("those arguments do not fit organize_plan".into())
            }
        }
        "organize_status" => core.handle(Request::OrganizeStatus),
        "import_sources" => core.handle(Request::ImportSources),
        "import_scan" => core.handle(request("import_scan", args)?),
        "import_plan" => core.handle(request("import_plan", args)?),
        "import_status" => core.handle(Request::ImportStatus),
        "open_folder" => core.handle(request("open_folder", args)?),
        "set_marks" => {
            let mark: Mark = text(args, "mark").and_then(Mark::parse).ok_or("`mark` must be keep, dump, skip or none")?;
            let ids: Vec<u32> = photo_ids(core, args)?;
            core.handle(Request::SetMark { ids, mark })
        }
        "set_stars" => {
            let stars: u64 = args.get("stars").and_then(|v| v.as_u64()).filter(|n| *n <= 5).ok_or("`stars` must be a whole number from 0 to 5")?;
            let ids: Vec<u32> = photo_ids(core, args)?;
            core.handle(Request::SetScore { ids, score: stars as u8 })
        }
        "organize_set_rules" => {
            let rules: RuleSet = serde_json::from_value(args.get("rules").cloned().unwrap_or(Value::Null)).map_err(|e| format!("rules are not in the right shape: {e}"))?;
            refuse_delete(&rules, &OrganizeOptions::default())?;
            let problems: Vec<String> = crate::organize::rules::check(&rules);
            if !problems.is_empty() {
                return Err(format!("fix these and call again: {}", problems.join("; ")));
            }
            core.keep_organize_draft(&rules);
            core.announce(Event::OrganizeRules { rules: serde_json::to_value(&rules).unwrap_or_default(), options: json!({}) });
            Ok(json!({ "shown_on_screen": true, "note": "nothing has moved; run organize_plan to see what it would do" }))
        }
        "organize_run" => {
            if let Request::OrganizeRun { rules, options, .. } = request("organize_run", args)? {
                refuse_delete(&rules, &options)?;
                if options.on_conflict == Conflict::Overwrite {
                    return Err("Overwriting files is only for the person to choose. Use skip or keep_both.".into());
                }
            }
            core.handle(request("organize_run", args)?)
        }
        "organize_cancel" => core.handle(Request::OrganizeCancel),
        "import_run" => {
            if let Request::ImportRun { options } = request("import_run", args)? {
                if options.on_conflict == Conflict::Overwrite {
                    return Err("Overwriting files is only for the person to choose. Use skip or keep_both.".into());
                }
            }
            core.handle(request("import_run", args)?)
        }
        "import_cancel" => core.handle(Request::ImportCancel),
        _ => Err(format!("there is no tool named {name}")),
    }
}
