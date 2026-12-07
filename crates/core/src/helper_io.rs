//! Talking to a long-lived embedded Swift helper (`develop`, `decode`). Protocol: one JSON
//! request per line on stdin, carrying an `id`; each reply on stdout is a 4-byte little-endian
//! header length, the header JSON (`id`, `ok`, `error`?, `len`, anything else), then `len` bytes.
use crate::paths;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub(crate) type Reply = Result<(Value, Vec<u8>)>;

pub(crate) struct Running {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    replies: Receiver<Reply>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start the helper `name` (`what` names it in messages), whose executable is `bytes` (installed under the support folder).
pub(crate) fn spawn(what: &str, name: &str, bytes: &'static [u8]) -> Result<Running> {
    let exe: PathBuf = paths::install_helper(name, bytes).ok_or_else(|| anyhow!("the {what} helper is not available on this computer"))?;
    let mut child: Child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().with_context(|| format!("start the {what} helper"))?;
    let stdin: ChildStdin = child.stdin.take().ok_or_else(|| anyhow!("no helper stdin"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("no helper stdout"))?;
    let (tx, rx) = std::sync::mpsc::channel::<Reply>();
    // Replies are read on their own thread so a hang can be timed out.
    std::thread::spawn(move || loop {
        let mut len: [u8; 4] = [0; 4];
        if stdout.read_exact(&mut len).is_err() {
            let _ = tx.send(Err(anyhow!("the helper stopped")));
            return;
        }
        let mut head: Vec<u8> = vec![0; u32::from_le_bytes(len) as usize];
        let parsed: Reply = (|| {
            stdout.read_exact(&mut head)?;
            let h: Value = serde_json::from_slice(&head)?;
            let mut body: Vec<u8> = vec![0; h["len"].as_u64().unwrap_or(0) as usize];
            stdout.read_exact(&mut body)?;
            Ok((h, body))
        })();
        let failed: bool = parsed.is_err();
        if tx.send(parsed).is_err() || failed {
            return;
        }
    });
    Ok(Running { child, stdin: BufWriter::new(stdin), replies: rx })
}

/// Send `req` (which carries `id`) to the helper in `slot`, starting it if needed, and wait up to
/// `timeout` for its reply. A helper that fails or hangs is dropped, so the next call restarts it.
/// A reply whose `ok` is not true becomes an error carrying the helper's message.
pub(crate) fn ask(slot: &mut Option<Running>, what: &str, name: &str, bytes: &'static [u8], req: &Value, timeout: Duration) -> Reply {
    if slot.is_none() {
        *slot = Some(spawn(what, name, bytes)?);
    }
    let id: Option<u64> = req["id"].as_u64();
    let r: &mut Running = slot.as_mut().unwrap();
    let sent: std::io::Result<()> = writeln!(r.stdin, "{req}").and_then(|_| r.stdin.flush());
    if let Err(err) = sent {
        *slot = None;
        return Err(err).with_context(|| format!("send to the {what} helper"));
    }
    loop {
        match r.replies.recv_timeout(timeout) {
            Ok(Ok((h, body))) => {
                if h["id"].as_u64() != id {
                    continue; // a reply to a request that timed out earlier
                }
                if h["ok"].as_bool() != Some(true) {
                    bail!("{}", h["error"].as_str().unwrap_or("the helper failed"));
                }
                return Ok((h, body));
            }
            Ok(Err(err)) => {
                *slot = None;
                return Err(err);
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                *slot = None;
                bail!("the {what} helper did not answer in time");
            }
        }
    }
}
