//! How an agent's `cull mcp` process reaches the running app. The app (or `cull serve`) listens
//! on a Unix socket in Cullinator's own folder, readable only by this user, and speaks the same
//! line-per-message JSON-RPC as stdio. If nobody is listening, `mcp` opens a core of its own.
use super::mcp;
use crate::api::{Core, Request};
use anyhow::{bail, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;

pub fn socket_path() -> PathBuf {
    crate::paths::support_dir().join("agent.sock")
}

/// The app's socket if something is listening on it. A file left by a crashed app is not.
pub fn connect_running() -> Option<UnixStream> {
    UnixStream::connect(socket_path()).ok()
}

/// Answer every line of `input` on `out` until it ends.
pub fn serve_lines<R: BufRead, W: Write>(core: &Core, input: R, mut out: W) -> std::io::Result<()> {
    for line in input.lines() {
        if let Some(reply) = mcp::handle(core, &line?) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// Listen for agents on `socket_path()` in the background. Fails if another app already does.
pub fn serve_socket(core: Arc<Core>) -> Result<()> {
    let path: PathBuf = socket_path();
    // A Unix socket path must fit in 104 bytes; say so rather than quietly serving nobody.
    if path.as_os_str().len() > 100 {
        bail!("{} is too long for a socket; use a shorter CULLINATOR_HOME", path.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
        // The folder is private too, so the socket is never reachable between bind and chmod.
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    if connect_running().is_some() {
        bail!("another Cullinator is already serving agents on {}", path.display());
    }
    let _ = std::fs::remove_file(&path);
    let listener: UnixListener = UnixListener::bind(&path).with_context(|| format!("listening on {}", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let core: Arc<Core> = core.clone();
            std::thread::spawn(move || {
                if let Ok(reader) = stream.try_clone() {
                    let _ = serve_lines(&core, BufReader::new(reader), stream);
                }
            });
        }
    });
    Ok(())
}

/// No app is running: open `folder` (when given) in a core of our own and serve `input`.
pub fn serve_own_core<R: BufRead, W: Write>(folder: Option<&str>, input: R, out: W) -> Result<()> {
    let core: Arc<Core> = Core::new();
    if let Some(f) = folder {
        core.handle(Request::OpenFolder { path: f.to_string() }).map_err(|e| anyhow::anyhow!(e))?;
    }
    serve_lines(&core, input, out)?;
    Ok(())
}

/// Carry lines between this process's stdin/stdout and the running app.
fn forward<R: BufRead, W: Write + Send + 'static>(stream: UnixStream, input: R, out: W) -> Result<()> {
    let back: UnixStream = stream.try_clone()?;
    let pump = std::thread::spawn(move || {
        let mut out: W = out;
        for line in BufReader::new(back).lines().map_while(|l| l.ok()) {
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    });
    let mut stream: UnixStream = stream;
    for line in input.lines() {
        let line: String = line?;
        if writeln!(stream, "{line}").is_err() {
            break;
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = pump.join();
    Ok(())
}

/// `cull mcp [folder]`: serve this process's stdin/stdout, through the running app when there is one.
pub fn run_stdio(folder: Option<&str>) -> Result<()> {
    let stdin: std::io::Stdin = std::io::stdin();
    match connect_running() {
        Some(stream) => forward(stream, stdin.lock(), std::io::stdout()),
        None => serve_own_core(folder, stdin.lock(), std::io::stdout().lock()),
    }
}
