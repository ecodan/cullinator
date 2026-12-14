//! Drives the real `cull` binary against a temp folder.
use std::path::Path;
use std::process::{Command, Output};

fn make_jpeg() -> Vec<u8> {
    let (w, h): (usize, usize) = (64, 48);
    let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 255) as u8, 90, 160, 255]).collect();
    let img = turbojpeg::Image { pixels: px.as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA };
    turbojpeg::compress(img, 85, turbojpeg::Subsamp::Sub2x2).unwrap().to_vec()
}

fn cull(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cull")).env("CULLINATOR_HOME", home).args(args).output().unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn scan_mark_and_list_round_trip() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg();
    std::fs::create_dir_all(dir.path().join("day1")).unwrap();
    for name in ["a.jpg", "b.jpg", "day1/c.jpg"] {
        std::fs::write(dir.path().join(name), &jpeg).unwrap();
    }
    let folder: &str = dir.path().to_str().unwrap();

    let out = cull(home.path(), &["scan", folder]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("3 photos: 0 keep, 0 dump, 0 skip, 3 unmarked"), "{}", text(&out));
    assert!(!text(&out).contains("could not be read"), "{}", text(&out));

    let out = cull(home.path(), &["mark", folder, "--keep", "--score", "4", "a.jpg", "day1/c.jpg"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("updated 2 photos"));
    assert!(cull(home.path(), &["mark", folder, "--dump", "b.jpg"]).status.success());

    let out = cull(home.path(), &["list", folder, "--status", "keep", "--sort", "name"]);
    let lines: Vec<String> = text(&out).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(lines, vec!["keep 4 a.jpg", "keep 4 day1/c.jpg"]);

    let out = cull(home.path(), &["list", folder, "--json", "--status", "dump"]);
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(parsed[0]["rel_path"], "b.jpg");

    // Photos are untouched; only the state folder and a star-rating sidecar (on by default) were added.
    assert_eq!(std::fs::read(dir.path().join("a.jpg")).unwrap(), jpeg);
    let mut names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, vec![".cullinator", "a.jpg", "a.xmp", "b.jpg", "day1"]);
}

#[test]
fn bad_input_is_refused_with_a_clear_message() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jpg"), make_jpeg()).unwrap();
    let folder: &str = dir.path().to_str().unwrap();
    for (args, needle) in [
        (vec!["mark", folder, "--keep", "nope.jpg"], "no photo at nope.jpg"),
        (vec!["mark", folder, "--keep", "--dump", "a.jpg"], "use only one of"),
        (vec!["mark", folder, "--score", "9", "a.jpg"], "--score must be 0 to 5"),
        (vec!["mark", folder, "a.jpg"], "mark needs --keep"),
        (vec!["list", folder, "--status", "maybe"], "--status must be"),
        (vec!["scan", "/no/such/folder"], "/no/such/folder"),
        (vec!["frobnicate"], "unknown command"),
    ] {
        let out = cull(home.path(), &args);
        assert!(!out.status.success(), "{args:?} should fail");
        assert!(text(&out).contains(needle), "{args:?} said: {}", text(&out));
    }
}

fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> String {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        req += &format!("{k}: {v}\r\n");
    }
    s.write_all(format!("{req}\r\n").as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn the_local_server_refuses_requests_without_the_token_or_from_other_origins() {
    use std::io::{BufRead, BufReader};
    let home = tempfile::tempdir().unwrap();
    let port: u16 = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_cull"))
        .args(["serve", "--port", &port.to_string()])
        .env("CULLINATOR_HOME", home.path())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let token = first.split("token=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    let no_token = get(port, "/", &[]);
    let foreign = get(port, &format!("/?token={token}"), &[("Origin", "http://evil.example")]);
    let good = get(port, &format!("/?token={token}"), &[]);
    let cookie = get(port, "/", &[("Cookie", &format!("cull_token={token}"))]);
    let bad_host = {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("GET /?token={token} HTTP/1.1\r\nHost: evil.example\r\n\r\n").as_bytes()).unwrap();
        let mut o = String::new();
        s.read_to_string(&mut o).unwrap();
        o
    };
    child.kill().unwrap();
    assert!(no_token.starts_with("HTTP/1.1 403"), "{no_token}");
    assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
    assert!(bad_host.starts_with("HTTP/1.1 403"), "{bad_host}");
    assert!(good.starts_with("HTTP/1.1 200") && good.contains("Set-Cookie: cull_token="), "{good}");
    assert!(cookie.starts_with("HTTP/1.1 200"), "{cookie}");
}

#[test]
fn ask_prints_numbered_proposals_and_apply_performs_one_after_a_separate_run() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(dir.path().join(name), make_jpeg()).unwrap();
    }
    let script = home.path().join("script.json");
    std::fs::write(
        &script,
        r#"[{"calls":[{"name":"find_photos","args":{"name_contains":"a.jpg"}}]},
            {"calls":[{"name":"propose_marks","args":{"result":"r1","mark":"dump"}}]},
            {"text":"Will dump a.jpg."}]"#,
    )
    .unwrap();
    let folder: &str = dir.path().to_str().unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_cull")).env("CULLINATOR_HOME", home.path()).env("CULLINATOR_FAKE_MODEL", &script).args(args).output().unwrap();
    let asked = text(&run(&["ask", folder, "dump", "a.jpg"]));
    assert!(asked.contains("Will dump a.jpg.") && asked.contains("proposal 1: Mark 1 photo as dump"), "{asked}");
    let listed = text(&cull(home.path(), &["list", folder, "--status", "dump"]));
    assert!(listed.trim().is_empty(), "ask alone changes nothing: {listed}");
    let applied = text(&run(&["apply", folder, "1"]));
    assert!(applied.contains("applied"), "{applied}");
    let listed = text(&cull(home.path(), &["list", folder, "--status", "dump"]));
    assert!(listed.contains("a.jpg"), "{listed}");
}

#[test]
fn cull_import_dry_run_writes_nothing_and_a_real_run_imports_then_adds_nothing() {
    let home = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg();
    for (i, name) in ["a.jpg", "b.jpg"].iter().enumerate() {
        let mut bytes: Vec<u8> = jpeg.clone();
        bytes.push(i as u8); // trailing byte: two different files
        std::fs::write(src.path().join(name), bytes).unwrap();
    }
    std::fs::write(src.path().join("notes.txt"), b"hello").unwrap();
    let (s, d): (&str, &str) = (src.path().to_str().unwrap(), dest.path().to_str().unwrap());

    let out = cull(home.path(), &["import", s, "--to", d, "--dry-run", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["plan"]["counts"]["groups"], 2);
    assert_eq!(v["plan"]["counts"]["new"], 2);
    assert!(std::fs::read_dir(dest.path()).unwrap().next().is_none(), "a dry run must write nothing");

    let out = cull(home.path(), &["import", s, "--to", d, "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["main"]["imported"], 2);
    assert_eq!(v["complete"], true);
    assert!(dest.path().join("_card files").exists());
    let jpgs: usize = std::fs::read_dir(dest.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".jpg")).count();
    assert_eq!(jpgs, 2);

    let out = cull(home.path(), &["import", s, "--to", d, "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((v["main"]["imported"].clone(), v["main"]["already_there"].clone()), (0.into(), 2.into()));
    // The source never changes.
    assert_eq!(std::fs::read(src.path().join("notes.txt")).unwrap(), b"hello");

    let out = cull(home.path(), &["import", s, "--to", s]);
    assert!(!out.status.success() && text(&out).contains("inside one another"), "{}", text(&out));
}

fn cull_env(home: &Path, env: &[(&str, &Path)], args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cull"));
    c.env("CULLINATOR_HOME", home).env("CULLINATOR_NO_ANALYSIS", "1");
    for (k, v) in env {
        c.env(k, v);
    }
    c.args(args).output().unwrap()
}

#[test]
fn cull_organize_plans_then_files_keepers_and_trashes_dumps() {
    let home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("shoot");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.jpg", "b.jpg", "c.jpg"] {
        let mut bytes: Vec<u8> = make_jpeg();
        bytes.push(name.as_bytes()[0]);
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let folder: &str = dir.to_str().unwrap();
    let run = |args: &[&str]| cull_env(home.path(), &[("CULLINATOR_TRASH_DIR", &root.path().join("trash"))], args);
    assert!(run(&["mark", folder, "--keep", "a.jpg"]).status.success());
    assert!(run(&["mark", folder, "--dump", "b.jpg"]).status.success());
    let kept = root.path().join("kept");
    let lanes = root.path().join("lanes.json");
    std::fs::write(&lanes, format!(r#"{{"lanes": {{"keep": {{"action": "folder", "folder": "{}"}}, "dump": {{"action": "trash"}}}}}}"#, kept.display())).unwrap();
    let lanes: &str = lanes.to_str().unwrap();

    // Wrong or missing options are refused before anything is read.
    for (args, want) in [
        (vec!["organize", folder], "organize needs --rules"),
        (vec!["organize"], "organize needs the folder"),
        (vec!["organize", folder, "--rules", lanes, "--dumps", "shred"], "--dumps must be"),
        (vec!["organize", folder, "--rules", lanes, "--on-conflict", "maybe"], "--on-conflict must be"),
        (vec!["organize", folder, "--rules", "/no/such.json"], "/no/such.json"),
    ] {
        let out = run(&args);
        assert!(!out.status.success() && text(&out).contains(want), "{args:?}: {}", text(&out));
    }
    // Old shape without a folder to file into: refused with a reason.
    let old = root.path().join("old.json");
    std::fs::write(&old, r#"[{"name": "all", "folder": "{year}"}]"#).unwrap();
    let out = run(&["organize", folder, "--rules", old.to_str().unwrap(), "--dumps", "leave", "--dry-run"]);
    assert!(!out.status.success() && text(&out).contains("problem:"), "{}", text(&out));

    let dry = run(&["organize", folder, "--rules", lanes, "--dry-run"]);
    assert!(dry.status.success() && text(&dry).contains("1 to file") && text(&dry).contains("1 dumps"), "{}", text(&dry));
    let json_dry = run(&["organize", folder, "--rules", lanes, "--dry-run", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&json_dry.stdout).unwrap();
    assert_eq!((v["plan"]["to_file"].as_u64(), v["plan"]["left"].as_u64()), (Some(1), Some(1)));
    assert!(dir.join("a.jpg").exists() && !kept.exists(), "a dry run moves nothing");

    let out = run(&["organize", folder, "--rules", lanes]);
    assert!(out.status.success() && text(&out).contains("filed 1"), "{}", text(&out));
    assert!(kept.join("a.jpg").exists() && root.path().join("trash/b.jpg").exists() && dir.join("c.jpg").exists());
    let again = run(&["organize", folder, "--rules", lanes, "--json"]);
    assert!(again.status.success(), "{}", text(&again));
}

#[test]
fn the_other_commands_help_and_refuse_in_words() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jpg"), make_jpeg()).unwrap();
    let folder: &str = dir.path().to_str().unwrap();
    let run = |args: &[&str]| cull_env(home.path(), &[], args);
    assert!(text(&run(&[])).contains("cull organize"), "no arguments prints the help");
    // `--help` after a command prints the usage and does nothing else (`serve --help` once started a server).
    for command in ["serve", "scan", "mark", "organize", "import"] {
        for flag in ["--help", "-h"] {
            let out = run(&[command, flag]);
            assert!(out.status.success() && text(&out).contains("cull serve"), "{command} {flag}: {}", text(&out));
        }
    }
    for (args, want) in [
        (vec!["frobnicate"], "unknown command frobnicate"),
        (vec!["mark", folder], "at least one photo path"),
        (vec!["mark", folder, "--keep", "--dump", "a.jpg"], "use only one of"),
        (vec!["mark", folder, "--score", "9", "a.jpg"], "--score must be 0 to 5"),
        (vec!["list", folder, "--status", "maybe"], "--status must be"),
        (vec!["ask", folder], "ask needs a request"),
        (vec!["assistant", "forget"], "usage: cull assistant memory"),
        (vec!["serve", "--ui", "/no/such/ui"], "no web UI found"),
        (vec!["import", folder], "import needs --to"),
        (vec!["import", folder, "--to", folder, "--on-conflict", "maybe"], "--on-conflict must be"),
        (vec!["import", folder, "--to", folder, "--shift", "nikon"], "--shift needs"),
    ] {
        let out = run(&args);
        assert!(!out.status.success() && text(&out).contains(want), "{args:?}: {}", text(&out));
    }
    let scan: serde_json::Value = serde_json::from_slice(&run(&["scan", folder, "--json"]).stdout).unwrap();
    assert_eq!(scan["counts"]["all"], 1);
    assert!(run(&["mark", folder, "--score", "3", "a.jpg"]).status.success());
    assert!(run(&["mark", folder, "--clear", "a.jpg"]).status.success());
    let listed = run(&["list", folder, "--json", "--min-score", "3"]);
    assert!(String::from_utf8_lossy(&listed.stdout).contains("a.jpg"), "{}", text(&listed));
    assert!(text(&run(&["assistant", "memory", "add", "Prefers", "seasons"])).contains("remembered: Prefers seasons"));
    assert!(text(&run(&["assistant", "memory", "list"])).contains("Prefers seasons"));
    assert!(text(&run(&["assistant", "memory", "forget", "99"])).contains("no such entry"));
}

#[test]
fn cull_import_shifts_names_and_prints_a_readable_plan() {
    let home = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(src.path().join("a.jpg"), make_jpeg()).unwrap();
    let (s, d): (&str, &str) = (src.path().to_str().unwrap(), dest.path().to_str().unwrap());
    let args = ["import", s, "--to", d, "--pattern", "{date}_{seq}", "--shift", "cam=+01:00:00", "--creator", "Dan", "--keyword", "test", "--no-other"];
    let dry = cull_env(home.path(), &[], &[&args[..], &["--dry-run"]].concat());
    assert!(dry.status.success() && text(&dry).contains("1 new"), "{}", text(&dry));
    let out = cull_env(home.path(), &[], &args);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn edit_command_rotates_and_shows() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jpg"), make_jpeg()).unwrap();
    let folder: &str = dir.path().to_str().unwrap();
    let out = cull(home.path(), &["edit", folder, "a.jpg", "--rotate", "90", "--exposure", "-0.5"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("edited 1 photo"), "{}", text(&out));
    let out = cull(home.path(), &["edit", folder, "a.jpg", "--show", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    assert_eq!(v["edit"]["rotate"], 90);
    assert_eq!(v["edit"]["exposure"], -0.5);
    let out = cull(home.path(), &["edit", folder, "a.jpg", "--rotate", "-90", "--crop", "0.1,0.1,0.9,0.8", "--angle", "2"]);
    assert!(out.status.success(), "{}", text(&out));
    let v: serde_json::Value = serde_json::from_slice(&cull(home.path(), &["edit", folder, "a.jpg", "--show", "--json"]).stdout).unwrap();
    assert_eq!(v["edit"]["rotate"], 0);
    assert_eq!(v["edit"]["angle"], 2.0);
    assert!((v["edit"]["crop"]["bottom"].as_f64().unwrap() - 0.8).abs() < 1e-4);
    let shown = text(&cull(home.path(), &["edit", folder, "a.jpg", "--show"]));
    assert!(shown.contains("exposure -0.50") && shown.contains("crop"), "{shown}");
    assert!(cull(home.path(), &["edit", folder, "a.jpg", "--reset"]).status.success());
    let v: serde_json::Value = serde_json::from_slice(&cull(home.path(), &["edit", folder, "a.jpg", "--show", "--json"]).stdout).unwrap();
    assert_eq!(v["edit"]["rotate"], 0);
    assert!(v["edit"]["crop"].is_null());
    let out = cull(home.path(), &["edit", folder, "nope.jpg", "--rotate", "90"]);
    assert!(!out.status.success() && text(&out).contains("no photo at nope.jpg"));
    let out = cull(home.path(), &["edit", folder, "a.jpg", "--rotate", "45"]);
    assert!(!out.status.success() && text(&out).contains("--rotate"), "{}", text(&out));
    assert!(!cull(home.path(), &["edit", folder, "a.jpg"]).status.success(), "nothing to do is an error");
}

#[test]
fn docs_lists_shows_and_searches() {
    let home = tempfile::tempdir().unwrap();
    let out = cull(home.path(), &["docs"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("03-culling#compare"), "{}", text(&out));
    let out = cull(home.path(), &["docs", "03-culling#compare"]);
    assert!(out.status.success() && text(&out).contains("Compare"), "{}", text(&out));
    let out = cull(home.path(), &["docs", "--search", "superimpose"]);
    assert!(out.status.success() && text(&out).contains("03-culling#superimpose"), "{}", text(&out));
    let out = cull(home.path(), &["docs", "--search", "superimpose", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!v.as_array().unwrap().is_empty());
    let out = cull(home.path(), &["docs", "nope"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn docs_version_prints_the_manual_hash() {
    let home = tempfile::tempdir().unwrap();
    let out = cull(home.path(), &["docs", "--version"]);
    assert!(out.status.success(), "{}", text(&out));
    let printed: String = text(&out).trim().to_string();
    assert_eq!(printed.len(), 64, "{printed}");
    assert!(printed.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{printed}");
    let out = cull(home.path(), &["docs", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["manual_hash"], printed.as_str());
}

fn mcp_session(home: &Path, args: &[&str], messages: &[serde_json::Value]) -> Vec<serde_json::Value> {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_cull"))
        .env("CULLINATOR_HOME", home)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for m in messages {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn tool(id: u32, name: &str, args: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } })
}

fn tool_text(reply: &serde_json::Value) -> serde_json::Value {
    serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap_or("null")).unwrap_or(serde_json::Value::Null)
}

#[test]
fn cull_mcp_serves_a_folder_over_stdio_and_keeps_the_switch_off_until_asked() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(dir.path().join(name), make_jpeg()).unwrap();
    }
    let replies = mcp_session(home.path(), &["mcp", dir.path().to_str().unwrap()], &[
        serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        tool(2, "list_photos", serde_json::json!({})),
        tool(3, "set_marks", serde_json::json!({ "paths": ["a.jpg"], "mark": "keep" })),
    ]);
    assert_eq!(replies.len(), 3, "the notification is not answered");
    assert_eq!(tool_text(&replies[1])["total"], 2);
    assert_eq!(replies[2]["result"]["isError"], true);
    assert!(replies[2]["result"]["content"][0]["text"].as_str().unwrap().contains("Let outside agents change things"));
    // The person turns the switch on; the same command can then change marks.
    let path = home.path().join("support/settings.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::json!({ "agents_may_change": true }).to_string()).unwrap();
    let replies = mcp_session(home.path(), &["mcp", dir.path().to_str().unwrap()], &[tool(1, "set_marks", serde_json::json!({ "paths": ["a.jpg"], "mark": "keep" }))]);
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    let out = cull(home.path(), &["list", dir.path().to_str().unwrap(), "--status", "keep"]);
    assert!(text(&out).contains("a.jpg"));
}

#[test]
fn cull_mcp_talks_to_a_running_server_and_sees_its_open_folder() {
    let home = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jpg"), make_jpeg()).unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_cull"))
        .env("CULLINATOR_HOME", home.path())
        .args(["serve", dir.path().to_str().unwrap(), "--port", "47391"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let socket = home.path().join("support/agent.sock");
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // No folder is given: whatever the running server has open is what the agent sees.
    let replies = mcp_session(home.path(), &["mcp"], &[tool(1, "get_status", serde_json::json!({}))]);
    let _ = server.kill();
    let _ = server.wait();
    assert_eq!(tool_text(&replies[0])["open"], true, "{}", replies[0]);
}
