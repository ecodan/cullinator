//! Import: scan, plan and run against synthetic cards in temp folders. Never touches real photos.
use cullinator_core::import::plan::{plan, Conflict, FileStatus, Options};
use cullinator_core::import::run::run;
use cullinator_core::import::scan::scan;
use cullinator_core::media_time;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());

/// One test at a time (they share the environment), with settings and state in a temp folder.
fn guard() -> (MutexGuard<'static, ()>, tempfile::TempDir) {
    let g: MutexGuard<()> = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home: tempfile::TempDir = tempfile::tempdir().unwrap();
    std::env::set_var("CULLINATOR_HOME", home.path());
    std::env::remove_var("CULLINATOR_TEST_CORRUPT");
    (g, home)
}

fn ascii(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// A little-endian TIFF block with camera and EXIF fields, then `payload` (so files differ).
fn tiff(make: &str, model: &str, when: &str, subsec: &str, serial: &str, payload: &[u8]) -> Vec<u8> {
    let (make, model, when, subsec, serial) = (ascii(make), ascii(model), ascii(when), ascii(subsec), ascii(serial));
    let ifd0: usize = 8;
    let exif: usize = ifd0 + 2 + 3 * 12 + 4;
    let data: usize = exif + 2 + 3 * 12 + 4;
    let (make_at, model_at, when_at, serial_at) = (data, data + make.len(), data + make.len() + model.len(), data + make.len() + model.len() + when.len());
    let mut d: Vec<u8> = b"II*\0".to_vec();
    d.extend_from_slice(&(ifd0 as u32).to_le_bytes());
    let entry = |d: &mut Vec<u8>, tag: u16, count: u32, val: [u8; 4]| {
        d.extend_from_slice(&tag.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&count.to_le_bytes());
        d.extend_from_slice(&val);
    };
    d.extend_from_slice(&3u16.to_le_bytes());
    entry(&mut d, 0x010F, make.len() as u32, (make_at as u32).to_le_bytes());
    entry(&mut d, 0x0110, model.len() as u32, (model_at as u32).to_le_bytes());
    d.extend_from_slice(&0x8769u16.to_le_bytes());
    d.extend_from_slice(&4u16.to_le_bytes());
    d.extend_from_slice(&1u32.to_le_bytes());
    d.extend_from_slice(&(exif as u32).to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&3u16.to_le_bytes());
    entry(&mut d, 0x9003, when.len() as u32, (when_at as u32).to_le_bytes());
    let mut inline: [u8; 4] = [0; 4];
    inline[..subsec.len().min(4)].copy_from_slice(&subsec[..subsec.len().min(4)]);
    entry(&mut d, 0x9291, subsec.len() as u32, inline);
    entry(&mut d, 0xA431, serial.len() as u32, (serial_at as u32).to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    for part in [&make, &model, &when, &serial] {
        d.extend_from_slice(part);
    }
    d.extend_from_slice(payload);
    d
}

/// A raw-like file: the TIFF block is the file.
fn nef(model: &str, when: &str, subsec: &str, serial: &str, payload: &[u8]) -> Vec<u8> {
    tiff("NIKON CORPORATION", model, when, subsec, serial, payload)
}

/// A JPEG whose EXIF segment is the TIFF block.
fn jpg(make: &str, model: &str, when: &str, subsec: &str, serial: &str, payload: &[u8]) -> Vec<u8> {
    let t: Vec<u8> = tiff(make, model, when, subsec, serial, payload);
    let mut seg: Vec<u8> = b"Exif\0\0".to_vec();
    seg.extend_from_slice(&t);
    let mut out: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&((seg.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&seg);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p: PathBuf = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with(".cullinator"))
        .collect();
    v.sort();
    v
}

fn run_all(src: &Path, o: &Options) -> cullinator_core::import::run::Outcome {
    let s = scan(src, &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, o);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    run(&s, &p, o, &|_| {}, &AtomicBool::new(false)).unwrap()
}

fn opts(dest: &Path) -> Options {
    Options { dest: dest.to_path_buf(), ..Options::default() }
}

fn nikon_when(t: &str) -> String {
    // "2025-09-03T10:17:21" -> EXIF "2025:09:03 10:17:21"
    format!("{} {}", t[..10].replace('-', ":"), &t[11..19])
}

fn nikon_card(root: &Path) {
    put(root, "DCIM/100NIKON/DSC_0001.NEF", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "10", "1111", b"one"));
    put(root, "DCIM/100NIKON/DSC_0001.JPG", &jpg("NIKON CORPORATION", "NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "10", "1111", b"one-jpg"));
    put(root, "DCIM/100NIKON/DSC_0001.xmp", b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmp:Rating=\"3\"/></rdf:RDF></x:xmpmeta>");
    put(root, "DCIM/100NIKON/DSC_0002.NEF", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "20", "1111", b"two"));
    put(root, "DCIM/101APPLE/IMG_9000.JPG", &jpg("Apple", "iPhone 12 Pro", &nikon_when("2025-09-01T14:51:46"), "0", "", b"phone"));
    put(root, "DCIM/101APPLE/IMG_9000.MOV", b"live photo movie");
    put(root, "DCIM/101APPLE/.DS_Store", b"junk");
    put(root, "DCIM/101APPLE/._IMG_9000.JPG", b"junk");
    put(root, "PRIVATE/AVCHD/BDMV/STREAM/00000.MTS", b"avchd");
    put(root, "MISC/notes.txt", b"hello");
}

#[test]
fn quicktime_and_exif_times_are_read_and_a_missing_time_falls_back_to_mtime() {
    let (_g, _h) = guard();
    let d = tempfile::tempdir().unwrap();
    // A movie: ftyp + moov(mvhd) with creation time 2025-09-01T14:51:46Z.
    let unix: u64 = 1_756_738_306;
    let mut mvhd: Vec<u8> = vec![0u8; 100];
    mvhd[4..8].copy_from_slice(&((unix + 2_082_844_800) as u32).to_be_bytes());
    let mut mov: Vec<u8> = Vec::new();
    mov.extend_from_slice(&16u32.to_be_bytes());
    mov.extend_from_slice(b"ftypqt  \0\0\0\0");
    mov.extend_from_slice(&(8 + 8 + 100u32).to_be_bytes());
    mov.extend_from_slice(b"moov");
    mov.extend_from_slice(&(8 + 100u32).to_be_bytes());
    mov.extend_from_slice(b"mvhd");
    mov.extend_from_slice(&mvhd);
    put(d.path(), "clip.mov", &mov);
    let info = media_time::read(&d.path().join("clip.mov"), None);
    assert_eq!(info.captured, "2025-09-01T14:51:46");
    assert!(!info.from_mtime);

    put(d.path(), "a.nef", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "5", "SER9", b"x"));
    let info = media_time::read(&d.path().join("a.nef"), None);
    assert_eq!((info.captured.as_str(), info.subsec_ms, info.serial.as_deref(), info.model.as_deref()), ("2025-09-03T10:17:21", 500, Some("SER9"), Some("NIKON D7100")));
    // A sidecar's corrected time wins.
    let side: &str = "exif:DateTimeOriginal=\"2025-09-03T11:00:00\"";
    assert_eq!(media_time::read(&d.path().join("a.nef"), Some(side)).captured, "2025-09-03T11:00:00");

    put(d.path(), "blank.tif", b"nothing here");
    let info = media_time::read(&d.path().join("blank.tif"), None);
    assert!(info.from_mtime && info.captured.len() == 19);
}

#[test]
fn companions_stay_with_their_photo_and_card_structures_and_junk_are_handled() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(s.groups.len(), 3, "{:?}", s.groups.iter().map(|g| &g.media.rel).collect::<Vec<_>>());
    let a = s.groups.iter().find(|g| g.media.rel.ends_with("DSC_0001.NEF")).unwrap();
    let mut comp: Vec<&str> = a.companions.iter().map(|c| c.rel.as_str()).collect();
    comp.sort();
    assert_eq!(comp, ["DCIM/100NIKON/DSC_0001.JPG", "DCIM/100NIKON/DSC_0001.xmp"]);
    let phone = s.groups.iter().find(|g| g.media.rel.ends_with("IMG_9000.JPG")).unwrap();
    assert_eq!(phone.companions.iter().map(|c| c.rel.as_str()).collect::<Vec<_>>(), ["DCIM/101APPLE/IMG_9000.MOV"]);
    let other: Vec<&str> = s.other.iter().map(|o| o.rel.as_str()).collect();
    assert_eq!(other, ["MISC/notes.txt", "PRIVATE/AVCHD/BDMV/STREAM/00000.MTS"]);
    assert_eq!(s.bodies.len(), 2);
    // A scan can be cancelled.
    let stop = AtomicBool::new(true);
    assert!(scan(src.path(), &|_| {}, &stop).is_err());
}

#[test]
fn names_follow_the_pattern_bursts_are_numbered_in_capture_order_and_shifts_apply() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &opts(dest.path()));
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let to: Vec<String> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.clone())).collect();
    for want in ["iph_20250901_145146.jpg", "iph_20250901_145146.mov", "nik_20250903_101721.nef", "nik_20250903_101721.jpg", "nik_20250903_101721.xmp", "nik_20250903_101721_01.nef"] {
        assert!(to.contains(&want.to_string()), "{want} not in {to:?}");
    }
    // The earlier sub-second frame keeps the plain name.
    let first = p.rows.iter().find(|r| r.files.iter().any(|f| f.from.ends_with("DSC_0001.NEF"))).unwrap();
    assert!(first.files.iter().any(|f| f.to == "nik_20250903_101721.nef"));
    // Same names on a second planning.
    let again = plan(&s, &opts(dest.path()));
    assert_eq!(to, again.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.clone())).collect::<Vec<_>>());

    // A shift for one body, a code for another, and a sub-folder.
    let mut o = opts(dest.path());
    o.shifts.insert("NIKON D7100|1111".into(), 3600);
    o.codes.insert("iPhone 12 Pro".into(), "ph1".into());
    o.subfolder = "{year}".into();
    o.pattern = "{cam}_{date}_{time}_{seq}".into();
    let p = plan(&s, &o);
    let to: Vec<String> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.clone())).collect();
    assert!(to.contains(&"2025/ph1_20250901_145146_0001.jpg".to_string()), "{to:?}");
    assert!(to.iter().any(|t| t.starts_with("2025/nik_20250903_111721_000")), "{to:?}");
    // Bad patterns and nesting are reported, not run.
    let mut bad = opts(dest.path());
    bad.pattern = "{nope}".into();
    assert!(!plan(&s, &bad).problems.is_empty());
    assert!(!plan(&s, &opts(&src.path().join("inside"))).problems.is_empty());
}

#[test]
fn an_import_copies_renames_and_verifies_and_running_twice_adds_nothing() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let before: Vec<u8> = std::fs::read(src.path().join("DCIM/100NIKON/DSC_0001.NEF")).unwrap();
    let mut o = opts(dest.path());
    o.creator = "Dan".into();
    o.manifest = true;
    let out = run_all(src.path(), &o);
    assert_eq!(out.main.imported, 3, "{out:?}");
    assert!(out.main.failed.is_empty() && out.complete, "{out:?}");
    let got: Vec<String> = names(dest.path());
    assert!(got.contains(&"nik_20250903_101721.nef".to_string()));
    // Bytes are identical, the source is untouched.
    assert_eq!(std::fs::read(dest.path().join("nik_20250903_101721.nef")).unwrap(), before);
    assert_eq!(std::fs::read(src.path().join("DCIM/100NIKON/DSC_0001.NEF")).unwrap(), before);
    // The sidecar was renamed with the photo, kept its rating, and got the creator.
    let side: String = std::fs::read_to_string(dest.path().join("nik_20250903_101721.xmp")).unwrap();
    assert!(side.contains("xmp:Rating=\"3\"") && side.contains("<dc:creator><rdf:Seq><rdf:li>Dan</rdf:li>"), "{side}");
    // The phone photo has no sidecar of its own: one is made for the creator.
    assert!(dest.path().join("iph_20250901_145146.xmp").exists());
    // Card structure and loose files land under _card files, keeping their paths.
    assert!(got.iter().any(|n| n.ends_with("PRIVATE/AVCHD/BDMV/STREAM/00000.MTS") && n.starts_with("_card files/")), "{got:?}");
    assert!(out.manifest.is_some());
    assert!(!got.iter().any(|n| n.contains(".cullinator-partial")), "{got:?}");

    let again = run_all(src.path(), &o);
    assert_eq!(again.main.imported, 0, "{again:?}");
    assert_eq!(again.main.already_there, 3);
    assert!(again.complete);
    assert_eq!(names(dest.path()).len(), got.len() + usize::from(again.manifest.is_some()));
}

#[test]
fn skip_keep_both_and_overwrite_do_what_they_say() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let mut o = opts(dest.path());
    o.copy_other = false;
    run_all(src.path(), &o);
    // Someone edits the photo in the destination: now it differs from the card.
    std::fs::write(dest.path().join("iph_20250901_145146.jpg"), b"edited").unwrap();
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    assert_eq!(p.counts.conflicts, 1, "{:?}", p.counts);

    let out = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.main.skipped, 1);
    assert!(!out.complete, "a skipped conflict is not a complete import");
    assert_eq!(std::fs::read(dest.path().join("iph_20250901_145146.jpg")).unwrap(), b"edited");

    o.on_conflict = Conflict::KeepBoth;
    let out = run_all(src.path(), &o);
    assert_eq!(out.main.kept_both, 1, "{out:?}");
    assert_eq!(std::fs::read(dest.path().join("iph_20250901_145146.jpg")).unwrap(), b"edited");
    assert!(dest.path().join("iph_20250901_145146_01.jpg").exists());
    assert!(dest.path().join("iph_20250901_145146_01.mov").exists());

    o.on_conflict = Conflict::Overwrite;
    let out = run_all(src.path(), &o);
    assert_eq!(out.main.overwritten, 1, "{out:?}");
    assert_ne!(std::fs::read(dest.path().join("iph_20250901_145146.jpg")).unwrap(), b"edited");
}

#[test]
fn identical_files_already_in_the_destination_are_already_there_not_duplicates() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    // The user imported the first frame by hand under the same name.
    std::fs::copy(src.path().join("DCIM/100NIKON/DSC_0001.NEF"), dest.path().join("nik_20250903_101721.nef")).unwrap();
    let mut o = opts(dest.path());
    o.on_conflict = Conflict::KeepBoth;
    o.copy_other = false;
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    let row = p.rows.iter().find(|r| r.files.iter().any(|f| f.from.ends_with("DSC_0001.NEF"))).unwrap();
    let media = row.files.iter().find(|f| f.from.ends_with("DSC_0001.NEF")).unwrap();
    assert_eq!((media.status, media.to.as_str()), (FileStatus::AlreadyThere, "nik_20250903_101721.nef"));
    assert!(!names(dest.path()).iter().any(|n| n.contains("_01")));
    let out = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.main.already_there, 1);
}

#[test]
fn a_corrupt_copy_is_never_placed_and_the_rest_continue() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let mut o = opts(dest.path());
    o.copy_other = false;
    std::env::set_var("CULLINATOR_TEST_CORRUPT", "DSC_0002.NEF");
    let out = run_all(src.path(), &o);
    std::env::remove_var("CULLINATOR_TEST_CORRUPT");
    assert_eq!(out.main.failed.len(), 1, "{out:?}");
    assert!(out.main.failed[0].0.ends_with("DSC_0002.NEF") && out.main.failed[0].1.contains("did not match"));
    assert!(!out.complete);
    assert_eq!(out.main.imported, 2);
    let got = names(dest.path());
    assert!(!got.iter().any(|n| n.contains("_01")) && !got.iter().any(|n| n.contains("partial")), "{got:?}");
    // A rerun finishes the one that failed.
    let again = run_all(src.path(), &o);
    assert_eq!(again.main.imported, 1);
    assert!(again.complete);
}

#[test]
fn a_second_import_into_the_same_folder_is_refused_and_leaves_the_first_alone() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    std::fs::create_dir_all(dest.path().join(".cullinator")).unwrap();
    // A running import holds the lock: this very process counts as alive.
    std::fs::write(dest.path().join(".cullinator/import.lock"), std::process::id().to_string()).unwrap();
    std::fs::write(dest.path().join(".cullinator-partial-other-1"), b"in progress").unwrap();
    let o = opts(dest.path());
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    let err = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap_err();
    assert!(format!("{err:#}").contains("is running"), "{err:#}");
    assert!(dest.path().join(".cullinator-partial-other-1").exists());
    // A lock left by a dead process is taken over and its partials are cleaned.
    std::fs::write(dest.path().join(".cullinator/import.lock"), "999999").unwrap();
    let out = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert!(out.complete);
    assert!(!dest.path().join(".cullinator-partial-other-1").exists());
    assert!(!dest.path().join(".cullinator/import.lock").exists());
}

#[test]
fn a_vanished_source_file_fails_that_file_and_a_cancel_leaves_no_partials() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let mut o = opts(dest.path());
    o.copy_other = false;
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    std::fs::remove_file(src.path().join("DCIM/100NIKON/DSC_0002.NEF")).unwrap();
    let out = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.main.failed.len(), 1, "{out:?}");
    assert_eq!(out.main.imported, 2);
    assert!(!names(dest.path()).iter().any(|n| n.contains("partial")));

    let stop = AtomicBool::new(true);
    let dest2 = tempfile::tempdir().unwrap();
    let o2 = opts(dest2.path());
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o2);
    let out = run(&s, &p, &o2, &|_| {}, &stop).unwrap();
    assert!(out.cancelled && !out.complete);
    assert!(names(dest2.path()).is_empty(), "{:?}", names(dest2.path()));
}

#[test]
fn a_second_destination_gets_the_same_files_and_the_time_shift_goes_in_the_sidecar_only() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let backup = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let mut o = opts(dest.path());
    o.also = Some(backup.path().to_path_buf());
    o.copy_other = false;
    o.shifts.insert("NIKON D7100|1111".into(), 60);
    let before: Vec<u8> = std::fs::read(src.path().join("DCIM/100NIKON/DSC_0001.NEF")).unwrap();
    let out = run_all(src.path(), &o);
    assert_eq!(out.also.as_ref().unwrap().imported, 3, "{out:?}");
    assert_eq!(names(dest.path()), names(backup.path()));
    // The name uses the shifted time, the photo is untouched, the sidecar carries the new time.
    assert_eq!(std::fs::read(dest.path().join("nik_20250903_101821.nef")).unwrap(), before);
    let side: String = std::fs::read_to_string(dest.path().join("nik_20250903_101821.xmp")).unwrap();
    assert!(side.contains("exif:DateTimeOriginal=\"2025-09-03T10:18:21\"") && side.contains("xmp:Rating=\"3\""), "{side}");
    assert_eq!(std::fs::read(backup.path().join("nik_20250903_101821.xmp")).unwrap(), side.as_bytes());
}

#[test]
fn the_last_import_is_remembered_for_the_cull_filter() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let mut o = opts(dest.path());
    o.copy_other = false;
    run_all(src.path(), &o);
    let db = cullinator_core::state::StateDb::open_for(dest.path()).unwrap();
    let last = db.load_last_import().unwrap();
    assert_eq!(last.len(), 3, "{last:?}");
    assert!(last.contains("nik_20250903_101721.nef"));
    // The next import replaces it: a new card with one new photo.
    let src2 = tempfile::tempdir().unwrap();
    put(src2.path(), "DCIM/IMG_1.NEF", &nef("NIKON D7100", &nikon_when("2025-10-01T09:00:00"), "0", "1111", b"later"));
    run_all(src2.path(), &o);
    let last = cullinator_core::state::StateDb::open_for(dest.path()).unwrap().load_last_import().unwrap();
    assert_eq!(last.len(), 1);
}

#[test]
fn a_raw_and_its_jpeg_imported_in_separate_runs_get_the_same_name() {
    let (_g, _h) = guard();
    let dest = tempfile::tempdir().unwrap();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    put(a.path(), "DSC_1.NEF", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "0", "1", b"raw"));
    put(b.path(), "DSC_1.JPG", &jpg("NIKON CORPORATION", "NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "0", "1", b"jpg"));
    let mut o = opts(dest.path());
    o.on_conflict = Conflict::KeepBoth;
    run_all(a.path(), &o);
    run_all(b.path(), &o);
    assert_eq!(names(dest.path()), ["nik_20250903_101721.jpg", "nik_20250903_101721.nef"]);
}

#[test]
fn names_that_differ_only_by_case_still_clash() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    put(src.path(), "A.NEF", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "0", "1", b"1"));
    put(src.path(), "B.NEF", &nef("NIKON D7100", &nikon_when("2025-09-03T10:17:21"), "0", "1", b"2"));
    let mut o = opts(dest.path());
    o.pattern = "{orig}-{date}".into();
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    let to: Vec<&str> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.as_str())).collect();
    assert_eq!(to.len(), 2);
    // Different originals, so different names; now force the same name from both.
    o.pattern = "Same".into();
    let p = plan(&s, &o);
    let mut to: Vec<String> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.to_lowercase())).collect();
    to.sort();
    assert_eq!(to, ["same.nef", "same_01.nef"]);
}

#[test]
fn a_photo_already_there_under_another_name_is_not_copied_again() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    // An older naming scheme: the same file, a different name, in a sub-folder.
    std::fs::create_dir_all(dest.path().join("older")).unwrap();
    std::fs::copy(src.path().join("DCIM/100NIKON/DSC_0001.NEF"), dest.path().join("older/frame one.nef")).unwrap();
    std::fs::copy(src.path().join("DCIM/100NIKON/DSC_0001.xmp"), dest.path().join("older/frame one.xmp")).unwrap();
    let mut o = opts(dest.path());
    o.copy_other = false;
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let p = plan(&s, &o);
    let row = p.rows.iter().find(|r| r.files.iter().any(|f| f.from.ends_with("DSC_0001.NEF"))).unwrap();
    assert!(row.flags.contains(&"already_there_renamed".to_string()), "{row:?}");
    let media = row.files.iter().find(|f| f.from.ends_with("DSC_0001.NEF")).unwrap();
    assert_eq!((media.status, media.to.as_str()), (FileStatus::AlreadyThere, "older/frame one.nef"));
    let side = row.files.iter().find(|f| f.from.ends_with("DSC_0001.xmp")).unwrap();
    assert_eq!(side.status, FileStatus::AlreadyThere);
    let out = run(&s, &p, &o, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.main.already_there, 1);
    assert_eq!(out.main.imported, 2);
    // The photo and its sidecar were not copied again; the JPEG that came with it sits beside them.
    let got = names(dest.path());
    assert!(!got.contains(&"nik_20250903_101721.xmp".to_string()) && got.contains(&"older/frame one.jpg".to_string()), "{got:?}");
}

#[test]
fn text_fills_the_pattern_and_cannot_act_as_a_variable_or_folder() {
    let (_g, _h) = guard();
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    nikon_card(src.path());
    let s = scan(src.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
    let mut o = opts(dest.path());
    o.pattern = "{text}_{cam}_{date}_{time}".into();
    o.subfolder = "{year}/{text}".into();
    o.text = "Smith wedding".into();
    let p = plan(&s, &o);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let to: Vec<String> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.clone())).collect();
    assert!(to.contains(&"2025/Smith wedding/Smith wedding_nik_20250903_101721.nef".to_string()), "{to:?}");
    // Braces and slashes in the text are neutralised.
    o.text = "a/{date}".into();
    let p = plan(&s, &o);
    let to: Vec<String> = p.rows.iter().flat_map(|r| r.files.iter().map(|f| f.to.clone())).collect();
    assert!(to.iter().any(|t| t.starts_with("2025/a--date-/a--date-_nik_")), "{to:?}");
    // Empty text just leaves the rest of the pattern.
    o.text = String::new();
    let p = plan(&s, &o);
    assert!(p.problems.is_empty());
}
