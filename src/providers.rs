//! Provider/settings layer for the GUI shell: a list of OpenAI-compatible
//! providers, model discovery via `GET /v1/models`, token budget, image support.
//! Stored in `<root>/gui/settings.json`.

use crate::config::Config;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    /// Context window if the server exposes it (`context_length`, `max_model_len`).
    pub context: Option<usize>,
    /// Vision support detected from `architecture.input_modalities`.
    pub images: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    /// Direct key (local servers accept anything) or the env var name to read.
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub models: Vec<ModelInfo>,
    pub selected_model: Option<String>,
    /// Force image sending when detection said nothing ("нет инфы" → решаем сами).
    pub send_images: Option<bool>,
}

impl Provider {
    pub fn key(&self) -> String {
        if let Some(k) = &self.api_key {
            if !k.is_empty() {
                return k.clone();
            }
        }
        self.api_key_env
            .as_deref()
            .map(|env| std::env::var(env).unwrap_or_default())
            .unwrap_or_default()
    }
}

/// Окно и панели: альфа базовой вуали под acrylic, альфа чёрных панелей, базовый цвет окна.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiPrefs {
    /// альфа серой вуали окна (0..1)
    pub veil: f32,
    /// альфа панелей (0..1)
    pub panel: f32,
    /// базовый цвет окна, `#rrggbb`
    pub bg: String,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            veil: 0.32,
            panel: 0.34,
            bg: "#2a2a2e".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiSettings {
    pub providers: Vec<Provider>,
    pub active_provider: String,
    /// Model picked in the Providers settings; overrides the provider's own.
    pub selected_model: Option<String>,
    pub context_budget_tokens: usize,
    pub max_tool_rounds: usize,
    pub show_reasoning: bool,
    pub pretty: bool,
    pub reasoning_mode: Option<String>,
    /// Scripted provider: no network, for tests and UI screenshots.
    pub fake: bool,
    /// Внешность окна (прозрачность/цвет), применяется к CSS-переменным.
    #[serde(default)]
    pub ui: UiPrefs,
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            providers: vec![Provider {
                id: "local".into(),
                name: "Локальный (v1)".into(),
                base_url: "http://127.0.0.1:8080/v1".into(),
                api_key: Some("local".into()),
                api_key_env: None,
                models: Vec::new(),
                selected_model: None,
                send_images: None,
            }],
            active_provider: "local".into(),
            selected_model: None,
            context_budget_tokens: 16_000,
            max_tool_rounds: 12,
            show_reasoning: true,
            pretty: true,
            reasoning_mode: Some("on".into()),
            fake: false,
            ui: UiPrefs::default(),
        }
    }
}

pub fn settings_path(root: &Path) -> PathBuf {
    root.join("gui").join("settings.json")
}

pub fn load_settings(root: &Path) -> GuiSettings {
    let path = settings_path(root);
    if !path.exists() {
        return GuiSettings::default();
    }
    match std::fs::read_to_string(&path)
        .with_context(|| format!("read {}", path.display()))
        .and_then(|raw| serde_json::from_str::<GuiSettings>(&raw).with_context(|| format!("parse {}", path.display())))
    {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[settings] {e:#}, using defaults");
            GuiSettings::default()
        }
    }
}

pub fn save_settings(root: &Path, s: &GuiSettings) -> Result<()> {
    let path = settings_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(s)?)?;
    Ok(())
}

/// Vision detection: any modality list containing "image"/"vision".
fn detect_images(v: &Value) -> Option<bool> {
    let mods = v.get("architecture")?.get("input_modalities")?.as_array()?;
    Some(
        mods.iter()
            .filter_map(Value::as_str)
            .any(|m| m.eq_ignore_ascii_case("image") || m.eq_ignore_ascii_case("vision")),
    )
}

/// Parse `GET /v1/models` responses (OpenAI shape; tolerant to extra fields).
pub fn parse_models(v: &Value) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    if let Some(data) = v.get("data").and_then(Value::as_array) {
        for m in data {
            let Some(id) = m.get("id").and_then(Value::as_str) else {
                continue;
            };
            let context = ["context_length", "max_model_len", "n_ctx"]
                .iter()
                .find_map(|k| m.get(k).and_then(Value::as_u64))
                .or_else(|| {
                    m.get("meta")
                        .and_then(|meta| meta.get("n_ctx"))
                        .and_then(Value::as_u64)
                })
                .map(|n| n as usize);
            out.push(ModelInfo {
                id: id.to_string(),
                context,
                images: detect_images(m),
            });
        }
    }
    out
}

/// Fetch the model list from a provider. No cache: the caller stores it back.
pub async fn fetch_models(p: &Provider) -> Result<Vec<ModelInfo>> {
    let client = reqwest::Client::new();
    let url = format!("{}/models", p.base_url.trim_end_matches('/'));
    let mut req = client.get(&url);
    let key = p.key();
    if !key.is_empty() {
        req = req.bearer_auth(key);
    }
    let resp = req.send().await.with_context(|| format!("GET {url}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!("HTTP {}: {}", status, &body[..body.len().min(300)]));
    }
    let v: Value = resp.json().await.with_context(|| format!("parse {url}"))?;
    Ok(parse_models(&v))
}

/// Merge fetched models, keeping the user's selected model when it still exists.
pub fn merge_models(existing: &[ModelInfo], fetched: Vec<ModelInfo>) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    for f in fetched {
        let kept = existing.iter().find(|e| e.id == f.id);
        out.push(ModelInfo {
            images: kept.and_then(|k| k.images).or(f.images),
            ..f
        });
    }
    out
}

impl GuiSettings {
    pub fn provider(&self) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == self.active_provider)
    }

    /// Build the runtime Config for a workspace out of the active provider.
    pub fn effective_config(&self, workspace: PathBuf, session: PathBuf) -> Config {
        let p = self.provider();
        Config {
            name: p.map(|x| x.name.clone()).unwrap_or_else(|| "Moh".into()),
            base_url: p.map(|x| x.base_url.clone()).unwrap_or_else(|| "http://127.0.0.1:8080/v1".into()),
            model: self
                .selected_model
                .clone()
                .or_else(|| p.and_then(|x| x.selected_model.clone()))
                .or_else(|| p.and_then(|x| x.models.first()).map(|m| m.id.clone()))
                .unwrap_or_else(|| "unknown-model".into()),
            api_key: p.map(|x| x.key()).unwrap_or_else(|| "local".into()),
            workspace,
            session_path: session,
            context_budget_tokens: self.context_budget_tokens,
            max_tool_rounds: self.max_tool_rounds,
            show_reasoning: self.show_reasoning,
            pretty: self.pretty,
            enable_thinking: None,
            reasoning_effort: None,
            reasoning_mode: self.reasoning_mode.clone(),
            fake: self.fake,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_openai_and_llama_model_shapes() {
        let v = json!({
            "object": "list",
            "data": [
                {"id": "qwen-vl", "context_length": 262144,
                 "architecture": {"input_modalities": ["text", "image"]}},
                {"id": "qwen-text", "max_model_len": 8192,
                 "architecture": {"input_modalities": ["text"]}},
                {"id": "no-meta"},
                {"no_id": 1}
            ]
        });
        let m = parse_models(&v);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].images, Some(true));
        assert_eq!(m[0].context, Some(262144));
        assert_eq!(m[1].images, Some(false));
        assert_eq!(m[1].context, Some(8192));
        assert_eq!(m[2].images, None);
        assert_eq!(m[2].context, None);
    }

    #[test]
    fn merge_keeps_selection_and_manual_image_flag() {
        let existing = vec![ModelInfo { id: "a".into(), context: None, images: None }];
        let fetched = vec![
            ModelInfo { id: "a".into(), context: Some(4096), images: Some(true) },
            ModelInfo { id: "b".into(), context: None, images: None },
        ];
        let m = merge_models(&existing, fetched);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].context, Some(4096));
    }

    #[test]
    fn settings_roundtrip_and_effective_config() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join("settings");
        std::fs::create_dir_all(&root).ok();
        let mut s = GuiSettings::default();
        s.fake = true;
        s.selected_model = Some("scripted-1".into());
        save_settings(&root, &s).unwrap();
        let loaded = load_settings(&root);
        assert!(loaded.fake);
        let cfg = loaded.effective_config(root.clone(), root.join("s.jsonl"));
        assert_eq!(cfg.model, "scripted-1");
        assert!(cfg.fake);
        std::fs::remove_dir_all(root.join("gui")).ok();
    }
}
