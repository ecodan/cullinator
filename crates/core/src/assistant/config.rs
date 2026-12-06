//! Models and agents: `agents.json` in the support folder (`_models` plus named agents) and
//! versioned TOML prompts. Keys are written to the file but never returned by any request.
use crate::paths;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;

const BUILT_IN_PROMPTS: &[(&str, &str)] = &[("assistant", include_str!("../../../../prompts/assistant.toml"))];

#[derive(Clone, Debug)]
pub struct Agent {
    pub name: String,
    pub provider: String,
    pub model: String,
    pub prompt: String,
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
    pub api_key: Option<String>,
    /// Where the provider listens, when not its usual address (a local or self-hosted model).
    pub base_url: Option<String>,
}

pub fn agents_path() -> PathBuf {
    paths::support_dir().join("agents.json")
}

fn default_config() -> Value {
    json!({
        "_models": {
            "claude-standard": {
                "model_provider": "anthropic", "model_family": "claude", "model_version": "claude-haiku-5-5",
                "model_parameters": { "temperature": 0.2, "max_tokens": 4096 },
                "provider_auth": { "api_key_env": "ANTHROPIC_API_KEY" }
            },
            "gpt-standard": {
                "model_provider": "openai", "model_family": "gpt", "model_version": "gpt-4.1",
                "model_parameters": { "temperature": 0.2, "max_tokens": 4096 },
                "provider_auth": { "api_key_env": "OPENAI_API_KEY" }
            }
        },
        "assistant": { "model_id": "claude-standard", "prompt": "assistant:latest" }
    })
}

/// Read `agents.json`, creating it from the built-in default on first use.
fn load_file() -> Result<Value> {
    let path: PathBuf = agents_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).with_context(|| format!("{} is not valid JSON", path.display())),
        Err(_) => {
            let v: Value = default_config();
            write_file(&v)?;
            Ok(v)
        }
    }
}

fn write_file(v: &Value) -> Result<()> {
    let path: PathBuf = agents_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp: PathBuf = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(v)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn load_agent(name: &str) -> Result<Agent> {
    let cfg: Value = load_file()?;
    let a: &Value = cfg.get(name).ok_or_else(|| anyhow!("no agent named {name} in agents.json"))?;
    let model_id: &str = a["model_id"].as_str().ok_or_else(|| anyhow!("agent {name} has no model_id"))?;
    let m: &Value = &cfg["_models"][model_id];
    if m.is_null() {
        bail!("agent {name} uses model {model_id}, which is not in _models");
    }
    let param = |k: &str| a["model_parameters"].get(k).or_else(|| m["model_parameters"].get(k));
    let key: Option<String> = key_of(m).or_else(|| provider_key(&cfg, m["model_provider"].as_str().unwrap_or("")));
    let (prompt_name, version): (String, String) = match a["prompt"].as_str().unwrap_or("assistant:latest").split_once(':') {
        Some((n, v)) => (n.to_string(), v.to_string()),
        None => (a["prompt"].as_str().unwrap_or("assistant").to_string(), "latest".to_string()),
    };
    Ok(Agent {
        name: name.to_string(),
        provider: m["model_provider"].as_str().unwrap_or("openai").to_string(),
        model: m["model_version"].as_str().unwrap_or_default().to_string(),
        prompt: load_prompt(&prompt_name, &version)?,
        temperature: param("temperature").and_then(|v| v.as_f64()),
        max_tokens: param("max_tokens").and_then(|v| v.as_u64()).map(|v| v as u32),
        api_key: key,
        base_url: m["provider_auth"]["base_url"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
    })
}

/// A prompt by name and version (`latest` = highest). A file in `<support>/prompts/` overrides the built-in.
pub fn load_prompt(name: &str, version: &str) -> Result<String> {
    let text: String = std::fs::read_to_string(paths::support_dir().join("prompts").join(format!("{name}.toml")))
        .ok()
        .or_else(|| BUILT_IN_PROMPTS.iter().find(|p| p.0 == name).map(|p| p.1.to_string()))
        .ok_or_else(|| anyhow!("no prompt named {name}"))?;
    pick_version(&text, version)
}

pub fn pick_version(text: &str, version: &str) -> Result<String> {
    let table: toml::Table = text.parse().context("prompt file is not valid TOML")?;
    let key: String = if version == "latest" {
        let mut best: Option<(u32, String)> = None;
        for k in table.keys() {
            if let Some(n) = k.strip_prefix('v').and_then(|n| n.parse::<u32>().ok()) {
                if best.as_ref().map_or(true, |b| n > b.0) {
                    best = Some((n, k.clone()));
                }
            }
        }
        best.ok_or_else(|| anyhow!("prompt file has no versions"))?.1
    } else {
        version.to_string()
    };
    table.get(&key).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).ok_or_else(|| anyhow!("prompt has no version {key}"))
}

fn key_of(m: &Value) -> Option<String> {
    let auth: &Value = &m["provider_auth"];
    auth["api_key"].as_str().filter(|k| !k.is_empty()).map(String::from).or_else(|| auth["api_key_env"].as_str().and_then(|e| std::env::var(e).ok()).filter(|k| !k.is_empty()))
}

/// Any usable key for this provider: models of one provider share a key.
fn provider_key(cfg: &Value, provider: &str) -> Option<String> {
    cfg["_models"].as_object()?.values().filter(|m| m["model_provider"] == provider).find_map(key_of)
}

/// Add (or update) a model and make it the Assistant's. An empty key reuses the key of another
/// model from the same provider. Write-only: nothing returns the key.
pub fn configure(provider: &str, api_key: &str, model: &str) -> Result<()> {
    let provider: String = provider.trim().to_lowercase();
    let (provider, model): (&str, &str) = (provider.as_str(), model.trim());
    if provider.is_empty() || model.is_empty() {
        bail!("choose a provider and a model");
    }
    let mut cfg: Value = load_file()?;
    let id: String = format!("{provider}-{model}");
    let auth: Value = if provider == "ollama" {
        // A local model needs no key. Keep an address set by hand; otherwise Ollama's default.
        let kept: Option<Value> = cfg["_models"][id.as_str()]["provider_auth"].get("base_url").filter(|v| v.as_str().map_or(false, |s| !s.trim().is_empty())).cloned();
        json!({ "base_url": kept.unwrap_or_else(|| json!("http://localhost:11434")) })
    } else if api_key.trim().is_empty() {
        let donor: Option<Value> = cfg["_models"].as_object().and_then(|ms| {
            ms.values().find(|m| m["model_provider"] == provider && key_of(m).is_some() && !m["provider_auth"].is_null()).map(|m| m["provider_auth"].clone())
        });
        donor.ok_or_else(|| anyhow!("paste an API key for {provider}"))?
    } else {
        json!({ "api_key": api_key.trim() })
    };
    cfg["_models"][id.as_str()] = json!({
        "model_provider": provider, "model_family": provider, "model_version": model,
        "model_parameters": { "temperature": 0.2, "max_tokens": 4096 },
        "provider_auth": auth
    });
    cfg["assistant"]["model_id"] = json!(id);
    write_file(&cfg)
}

/// The models in `agents.json`: (id, provider, version, has a key). Never includes keys.
pub fn list_models() -> Result<(Vec<Value>, String)> {
    let cfg: Value = load_file()?;
    let current: String = cfg["assistant"]["model_id"].as_str().unwrap_or("").to_string();
    let mut out: Vec<Value> = Vec::new();
    if let Some(ms) = cfg["_models"].as_object() {
        for (id, m) in ms {
            let provider: &str = m["model_provider"].as_str().unwrap_or("");
            out.push(json!({ "id": id, "provider": provider, "model": m["model_version"], "has_key": provider_key(&cfg, provider).is_some() || provider == "ollama" }));
        }
    }
    Ok((out, current))
}

pub fn set_model(id: &str) -> Result<()> {
    let mut cfg: Value = load_file()?;
    if cfg["_models"][id].is_null() {
        bail!("no model named {id}");
    }
    cfg["assistant"]["model_id"] = json!(id);
    write_file(&cfg)
}

/// (configured, "provider model") without exposing the key.
pub fn status() -> (bool, String) {
    match load_agent("assistant") {
        Ok(a) => (a.api_key.is_some() || a.provider == "ollama", format!("{} {}", a.provider, a.model)),
        Err(_) => (false, String::new()),
    }
}
