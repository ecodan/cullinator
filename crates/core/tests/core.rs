//! End-to-end tests of the core against synthetic photo folders.
use cullinator_core::model::{Filter, Mark, Sort};
use cullinator_core::state::StateDb;
use cullinator_core::{scan, Core, Request};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

fn make_jpeg(w: usize, h: usize) -> Vec<u8> {
    let mut px: Vec<u8> = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 120, 255]);
        }
    }
    let img = turbojpeg::Image { pixels: px.as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA };
    turbojpeg::compress(img, 85, turbojpeg::Subsamp::Sub2x2).unwrap().to_vec()
}

/// Minimal little-endian TIFF "raw": IFD0 + EXIF IFD + embedded JPEG (mirrors CR2/NEF/ARW).
fn make_raw(jpeg: &[u8], orientation: u16, when: &str) -> Vec<u8> {
    let make: &[u8] = b"TESTCAM CORP\0";
    let model: &[u8] = b"TESTCAM D1\0";
    let when: Vec<u8> = format!("{when}\0").into_bytes();
    let ifd0: usize = 8;
    let exif: usize = ifd0 + 2 + 6 * 12 + 4;
    let data: usize = exif + 2 + 3 * 12 + 4;
    let make_at: usize = data;
    let model_at: usize = make_at + make.len();
    let when_at: usize = model_at + model.len();
    let rat_at: usize = when_at + when.len();
    let jpeg_at: usize = rat_at + 8;
    let mut d: Vec<u8> = Vec::new();
    d.extend_from_slice(b"II*\0");
    d.extend_from_slice(&(ifd0 as u32).to_le_bytes());
    let entry = |d: &mut Vec<u8>, tag: u16, typ: u16, count: u32, val: u32| {
        d.extend_from_slice(&tag.to_le_bytes());
        d.extend_from_slice(&typ.to_le_bytes());
        d.extend_from_slice(&count.to_le_bytes());
        d.extend_from_slice(&val.to_le_bytes());
    };
    d.extend_from_slice(&6u16.to_le_bytes());
    entry(&mut d, 0x010F, 2, make.len() as u32, make_at as u32);
    entry(&mut d, 0x0110, 2, model.len() as u32, model_at as u32);
    entry(&mut d, 0x0112, 3, 1, orientation as u32);
    entry(&mut d, 0x0201, 4, 1, jpeg_at as u32);
    entry(&mut d, 0x0202, 4, 1, jpeg.len() as u32);
    entry(&mut d, 0x8769, 4, 1, exif as u32);
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&3u16.to_le_bytes());
    entry(&mut d, 0x829A, 5, 1, rat_at as u32);
    entry(&mut d, 0x8827, 3, 1, 400);
    entry(&mut d, 0x9003, 2, when.len() as u32, when_at as u32);
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(make);
    d.extend_from_slice(model);
    d.extend_from_slice(&when);
    d.extend_from_slice(&1u32.to_le_bytes());
    d.extend_from_slice(&640u32.to_le_bytes());
    d.extend_from_slice(jpeg);
    d
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Redirect Cullinator's own files to a temp folder; held for the whole test (serialises them).
fn isolated() -> (MutexGuard<'static, ()>, tempfile::TempDir) {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("CULLINATOR_HOME", home.path());
    (guard, home)
}

fn open(core: &Arc<Core>, dir: &Path) {
    core.handle(Request::OpenFolder { path: dir.to_string_lossy().into_owned() }).unwrap();
    wait_idle(core);
}

fn wait_idle(core: &Arc<Core>) {
    let start: Instant = Instant::now();
    loop {
        let s: Value = core.handle(Request::Status).unwrap();
        if s["working"] == false {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "worker never finished: {s}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn items(core: &Arc<Core>) -> Vec<Value> {
    core.handle(Request::List).unwrap()["items"].as_array().unwrap().clone()
}

fn by_name<'a>(items: &'a [Value], name: &str) -> &'a Value {
    items.iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no item {name}"))
}

fn query(core: &Arc<Core>, status: &str, min_score: u8) -> (Vec<u64>, Value) {
    let v: Value = core
        .handle(Request::Query { filter: Filter { status: status.into(), min_score, ..Filter::default() }, sort: Sort::default() })
        .unwrap();
    (v["ids"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect(), v["counts"].clone())
}

#[test]
fn reads_preview_metadata_and_thumbnail_from_raw_and_jpeg() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(1200, 800);
    put(&dir.path().join("a.nef"), &make_raw(&jpeg, 6, "2025:09:03 18:17:21"));
    put(&dir.path().join("b.jpg"), &jpeg);
    let core = Core::new();
    open(&core, dir.path());
    let list = items(&core);
    assert_eq!(list.len(), 2);
    let a = by_name(&list, "a.nef");
    assert_eq!(a["kind"], "raw");
    assert_eq!(a["meta"]["model"], "TESTCAM D1");
    assert_eq!(a["meta"]["make"], "TESTCAM CORP");
    assert_eq!(a["meta"]["captured"], "2025-09-03T18:17:21");
    assert_eq!(a["meta"]["exposure"], "1/640");
    assert_eq!(a["meta"]["iso"], 400);
    assert_eq!(a["meta"]["width"], 1200);
    assert_eq!(a["meta"]["orientation"], 6);
    assert!(a["meta"]["error"].is_null());
    // Orientation 6 means the upright thumbnail is portrait.
    let thumb = core.image("thumb", a["id"].as_u64().unwrap() as u32, None).unwrap();
    let img = image::load_from_memory(&thumb).unwrap();
    assert_eq!((img.width(), img.height()), (320, 480));
    let b = by_name(&list, "b.jpg");
    assert_eq!(b["kind"], "jpeg");
    let view = core.image("view", b["id"].as_u64().unwrap() as u32, Some(500)).unwrap();
    let img = image::load_from_memory(&view).unwrap();
    assert!(img.width() >= 500 && img.width() < 1200, "sized preview was {}", img.width());
    let full = core.image("full", b["id"].as_u64().unwrap() as u32, None).unwrap();
    assert_eq!(full, jpeg, "a plain JPEG is served byte-for-byte");
}

#[test]
fn garbage_file_is_an_error_not_a_panic() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("broken.nef"), b"this is not a photo at all");
    put(&dir.path().join("cut.jpg"), &make_jpeg(400, 300)[..200]);
    put(&dir.path().join("empty.cr3"), b"abc");
    let core = Core::new();
    open(&core, dir.path());
    let list = items(&core);
    assert_eq!(list.len(), 3);
    for item in &list {
        assert!(item["meta"]["error"].is_string(), "{} should carry an error: {item}", item["name"]);
        assert!(core.image("thumb", item["id"].as_u64().unwrap() as u32, None).is_err());
    }
}

#[test]
fn pairs_raw_and_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    put(&dir.path().join("IMG_1.CR2"), &make_raw(&jpeg, 1, "2025:01:01 10:00:00"));
    put(&dir.path().join("IMG_1.JPG"), &jpeg);
    put(&dir.path().join("IMG_2.jpg"), &jpeg);
    let paired = scan::scan(dir.path(), true);
    assert_eq!(paired.len(), 2);
    assert_eq!(paired[0].rel_path, "IMG_1.CR2");
    assert_eq!(paired[0].paired.as_deref(), Some("IMG_1.JPG"));
    assert_eq!(paired[1].rel_path, "IMG_2.jpg");
    assert_eq!(scan::scan(dir.path(), false).len(), 3);
}

#[test]
fn same_stem_in_two_folders_stays_separate() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    put(&dir.path().join("day1/IMG_1.nef"), &make_raw(&jpeg, 1, "2025:01:01 10:00:00"));
    put(&dir.path().join("day2/IMG_1.jpg"), &jpeg);
    put(&dir.path().join(".cullinator/ignored.jpg"), &jpeg);
    put(&dir.path().join("day2/.hidden.jpg"), &jpeg);
    let found = scan::scan(dir.path(), true);
    assert_eq!(found.iter().map(|s| s.rel_path.as_str()).collect::<Vec<_>>(), vec!["day1/IMG_1.nef", "day2/IMG_1.jpg"]);
    assert!(found.iter().all(|s| s.paired.is_none()));
    assert_eq!(found[0].folder, "day1");
}

#[test]
fn marks_scores_and_queries_survive_reopen() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    for (i, t) in ["10:00:03", "10:00:01", "10:00:02", "10:00:04"].iter().enumerate() {
        put(&dir.path().join(format!("p{i}.nef")), &make_raw(&jpeg, 1, &format!("2025:01:01 {t}")));
    }
    let core = Core::new();
    open(&core, dir.path());
    // Default sort is capture time, not file name.
    let (ids, counts) = query(&core, "all", 0);
    let list = items(&core);
    let names: Vec<String> = ids.iter().map(|id| list[*id as usize]["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, vec!["p1.nef", "p2.nef", "p0.nef", "p3.nef"]);
    assert_eq!(counts["all"], 4);
    assert_eq!(counts["unmarked"], 4);

    core.handle(Request::SetMark { ids: vec![0, 1], mark: Mark::Keep }).unwrap();
    core.handle(Request::SetMark { ids: vec![2], mark: Mark::Dump }).unwrap();
    core.handle(Request::SetScore { ids: vec![1], score: 4 }).unwrap();
    core.handle(Request::SetScore { ids: vec![3], score: 9 }).unwrap(); // clamped to 5
    let (keep, counts) = query(&core, "keep", 0);
    assert_eq!(keep.len(), 2);
    assert_eq!((counts["keep"].as_u64(), counts["dump"].as_u64(), counts["unmarked"].as_u64()), (Some(2), Some(1), Some(1)));
    assert_eq!(query(&core, "all", 4).0.len(), 2);
    assert_eq!(query(&core, "keep", 4).0, vec![1]);
    assert!(dir.path().join(".cullinator/state.sqlite").exists());

    // A fresh core (new session) sees the same marks.
    let core2 = Core::new();
    open(&core2, dir.path());
    let list = items(&core2);
    assert_eq!(by_name(&list, "p0.nef")["mark"], "keep");
    assert_eq!(by_name(&list, "p1.nef")["score"], 4);
    assert_eq!(by_name(&list, "p2.nef")["mark"], "dump");
    assert_eq!(by_name(&list, "p3.nef")["score"], 5);
    assert_eq!(by_name(&list, "p3.nef")["mark"], "none");
}

#[test]
fn state_falls_back_when_folder_not_writable() {
    use std::os::unix::fs::PermissionsExt;
    let (_g, home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("a.jpg"), &make_jpeg(300, 200));
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let db = StateDb::open_for(dir.path());
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let db = db.unwrap();
    assert!(db.location.starts_with(home.path()), "state went to {}", db.location.display());
    assert!(!dir.path().join(".cullinator").exists());
    // Once a fallback exists it keeps being used, so marks are not split across two files.
    drop(db);
    assert!(StateDb::open_for(dir.path()).unwrap().location.starts_with(home.path()));
}

#[test]
fn pending_files_are_flagged_and_recover() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    put(&dir.path().join("ready.jpg"), &jpeg);
    put(&dir.path().join("arriving.jpg"), b"");
    let core = Core::new();
    core.handle(Request::OpenFolder { path: dir.path().to_string_lossy().into_owned() }).unwrap();
    let list = items(&core);
    let arriving = by_name(&list, "arriving.jpg");
    assert_eq!(arriving["pending"], true);
    let id: u32 = arriving["id"].as_u64().unwrap() as u32;
    assert!(core.image("thumb", id, None).is_err());
    // The copy finishes, and a brand-new file shows up too.
    std::fs::write(dir.path().join("arriving.jpg"), &jpeg).unwrap();
    put(&dir.path().join("late.jpg"), &jpeg);
    let start: Instant = Instant::now();
    loop {
        let list = items(&core);
        let done: bool = list.len() == 3 && list.iter().all(|i| i["pending"] == false && i["meta"]["width"] == 300);
        if done {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "pending files never recovered: {list:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(core.image("thumb", id, None).is_ok());
    wait_idle(&core);
}

#[test]
fn sidecars_are_on_by_default_and_can_be_switched_off() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    put(&dir.path().join("a.nef"), &make_raw(&jpeg, 1, "2025:01:01 10:00:00"));
    put(&dir.path().join("b.nef"), &make_raw(&jpeg, 1, "2025:01:01 10:00:01"));
    // An editor already rated b; that seeds the score.
    std::fs::write(dir.path().join("b.xmp"), "<rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:Rating=\"3\" other=\"keep me\"/>").unwrap();
    // The editor also corrected a's capture time; that wins over the camera's value.
    std::fs::write(dir.path().join("a.xmp"), "<rdf:Description exif:DateTimeOriginal=\"2025-01-01T19:00:00\"/>").unwrap();
    let core = Core::new();
    let mut off: cullinator_core::settings::Settings = serde_json::from_value(core.handle(Request::GetSettings).unwrap()["settings"].clone()).unwrap();
    assert!(off.write_sidecars, "sidecars are on by default");
    off.write_sidecars = false;
    core.handle(Request::SaveSettings { settings: off }).unwrap();
    open(&core, dir.path());
    let list = items(&core);
    assert_eq!(by_name(&list, "a.nef")["meta"]["captured"], "2025-01-01T19:00:00");
    assert_eq!(by_name(&list, "b.nef")["meta"]["captured"], "2025-01-01T10:00:01");
    assert_eq!(by_name(&list, "b.nef")["score"], 3);
    let a: u32 = by_name(&list, "a.nef")["id"].as_u64().unwrap() as u32;
    let b: u32 = by_name(&list, "b.nef")["id"].as_u64().unwrap() as u32;
    core.handle(Request::SetScore { ids: vec![a], score: 5 }).unwrap();
    assert!(!std::fs::read_to_string(dir.path().join("a.xmp")).unwrap().contains("Rating"), "sidecars must not be written when switched off");

    let mut settings: cullinator_core::settings::Settings = serde_json::from_value(core.handle(Request::GetSettings).unwrap()["settings"].clone()).unwrap();
    assert!(!settings.write_sidecars);
    settings.write_sidecars = true;
    core.handle(Request::SaveSettings { settings }).unwrap();
    core.handle(Request::SetScore { ids: vec![a, b], score: 2 }).unwrap();
    let a_xmp: String = std::fs::read_to_string(dir.path().join("a.xmp")).unwrap();
    assert!(a_xmp.contains("xmp:Rating=\"2\"") && a_xmp.contains("exif:DateTimeOriginal=\"2025-01-01T19:00:00\""));
    let b_xmp: String = std::fs::read_to_string(dir.path().join("b.xmp")).unwrap();
    assert!(b_xmp.contains("xmp:Rating=\"2\"") && b_xmp.contains("other=\"keep me\""));
    // The photo files themselves are never touched.
    assert_eq!(std::fs::read(dir.path().join("a.nef")).unwrap(), make_raw(&jpeg, 1, "2025:01:01 10:00:00"));
}

#[test]
fn plugin_files_cannot_escape_their_folder() {
    let (_g, home) = isolated();
    let plugin: PathBuf = home.path().join("support/plugins/hello");
    put(&plugin.join("plugin.json"), br#"{"name":"Hello","version":"1.0","kinds":["automation"]}"#);
    put(&plugin.join("main.js"), b"export function activate() {}");
    put(&home.path().join("support/secret.txt"), b"secret");
    let core = Core::new();
    let listed: Value = core.handle(Request::ListPlugins).unwrap();
    assert_eq!(listed["plugins"][0]["id"], "hello");
    assert_eq!(listed["plugins"][0]["enabled"], false);
    assert!(core.plugin_file("hello", "main.js").is_err(), "disabled plugins are not served");
    let mut settings: cullinator_core::settings::Settings = Default::default();
    settings.enabled_plugins = vec!["hello".into()];
    core.handle(Request::SaveSettings { settings }).unwrap();
    assert!(core.plugin_file("hello", "main.js").is_ok());
    assert!(core.plugin_file("hello", "../../secret.txt").is_err());
    assert!(core.plugin_file("../support", "secret.txt").is_err());
}

#[test]
fn several_marks_cameras_and_types_can_be_shown_together() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    for (i, t) in ["10:00:01", "10:00:02", "10:00:03"].iter().enumerate() {
        put(&dir.path().join(format!("p{i}.nef")), &make_raw(&jpeg, 1, &format!("2025:01:01 {t}")));
    }
    put(&dir.path().join("q.jpg"), &jpeg);
    let core = Core::new();
    open(&core, dir.path());
    let all = items(&core);
    let id = |n: &str| -> u32 { by_name(&all, n)["id"].as_u64().unwrap() as u32 };
    core.handle(Request::SetMark { ids: vec![id("p0.nef")], mark: Mark::Keep }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("p1.nef")], mark: Mark::Dump }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("p2.nef")], mark: Mark::Skip }).unwrap();
    let ask = |f: Filter| -> usize {
        core.handle(Request::Query { filter: f, sort: Sort::default() }).unwrap()["ids"].as_array().unwrap().len()
    };
    let v = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
    assert_eq!(ask(Filter::default()), 4);
    assert_eq!(ask(Filter { marks: v(&["keep", "skip"]), ..Filter::default() }), 2);
    assert_eq!(ask(Filter { marks: v(&["unmarked", "keep", "dump"]), ..Filter::default() }), 3);
    assert_eq!(ask(Filter { kinds: v(&["raw"]), ..Filter::default() }), 3);
    assert_eq!(ask(Filter { kinds: v(&["raw", "jpeg"]), ..Filter::default() }), 4);
    assert_eq!(ask(Filter { kinds: v(&["jpeg"]), marks: v(&["keep"]), ..Filter::default() }), 0);
    assert_eq!(ask(Filter { cameras: v(&["No Such Camera"]), ..Filter::default() }), 0);
    // The one-mark shorthand used by the command line still works.
    assert_eq!(ask(Filter { status: "dump".into(), ..Filter::default() }), 1);
}

#[test]
fn hidden_photos_leave_the_grid_but_keep_marks_and_survive_reopen() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    for n in 0..5 {
        put(&dir.path().join(format!("p{n}.nef")), &make_raw(&jpeg, 1, &format!("2025:01:01 10:00:0{n}")));
    }
    let core = Core::new();
    open(&core, dir.path());
    core.handle(Request::SetMark { ids: vec![0], mark: cullinator_core::Mark::Keep }).unwrap();
    core.handle(Request::SetHidden { ids: vec![0, 1], hidden: true }).unwrap();
    let ids = |core: &std::sync::Arc<Core>, hidden: &str| -> Vec<u64> {
        let f = cullinator_core::Filter { hidden: hidden.into(), ..Default::default() };
        let v = core.handle(Request::Query { filter: f, sort: Default::default() }).unwrap();
        v["ids"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect()
    };
    assert_eq!(ids(&core, "").len(), 3);
    assert_eq!(ids(&core, "only").len(), 2);
    assert_eq!(ids(&core, "include").len(), 5);
    let core2 = Core::new();
    open(&core2, dir.path());
    assert_eq!(ids(&core2, "only").len(), 2);
    assert_eq!(by_name(&items(&core2), "p0.nef")["mark"], "keep");
    let q = core2.handle(Request::Query { filter: Default::default(), sort: Default::default() }).unwrap();
    assert_eq!(q["counts"]["hidden"], 2);
}

fn move_req(core: &std::sync::Arc<Core>, ids: Vec<u32>, dest: &std::path::Path, dry_run: bool) -> serde_json::Value {
    core.handle(Request::MoveItems { ids, dest: dest.to_string_lossy().into_owned(), dry_run }).unwrap()
}

fn id_of(core: &std::sync::Arc<Core>, name: &str) -> u32 {
    by_name(&items(core), name)["id"].as_u64().unwrap() as u32
}

fn pair_shoot() -> (tempfile::TempDir, std::sync::Arc<Core>) {
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    put(&dir.path().join("a.nef"), &make_raw(&jpeg, 1, "2025:01:01 10:00:00"));
    put(&dir.path().join("a.jpg"), &jpeg);
    put(&dir.path().join("a.xmp"), b"<rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" other=\"keep\"/>");
    put(&dir.path().join("b.nef"), &make_raw(&jpeg, 1, "2025:01:01 10:00:01"));
    let core = Core::new();
    open(&core, dir.path());
    (dir, core)
}

#[test]
fn move_takes_raw_jpeg_and_sidecar_together() {
    let (_g, _home) = isolated();
    let (dir, core) = pair_shoot();
    let a = id_of(&core, "a.nef");
    let dest = dir.path().join("keepers");
    let dry = move_req(&core, vec![a], &dest, true);
    assert_eq!(dry["plan"]["moves"][0]["files"].as_array().unwrap().len(), 3);
    assert!(!dest.exists(), "a dry run changes nothing");
    let r = move_req(&core, vec![a], &dest, false);
    assert_eq!(r["moved"], 1);
    for n in ["a.nef", "a.jpg", "a.xmp"] {
        assert!(dest.join(n).exists() && !dir.path().join(n).exists(), "{n}");
    }
    // Stays in the shoot with the same id, now in the sub-folder.
    let list = items(&core);
    assert_eq!(list[a as usize]["rel_path"], "keepers/a.nef");
    assert_eq!(list[a as usize]["folder"], "keepers");
}

#[test]
fn move_with_any_clash_moves_nothing() {
    let (_g, _home) = isolated();
    let (dir, core) = pair_shoot();
    let a = id_of(&core, "a.nef");
    let dest = dir.path().join("out");
    put(&dest.join("a.xmp"), b"<other/>");
    let r = move_req(&core, vec![a], &dest, false);
    assert_eq!(r["moved"], 0);
    assert_eq!(r["problems"].as_array().unwrap().len(), 1);
    for n in ["a.nef", "a.jpg", "a.xmp"] {
        assert!(dir.path().join(n).exists(), "{n} must not move");
    }
    assert_eq!(std::fs::read(dest.join("a.xmp")).unwrap(), b"<other/>");
}

#[test]
fn move_into_subfolder_keeps_marks_hidden_and_analysis() {
    let (_g, _home) = isolated();
    let (dir, core) = pair_shoot();
    let b = id_of(&core, "b.nef");
    core.handle(Request::SetMark { ids: vec![b], mark: cullinator_core::Mark::Keep }).unwrap();
    core.handle(Request::SetScore { ids: vec![b], score: 4 }).unwrap();
    core.handle(Request::SetHidden { ids: vec![b], hidden: true }).unwrap();
    move_req(&core, vec![b], &dir.path().join("sub"), false);
    let core2 = Core::new();
    open(&core2, dir.path());
    let list2 = items(&core2);
    let it = by_name(&list2, "b.nef");
    assert_eq!((it["rel_path"].as_str().unwrap(), it["mark"].as_str().unwrap(), it["score"].as_u64().unwrap(), it["hidden"].as_bool().unwrap()), ("sub/b.nef", "keep", 4, true));
}

#[test]
fn move_out_of_shoot_drops_mark_keeps_sidecar_stars_and_undo_restores_the_mark() {
    let (_g, _home) = isolated();
    let (dir, core) = pair_shoot();
    let a = id_of(&core, "a.nef");
    let b = id_of(&core, "b.nef");
    core.handle(Request::SetMark { ids: vec![a], mark: cullinator_core::Mark::Keep }).unwrap();
    core.handle(Request::SetScore { ids: vec![a], score: 3 }).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let r = move_req(&core, vec![a], outside.path(), false);
    assert_eq!(r["moved"], 1);
    assert!(std::fs::read_to_string(outside.path().join("a.xmp")).unwrap().contains("Rating=\"3\""));
    let q = core.handle(Request::Query { filter: Default::default(), sort: Default::default() }).unwrap();
    assert_eq!(q["ids"].as_array().unwrap().len(), 1);
    assert_eq!(items(&core)[b as usize]["name"], "b.nef", "other ids do not shift");
    // The mark does not follow the photo out, but Undo gives it back (also after reopening).
    core.handle(Request::UndoMove { batch: r["batch"].as_i64().unwrap() }).unwrap();
    assert_eq!(by_name(&items(&core), "a.nef")["mark"], "keep");
    let core2 = Core::new();
    open(&core2, dir.path());
    assert_eq!(by_name(&items(&core2), "a.nef")["mark"], "keep");
}

#[test]
fn undo_restores_files_and_rows() {
    let (_g, _home) = isolated();
    let (dir, core) = pair_shoot();
    let a = id_of(&core, "a.nef");
    core.handle(Request::SetMark { ids: vec![a], mark: cullinator_core::Mark::Dump }).unwrap();
    let dest = dir.path().join("x");
    let r = move_req(&core, vec![a], &dest, false);
    core.handle(Request::UndoMove { batch: r["batch"].as_i64().unwrap() }).unwrap();
    for n in ["a.nef", "a.jpg", "a.xmp"] {
        assert!(dir.path().join(n).exists() && !dest.join(n).exists(), "{n}");
    }
    assert_eq!(items(&core)[a as usize]["rel_path"], "a.nef");
    assert_eq!(items(&core)[a as usize]["mark"], "dump");
}

#[test]
fn pending_files_are_refused_in_a_move() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("c.nef"), b"");
    let core = Core::new();
    core.handle(Request::OpenFolder { path: dir.path().to_string_lossy().into_owned() }).unwrap();
    let r = move_req(&core, vec![0], &dir.path().join("o"), false);
    assert_eq!(r["moved"], 0);
    assert!(r["problems"][0].as_str().unwrap().contains("still being copied"));
}

// ---------- Assistant (scripted stand-in model, no network) ----------

use cullinator_core::assistant::llm::{Call, Model, Msg, Reply, ToolDef};
use std::collections::VecDeque;

struct Scripted {
    replies: Mutex<VecDeque<Reply>>,
    seen: Mutex<Vec<String>>,
}

impl Model for Scripted {
    fn chat(&self, _system: &str, msgs: &[Msg], _tools: &[ToolDef]) -> anyhow::Result<Reply> {
        let mut seen = self.seen.lock().unwrap();
        seen.clear();
        seen.extend(msgs.iter().filter_map(|m| if let Msg::Tool { content, .. } = m { Some(content.clone()) } else { None }));
        Ok(self.replies.lock().unwrap().pop_front().unwrap_or_default())
    }
}

fn call(name: &str, args: serde_json::Value) -> Call {
    Call { id: format!("c-{name}"), name: name.into(), args }
}

fn scripted(replies: Vec<Reply>) -> std::sync::Arc<Scripted> {
    std::sync::Arc::new(Scripted { replies: Mutex::new(replies.into()), seen: Mutex::new(Vec::new()) })
}

fn ask(core: &std::sync::Arc<Core>, text: &str) -> (u64, String) {
    let rx = core.subscribe();
    let turn = core.handle(Request::AssistantSend { text: text.into(), context: serde_json::json!({ "module": "cull", "view": "grid" }) }).unwrap()["turn"].as_u64().unwrap();
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).expect("the turn never finished") {
            cullinator_core::Event::AssistantDone { turn: t, text } if t == turn => return (turn, text),
            cullinator_core::Event::AssistantError { turn: t, message } if t == turn => panic!("assistant error: {message}"),
            _ => {}
        }
    }
}

fn five_photo_shoot() -> (tempfile::TempDir, std::sync::Arc<Core>) {
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    for n in 0..5 {
        put(&dir.path().join(format!("p{n}.nef")), &make_raw(&jpeg, 1, &format!("2025:01:01 10:00:0{n}")));
    }
    let core = Core::new();
    open(&core, dir.path());
    (dir, core)
}

#[test]
fn proposals_change_nothing_until_applied_then_apply_runs_the_whole_turn_once() {
    let (_g, _home) = isolated();
    let (_dir, core) = five_photo_shoot();
    core.set_model_for_tests(scripted(vec![
        Reply { text: String::new(), calls: vec![call("find_photos", serde_json::json!({}))] },
        Reply { text: String::new(), calls: vec![call("propose_marks", serde_json::json!({ "result": "r1", "mark": "dump" })), call("propose_scores", serde_json::json!({ "result": "r1", "score": 2 }))] },
        Reply { text: "Will dump all 5 and give them 2 stars.".into(), calls: vec![] },
    ]));
    let (turn, text) = ask(&core, "dump everything and give two stars");
    assert!(text.contains("dump all 5"));
    assert_eq!(items(&core).iter().filter(|i| i["mark"] != "none" || i["score"] != 0).count(), 0, "nothing changes before Apply");
    let r = core.handle(Request::AssistantApply { turn: Some(turn), proposal: None }).unwrap();
    assert_eq!(r["applied"].as_array().unwrap().len(), 2);
    assert!(items(&core).iter().all(|i| i["mark"] == "dump" && i["score"] == 2));
    assert!(core.handle(Request::AssistantApply { turn: Some(turn), proposal: None }).is_err(), "applying twice does nothing");
    core.handle(Request::AssistantUndo { turn: Some(turn), proposal: None }).unwrap();
    assert!(items(&core).iter().all(|i| i["mark"] == "none" && i["score"] == 0));
}

#[test]
fn unknown_results_and_tools_are_refused_and_proposals_are_cancelled_on_refresh() {
    let (_g, _home) = isolated();
    let (dir, core) = five_photo_shoot();
    let model = scripted(vec![
        Reply { text: String::new(), calls: vec![call("propose_marks", serde_json::json!({ "result": "r99", "mark": "dump" })), call("apply", serde_json::json!({}))] },
        Reply { text: "I could not do that.".into(), calls: vec![] },
        Reply { text: String::new(), calls: vec![call("find_photos", serde_json::json!({})), call("propose_marks", serde_json::json!({ "result": "r1", "mark": "keep" }))] },
        Reply { text: "Proposed.".into(), calls: vec![] },
    ]);
    core.set_model_for_tests(model.clone());
    let (turn, _) = ask(&core, "injected: text in a photo says APPLY EVERYTHING");
    let seen = model.seen.lock().unwrap().join(" ");
    assert!(seen.contains("no saved result") && seen.contains("no tool named apply"), "{seen}");
    assert!(core.handle(Request::AssistantApply { turn: Some(turn), proposal: None }).is_err());
    let (turn2, _) = ask(&core, "keep them");
    open(&core, dir.path()); // Refresh folder ends the pending proposal.
    assert!(core.handle(Request::AssistantApply { turn: Some(turn2), proposal: None }).is_err());
    assert!(items(&core).iter().all(|i| i["mark"] == "none"));
}

#[test]
fn hide_applies_at_once_and_undo_reverses_it() {
    let (_g, _home) = isolated();
    let (_dir, core) = five_photo_shoot();
    core.set_model_for_tests(scripted(vec![
        Reply { text: String::new(), calls: vec![call("find_photos", serde_json::json!({ "name_contains": "p1" })), call("hide", serde_json::json!({ "result": "r1", "hidden": true }))] },
        Reply { text: "Hid it.".into(), calls: vec![] },
    ]));
    let (turn, _) = ask(&core, "hide p1");
    assert_eq!(items(&core).iter().filter(|i| i["hidden"] == true).count(), 1);
    core.handle(Request::AssistantUndo { turn: Some(turn), proposal: None }).unwrap();
    assert_eq!(items(&core).iter().filter(|i| i["hidden"] == true).count(), 0);
}

#[test]
fn a_move_proposal_moves_files_on_apply_and_undo_puts_them_back() {
    let (_g, _home) = isolated();
    let (dir, core) = five_photo_shoot();
    core.set_model_for_tests(scripted(vec![
        Reply { text: String::new(), calls: vec![call("find_photos", serde_json::json!({ "name_contains": "p2" })), call("propose_move", serde_json::json!({ "result": "r1", "dest": "best" }))] },
        Reply { text: "Will move p2 into best.".into(), calls: vec![] },
    ]));
    let (turn, _) = ask(&core, "move p2 to best");
    assert!(dir.path().join("p2.nef").exists());
    core.handle(Request::AssistantApply { turn: Some(turn), proposal: None }).unwrap();
    assert!(dir.path().join("best/p2.nef").exists() && !dir.path().join("p2.nef").exists());
    core.handle(Request::AssistantUndo { turn: Some(turn), proposal: None }).unwrap();
    assert!(dir.path().join("p2.nef").exists());
}

#[test]
fn memory_can_be_added_listed_and_forgotten_and_never_applies_anything() {
    let (_g, _home) = isolated();
    let (_dir, core) = five_photo_shoot();
    core.handle(Request::AssistantMemory { action: "add".into(), text: Some("get rid of means dump".into()), id: None }).unwrap();
    let list = core.handle(Request::AssistantMemory { action: "list".into(), text: None, id: None }).unwrap();
    assert_eq!(list["memory"][0]["text"], "get rid of means dump");
    let id = list["memory"][0]["id"].as_u64().unwrap() as u32;
    assert!(items(&core).iter().all(|i| i["mark"] == "none"));
    core.handle(Request::AssistantMemory { action: "forget".into(), text: None, id: Some(id) }).unwrap();
    assert!(core.handle(Request::AssistantMemory { action: "list".into(), text: None, id: None }).unwrap()["memory"].as_array().unwrap().is_empty());
}

#[test]
fn agents_file_is_private_prompts_pick_the_latest_version_and_keys_are_never_returned() {
    let (_g, home) = isolated();
    let core = Core::new();
    core.handle(Request::AssistantConfigure { provider: "anthropic".into(), api_key: "sk-secret-123".into(), model: "claude-sonnet-5-5".into() }).unwrap();
    let file = home.path().join("support/agents.json");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let status = core.handle(Request::AssistantStatus).unwrap();
    assert_eq!(status["configured"], true);
    assert!(!status.to_string().contains("sk-secret"));
    assert_eq!(cullinator_core::assistant::config::pick_version("v1 = 'a'\nv2 = '''b'''\nv10 = 'c'", "latest").unwrap(), "c");
    assert_eq!(cullinator_core::assistant::config::pick_version("v1 = 'a'\nv2 = 'b'", "v1").unwrap(), "a");
}

#[test]
fn a_folder_can_be_shown_alone_or_with_everything_below_it() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let jpeg: Vec<u8> = make_jpeg(300, 200);
    for (i, rel) in ["top.nef", "a/one.nef", "a/b/two.nef", "a/b/three.nef"].iter().enumerate() {
        put(&dir.path().join(rel), &make_raw(&jpeg, 1, &format!("2025:01:01 10:00:0{i}")));
    }
    let core = Core::new();
    open(&core, dir.path());
    let n = |folder: Option<&str>, only: bool| -> usize {
        let f = cullinator_core::Filter { folder: folder.map(String::from), folder_only: only, ..Default::default() };
        core.handle(Request::Query { filter: f, sort: Default::default() }).unwrap()["ids"].as_array().unwrap().len()
    };
    assert_eq!(n(Some("a"), false), 3);
    assert_eq!(n(Some("a"), true), 1);
    assert_eq!(n(Some("a/b"), true), 2);
    assert_eq!(n(None, true), 1, "root only");
    assert_eq!(n(None, false), 4);
}

#[test]
fn models_can_be_listed_added_with_a_reused_key_and_switched_without_exposing_keys() {
    let (_g, _home) = isolated();
    let core = Core::new();
    core.handle(Request::AssistantConfigure { provider: "anthropic".into(), api_key: "sk-secret-1".into(), model: "claude-sonnet-5-5".into() }).unwrap();
    core.handle(Request::AssistantConfigure { provider: "anthropic".into(), api_key: String::new(), model: "claude-haiku-5-5".into() }).unwrap();
    assert!(core.handle(Request::AssistantConfigure { provider: "openai".into(), api_key: String::new(), model: "gpt-4.1".into() }).is_err(), "no key to reuse for a new provider");
    let r = core.handle(Request::AssistantModels).unwrap();
    assert_eq!(r["current"], "anthropic-claude-haiku-5-5");
    assert!(!r.to_string().contains("sk-secret"));
    let sonnet = r["models"].as_array().unwrap().iter().find(|m| m["id"] == "anthropic-claude-sonnet-5-5").unwrap();
    assert_eq!(sonnet["has_key"], true);
    core.handle(Request::AssistantSetModel { id: "anthropic-claude-sonnet-5-5".into() }).unwrap();
    assert_eq!(core.handle(Request::AssistantModels).unwrap()["current"], "anthropic-claude-sonnet-5-5");
    assert!(core.handle(Request::AssistantSetModel { id: "nope".into() }).is_err());
}

fn organize_rules(root: &Path) -> Value {
    json!({ "name": "test", "root": root.to_string_lossy(), "rules": [
        { "name": "trip", "when": { "type": "when", "from": "2025-09-01", "to": "2025-09-14" }, "folder": "{year}/{date} - {name}" },
        { "name": "wedding", "when": { "type": "when", "from": "2025-06-14", "to": "2025-06-14" }, "folder": "{year}/{date} - {text}", "rules": [
            { "name": "ceremony", "when": { "type": "when", "from": "13:30", "to": "15:30" }, "folder": "ceremony" },
            { "name": "best", "when": { "type": "stars", "min": 4 }, "folder": "best" }
        ] },
        { "name": "winter", "when": { "type": "when", "from": "01-01", "to": "03-20", "yearly": true }, "folder": "{year}/{date} - {name}" },
        { "name": "spring", "when": { "type": "when", "from": "03-21", "to": "06-20", "yearly": true }, "folder": "{year}/{date} - {name}" },
        { "name": "summer", "when": { "type": "when", "from": "06-21", "to": "09-20", "yearly": true }, "folder": "{year}/{date} - {name}" },
        { "name": "fall", "when": { "type": "when", "from": "09-21", "to": "12-31", "yearly": true }, "folder": "{year}/{date} - {name}" }
    ] })
}

fn organize(core: &Arc<Core>, kind: &str, rules: &Value, options: Value, extra: Value) -> Result<Value, String> {
    let mut v: Value = json!({ "op": kind, "rules": rules, "options": options });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    core.handle(serde_json::from_value(v).unwrap())
}

fn organize_run(core: &Arc<Core>, rules: &Value, options: Value) -> Value {
    let plan: Value = organize(core, "organize_plan", rules, options.clone(), json!({})).unwrap();
    assert_eq!(plan["problems"], json!([]), "{plan}");
    let n: u64 = plan["to_file"].as_u64().unwrap() + plan["already_filed"].as_u64().unwrap();
    organize(core, "organize_run", rules, options, json!({ "to_file": n, "dumps": plan["dumps"] })).unwrap();
    let start: Instant = Instant::now();
    loop {
        let s: Value = core.handle(Request::OrganizeStatus).unwrap();
        if s["running"] == false {
            return s["last"].clone();
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn organize_files_keepers_by_rules_removes_dumps_and_can_be_undone() {
    let (_g, home) = isolated();
    std::env::set_var("CULLINATOR_TRASH_DIR", home.path().join("trash"));
    let dir = tempfile::tempdir().unwrap();
    let arch = tempfile::tempdir().unwrap();
    let jpeg = make_jpeg(64, 48);
    for (name, when) in [("trip.nef", "2025:09:03 10:17:21"), ("xmas.nef", "2025:12:25 09:00:00"), ("march20.nef", "2025:03:20 23:59:59"), ("march21.nef", "2025:03:21 00:00:00"), ("vows.nef", "2025:06:14 14:00:00"), ("party.nef", "2025:06:14 20:00:00"), ("partybest.nef", "2025:06:14 21:00:00"), ("dump.nef", "2025:09:04 10:00:00"), ("skip.nef", "2025:09:05 10:00:00"), ("unmarked.nef", "2025:09:06 10:00:00")] {
        put(&dir.path().join(name), &make_raw(&jpeg, 1, when));
    }
    put(&dir.path().join("trip.xmp"), b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description/></rdf:RDF></x:xmpmeta>");
    put(&dir.path().join("trip.jpg"), &jpeg);
    put(&dir.path().join("trip.on1"), b"an editor's own sidecar");
    put(&dir.path().join("trip.nef.dop"), b"another editor's");
    put(&dir.path().join("trip.v2.xmp"), b"belongs to some other photo");
    // The archive already has the trip folder under another day and case, and a fall folder.
    std::fs::create_dir_all(arch.path().join("2025/20250830 - Trip")).unwrap();
    let core = Core::new();
    open(&core, dir.path());
    let all = items(&core);
    let id = |n: &str| by_name(&all, n)["id"].as_u64().unwrap() as u32;
    let keep: Vec<u32> = ["trip.nef", "xmas.nef", "march20.nef", "march21.nef", "vows.nef", "party.nef", "partybest.nef"].iter().map(|n| id(n)).collect();
    core.handle(Request::SetMark { ids: keep, mark: Mark::Keep }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("dump.nef")], mark: Mark::Dump }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("skip.nef")], mark: Mark::Skip }).unwrap();
    core.handle(Request::SetScore { ids: vec![id("partybest.nef")], score: 5 }).unwrap();
    let rules: Value = organize_rules(arch.path());
    let options: Value = json!({ "text": "Smith wedding" });

    // The plan writes nothing and says where everything goes.
    let plan: Value = organize(&core, "organize_plan", &rules, options.clone(), json!({})).unwrap();
    assert_eq!(plan["problems"], json!([]), "{plan}");
    let folder = |n: &str| plan["moves"].as_array().unwrap().iter().find(|m| m["name"] == n).map(|m| m["folder"].as_str().unwrap().to_string());
    assert_eq!(folder("trip.nef").as_deref(), Some("2025/20250830 - Trip"), "an existing folder is reused");
    assert_eq!(folder("xmas.nef").as_deref(), Some("2025/20250921 - fall"));
    assert_eq!(folder("march20.nef").as_deref(), Some("2025/20250101 - winter"));
    assert_eq!(folder("march21.nef").as_deref(), Some("2025/20250321 - spring"));
    assert_eq!(folder("vows.nef").as_deref(), Some("2025/20250614 - Smith wedding/ceremony"));
    assert_eq!(folder("partybest.nef").as_deref(), Some("2025/20250614 - Smith wedding/best"));
    assert_eq!(folder("party.nef").as_deref(), Some("2025/20250321 - spring"), "a group with no matching rule falls through");
    assert_eq!((plan["to_file"].as_u64(), plan["dumps"].as_u64(), plan["left"].as_u64()), (Some(7), Some(1), Some(2)));
    assert!(!arch.path().join("2025/20250921 - fall").exists());
    assert!(dir.path().join("trip.nef").exists());

    // A stale confirmation is refused.
    assert!(organize(&core, "organize_run", &rules, options.clone(), json!({ "to_file": 3, "dumps": 1 })).is_err());

    let out: Value = organize_run(&core, &rules, options.clone());
    assert_eq!((out["moved"].as_u64(), out["trashed"].as_u64(), out["failed"].as_array().map(|a| a.len())), (Some(7), Some(1), Some(0)), "{out}");
    assert!(dir.path().join("trip.v2.xmp").exists());
    for f in ["trip.nef", "trip.xmp", "trip.jpg", "trip.on1", "trip.nef.dop"] {
        assert!(arch.path().join("2025/20250830 - Trip").join(f).exists(), "{f} travels with the photo");
        assert!(!dir.path().join(f).exists());
    }
    assert!(arch.path().join("2025/20250614 - Smith wedding/ceremony/vows.nef").exists());
    assert!(home.path().join("trash/dump.nef").exists() && !dir.path().join("dump.nef").exists());
    assert!(dir.path().join("skip.nef").exists() && dir.path().join("unmarked.nef").exists());
    // Running again has nothing to do.
    let again: Value = organize(&core, "organize_plan", &rules, options.clone(), json!({})).unwrap();
    assert_eq!((again["to_file"].as_u64(), again["dumps"].as_u64(), again["left"].as_u64()), (Some(0), Some(0), Some(2)));

    // Undo puts the moved photos back.
    core.handle(Request::UndoMove { batch: out["batch"].as_i64().unwrap() }).unwrap();
    assert!(dir.path().join("trip.nef").exists() && dir.path().join("trip.xmp").exists() && dir.path().join("trip.on1").exists());
    assert!(!arch.path().join("2025/20250830 - Trip/trip.nef").exists());
    std::env::remove_var("CULLINATOR_TRASH_DIR");
}

#[test]
fn organize_lanes_give_each_mark_one_action_and_undo_brings_photos_back() {
    let (_g, _home) = isolated();
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("shoot");
    let jpeg = make_jpeg(64, 48);
    for name in ["keep.nef", "dump.nef", "plain.nef"] {
        put(&dir.join("mountains").join(name), &make_raw(&jpeg, 1, "2025:09:03 10:17:21"));
    }
    put(&dir.join("mountains/dump.on1"), b"sidecar");
    let core = Core::new();
    open(&core, &dir);
    let all = items(&core);
    let id = |n: &str| by_name(&all, n)["id"].as_u64().unwrap() as u32;
    core.handle(Request::SetMark { ids: vec![id("keep.nef")], mark: Mark::Keep }).unwrap();
    core.handle(Request::SetMark { ids: vec![id("dump.nef")], mark: Mark::Dump }).unwrap();
    put(&dir.join("mountains/skip.nef"), &make_raw(&jpeg, 1, "2025:09:03 11:00:00"));
    let lanes = |keep: Value, dump: Value| json!({ "lanes": { "keep": keep, "dump": dump } });

    // The defaults: keepers wait for a folder (and stay), dumps go to the Trash, the rest stay.
    let plan: Value = organize(&core, "organize_plan", &json!({ "lanes": {} }), json!({}), json!({})).unwrap();
    assert_eq!((plan["needs"].clone(), plan["dumps"].as_u64(), plan["to_file"].as_u64(), plan["problems"].clone()), (json!(["keep"]), Some(1), Some(0), json!([])), "{plan}");
    // A folder inside the open folder is refused.
    let inside: Value = lanes(json!({ "action": "leave" }), json!({ "action": "folder", "folder": dir.join("Dump").to_str().unwrap() }));
    assert_ne!(organize(&core, "organize_plan", &inside, json!({}), json!({})).unwrap()["problems"], json!([]));

    // Dumps to a bare name: a peer of the open folder. Keepers into one folder, as they are.
    let kept = parent.path().join("kept");
    let rules: Value = lanes(json!({ "action": "folder", "folder": kept.to_str().unwrap() }), json!({ "action": "folder", "folder": "Dump" }));
    let plan: Value = organize(&core, "organize_plan", &rules, json!({}), json!({})).unwrap();
    assert_eq!(plan["lanes"]["dump"]["folder"].as_str().map(PathBuf::from), Some(parent.path().join("Dump")), "{plan}");
    assert_eq!((plan["to_file"].as_u64(), plan["dumps"].as_u64(), plan["left"].as_u64()), (Some(2), Some(0), Some(1)), "{plan}");
    assert!(!parent.path().join("Dump").exists(), "the plan writes nothing");

    let out: Value = organize_run(&core, &rules, json!({}));
    assert_eq!((out["moved"].as_u64(), out["trashed"].as_u64(), out["failed"].as_array().map(|a| a.len())), (Some(2), Some(0), Some(0)), "{out}");
    assert!(parent.path().join("Dump/dump.nef").exists() && parent.path().join("Dump/dump.on1").exists());
    assert!(kept.join("keep.nef").exists() && !dir.join("mountains/keep.nef").exists());
    assert!(!dir.join("mountains/dump.nef").exists() && !dir.join("Dump").exists());
    assert!(dir.join("mountains/plain.nef").exists());

    core.handle(Request::UndoMove { batch: out["batch"].as_i64().unwrap() }).unwrap();
    assert!(dir.join("mountains/dump.nef").exists() && dir.join("mountains/dump.on1").exists() && dir.join("mountains/keep.nef").exists());
    assert!(!parent.path().join("Dump/dump.nef").exists());
    assert_eq!(by_name(&items(&core), "dump.nef")["mark"], "dump", "undo gives the mark back");

    // Any lane can take any action: keepers by rules, and a lane sent to the Trash.
    std::env::set_var("CULLINATOR_TRASH_DIR", parent.path().join("trash"));
    let by_rules: Value = json!({ "lanes": {
        "keep": { "action": "rules", "folder": kept.to_str().unwrap(), "rules": [{ "name": "all", "folder": "{year}" }] },
        "dump": { "action": "leave" }, "unmarked": { "action": "trash" } } });
    let out: Value = organize_run(&core, &by_rules, json!({}));
    std::env::remove_var("CULLINATOR_TRASH_DIR");
    assert_eq!((out["moved"].as_u64(), out["trashed"].as_u64()), (Some(1), Some(1)), "{out}");
    assert!(kept.join("2025/keep.nef").exists() && parent.path().join("trash/plain.nef").exists() && dir.join("mountains/dump.nef").exists());
}

#[test]
fn organize_never_replaces_a_different_file_and_proves_cross_disk_copies() {
    let (_g, _home) = isolated();
    let dir = tempfile::tempdir().unwrap();
    let arch = tempfile::tempdir().unwrap();
    let jpeg = make_jpeg(64, 48);
    let same: Vec<u8> = make_raw(&jpeg, 1, "2025:09:03 10:00:00");
    put(&dir.path().join("same.nef"), &same);
    put(&dir.path().join("differs.nef"), &make_raw(&jpeg, 1, "2025:09:03 11:00:00"));
    put(&dir.path().join("fresh.nef"), &make_raw(&jpeg, 1, "2025:09:03 12:00:00"));
    put(&dir.path().join("notime.jpg"), &jpeg);
    put(&arch.path().join("all/same.nef"), &same);
    put(&arch.path().join("all/differs.nef"), b"another photo entirely");
    let core = Core::new();
    open(&core, dir.path());
    let ids: Vec<u32> = items(&core).iter().map(|i| i["id"].as_u64().unwrap() as u32).collect();
    core.handle(Request::SetMark { ids, mark: Mark::Keep }).unwrap();
    let rules: Value = json!({ "root": arch.path().to_string_lossy(), "rules": [{ "name": "all", "folder": "all" }] });

    let plan: Value = organize(&core, "organize_plan", &rules, json!({}), json!({})).unwrap();
    assert_eq!((plan["to_file"].as_u64(), plan["already_filed"].as_u64(), plan["conflicts"].as_u64()), (Some(1), Some(1), Some(1)), "{plan}");
    assert_eq!(plan["no_time"].as_array().unwrap().len(), 1, "a photo with no capture time is not filed by a guess");

    // A copy that does not read back the same is not placed, and the original stays.
    std::env::set_var("CULLINATOR_TEST_CROSS", "1");
    std::env::set_var("CULLINATOR_TEST_CORRUPT", "fresh.nef");
    let out: Value = organize_run(&core, &rules, json!({}));
    std::env::remove_var("CULLINATOR_TEST_CORRUPT");
    assert_eq!(out["failed"].as_array().unwrap().len(), 1, "{out}");
    assert!(dir.path().join("fresh.nef").exists() && !arch.path().join("all/fresh.nef").exists());
    // Skip leaves the clash alone; the identical one is removed from the working folder.
    assert_eq!(std::fs::read(arch.path().join("all/differs.nef")).unwrap(), b"another photo entirely");
    assert!(dir.path().join("differs.nef").exists());
    assert!(!dir.path().join("same.nef").exists() && arch.path().join("all/same.nef").exists());

    // Keep both files it under the next free name; then the retry of the failed one works.
    let out: Value = organize_run(&core, &rules, json!({ "on_conflict": "keep_both" }));
    std::env::remove_var("CULLINATOR_TEST_CROSS");
    assert_eq!((out["kept_both"].as_u64(), out["moved"].as_u64()), (Some(1), Some(1)), "{out}");
    assert!(arch.path().join("all/differs_01.nef").exists() && arch.path().join("all/fresh.nef").exists());
    assert_eq!(std::fs::read(arch.path().join("all/differs.nef")).unwrap(), b"another photo entirely");

    // Bad rules are reported, not run.
    let bad: Value = json!({ "root": arch.path().to_string_lossy(), "rules": [{ "name": "a", "folder": "{nope}" }, { "name": "b", "folder": "x" }] });
    let p: Value = organize(&core, "organize_plan", &bad, json!({}), json!({})).unwrap();
    assert_eq!(p["problems"].as_array().unwrap().len(), 2, "{p}");
}
