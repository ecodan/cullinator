//! THROWAWAY SPIKE: Tauri viewer (Rust backend, web UI). Usage: tauri-viewer <folder>
use spike_core::Photo;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::http::{Response, StatusCode};

struct AppState {
    photos: Vec<Photo>,
    thumbs_done: AtomicUsize,
    start: Instant,
}

#[derive(serde::Serialize)]
struct Listing {
    names: Vec<String>,
}

#[tauri::command]
fn list_photos(state: tauri::State<'_, Arc<AppState>>) -> Listing {
    Listing { names: state.photos.iter().map(|p| p.name.clone()).collect() }
}

#[tauri::command]
fn thumbs_done(state: tauri::State<'_, Arc<AppState>>) -> usize {
    state.thumbs_done.load(Ordering::Relaxed)
}

/// The web UI reports its own timings here so they land in the terminal.
#[tauri::command]
fn log_timing(state: tauri::State<'_, Arc<AppState>>, label: String, ms: Option<f64>) {
    match ms {
        Some(ms) => eprintln!("[timing] {label}: {ms:.0} ms"),
        None => eprintln!("[timing] {label}: {:.0} ms after start", state.start.elapsed().as_secs_f64() * 1000.0),
    }
}

#[tauri::command]
fn autopilot_ms() -> Option<u64> {
    std::env::var("SPIKE_AUTOPILOT").ok().and_then(|v| v.parse().ok())
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

fn serve(state: &AppState, path: &str) -> Result<Vec<u8>, String> {
    let mut parts = path.trim_start_matches('/').split('/');
    let kind: &str = parts.next().unwrap_or("");
    let i: usize = parts.next().and_then(|s| s.parse().ok()).ok_or("bad index")?;
    let photo: &Photo = state.photos.get(i).ok_or("index out of range")?;
    match kind {
        "thumb" => {
            let p = spike_core::ensure_thumb(photo).map_err(|e| format!("{e:#}"))?;
            std::fs::read(p).map_err(|e| e.to_string())
        }
        "view" => {
            // Screen-sized preview, scaled and re-encoded in Rust.
            let long: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(2560);
            spike_core::sized_preview(&photo.path, long.clamp(256, 8000)).map_err(|e| format!("{e:#}"))
        }
        "full" => {
            // Plain JPEG files go out byte-for-byte: they carry their own orientation, and phone
            // JPEGs hold extra images (HDR gain map) at offsets that break if bytes are inserted.
            let ext: String = photo.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "jpg" || ext == "jpeg" {
                return std::fs::read(&photo.path).map_err(|e| e.to_string());
            }
            let pv = spike_core::extract_preview(&photo.path).map_err(|e| format!("{e:#}"))?;
            Ok(spike_core::with_orientation(&pv.jpeg, pv.orientation))
        }
        _ => Err("unknown kind".into()),
    }
}

fn main() {
    let dir: String = std::env::args().nth(1).expect("usage: tauri-viewer <folder>");
    let start: Instant = Instant::now();
    let photos: Vec<Photo> = spike_core::scan(std::path::Path::new(&dir));
    eprintln!("[timing] folder scan: {} photos in {:.0} ms", photos.len(), start.elapsed().as_secs_f64() * 1000.0);
    let state: Arc<AppState> = Arc::new(AppState { photos, thumbs_done: AtomicUsize::new(0), start });

    // Background: build every thumbnail into the disk cache.
    {
        let state: Arc<AppState> = state.clone();
        std::thread::spawn(move || {
            use rayon::prelude::*;
            let cpus: usize = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
            let pool: rayon::ThreadPool =
                rayon::ThreadPoolBuilder::new().num_threads(cpus.saturating_sub(3).max(2)).build().unwrap();
            pool.install(|| {
                state.photos.par_iter().for_each(|p| {
                    if let Err(e) = spike_core::ensure_thumb(p) {
                        eprintln!("thumb failed for {}: {e:#}", p.name);
                    }
                    state.thumbs_done.fetch_add(1, Ordering::Relaxed);
                })
            });
            eprintln!("[timing] all {} thumbnails cached: {:.2} s after start", state.photos.len(), state.start.elapsed().as_secs_f64());
        });
    }

    let interactive: Arc<rayon::ThreadPool> = Arc::new(rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap());
    let proto_state: Arc<AppState> = state.clone();
    tauri::Builder::default()
        .manage(state)
        .register_asynchronous_uri_scheme_protocol("cull", move |_ctx, request, responder| {
            let state: Arc<AppState> = proto_state.clone();
            let path: String = request.uri().path().to_string();
            let queued: Instant = Instant::now();
            interactive.spawn(move || {
                let waited = queued.elapsed();
                let t: Instant = Instant::now();
                let result = serve(&state, &path);
                if std::env::var("SPIKE_AUTOPILOT").is_ok() && !path.contains("thumb") {
                    eprintln!("[serve] {path}: waited {:.0} ms, built in {:.0} ms", waited.as_secs_f64() * 1000.0, t.elapsed().as_secs_f64() * 1000.0);
                }
                let response = match result {
                    Ok(bytes) => Response::builder()
                        .header("Content-Type", "image/jpeg")
                        .header("Cache-Control", "max-age=3600")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes)
                        .unwrap(),
                    Err(e) => {
                        eprintln!("serve {path}: {e}");
                        Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap()
                    }
                };
                responder.respond(response);
            });
        })
        .setup(|app| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![list_photos, thumbs_done, log_timing, autopilot_ms, quit])
        .build(tauri::generate_context!())
        .expect("error building tauri app")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                eprintln!("[memory] peak {:.0} MB (Rust process only; the web view runs in separate processes)", spike_core::peak_memory_mb());
            }
        });
}
