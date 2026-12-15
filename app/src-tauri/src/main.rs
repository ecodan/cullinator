//! Cullinator desktop app: a window around the web UI, with the core running in-process.
//! Usage: cullinator [folder]
use cullinator_core::{Core, Request};
use serde_json::Value;
use std::sync::Arc;
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// Every core request from the UI. `async` keeps slow ones (opening a big folder) off the
/// main thread.
#[tauri::command(async)]
fn api(core: tauri::State<'_, Arc<Core>>, request: Request) -> Result<Value, String> {
    core.handle(request)
}

#[tauri::command(async)]
fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
}

/// Opens an `https://` address in the default browser. Anything else is refused: the UI may be
/// showing manual text or a plugin's, and must not be able to launch other things.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !cullinator_core::help::is_openable_url(&url) {
        return Err("only https:// addresses can be opened".into());
    }
    let mut child: std::process::Child = std::process::Command::new("open").arg(&url).spawn().map_err(|e| e.to_string())?;
    // `open` returns at once; waiting off-thread reaps it so no zombie is left behind.
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

/// Lets the UI report problems to the terminal the app was started from.
#[tauri::command]
fn ui_log(message: String) {
    eprintln!("[ui] {message}");
}

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

/// A Live Photo's motion clip, `cull://localhost/motion/<id>`, in the byte range the video
/// player asks for (WebKit won't play a video from a source that ignores ranges).
fn motion(core: &Core, id: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let clip = id.parse::<u32>().map_err(|_| "bad id".to_string()).and_then(|id| core.motion(id, range));
    match clip {
        Ok(clip) => {
            let status: StatusCode = if !clip.satisfiable {
                StatusCode::RANGE_NOT_SATISFIABLE
            } else if clip.partial {
                StatusCode::PARTIAL_CONTENT
            } else {
                StatusCode::OK
            };
            let mut r = Response::builder()
                .status(status)
                .header("Content-Type", clip.content_type)
                .header("Accept-Ranges", "bytes")
                .header("Access-Control-Allow-Origin", "*");
            if status != StatusCode::OK {
                r = r.header("Content-Range", clip.content_range());
            }
            r.body(clip.body).unwrap()
        }
        Err(e) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Access-Control-Allow-Origin", "*")
            .body(e.into_bytes())
            .unwrap(),
    }
}

/// `cull://localhost/img/<kind>/<id>[/<long>]` and `cull://localhost/plugin/<id>/<file>`.
fn serve(core: &Core, path: &str) -> Result<(Vec<u8>, &'static str), String> {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match parts.as_slice() {
        ["img", kind, id, rest @ ..] => {
            let id: u32 = id.parse().map_err(|_| "bad id".to_string())?;
            let long: Option<u32> = rest.first().and_then(|s| s.parse().ok());
            Ok((core.image(kind, id, long)?, "image/jpeg"))
        }
        ["plugin", id, rest @ ..] if !rest.is_empty() => {
            let rel: String = rest.join("/");
            Ok((core.plugin_file(id, &rel)?, content_type(&rel)))
        }
        _ => Err("not found".into()),
    }
}

fn main() {
    // `cullinator mcp [folder]` is the stdio tool server for other AI agents (the same as `cull mcp`).
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        let folder: Option<String> = std::env::args().nth(2);
        if let Err(e) = cullinator_core::agent::link::run_stdio(folder.as_deref()) {
            eprintln!("cullinator: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    let core: Arc<Core> = Core::new();
    // Agents reach this running app through a private socket, so they see what the person sees.
    if let Err(e) = cullinator_core::agent::link::serve_socket(core.clone()) {
        eprintln!("cullinator: agents cannot connect: {e:#}");
    }
    if let Some(folder) = std::env::args().nth(1) {
        match std::fs::canonicalize(&folder) {
            Ok(abs) => {
                if let Err(e) = core.handle(Request::OpenFolder { path: abs.to_string_lossy().into_owned() }) {
                    eprintln!("cullinator: {e}");
                }
            }
            Err(e) => eprintln!("cullinator: {folder}: {e}"),
        }
    }
    let images: Arc<rayon::ThreadPool> = Arc::new(rayon::ThreadPoolBuilder::new().num_threads(6).build().expect("image thread pool"));
    let protocol_core: Arc<Core> = core.clone();
    let event_core: Arc<Core> = core.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(core)
        .register_asynchronous_uri_scheme_protocol("cull", move |_ctx, request, responder| {
            let core: Arc<Core> = protocol_core.clone();
            let path: String = request.uri().path().to_string();
            let range: Option<String> = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
            images.spawn(move || {
                if let Some(id) = path.strip_prefix("/motion/") {
                    responder.respond(motion(&core, id, range.as_deref()));
                    return;
                }
                let response = match serve(&core, &path) {
                    Ok((bytes, ctype)) => Response::builder()
                        .header("Content-Type", ctype)
                        .header("Cache-Control", "private, max-age=3600")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes)
                        .unwrap(),
                    Err(e) => Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .header("Access-Control-Allow-Origin", "*")
                        .body(e.into_bytes())
                        .unwrap(),
                };
                responder.respond(response);
            });
        })
        .invoke_handler(tauri::generate_handler![api, pick_folder, open_url, ui_log])
        .setup(move |app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
            // Forward core events (progress, changed marks...) to the UI.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                for event in event_core.subscribe() {
                    let _ = handle.emit("core-event", event);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Cullinator");
}
