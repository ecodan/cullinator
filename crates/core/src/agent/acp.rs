//! The Agent Client Protocol, client side: Cullinator starts the person's outside agent (a
//! command line from Settings), gives it Cullinator's tools as an MCP server, and carries the
//! conversation. Cullinator itself offers the agent no file or terminal service, and approves a
//! permission request only for one of its own tools. That is not a sandbox: an agent such as
//! Claude Code reads files and runs commands under its own permission mode, so the person should
//! run it in its most restrictive one. Cullinator's tools are gated by the Settings switch.
use super::tools;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// The only protocol version this client speaks.
const VERSION: u64 = 1;
/// How long an agent gets to wind a turn up after Stop before it is killed.
const CANCEL_GRACE: Duration = Duration::from_secs(5);
/// The MCP server name the agent is given.
const OUR_SERVER: &str = "cullinator";
/// How long an agent gets to answer `initialize` and `session/new`.
const START_TIMEOUT: Duration = Duration::from_secs(20);
/// Kinds of tool call that are never Cullinator's tools.
const NOT_OURS: [&str; 5] = ["execute", "edit", "delete", "move", "fetch"];

/// How the agent should start Cullinator's tool server.
#[derive(Clone, Debug)]
pub struct McpCommand {
    pub command: String,
    pub args: Vec<String>,
    /// `CULLINATOR_HOME`, passed on so the tool server reaches this app's socket.
    pub home: Option<String>,
}

/// What the person should see while a turn runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Text(String),
    /// The agent started one of its tools.
    Tool(String),
    /// A request that was not for Cullinator's tools, and was refused.
    Declined(String),
}

pub struct AcpSession {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    session: String,
    agent: String,
    next_id: u64,
}

impl Drop for AcpSession {
    fn drop(&mut self) {
        // The agent was started in its own process group, so helpers it launched go too.
        let _ = Command::new("/bin/kill").args(["-KILL", &format!("-{}", self.child.id())]).stderr(Stdio::null()).status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Turn<'a> {
    on_update: &'a mut dyn FnMut(Update),
    cancel: &'a AtomicBool,
    text: String,
    /// When the agent must have answered (start-up only; a prompt may take as long as it takes).
    deadline: Option<Instant>,
}

impl AcpSession {
    /// Start `command`, agree on the protocol and open a session in `cwd`. `cancel` ends the wait.
    pub fn start(command: &str, cwd: &Path, mcp: &McpCommand, cancel: &AtomicBool) -> Result<AcpSession> {
        AcpSession::start_within(command, cwd, mcp, cancel, START_TIMEOUT)
    }

    pub fn start_within(command: &str, cwd: &Path, mcp: &McpCommand, cancel: &AtomicBool, within: Duration) -> Result<AcpSession> {
        let mut child: Child = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting the outside agent `{command}`"))?;
        let stdin: ChildStdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin for the agent"))?;
        let stdout: std::process::ChildStdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout for the agent"))?;
        let (tx, rx): (Sender<Value>, Receiver<Value>) = channel::<Value>();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut s: AcpSession = AcpSession { child, stdin, rx, session: String::new(), agent: String::new(), next_id: 0 };
        let mut quiet = |_: Update| {};
        let mut turn: Turn = Turn { on_update: &mut quiet, cancel, text: String::new(), deadline: Some(Instant::now() + within) };
        let init: Value = s.request("initialize", json!({
            "protocolVersion": VERSION,
            // No file system and no terminal: the agent works through Cullinator's tools only.
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            "clientInfo": { "name": "cullinator", "title": "Cullinator", "version": env!("CARGO_PKG_VERSION") },
        }), &mut turn).context("the outside agent did not start up")?;
        if init["protocolVersion"].as_u64() != Some(VERSION) {
            bail!("the outside agent speaks protocol version {} and Cullinator speaks {VERSION}", init["protocolVersion"]);
        }
        s.agent = init["agentInfo"]["title"].as_str().or(init["agentInfo"]["name"].as_str()).unwrap_or("outside agent").to_string();
        let env: Vec<Value> = mcp.home.iter().map(|h| json!({ "name": "CULLINATOR_HOME", "value": h })).collect();
        let made: Value = s.request("session/new", json!({
            "cwd": cwd.to_string_lossy(),
            "mcpServers": [{ "name": OUR_SERVER, "command": mcp.command, "args": mcp.args, "env": env }],
        }), &mut turn)?;
        s.session = made["sessionId"].as_str().ok_or_else(|| anyhow!("the outside agent gave no session"))?.to_string();
        Ok(s)
    }

    pub fn agent_name(&self) -> &str {
        &self.agent
    }

    /// Send one message and return the agent's whole answer. `on_update` sees it as it streams.
    /// Setting `cancel` asks the agent to stop; the answer is then "Stopped.".
    pub fn prompt(&mut self, text: &str, on_update: &mut dyn FnMut(Update), cancel: &AtomicBool) -> Result<String> {
        let mut turn: Turn = Turn { on_update, cancel, text: String::new(), deadline: None };
        let result: Value = self.request("session/prompt", json!({ "sessionId": self.session, "prompt": [{ "type": "text", "text": text }] }), &mut turn)?;
        match result["stopReason"].as_str().unwrap_or("end_turn") {
            "cancelled" => Ok("Stopped.".into()),
            "refusal" => bail!("The outside agent declined to answer that."),
            _ => Ok(turn.text),
        }
    }

    fn send(&mut self, message: Value) -> Result<()> {
        writeln!(self.stdin, "{message}").and_then(|_| self.stdin.flush()).map_err(|_| anyhow!("the outside agent stopped"))
    }

    fn request(&mut self, method: &str, params: Value, turn: &mut Turn) -> Result<Value> {
        self.next_id += 1;
        let id: u64 = self.next_id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let mut cancelled_at: Option<Instant> = None;
        loop {
            if method != "session/prompt" {
                if turn.cancel.load(Ordering::Relaxed) {
                    bail!("stopped before the outside agent was ready");
                }
                if turn.deadline.map(|d| Instant::now() > d).unwrap_or(false) {
                    bail!("the outside agent did not answer {method}; is the command one that speaks the Agent Client Protocol?");
                }
            }
            if turn.cancel.load(Ordering::Relaxed) && cancelled_at.is_none() && method == "session/prompt" {
                cancelled_at = Some(Instant::now());
                let session: String = self.session.clone();
                self.send(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }))?;
            }
            if cancelled_at.map(|t| t.elapsed() > CANCEL_GRACE).unwrap_or(false) {
                let _ = self.child.kill();
                bail!("the outside agent did not stop when asked, so it was stopped");
            }
            let message: Value = match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => bail!("the outside agent stopped before it finished"),
            };
            if let Some(m) = message["method"].as_str() {
                match message.get("id").filter(|v| !v.is_null()).cloned() {
                    Some(rid) => self.answer_request(&rid, m, &message["params"], turn)?,
                    None => on_notification(m, &message["params"], turn),
                }
            } else if message["id"].as_u64() == Some(id) {
                if let Some(e) = message.get("error") {
                    bail!("{}", e["message"].as_str().unwrap_or("the outside agent reported an error"));
                }
                return Ok(message["result"].clone());
            }
        }
    }

    /// The agent asked us something. Permission for Cullinator's own tools is given; every other
    /// request is refused (and shown), and file or terminal requests are not supported.
    fn answer_request(&mut self, id: &Value, method: &str, params: &Value, turn: &mut Turn) -> Result<()> {
        if method != "session/request_permission" {
            return self.send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Cullinator does not offer {method}") } }));
        }
        let title: String = params["toolCall"]["title"].as_str().unwrap_or("").to_string();
        let ours: bool = is_ours(&params["toolCall"]);
        // Never "always": each use of a tool is approved on its own.
        let wanted: [&str; 2] = if ours { ["allow_once", "allow_once"] } else { ["reject_once", "reject_always"] };
        let options: Vec<Value> = params["options"].as_array().cloned().unwrap_or_default();
        let choice: Option<&str> = wanted.iter().find_map(|kind| options.iter().find(|o| o["kind"] == *kind).and_then(|o| o["optionId"].as_str()));
        if !ours {
            (turn.on_update)(Update::Declined(title));
        }
        let outcome: Value = match choice {
            Some(option) => json!({ "outcome": "selected", "optionId": option }),
            None => json!({ "outcome": "cancelled" }),
        };
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }))
    }
}

/// Whether a tool call is one of Cullinator's own tools: its title is exactly one of the names an
/// agent shows for them, and it is not a command, an edit or a download. A title that merely
/// mentions Cullinator (a path, a shell line) is not.
fn is_ours(call: &Value) -> bool {
    let title: &str = call["title"].as_str().unwrap_or("");
    if NOT_OURS.contains(&call["kind"].as_str().unwrap_or("")) {
        return false;
    }
    tools::defs().iter().any(|d| {
        [d.name.clone(), format!("mcp__{OUR_SERVER}__{}", d.name), format!("{OUR_SERVER}__{}", d.name), format!("{OUR_SERVER}: {}", d.name)].iter().any(|n| n == title)
    })
}

fn on_notification(method: &str, params: &Value, turn: &mut Turn) {
    if method != "session/update" {
        return;
    }
    let update: &Value = &params["update"];
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => {
            if let Some(t) = update["content"]["text"].as_str() {
                turn.text.push_str(t);
                (turn.on_update)(Update::Text(t.to_string()));
            }
        }
        Some("tool_call") => (turn.on_update)(Update::Tool(update["title"].as_str().unwrap_or("a tool").to_string())),
        _ => {}
    }
}
