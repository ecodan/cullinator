//! The one place that talks to model providers, through the `genai` crate. Everything else
//! sees only `Model`, `Msg` and `Reply`, so the provider library can change (or be faked in
//! tests) without touching the rest.
use super::config::Agent;
use anyhow::{anyhow, Result};
use genai::chat::{ChatMessage, ChatOptions, ChatRequest, Tool, ToolCall, ToolResponse};
use genai::resolver::{AuthData, AuthResolver, Endpoint, ServiceTargetResolver};
use genai::{Client, ModelIden, ServiceTarget};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Clone, Debug)]
pub enum Msg {
    User(String),
    Assistant { text: String, calls: Vec<Call> },
    Tool { id: String, name: String, content: String },
}

#[derive(Clone, Debug)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
}

pub trait Model: Send + Sync {
    fn chat(&self, system: &str, msgs: &[Msg], tools: &[ToolDef]) -> Result<Reply>;
}

pub struct GenaiModel {
    client: Client,
    model: String,
    options: ChatOptions,
    rt: tokio::runtime::Runtime,
}

impl GenaiModel {
    pub fn new(agent: &Agent) -> Result<GenaiModel> {
        let key: Option<String> = agent.api_key.clone();
        let auth = AuthResolver::from_resolver_fn(move |_: ModelIden| -> Result<Option<AuthData>, genai::resolver::Error> {
            Ok(key.clone().map(AuthData::from_single))
        });
        let mut builder = Client::builder().with_auth_resolver(auth);
        if let Some(url) = agent.base_url.clone() {
            // genai joins paths onto the endpoint, so it must end with a slash.
            let url: String = if url.ends_with('/') { url } else { format!("{url}/") };
            builder = builder.with_service_target_resolver(ServiceTargetResolver::from_resolver_fn(move |mut t: ServiceTarget| -> Result<ServiceTarget, genai::resolver::Error> {
                t.endpoint = Endpoint::from_owned(url.clone());
                Ok(t)
            }));
        }
        let client: Client = builder.build()?;
        let mut options: ChatOptions = ChatOptions::default();
        if let Some(t) = agent.temperature {
            options = options.with_temperature(t);
        }
        if let Some(m) = agent.max_tokens {
            options = options.with_max_tokens(m);
        }
        // `provider::model` names the adapter explicitly instead of guessing from the model name.
        let model: String = format!("{}::{}", agent.provider.replace("vertex_ai", "vertex").replace("open_router", "openrouter"), agent.model);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        Ok(GenaiModel { client, model, options, rt })
    }
}

impl Model for GenaiModel {
    fn chat(&self, system: &str, msgs: &[Msg], tools: &[ToolDef]) -> Result<Reply> {
        let mut req: ChatRequest = ChatRequest::default().with_system(system);
        for m in msgs {
            req = match m {
                Msg::User(t) => req.append_message(ChatMessage::user(t.clone())),
                Msg::Assistant { text, calls } if calls.is_empty() => req.append_message(ChatMessage::assistant(text.clone())),
                Msg::Assistant { calls, .. } => req.append_message(
                    calls.iter().map(|c| ToolCall { call_id: c.id.clone(), fn_name: c.name.clone(), fn_arguments: c.args.clone(), thought_signatures: None }).collect::<Vec<ToolCall>>(),
                ),
                Msg::Tool { id, content, .. } => req.append_message(ToolResponse::new(id.clone(), content.clone())),
            };
        }
        if !tools.is_empty() {
            req = req.with_tools(tools.iter().map(|t| Tool::new(t.name.clone()).with_description(t.description.clone()).with_schema(t.schema.clone())).collect::<Vec<Tool>>());
        }
        let res = self.rt.block_on(self.client.exec_chat(&self.model, req, Some(&self.options))).map_err(|e| anyhow!("{e}"))?;
        let text: String = res.first_text().unwrap_or_default().to_string();
        let calls: Vec<Call> = res.into_tool_calls().into_iter().map(|c| Call { id: c.call_id, name: c.fn_name, args: c.fn_arguments }).collect();
        Ok(Reply { text, calls })
    }
}

/// A model that replays canned replies from a JSON file, for tests of the app and CLI
/// (`CULLINATOR_FAKE_MODEL=<file>`): `[{ "text": "...", "calls": [{ "name": "...", "args": {} }] }, ...]`.
pub struct ScriptModel {
    replies: std::sync::Mutex<std::collections::VecDeque<Reply>>,
}

impl ScriptModel {
    pub fn from_file(path: &str) -> Result<ScriptModel> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let mut replies = std::collections::VecDeque::new();
        for (n, r) in v.as_array().ok_or_else(|| anyhow!("script must be a list"))?.iter().enumerate() {
            let calls: Vec<Call> = r["calls"]
                .as_array()
                .map(|a| a.iter().enumerate().map(|(i, c)| Call { id: format!("s{n}-{i}"), name: c["name"].as_str().unwrap_or("").into(), args: c["args"].clone() }).collect())
                .unwrap_or_default();
            replies.push_back(Reply { text: r["text"].as_str().unwrap_or("").into(), calls });
        }
        Ok(ScriptModel { replies: std::sync::Mutex::new(replies) })
    }
}

impl Model for ScriptModel {
    fn chat(&self, _system: &str, _msgs: &[Msg], _tools: &[ToolDef]) -> Result<Reply> {
        Ok(self.replies.lock().unwrap().pop_front().unwrap_or(Reply { text: "(script ended)".into(), calls: vec![] }))
    }
}
