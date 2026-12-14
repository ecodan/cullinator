//! `cull`: command-line front end over the same core the app uses.
mod server;

use cullinator_core::model::{Filter, Mark, Sort};
use cullinator_core::{Core, Request};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "cull: Cullinator command line

USAGE
  cull scan  <folder> [--json]
      Count the photos and marks in a folder (builds thumbnails and reads metadata).
  cull list  <folder> [--status all|unmarked|keep|dump|skip] [--min-score N]
                      [--sort captured|name|score] [--about <words>] [--json]
      List photos, one per line: mark, score, path.
  cull mark  <folder> (--keep | --dump | --skip | --clear) [--score N] <path>...
  cull mark  <folder> --score N <path>...
      Mark photos. Paths are relative to the folder, as printed by `cull list`.
  cull edit  <folder> <path>... [--rotate 90|-90|180] [--exposure ±EV] [--crop l,t,r,b] [--angle deg] [--reset]
  cull edit  <folder> <path> --show [--json]
      Quick edits (non-destructive). --rotate and --exposure add to the current edit; --crop
      (0..1 fractions of the picture) and --angle (straighten, -45..45) replace it.
      Orientation, crop, angle and exposure are written to the .xmp sidecar for other editors.
  cull organize <folder> --rules <file.json> [--root <archive>] [--on-conflict skip|keep-both|overwrite]
              [--dumps trash|permanent|leave|folder] [--dumps-folder <path>] [--text <words for {text}>] [--dry-run] [--json]
      File photos marked keep into the archive by rules; remove dumps. Skip and unmarked stay.
      The rules file may instead give lanes (keep, dump, skip, unmarked), each with an action
      (folder, rules, trash, delete, leave), a folder and rules; then --root and --dumps are not used.
  cull ask   <folder> \"<request>\"
      Ask the Assistant (needs a provider key in Settings or ANTHROPIC_API_KEY / OPENAI_API_KEY).
      Prints its reply and numbered proposals; nothing changes until `cull apply`.
  cull apply <folder> <number>
      Apply one proposal printed by `cull ask`, after you have read it.
  cull assistant memory list | add \"<text>\" | forget <id>
      What the Assistant remembers about you.
  cull import <source> --to <folder> [--also <folder>] [--pattern \"{cam}_{date}_{time}\"]
              [--subfolder <pattern>] [--text <words for {text}>] [--on-conflict skip|keep-both|overwrite]
              [--shift \"<body>=+HH:MM:SS\"]... [--creator T] [--rights T] [--description T]
              [--keyword K]... [--no-other] [--verify-source] [--manifest] [--dry-run] [--json]
      Copy photos and video from a card or folder into <folder>, renamed and verified.
      --dry-run prints what would happen and writes nothing. Existing files are never replaced
      unless --on-conflict overwrite. The source is only read. Exit code 1 if anything failed.
  cull docs [<page>] [--search <words>] [--json] [--version]
      Read the user manual: no page lists the chapters and their sections; a page id such as
      03-culling or 03-culling#compare prints it; --search finds sections by words;
      --version prints the manual's SHA-256, to prove a build carries the repository's manual.
  cull serve [folder] [--port 4173] [--ui <dir>]
      Serve the web UI on http://127.0.0.1:<port> (this computer only).
  cull mcp [folder]
      Let another AI agent (Claude Desktop, Claude Code, a script) use Cullinator over the Model
      Context Protocol on stdin/stdout. If the Cullinator app (or `cull serve`) is running it
      talks to that one, so the agent sees the same open folder; otherwise it opens <folder>
      itself. Looking is always allowed; changing marks, stars, Organize and Import needs
      \"Let outside agents change things\" in Settings. Nothing is ever deleted or overwritten.

No command modifies a photo file. Only `organize` (and an applied Assistant proposal) moves or removes photos.";

fn fail(message: &str) -> ! {
    eprintln!("cull: {message}");
    std::process::exit(2);
}

struct Args {
    positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

/// Flags that take a value; everything else starting with `--` is a switch.
const VALUE_FLAGS: [&str; 27] = ["--search", "--rotate", "--exposure", "--crop", "--angle", "--dumps-folder", "--about", "--status", "--min-score", "--sort", "--score", "--port", "--ui", "--to", "--also", "--pattern", "--subfolder", "--text", "--rules", "--root", "--dumps", "--on-conflict", "--shift", "--creator", "--rights", "--description", "--keyword"];

fn parse(args: Vec<String>) -> Args {
    let mut out: Args = Args { positional: Vec::new(), flags: Vec::new() };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if VALUE_FLAGS.contains(&a.as_str()) {
            let v: String = it.next().unwrap_or_else(|| fail(&format!("{a} needs a value")));
            out.flags.push((a, Some(v)));
        } else if a.starts_with("--") {
            out.flags.push((a, None));
        } else {
            out.positional.push(a);
        }
    }
    out
}

impl Args {
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f.0 == flag)
    }
    fn value(&self, flag: &str) -> Option<&str> {
        self.flags.iter().find(|f| f.0 == flag).and_then(|f| f.1.as_deref())
    }
    fn values(&self, flag: &str) -> Vec<&str> {
        self.flags.iter().filter(|f| f.0 == flag).filter_map(|f| f.1.as_deref()).collect()
    }
    fn number(&self, flag: &str) -> Option<u32> {
        self.value(flag).map(|v| v.parse().unwrap_or_else(|_| fail(&format!("{flag} needs a number, got {v}"))))
    }
}

fn call(core: &Arc<Core>, request: Request) -> Value {
    core.handle(request).unwrap_or_else(|e| fail(&e))
}

/// Open the folder and wait for thumbnails and metadata (sorting by capture time needs them).
fn open(core: &Arc<Core>, folder: &str) {
    open_inner(core, folder, false)
}

/// Like `open`, but also waits for local image recognition (needed for `--about`).
fn open_recognised(core: &Arc<Core>, folder: &str) {
    open_inner(core, folder, true)
}

fn open_inner(core: &Arc<Core>, folder: &str, recognise: bool) {
    let abs: PathBuf = std::fs::canonicalize(folder).unwrap_or_else(|e| fail(&format!("{folder}: {e}")));
    call(core, Request::OpenFolder { path: abs.to_string_lossy().into_owned() });
    loop {
        let status: Value = call(core, Request::Status);
        let thumbs_ready: bool = status["working"] == false || status["pending"].as_u64().unwrap_or(0) > 0 && status["done"] == status["total"];
        let recognised: bool = !recognise || status["analyzing"] == false || status["analysis_available"] == false;
        if thumbs_ready && recognised {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() {
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() || raw[0] == "--help" || raw[0] == "-h" || raw[0] == "help" {
        println!("{USAGE}");
        return;
    }
    let command: String = raw.remove(0);
    let args: Args = parse(raw);
    // Asking for help must never run the command (`serve --help` used to start a server).
    if args.has("--help") || args.positional.iter().any(|p| p == "-h") {
        println!("{USAGE}");
        return;
    }
    if command == "mcp" {
        let folder: Option<String> = args.positional.first().map(|f| std::fs::canonicalize(f).unwrap_or_else(|e| fail(&format!("{f}: {e}"))).to_string_lossy().into_owned());
        cullinator_core::agent::link::run_stdio(folder.as_deref()).unwrap_or_else(|e| fail(&format!("{e:#}")));
        return;
    }
    let core: Arc<Core> = Core::new();
    match command.as_str() {
        "scan" => {
            let folder: &String = args.positional.first().unwrap_or_else(|| fail("scan needs a folder"));
            open(&core, folder);
            let q: Value = call(&core, Request::Query { filter: Filter::default(), sort: Sort::default() });
            let status: Value = call(&core, Request::Status);
            let errors: usize = call(&core, Request::List)["items"].as_array().map(|a| a.iter().filter(|i| i["meta"]["error"].is_string()).count()).unwrap_or(0);
            if args.has("--json") {
                println!("{}", json!({ "counts": q["counts"], "pending": status["pending"], "unreadable": errors, "state_file": status["state_location"] }));
            } else {
                let c: &Value = &q["counts"];
                println!("{} photos: {} keep, {} dump, {} skip, {} unmarked", c["all"], c["keep"], c["dump"], c["skip"], c["unmarked"]);
                if errors > 0 {
                    println!("{errors} could not be read");
                }
                if status["pending"].as_u64().unwrap_or(0) > 0 {
                    println!("{} still being copied", status["pending"]);
                }
                println!("marks are saved in {}", status["state_location"].as_str().unwrap_or(""));
            }
        }
        "list" => {
            let folder: &String = args.positional.first().unwrap_or_else(|| fail("list needs a folder"));
            let about: String = args.value("--about").unwrap_or("").to_string();
            if about.is_empty() {
                open(&core, folder);
            } else {
                open_recognised(&core, folder);
            }
            let filter: Filter = Filter {
                about,
                status: args.value("--status").unwrap_or("all").to_string(),
                min_score: args.number("--min-score").unwrap_or(0).min(5) as u8,
                ..Filter::default()
            };
            if !["all", "unmarked", "keep", "dump", "skip"].contains(&filter.status.as_str()) {
                fail("--status must be all, unmarked, keep, dump or skip");
            }
            let sort: Sort = Sort { by: args.value("--sort").unwrap_or("captured").to_string(), descending: false };
            let ids: Value = call(&core, Request::Query { filter, sort })["ids"].clone();
            let items: Value = call(&core, Request::List)["items"].clone();
            let picked: Vec<&Value> = ids.as_array().unwrap().iter().map(|id| &items[id.as_u64().unwrap() as usize]).collect();
            if args.has("--json") {
                println!("{}", serde_json::to_string(&picked).unwrap());
            } else {
                for item in picked {
                    println!("{:8} {} {}", item["mark"].as_str().unwrap_or(""), item["score"], item["rel_path"].as_str().unwrap_or(""));
                }
            }
        }
        "mark" => {
            let folder: &String = args.positional.first().unwrap_or_else(|| fail("mark needs a folder"));
            let paths: &[String] = &args.positional[1..];
            if paths.is_empty() {
                fail("mark needs at least one photo path");
            }
            let mark: Option<Mark> = match (args.has("--keep"), args.has("--dump"), args.has("--skip"), args.has("--clear")) {
                (true, false, false, false) => Some(Mark::Keep),
                (false, true, false, false) => Some(Mark::Dump),
                (false, false, true, false) => Some(Mark::Skip),
                (false, false, false, true) => Some(Mark::None),
                (false, false, false, false) => None,
                _ => fail("use only one of --keep, --dump, --skip, --clear"),
            };
            let score: Option<u32> = args.number("--score");
            if mark.is_none() && score.is_none() {
                fail("mark needs --keep, --dump, --skip, --clear or --score N");
            }
            if score.map_or(false, |s| s > 5) {
                fail("--score must be 0 to 5");
            }
            open(&core, folder);
            let items: Value = call(&core, Request::List)["items"].clone();
            let mut ids: Vec<u32> = Vec::new();
            for p in paths {
                match items.as_array().unwrap().iter().find(|i| i["rel_path"] == p.as_str()) {
                    Some(i) => ids.push(i["id"].as_u64().unwrap() as u32),
                    None => fail(&format!("no photo at {p} (paths are relative to the folder)")),
                }
            }
            let mut warnings: Vec<Value> = Vec::new();
            if let Some(mark) = mark {
                warnings.extend(call(&core, Request::SetMark { ids: ids.clone(), mark })["warnings"].as_array().cloned().unwrap_or_default());
            }
            if let Some(score) = score {
                warnings.extend(call(&core, Request::SetScore { ids: ids.clone(), score: score as u8 })["warnings"].as_array().cloned().unwrap_or_default());
            }
            for w in &warnings {
                eprintln!("warning: {}", w.as_str().unwrap_or(""));
            }
            println!("updated {} photo{}", ids.len(), if ids.len() == 1 { "" } else { "s" });
        }
        "edit" => edit(&core, &args),
        "import" => import(&core, &args),
        "organize" => organize(&core, &args),
        "ask" => {
            let folder: &String = args.positional.first().unwrap_or_else(|| fail("ask needs a folder"));
            let text: String = args.positional[1..].join(" ");
            if text.trim().is_empty() {
                fail("ask needs a request in quotes");
            }
            open_recognised(&core, folder);
            let rx = core.subscribe();
            let turn: u64 = call(&core, Request::AssistantSend { text, context: json!({ "module": "cull", "view": "grid" }) })["turn"].as_u64().unwrap_or(0);
            loop {
                match rx.recv_timeout(Duration::from_secs(180)) {
                    Ok(cullinator_core::Event::AssistantTool { turn: t, summary }) if t == turn => eprintln!("  . {summary}"),
                    Ok(cullinator_core::Event::AssistantDone { turn: t, text }) if t == turn => {
                        println!("{text}");
                        break;
                    }
                    Ok(cullinator_core::Event::AssistantError { turn: t, message }) if t == turn => fail(&message),
                    Ok(_) => {}
                    Err(_) => fail("the Assistant did not answer in time"),
                }
            }
            let proposals: Value = call(&core, Request::AssistantProposals)["proposals"].clone();
            for p in proposals.as_array().into_iter().flatten().filter(|p| p["status"] == "pending") {
                println!("proposal {}: {}", p["id"], p["summary"].as_str().unwrap_or(""));
            }
        }
        "apply" => {
            let folder: &String = args.positional.first().unwrap_or_else(|| fail("apply needs a folder"));
            let n: i64 = args.positional.get(1).and_then(|n| n.parse().ok()).unwrap_or_else(|| fail("apply needs a proposal number"));
            open(&core, folder);
            let r: Value = call(&core, Request::AssistantApply { turn: None, proposal: Some(n) });
            for p in r["applied"].as_array().into_iter().flatten() {
                println!("{}: {}", p["status"].as_str().unwrap_or(""), p["summary"].as_str().unwrap_or(""));
            }
        }
        "assistant" => {
            if args.positional.first().map(String::as_str) != Some("memory") {
                fail("usage: cull assistant memory list | add \"<text>\" | forget <id>");
            }
            let action: String = args.positional.get(1).cloned().unwrap_or_else(|| "list".into());
            let rest: String = args.positional[2.min(args.positional.len())..].join(" ");
            let r: Value = call(&core, Request::AssistantMemory { action: action.clone(), text: Some(rest.clone()), id: rest.parse().ok() });
            match action.as_str() {
                "list" => {
                    for e in r["memory"].as_array().into_iter().flatten() {
                        println!("{}  {}  ({})", e["id"], e["text"].as_str().unwrap_or(""), e["saved"].as_str().unwrap_or(""));
                    }
                }
                "add" => println!("remembered: {}", r["entry"]["text"].as_str().unwrap_or("")),
                _ => println!("{}", if r["forgot"] == true { "forgotten" } else { "no such entry" }),
            }
        }
        "docs" => {
            let json_out: bool = args.has("--json");
            if args.has("--version") {
                println!("{}", cullinator_core::help::manual_hash());
                return;
            }
            if let Some(q) = args.value("--search") {
                let hits: Vec<Value> = cullinator_core::help::search(q);
                if json_out {
                    println!("{}", json!(hits));
                } else if hits.is_empty() {
                    println!("nothing found for \"{q}\"");
                } else {
                    for h in &hits {
                        println!("{}  {}  {}", h["id"].as_str().unwrap_or(""), h["title"].as_str().unwrap_or(""), h["snippet"].as_str().unwrap_or(""));
                    }
                }
            } else if let Some(id) = args.positional.first() {
                if json_out {
                    println!("{}", cullinator_core::help::page(id).unwrap_or_else(|e| fail(&e)));
                } else {
                    println!("{}", cullinator_core::help::text(id).unwrap_or_else(|e| fail(&e)));
                }
            } else {
                let idx: Value = cullinator_core::help::index();
                if json_out {
                    println!("{idx}");
                } else {
                    for ch in idx["chapters"].as_array().into_iter().flatten() {
                        println!("{}  {}", ch["slug"].as_str().unwrap_or(""), ch["title"].as_str().unwrap_or(""));
                        for sec in ch["sections"].as_array().into_iter().flatten() {
                            println!("    {}  {}", sec["id"].as_str().unwrap_or(""), sec["title"].as_str().unwrap_or(""));
                        }
                    }
                }
            }
        }
        "serve" => {
            let port: u16 = args.number("--port").unwrap_or(4173) as u16;
            let ui: PathBuf = match args.value("--ui") {
                Some(p) => PathBuf::from(p),
                None => server::default_ui_dir(),
            };
            if !ui.join("index.html").exists() {
                fail(&format!("no web UI found at {} (pass --ui <dir>)", ui.display()));
            }
            if let Some(folder) = args.positional.first() {
                let abs: PathBuf = std::fs::canonicalize(folder).unwrap_or_else(|e| fail(&format!("{folder}: {e}")));
                call(&core, Request::OpenFolder { path: abs.to_string_lossy().into_owned() });
            }
            // Agents (`cull mcp`) reach this core too, so they see the folder the browser has open.
            if let Err(e) = cullinator_core::agent::link::serve_socket(core.clone()) {
                eprintln!("cull: agents cannot connect to this server: {e:#}");
            }
            server::serve(core, ui, port).unwrap_or_else(|e| fail(&e));
        }
        other => fail(&format!("unknown command {other}; run `cull --help`")),
    }
}

/// `+HH:MM:SS` or `-HH:MM:SS` (or `+MM:SS`, `+SS`) as seconds.
fn parse_shift(v: &str) -> i64 {
    let (sign, rest): (i64, &str) = match v.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, v.strip_prefix('+').unwrap_or(v)),
    };
    let secs: i64 = rest.split(':').fold(0i64, |acc, p| acc * 60 + p.parse::<i64>().unwrap_or_else(|_| fail(&format!("bad time shift {v}"))));
    sign * secs
}

/// File keepers into an archive by rules and remove dumps; `--dry-run` only prints the plan.
fn organize(core: &Arc<Core>, args: &Args) {
    let folder: &String = args.positional.first().unwrap_or_else(|| fail("organize needs the folder to organize"));
    let file: &str = args.value("--rules").unwrap_or_else(|| fail("organize needs --rules <file.json>"));
    let text: String = std::fs::read_to_string(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let mut rules: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if rules.is_array() {
        rules = json!({ "rules": rules });
    }
    if let Some(root) = args.value("--root") {
        let path: PathBuf = PathBuf::from(root);
        let abs: PathBuf = if path.is_absolute() { path } else { std::env::current_dir().unwrap_or_default().join(path) };
        rules["root"] = json!(abs.to_string_lossy());
    }
    let conflict: &str = args.value("--on-conflict").unwrap_or("skip");
    if !["skip", "keep-both", "overwrite"].contains(&conflict) {
        fail("--on-conflict must be skip, keep-both or overwrite");
    }
    let dumps: &str = args.value("--dumps").unwrap_or("trash");
    if !["trash", "permanent", "leave", "folder"].contains(&dumps) {
        fail("--dumps must be trash, permanent, leave or folder");
    }
    let options: serde_json::Value = json!({ "on_conflict": conflict.replace('-', "_"), "dumps": dumps, "dumps_folder": args.value("--dumps-folder").unwrap_or(""), "text": args.value("--text").unwrap_or("") });
    open(core, folder);
    let request = |kind: &str, extra: serde_json::Value| -> Request {
        let mut v: serde_json::Value = json!({ "op": kind, "rules": rules, "options": options });
        if let (Some(a), Some(b)) = (v.as_object_mut(), extra.as_object()) {
            a.extend(b.clone());
        }
        serde_json::from_value(v).unwrap_or_else(|e| fail(&format!("{file}: {e}")))
    };
    let plan: serde_json::Value = call(core, request("organize_plan", json!({})));
    let json_out: bool = args.has("--json");
    if !json_out {
        for f in plan["folders"].as_array().into_iter().flatten() {
            println!("{:>6}  {}{}", f["photos"], f["folder"].as_str().unwrap_or(""), if f["exists"] == true { "" } else { "  (new folder)" });
        }
        println!("{} to file, {} already in the archive, {} clash, {} dumps, {} left (skip or unmarked), {} with no rule, {} with no capture time", plan["to_file"], plan["already_filed"], plan["conflicts"], plan["dumps"], plan["left"], plan["no_rule"].as_array().map(|a| a.len()).unwrap_or(0), plan["no_time"].as_array().map(|a| a.len()).unwrap_or(0));
        for p in plan["problems"].as_array().into_iter().flatten() {
            eprintln!("problem: {}", p.as_str().unwrap_or(""));
        }
    }
    let needs: bool = plan["needs"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
    if needs && !json_out {
        eprintln!("problem: no folder to file into (give --root, or a folder for each lane in the rules file)");
    }
    let blocked: bool = needs || plan["problems"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
    if args.has("--dry-run") || blocked {
        if json_out {
            println!("{}", json!({ "plan": plan }));
        }
        if blocked {
            std::process::exit(1);
        }
        return;
    }
    let to_file: u64 = plan["to_file"].as_u64().unwrap_or(0) + plan["already_filed"].as_u64().unwrap_or(0);
    call(core, request("organize_run", json!({ "to_file": to_file, "dumps": plan["dumps"] })));
    let outcome: serde_json::Value = loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let s: serde_json::Value = call(core, Request::OrganizeStatus);
        if s["running"] == false {
            break s["last"].clone();
        }
    };
    if json_out {
        println!("{}", json!({ "plan": plan, "outcome": outcome }));
    } else {
        println!("filed {}, already in the archive {}, kept both {}, replaced {}, skipped {}, to the Trash {}, deleted {}, failed {}", outcome["moved"], outcome["already_filed"], outcome["kept_both"], outcome["overwritten"], outcome["skipped"], outcome["trashed"], outcome["deleted"], outcome["failed"].as_array().map(|a| a.len()).unwrap_or(0));
        for f in outcome["failed"].as_array().into_iter().flatten() {
            eprintln!("failed: {}", f.as_str().unwrap_or(""));
        }
    }
    if outcome.is_null() || outcome["failed"].as_array().map(|a| !a.is_empty()).unwrap_or(true) {
        std::process::exit(1);
    }
}

fn import(core: &Arc<Core>, args: &Args) {
    use cullinator_core::import::plan::{Conflict, Options};
    use cullinator_core::Event;
    let source: &String = args.positional.first().unwrap_or_else(|| fail("import needs a source folder or card"));
    let dest: &str = args.value("--to").unwrap_or_else(|| fail("import needs --to <folder>"));
    let abs = |p: &str| -> PathBuf {
        let path: PathBuf = PathBuf::from(p);
        if path.is_absolute() { path } else { std::env::current_dir().unwrap_or_default().join(path) }
    };
    let mut o: Options = Options { dest: abs(dest), also: args.value("--also").map(abs), ..Options::default() };
    if let Some(p) = args.value("--pattern") { o.pattern = p.to_string(); }
    if let Some(p) = args.value("--subfolder") { o.subfolder = p.to_string(); }
    if let Some(p) = args.value("--text") { o.text = p.to_string(); }
    if let Some(c) = args.value("--on-conflict") {
        o.on_conflict = Conflict::parse(c).unwrap_or_else(|| fail("--on-conflict must be skip, keep-both or overwrite"));
    }
    for sh in args.values("--shift") {
        let (body, t) = sh.rsplit_once('=').unwrap_or_else(|| fail("--shift needs \"<body>=+HH:MM:SS\""));
        o.shifts.insert(body.to_string(), parse_shift(t));
    }
    o.creator = args.value("--creator").unwrap_or("").to_string();
    o.rights = args.value("--rights").unwrap_or("").to_string();
    o.description = args.value("--description").unwrap_or("").to_string();
    o.keywords = args.values("--keyword").into_iter().map(String::from).collect();
    o.copy_other = !args.has("--no-other");
    o.verify_source = args.has("--verify-source");
    o.manifest = args.has("--manifest");
    let json_out: bool = args.has("--json") || !std::io::IsTerminal::is_terminal(&std::io::stderr());
    let json_flag: bool = args.has("--json");

    let rx = core.subscribe();
    let abs_source: PathBuf = std::fs::canonicalize(source).unwrap_or_else(|e| fail(&format!("{source}: {e}")));
    call(core, Request::ImportScan { source: abs_source.to_string_lossy().into_owned() });
    let summary: Value = loop {
        match rx.recv().unwrap_or_else(|_| fail("the import stopped unexpectedly")) {
            Event::ImportScan { done } if !json_out => eprint!("\rreading {done} files"),
            Event::ImportScanDone { summary: Some(s), .. } => break s,
            Event::ImportScanDone { error: Some(e), .. } => fail(&e),
            _ => {}
        }
    };
    if !json_out {
        eprintln!();
    }
    let plan: Value = call(core, Request::ImportPlan { options: o.clone(), limit: 1_000_000, only: None });
    let problems: Vec<&str> = plan["problems"].as_array().map(|a| a.iter().filter_map(|p| p.as_str()).collect()).unwrap_or_default();
    if args.has("--dry-run") {
        if json_flag {
            println!("{}", json!({ "source": summary, "plan": plan }));
        } else {
            for r in plan["rows"].as_array().cloned().unwrap_or_default() {
                println!("{:<13} {} -> {}", r["status"].as_str().unwrap_or(""), r["from"].as_str().unwrap_or(""), r["to"].as_str().unwrap_or(""));
            }
            let c: &Value = &plan["counts"];
            println!("{} photos: {} new, {} already there, {} conflicts, {} other files, {} MB to copy", c["groups"], c["new"], c["already_there"], c["conflicts"], c["other_files"], plan["bytes"].as_u64().unwrap_or(0) / 1_000_000);
        }
        for p in &problems {
            eprintln!("cull: cannot import: {p}");
        }
        std::process::exit(if problems.is_empty() { 0 } else { 1 });
    }
    if !problems.is_empty() {
        fail(&problems.join("; "));
    }
    call(core, Request::ImportRun { options: o });
    let outcome: Value = loop {
        match rx.recv().unwrap_or_else(|_| fail("the import stopped unexpectedly")) {
            Event::ImportProgress { done, total, .. } if !json_out => eprint!("\rcopying {done}/{total}"),
            Event::ImportDone { outcome: Some(v), .. } => break v,
            Event::ImportDone { error: Some(e), .. } => fail(&e),
            _ => {}
        }
    };
    if json_flag {
        println!("{outcome}");
    } else {
        eprintln!();
        let m: &Value = &outcome["main"];
        println!("imported {}, already there {}, skipped {}, kept both {}, overwritten {}, failed {}",
            m["imported"], m["already_there"], m["skipped"], m["kept_both"], m["overwritten"], m["failed"].as_array().map(|a| a.len()).unwrap_or(0));
        for f in m["failed"].as_array().cloned().unwrap_or_default() {
            println!("  failed: {} ({})", f[0].as_str().unwrap_or(""), f[1].as_str().unwrap_or(""));
        }
        for n in outcome["notes"].as_array().cloned().unwrap_or_default() {
            println!("  note: {}", n.as_str().unwrap_or(""));
        }
        println!("{}", if outcome["complete"] == true { "every file is in the destination and verified" } else { "not complete: do not erase the card" });
    }
    let failed: bool = outcome["main"]["failed"].as_array().map(|a| !a.is_empty()).unwrap_or(false) || outcome["also"]["failed"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
    std::process::exit(if failed { 1 } else { 0 });
}

fn float(args: &Args, flag: &str) -> Option<f32> {
    args.value(flag).map(|v| v.parse::<f32>().ok().filter(|f| f.is_finite()).unwrap_or_else(|| fail(&format!("{flag} needs a number, got {v}"))))
}

fn edit(core: &Arc<Core>, args: &Args) {
    let folder: &String = args.positional.first().unwrap_or_else(|| fail("edit needs a folder"));
    let paths: &[String] = &args.positional[1..];
    if paths.is_empty() {
        fail("edit needs at least one photo path");
    }
    open(core, folder);
    let items: Value = call(core, Request::List)["items"].clone();
    let ids: Vec<u32> = paths
        .iter()
        .map(|p| match items.as_array().unwrap().iter().find(|i| i["rel_path"] == p.as_str()) {
            Some(i) => i["id"].as_u64().unwrap() as u32,
            None => fail(&format!("no photo at {p} (paths are relative to the folder)")),
        })
        .collect();
    if args.has("--show") {
        let v: Value = call(core, Request::EditGet { id: ids[0] });
        if args.has("--json") {
            println!("{}", serde_json::to_string(&v).unwrap());
        } else {
            let e: &Value = &v["edit"];
            let crop: String = match e["crop"].as_object() {
                Some(c) => format!("{:.3},{:.3},{:.3},{:.3}", c["left"].as_f64().unwrap_or(0.0), c["top"].as_f64().unwrap_or(0.0), c["right"].as_f64().unwrap_or(1.0), c["bottom"].as_f64().unwrap_or(1.0)),
                None => "none".into(),
            };
            let f = |k: &str| e[k].as_f64().unwrap_or(0.0);
            println!("rotate {}  angle {:.2}  crop {crop}  exposure {:+.2}  highlights {}  shadows {}  temperature {:+}  tint {:+}", e["rotate"], f("angle"), f("exposure"), f("highlights"), f("shadows"), f("temperature"), f("tint"));
            if v["tone"]["ok"] == false {
                println!("tonal edits unavailable: {}", v["tone"]["reason"].as_str().unwrap_or(""));
            }
        }
        return;
    }
    let result: Value = if args.has("--reset") {
        call(core, Request::EditReset { ids: ids.clone() })
    } else {
        let mut change: serde_json::Map<String, Value> = serde_json::Map::new();
        if let Some(r) = args.value("--rotate") {
            let turns: i32 = match r {
                "90" | "+90" => 1,
                "-90" | "270" => -1,
                "180" | "-180" => 2,
                _ => fail("--rotate must be 90, -90 or 180"),
            };
            change.insert("rotate_by".into(), json!(turns));
        }
        if let Some(x) = float(args, "--exposure") {
            change.insert("exposure_by".into(), json!(x));
        }
        if let Some(a) = float(args, "--angle") {
            change.insert("angle".into(), json!(a));
        }
        if let Some(c) = args.value("--crop") {
            let v: Vec<f32> = c.split(',').map(|x| x.trim().parse::<f32>().unwrap_or_else(|_| fail("--crop needs four numbers: left,top,right,bottom"))).collect();
            if v.len() != 4 {
                fail("--crop needs four numbers: left,top,right,bottom");
            }
            change.insert("crop".into(), json!({ "left": v[0], "top": v[1], "right": v[2], "bottom": v[3] }));
        }
        if change.is_empty() {
            fail("edit needs --rotate, --exposure, --crop, --angle, --reset or --show");
        }
        let change = serde_json::from_value(Value::Object(change)).unwrap_or_else(|e| fail(&format!("{e}")));
        call(core, Request::EditSet { ids: ids.clone(), change, draft: false })
    };
    for w in result["warnings"].as_array().cloned().unwrap_or_default() {
        eprintln!("warning: {}", w.as_str().unwrap_or(""));
    }
    println!("edited {} photo{}", ids.len(), if ids.len() == 1 { "" } else { "s" });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command and `--flag` the help text lists must be explained in the manual's command
    /// line chapter, so a new flag cannot ship undocumented.
    #[test]
    fn every_flag_and_command_in_usage_is_in_the_manual() {
        let manual: String = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/09-command-line.md")).unwrap();
        let mut missing: Vec<String> = Vec::new();
        for line in USAGE.lines() {
            let t: &str = line.trim_start();
            if let Some(rest) = t.strip_prefix("cull ") {
                let cmd: &str = rest.split_whitespace().next().unwrap_or("");
                if !cmd.is_empty() && !cmd.starts_with('<') && !cmd.starts_with('[') && !manual.contains(&format!("cull {cmd}")) {
                    missing.push(format!("command `cull {cmd}`"));
                }
            }
            for word in t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| w.starts_with("--") && w.len() > 2) {
                if word != "--help" && !manual.contains(word) {
                    missing.push(format!("flag `{word}`"));
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "in `cull --help` but not in docs/manual/09-command-line.md: {missing:?}");
    }
}
