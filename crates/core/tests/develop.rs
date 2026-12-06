//! The Core Image develop helper. Each test skips itself when the helper is not built in
//! (no `swiftc`, or not macOS).
use cullinator_core::develop::{self, Developer};
use cullinator_core::edit::{Edit, Rect};
use cullinator_core::imaging;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn make_jpeg(w: usize, h: usize) -> Vec<u8> {
    let mut px: Vec<u8> = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&[(x * 200 / w) as u8 + 20, (y * 200 / h) as u8 + 20, 100, 255]);
        }
    }
    let img = turbojpeg::Image { pixels: px.as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA };
    turbojpeg::compress(img, 90, turbojpeg::Subsamp::Sub2x2).unwrap().to_vec()
}

fn mean_luma(jpeg: &[u8]) -> f64 {
    let img = imaging::decode_rgba(jpeg, u32::MAX, 1).unwrap();
    let n = (img.width() * img.height()) as f64;
    img.pixels().map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).sum::<f64>() / n
}

fn setup() -> Option<(tempfile::TempDir, std::path::PathBuf, Developer)> {
    if !develop::available() {
        eprintln!("develop helper not built in; skipping");
        return None;
    }
    // One home for the whole test binary: tests run in parallel and share the installed helper.
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    std::env::set_var("CULLINATOR_HOME", HOME.get_or_init(|| tempfile::tempdir().unwrap()).path());
    let dir = tempfile::tempdir().unwrap();
    let photo = dir.path().join("a.jpg");
    std::fs::write(&photo, make_jpeg(600, 400)).unwrap();
    Some((dir, photo, Developer::new()))
}

#[test]
fn develops_a_jpeg_with_exposure() {
    let Some((_d, photo, dev)) = setup() else { return };
    let (plain, _) = dev.render(&photo, 1, &Edit::default(), 300).unwrap();
    let (bright, _) = dev.render(&photo, 1, &Edit { exposure: 1.0, ..Edit::default() }, 300).unwrap();
    let img = imaging::decode_rgba(&bright, u32::MAX, 1).unwrap();
    assert_eq!(img.width().max(img.height()), 300);
    assert!(mean_luma(&bright) > mean_luma(&plain) + 10.0, "{} vs {}", mean_luma(&bright), mean_luma(&plain));
    let (warm, _) = dev.render(&photo, 1, &Edit { temperature: 1500.0, ..Edit::default() }, 300).unwrap();
    let w = imaging::decode_rgba(&warm, u32::MAX, 1).unwrap();
    let p = imaging::decode_rgba(&plain, u32::MAX, 1).unwrap();
    let ratio = |i: &image::RgbaImage| i.pixels().map(|x| x[0] as f64).sum::<f64>() / i.pixels().map(|x| x[2] as f64 + 1.0).sum::<f64>();
    assert!(ratio(&w) > ratio(&p), "warmer means more red against blue");
}

#[test]
fn geometry_matches_rust_dimensions() {
    let Some((_d, photo, dev)) = setup() else { return };
    let e = Edit { rotate: 90, angle: 4.0, crop: Some(Rect { left: 0.0, top: 0.0, right: 0.5, bottom: 1.0 }), exposure: 0.3, ..Edit::default() };
    let (out, _) = dev.render(&photo, 1, &e, 0).unwrap();
    let ours = imaging::apply_geometry(imaging::decode_rgba(&make_jpeg(600, 400), u32::MAX, 1).unwrap(), &e);
    let theirs = imaging::decode_rgba(&out, u32::MAX, 1).unwrap();
    assert!((ours.width() as i64 - theirs.width() as i64).abs() <= 2 && (ours.height() as i64 - theirs.height() as i64).abs() <= 2, "{:?} vs {:?}", ours.dimensions(), theirs.dimensions());
}

#[test]
fn bad_file_is_an_error_not_a_hang() {
    let Some((d, photo, dev)) = setup() else { return };
    let bad = d.path().join("bad.nef");
    std::fs::write(&bad, b"not an image").unwrap();
    let t = Instant::now();
    assert!(dev.render(&bad, 1, &Edit { exposure: 1.0, ..Edit::default() }, 300).is_err());
    assert!(t.elapsed() < Duration::from_secs(10));
    assert!(dev.render(&photo, 1, &Edit { exposure: 1.0, ..Edit::default() }, 300).is_ok());
}

#[test]
fn latest_draft_wins() {
    let Some((_d, photo, dev)) = setup() else { return };
    let dev = Arc::new(dev);
    let mut handles = Vec::new();
    for i in 0..10 {
        let (dev, photo) = (dev.clone(), photo.clone());
        handles.push(std::thread::spawn(move || {
            let t = Instant::now();
            let r = dev.render_latest("v", &photo, 1, &Edit { exposure: 0.1 * i as f32, ..Edit::default() }, 300).unwrap();
            (r.is_some(), t.elapsed())
        }));
        std::thread::sleep(Duration::from_millis(3));
    }
    let results: Vec<(bool, Duration)> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(results.iter().any(|r| r.0));
    assert!(results.last().unwrap().0, "the newest draft is always drawn");
    assert!(results.iter().all(|r| r.1 < Duration::from_secs(10)));
}
