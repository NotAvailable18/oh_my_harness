use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub workspace: PathBuf,
    pub session_path: PathBuf,
    /// Каталог, внутри которого лежит `media/` с вложениями этого чата.
    pub media_dir: PathBuf,
    /// Куда инструменты пишут временные файлы проекта (скриншоты и т. п.).
    pub temp_dir: PathBuf,
    pub context_budget_tokens: usize,
    /// Сжимать старую часть разговора автоматически (иначе только `/compact` вручную).
    pub auto_compact: bool,
    /// Доля бюджета контекста, при которой начинается автосжатие (0.05–0.95).
    pub compact_trigger: f64,
    /// лимит генерации конкретной модели (из настроек провайдера)
    pub max_tokens: Option<usize>,
    pub max_tool_rounds: usize,
    /// REPL display defaults (toggled live with /reasoning and /pretty).
    pub show_reasoning: bool,
    pub pretty: bool,
    /// Optional thinking knobs forwarded to the provider when set.
    pub enable_thinking: Option<bool>,
    pub reasoning_effort: Option<String>,
    /// llama.cpp-style switch: "on" | "off" | "auto". This is what makes local
    /// llama.cpp servers stream `reasoning_content`.
    pub reasoning_mode: Option<String>,
    /// Scripted provider (no network): tests and UI screenshots.
    pub fake: bool,
    /// Снимки экрана подклеиваются в контекст через OpenAI `image_url`.
    /// По умолчанию включается только если модель помечена как vision.
    pub vision: bool,
    /// Модель принимает аудио (`input_audio`); без этого флага голосовые не отправляются.
    pub audio: bool,
    /// Активный профиль (свой промпт + набор инструментов).
    pub profile_id: String,
    /// Системный промпт профиля; `None` — базовый из `prompt.rs`.
    pub profile_prompt: Option<String>,
    /// Разрешённые инструменты профиля; пустой список — все.
    pub allowed_tools: Vec<String>,
}

#[derive(Debug, Deserialize, Default)]
struct FileConfig {
    name: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    api_key_env: Option<String>,
    context_budget_tokens: Option<usize>,
    auto_compact: Option<bool>,
    compact_trigger_percent: Option<u32>,
    max_tokens: Option<usize>,
    max_tool_rounds: Option<usize>,
    show_reasoning: Option<bool>,
    pretty: Option<bool>,
    enable_thinking: Option<bool>,
    reasoning_effort: Option<String>,
    reasoning: Option<String>,
    fake: Option<bool>,
    vision: Option<bool>,
    audio: Option<bool>,
    profile: Option<String>,
}

/// Walks upward from cwd (then the exe's directory) looking for harness.json,
/// so `harness.exe` launched from anywhere still finds the project config.
pub fn discover_root(cwd: &Path, exe: Option<&Path>) -> PathBuf {
    for base in [Some(cwd.to_path_buf()), exe.and_then(|p| p.parent().map(Path::to_path_buf))]
        .into_iter()
        .flatten()
    {
        let mut dir = base;
        loop {
            if dir.join("harness.json").exists() {
                return dir;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    cwd.to_path_buf()
}

impl Config {
    /// Loads harness.json from the workspace (optional), env overrides the key.
    pub fn load(workspace: PathBuf, session: Option<PathBuf>) -> Result<Self> {
        let cfg_path = workspace.join("harness.json");
        let file_cfg: FileConfig = if cfg_path.exists() {
            let raw = std::fs::read_to_string(&cfg_path)
                .with_context(|| format!("read {}", cfg_path.display()))?;
            serde_json::from_str(&raw).with_context(|| format!("parse {}", cfg_path.display()))?
        } else {
            FileConfig::default()
        };

        // Direct api_key wins (local providers accept dummy strings); otherwise env.
        let api_key = file_cfg.api_key.clone().unwrap_or_else(|| {
            let api_key_env = file_cfg
                .api_key_env
                .clone()
                .unwrap_or_else(|| "DEEPSEEK_API_KEY".into());
            std::env::var(&api_key_env).unwrap_or_default()
        });

        let session = session.unwrap_or_else(|| PathBuf::from("session.jsonl"));
        let session_path = if session.is_absolute() {
            session
        } else {
            workspace.join(session)
        };

        let media_dir = session_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| workspace.clone());
        let temp_dir = workspace.join("shots");

        Ok(Self {
            name: file_cfg.name.clone().unwrap_or_else(|| "Moh".into()),            base_url: file_cfg
                .base_url
                .clone()
                .unwrap_or_else(|| "https://api.deepseek.com/v1".into()),
            model: file_cfg.model.clone().unwrap_or_else(|| "deepseek-chat".into()),
            api_key,
            workspace,
            session_path,
            media_dir,
            temp_dir,
            context_budget_tokens: file_cfg.context_budget_tokens.unwrap_or(8000),
            auto_compact: file_cfg.auto_compact.unwrap_or(true),
            compact_trigger: file_cfg
                .compact_trigger_percent
                .map(|p| (p.clamp(5, 95) as f64) / 100.0)
                .unwrap_or(crate::compact::DEFAULT_TRIGGER),
            max_tokens: file_cfg.max_tokens,
            max_tool_rounds: file_cfg.max_tool_rounds.unwrap_or(12),
            show_reasoning: file_cfg.show_reasoning.unwrap_or(true),
            pretty: file_cfg.pretty.unwrap_or(true),
            enable_thinking: file_cfg.enable_thinking,
            reasoning_effort: file_cfg.reasoning_effort,
            reasoning_mode: file_cfg.reasoning,
            fake: file_cfg.fake.unwrap_or(false)
                || std::env::var("MOH_FAKE").is_ok_and(|v| v == "1" || v == "true"),
            vision: file_cfg.vision.unwrap_or(false),
            audio: file_cfg.audio.unwrap_or(false),
            profile_id: file_cfg.profile.clone().unwrap_or_else(|| "codex".into()),
            profile_prompt: None,
            allowed_tools: Vec::new(),
        })
    }
}
