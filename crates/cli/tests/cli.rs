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
