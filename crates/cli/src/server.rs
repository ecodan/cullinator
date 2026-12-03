//! Localhost HTTP front for the core: static web UI, `/api`, `/img`, `/plugin`, `/events`.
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
}

fn bytes(body: Vec<u8>, ctype: &'static str, cache: &'static str) -> Reply {
    Reply { status: 200, ctype, cache, body, set_cookie: None }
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

fn route(core: &Arc<Core>, log: &Arc<EventLog>, ui: &Path, method: &str, url: &str, body: &[u8]) -> Reply {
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
            let mut r: Reply = route(core, log, ui, &method, &url, &body);
            if set {
                r.set_cookie = Some(format!("cull_token={}; Path=/; HttpOnly; SameSite=Strict", guard.token));
            }
            r
        }
    };
    let reason: &str = match reply.status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let mut out: &TcpStream = &stream;
    write!(
        out,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{}Connection: close\r\n\r\n",
        reply.status, reason, reply.ctype, reply.body.len(), reply.cache,
        reply.set_cookie.as_ref().map(|c| format!("Set-Cookie: {c}\r\n")).unwrap_or_default()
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
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let (core, log, ui, guard) = (core.clone(), log.clone(), ui.clone(), guard.clone());
        std::thread::spawn(move || {
            let _ = handle(stream, &core, &log, &ui, &guard);
        });
    }
    Ok(())
}
