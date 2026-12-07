//! Localhost HTTP front for the core: static web UI, `/api`, `/img`, `/motion`, `/plugin`, `/events`.
//! This is the seed of the later remote UI. It listens on 127.0.0.1 only and, so that other
//! web pages and other users of this computer cannot drive it, checks the Host and Origin
//! headers and requires a per-launch token (given in the printed URL, then kept in a cookie).
use cullinator_core::{Core, Event, Request};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub fn default_ui_dir() -> PathBuf {
    if let Ok(p) = std::env::var("CULLINATOR_UI") {
        return PathBuf::from(p);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/ui")
}

/// Recent events with sequence numbers, so a browser can long-poll for "everything after N".
#[derive(Default)]
struct EventLog {
    inner: Mutex<(u64, VecDeque<(u64, Event)>)>,
    wake: Condvar,
}

impl EventLog {
    fn push(&self, event: Event) {
        let mut g = self.inner.lock().unwrap();
        g.0 += 1;
        let seq: u64 = g.0;
        g.1.push_back((seq, event));
        while g.1.len() > 500 {
            g.1.pop_front();
        }
        self.wake.notify_all();
    }

    fn after(&self, since: u64, wait: Duration) -> (u64, Vec<Event>) {
        let deadline: Instant = Instant::now() + wait;
        let mut g = self.inner.lock().unwrap();
        loop {
            // A client from before a restart (since > latest) starts over.
            let since: u64 = if since > g.0 { 0 } else { since };
            let events: Vec<Event> = g.1.iter().filter(|(s, _)| *s > since).map(|(_, e)| e.clone()).collect();
            let now: Instant = Instant::now();
            if !events.is_empty() || now >= deadline {
                return (g.0, events);
            }
            g = self.wake.wait_timeout(g, deadline - now).unwrap().0;
        }
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
}

struct Reply {
    status: u16,
    ctype: &'static str,
    cache: &'static str,
    body: Vec<u8>,
    set_cookie: Option<String>,
    /// More header lines, each ending in CRLF.
    extra: String,
}

fn bytes(body: Vec<u8>, ctype: &'static str, cache: &'static str) -> Reply {
    Reply { status: 200, ctype, cache, body, set_cookie: None, extra: String::new() }
}

/// A Live Photo's motion clip, in the byte range asked for (video players need ranges).
fn motion(core: &Arc<Core>, id: &str, range: Option<&str>) -> Reply {
    let Ok(id) = id.parse::<u32>() else { return error(400, "bad id") };
    match core.motion(id, range) {
        Ok(clip) => {
            let mut r: Reply = bytes(Vec::new(), clip.content_type, "private, max-age=3600");
            r.extra = "Accept-Ranges: bytes\r\n".into();
            if !clip.satisfiable || clip.partial {
                r.status = if clip.satisfiable { 206 } else { 416 };
                r.extra.push_str(&format!("Content-Range: {}\r\n", clip.content_range()));
            }
            r.body = clip.body;
            r
        }
        Err(e) => error(404, &e),
    }
}

/// 16 random bytes from the system, as hex.
fn new_token() -> String {
    let mut buf: [u8; 16] = [0; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

struct Guard {
    port: u16,
    token: String,
}

impl Guard {
    /// Err(reason) when the request must be refused. Ok(true) when the token came in the URL
    /// and a cookie should be set.
    fn check(&self, host: Option<&str>, origin: Option<&str>, cookie: Option<&str>, header_token: Option<&str>, url: &str) -> Result<bool, &'static str> {
        let host_ok = |h: &str| h == format!("127.0.0.1:{}", self.port) || h == format!("localhost:{}", self.port);
        if !host.map_or(false, host_ok) {
            return Err("unexpected Host header");
        }
        if let Some(o) = origin {
            let o: &str = o.trim_start_matches("http://");
            if !host_ok(o) {
                return Err("foreign Origin");
            }
        }
        let query_token: Option<&str> = url.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("token=")));
        let from_cookie: bool = cookie.map_or(false, |c| c.split(';').any(|kv| kv.trim().strip_prefix("cull_token=") == Some(self.token.as_str())));
        if from_cookie || header_token == Some(self.token.as_str()) {
            return Ok(false);
        }
        if query_token == Some(self.token.as_str()) {
            return Ok(true);
        }
        Err("missing or wrong token (use the URL printed by `cull serve`)")
    }
}

fn json_reply(value: Value) -> Reply {
    bytes(value.to_string().into_bytes(), "application/json; charset=utf-8", "no-store")
}

fn error(code: u16, message: &str) -> Reply {
    Reply { status: code, ..json_reply(json!({ "ok": false, "error": message })) }
}

fn static_file(ui: &Path, url_path: &str) -> Reply {
    let rel: &str = url_path.trim_start_matches('/');
    let rel: &str = if rel.is_empty() { "index.html" } else { rel };
    let Ok(base) = ui.canonicalize() else { return error(500, "web UI folder missing") };
    match base.join(rel).canonicalize() {
        Ok(target) if target.starts_with(&base) && target.is_file() => match std::fs::read(&target) {
            Ok(body) => bytes(body, content_type(&target), "no-cache"),
            Err(_) => error(404, "not found"),
        },
        _ => error(404, "not found"),
    }
}

fn route(core: &Arc<Core>, log: &Arc<EventLog>, ui: &Path, method: &str, url: &str, body: &[u8], range: Option<&str>) -> Reply {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        ("POST", ["api"]) => match serde_json::from_slice::<Request>(body) {
            Ok(request) => match core.handle(request) {
                Ok(value) => json_reply(json!({ "ok": true, "value": value })),
                Err(e) => json_reply(json!({ "ok": false, "error": e })),
            },
            Err(e) => error(400, &format!("bad request: {e}")),
        },
        ("GET", ["img", kind, id, rest @ ..]) => {
            let Ok(id) = id.parse::<u32>() else { return error(400, "bad id") };
            let long: Option<u32> = rest.first().and_then(|s| s.parse().ok());
            match core.image(kind, id, long) {
                Ok(body) => bytes(body, "image/jpeg", "private, max-age=3600"),
                Err(e) => error(404, &e),
            }
        }
        ("GET", ["motion", id]) => motion(core, id, range),
        ("GET", ["plugin", id, rest @ ..]) if !rest.is_empty() => {
            let rel: String = rest.join("/");
            match core.plugin_file(id, &rel) {
                Ok(body) => bytes(body, content_type(Path::new(&rel)), "no-cache"),
                Err(e) => error(404, &e),
            }
        }
        ("GET", ["events"]) => {
            let since: u64 = query.split('&').find_map(|kv| kv.strip_prefix("since=")).and_then(|v| v.parse().ok()).unwrap_or(0);
            let (seq, events) = log.after(since, Duration::from_secs(20));
            json_reply(json!({ "seq": seq, "events": events }))
        }
        ("GET", _) => static_file(ui, path),
        _ => error(405, "method not allowed"),
    }
}

/// One request per connection: read it, answer it, close. Simple and free of keep-alive
/// bookkeeping; on loopback the extra connections cost nothing noticeable.
fn handle(stream: TcpStream, core: &Arc<Core>, log: &Arc<EventLog>, ui: &Path, guard: &Guard) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_nodelay(true)?;
    let mut reader: BufReader<&TcpStream> = BufReader::new(&stream);
    let mut line: String = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(url)) = (parts.next().map(str::to_string), parts.next().map(str::to_string)) else { return Ok(()) };
    let mut content_length: usize = 0;
    let (mut host, mut origin, mut cookie, mut header_token): (Option<String>, Option<String>, Option<String>, Option<String>) = (None, None, None, None);
    let mut range: Option<String> = None;
    loop {
        let mut header: String = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let value: String = value.trim().to_string();
            match name.to_ascii_lowercase().as_str() {
                "content-length" => content_length = value.parse().unwrap_or(0),
                "host" => host = Some(value),
                "origin" => origin = Some(value),
                "cookie" => cookie = Some(value),
                "x-cull-token" => header_token = Some(value),
                "range" => range = Some(value),
                _ => {}
            }
        }
    }
    let mut body: Vec<u8> = vec![0u8; content_length.min(4 * 1024 * 1024)];
    reader.read_exact(&mut body)?;
    // Paths arrive percent-encoded; plugin and UI file names here are plain ASCII, so only
    // the common space escape needs undoing.
    let url: String = url.replace("%20", " ");
    let reply: Reply = match guard.check(host.as_deref(), origin.as_deref(), cookie.as_deref(), header_token.as_deref(), &url) {
        Err(why) => error(403, why),
        Ok(set) => {
            let mut r: Reply = route(core, log, ui, &method, &url, &body, range.as_deref());
            if set {
                r.set_cookie = Some(format!("cull_token={}; Path=/; HttpOnly; SameSite=Strict", guard.token));
            }
            r
        }
    };
    let reason: &str = match reply.status {
        200 => "OK",
        206 => "Partial Content",
        416 => "Range Not Satisfiable",
        400 => "Bad Request",
        404 => "Not Found",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let mut out: &TcpStream = &stream;
    write!(
        out,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{}{}Connection: close\r\n\r\n",
        reply.status, reason, reply.ctype, reply.body.len(), reply.cache,
        reply.set_cookie.as_ref().map(|c| format!("Set-Cookie: {c}\r\n")).unwrap_or_default(),
        reply.extra
    )?;
    out.write_all(&reply.body)?;
    out.flush()
}

pub fn serve(core: Arc<Core>, ui: PathBuf, port: u16) -> Result<(), String> {
    let listener: TcpListener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("cannot listen on port {port}: {e}"))?;
    let log: Arc<EventLog> = Arc::new(EventLog::default());
    {
        let (core, log) = (core.clone(), log.clone());
        std::thread::spawn(move || {
            for event in core.subscribe() {
                log.push(event);
            }
        });
    }
    let guard: Arc<Guard> = Arc::new(Guard { port, token: new_token() });
    println!("Cullinator web UI: http://127.0.0.1:{port}/?token={}  (this computer only; Ctrl-C to stop)", guard.token);
    accept(listener, core, log, ui, guard);
    Ok(())
}

fn accept(listener: TcpListener, core: Arc<Core>, log: Arc<EventLog>, ui: PathBuf, guard: Arc<Guard>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let (core, log, ui, guard) = (core.clone(), log.clone(), ui.clone(), guard.clone());
        std::thread::spawn(move || {
            let _ = handle(stream, &core, &log, &ui, &guard);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(port: u16, request: &str) -> (String, Vec<u8>) {
        let mut s: TcpStream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out: Vec<u8> = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let at: usize = out.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4).unwrap_or(out.len());
        (String::from_utf8_lossy(&out[..at]).into_owned(), out[at..].to_vec())
    }

    #[test]
    fn the_server_answers_api_images_events_files_and_refuses_strangers() {
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("CULLINATOR_HOME", home.path());
        std::env::set_var("CULLINATOR_NO_ANALYSIS", "1");
        let shoot = tempfile::tempdir().unwrap();
        let (w, h): (usize, usize) = (64, 48);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 255) as u8, 90, 160, 255]).collect();
        let jpeg = turbojpeg::compress(turbojpeg::Image { pixels: px.as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA }, 85, turbojpeg::Subsamp::Sub2x2).unwrap();
        std::fs::write(shoot.path().join("a.jpg"), &jpeg[..]).unwrap();
        // A Live Photo's motion clip (any bytes: only its name makes it one).
        std::fs::write(shoot.path().join("a.mov"), b"0123456789").unwrap();
        let ui = tempfile::tempdir().unwrap();
        std::fs::write(ui.path().join("index.html"), "<p>hi</p>").unwrap();
        std::fs::write(ui.path().join("app.js"), "export {}").unwrap();
        std::fs::write(home.path().join("secret.txt"), "no").unwrap();

        let core: Arc<Core> = Core::new();
        let listener: TcpListener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port: u16 = listener.local_addr().unwrap().port();
        let log: Arc<EventLog> = Arc::new(EventLog::default());
        {
            let (core, log) = (core.clone(), log.clone());
            std::thread::spawn(move || core.subscribe().into_iter().for_each(|e| log.push(e)));
        }
        let guard: Arc<Guard> = Arc::new(Guard { port, token: "tok".into() });
        {
            let (core, log, ui) = (core.clone(), log.clone(), ui.path().to_path_buf());
            std::thread::spawn(move || accept(listener, core, log, ui, guard));
        }
        let host: String = format!("Host: 127.0.0.1:{port}\r\n");
        let get = |path: &str, extra: &str| send(port, &format!("GET {path} HTTP/1.1\r\n{host}{extra}\r\n"));
        let post = |body: &str| send(port, &format!("POST /api HTTP/1.1\r\n{host}X-Cull-Token: tok\r\nContent-Length: {}\r\n\r\n{body}", body.len()));

        // Strangers are refused.
        assert!(get("/", "").0.starts_with("HTTP/1.1 403"));
        assert!(get("/?token=nope", "").0.starts_with("HTTP/1.1 403"));
        assert!(get("/?token=tok", "Origin: http://evil.example\r\n").0.starts_with("HTTP/1.1 403"));
        assert!(send(port, "GET /?token=tok HTTP/1.1\r\nHost: evil.example\r\n\r\n").0.starts_with("HTTP/1.1 403"));
        // The token in the URL sets a cookie; the cookie or a header is enough afterwards.
        let (head, body) = get("/?token=tok", &format!("Origin: http://localhost:{port}\r\n"));
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("Set-Cookie: cull_token=tok") && head.contains("text/html"), "{head}");
        assert_eq!(body, b"<p>hi</p>");
        assert!(get("/app.js", "Cookie: other=1; cull_token=tok\r\n").0.contains("text/javascript"));
        let cookie: &str = "Cookie: cull_token=tok\r\n";
        assert!(get("/../secret.txt", cookie).0.starts_with("HTTP/1.1 404"), "no files outside the UI folder");
        assert!(get("/missing%20file.css", cookie).0.starts_with("HTTP/1.1 404"));

        // The API, images and events.
        let (head, body) = post(&format!(r#"{{"op":"open_folder","path":"{}"}}"#, shoot.path().display()));
        assert!(head.starts_with("HTTP/1.1 200") && String::from_utf8_lossy(&body).contains(r#""ok":true"#), "{head}");
        assert!(String::from_utf8_lossy(&post(r#"{"op":"undo_move","batch":999}"#).1).contains(r#""ok":false"#));
        assert!(post(r#"{"op":"no_such_thing"}"#).0.starts_with("HTTP/1.1 400"));
        let start: Instant = Instant::now();
        let thumb = loop {
            let (head, body) = get("/img/thumb/0", cookie);
            if head.starts_with("HTTP/1.1 200") || start.elapsed() > Duration::from_secs(20) {
                break (head, body);
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(thumb.0.contains("image/jpeg") && thumb.1.starts_with(&[0xFF, 0xD8]), "{}", thumb.0);
        assert!(get("/img/view/0/200", cookie).0.starts_with("HTTP/1.1 200"));
        assert!(get("/img/thumb/x", cookie).0.starts_with("HTTP/1.1 400"));
        assert!(get("/img/thumb/99", cookie).0.starts_with("HTTP/1.1 404"));
        assert!(get("/plugin/nope/index.js", cookie).0.starts_with("HTTP/1.1 404"));
        // The motion clip, whole and in the ranges a video player asks for.
        let (head, body) = get("/motion/0", cookie);
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("video/quicktime") && head.contains("Accept-Ranges: bytes"), "{head}");
        assert_eq!(body, b"0123456789");
        let (head, body) = get("/motion/0", &format!("{cookie}Range: bytes=2-5\r\n"));
        assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 2-5/10"), "{head}");
        assert_eq!(body, b"2345");
        let head = get("/motion/0", &format!("{cookie}Range: bytes=50-\r\n")).0;
        assert!(head.starts_with("HTTP/1.1 416") && head.contains("Content-Range: bytes */10"), "{head}");
        assert!(get("/motion/x", cookie).0.starts_with("HTTP/1.1 400"));
        let events: Value = serde_json::from_slice(&get("/events?since=0", cookie).1).unwrap();
        assert!(events["seq"].as_u64().unwrap() > 0 && !events["events"].as_array().unwrap().is_empty(), "{events}");
        let seq: u64 = events["seq"].as_u64().unwrap();
        let later: Value = serde_json::from_slice(&get(&format!("/events?since={}", seq + 1000), cookie).1).unwrap();
        assert!(!later["events"].as_array().unwrap().is_empty(), "a client from before a restart starts over");
        assert!(send(port, &format!("DELETE /api HTTP/1.1\r\n{host}{cookie}\r\n")).0.starts_with("HTTP/1.1 405"));
        assert_eq!(content_type(Path::new("a.svg")), "image/svg+xml");
        assert!(default_ui_dir().ends_with("app/ui"));
        assert_eq!(new_token().len(), 32);
    }
}
