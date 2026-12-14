//! The Model Context Protocol, server side: JSON-RPC 2.0 messages, one per line. No transport
//! here (stdio and the app socket carry the lines); no state beyond the core it asks.
use super::tools;
use crate::api::Core;
use serde_json::{json, Value};

const PROTOCOL: &str = "2025-06-18";

fn answer(id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn fail(id: &Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

/// Answer one message. `None` for a notification, which gets no reply, and for a blank line.
pub fn handle(core: &Core, line: &str) -> Option<String> {
    let line: &str = line.trim();
    if line.is_empty() {
        return None;
    }
    let message: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Some(fail(&Value::Null, -32700, &format!("not JSON: {e}"))),
    };
    if !message.is_object() {
        return Some(fail(&Value::Null, -32600, "send one JSON-RPC message per line, not a batch"));
    }
    let id: Option<Value> = message.get("id").filter(|v| !v.is_null()).cloned();
    let method: &str = message.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params: Value = message.get("params").cloned().unwrap_or(Value::Null);
    let Some(id) = id else {
        // A notification (initialized, cancelled ...): nothing to say back.
        return None;
    };
    Some(match method {
        "initialize" => {
            let asked: &str = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL);
            let version: &str = if ["2024-11-05", "2025-03-26", "2025-06-18"].contains(&asked) { asked } else { PROTOCOL };
            answer(&id, json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "cullinator", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Cullinator culls photo shoots. Start with get_status and get_scope, look with list_photos, and use read_help to learn how a feature works. Tools that change things work only when the person has turned on \"Let outside agents change things\" in Settings."
            }))
        }
        "ping" => answer(&id, json!({})),
        "tools/list" => {
            let list: Vec<Value> = tools::defs().into_iter().map(|d| json!({
                "name": d.name, "description": d.description, "inputSchema": d.schema,
                "annotations": { "readOnlyHint": !d.changes, "destructiveHint": false, "openWorldHint": false },
            })).collect();
            answer(&id, json!({ "tools": list }))
        }
        "tools/call" => {
            let Some(name) = params.get("name").and_then(|n| n.as_str()) else {
                return Some(fail(&id, -32602, "tools/call needs a tool name"));
            };
            let args: Value = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error): (String, bool) = match tools::call(core, name, &args) {
                Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            answer(&id, json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        other => fail(&id, -32601, &format!("no method {other}")),
    })
}
