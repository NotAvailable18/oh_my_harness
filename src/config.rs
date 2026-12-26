use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Сколько модельных раундов разрешено одному ходу по умолчанию.
/// 12 было мало для «собери информацию о проекте»: чтение файлов + запись
/// Project_Docs/ спокойно уходит в 15–20 раундов и ход обрывался на середине.
pub const DEFAULT_MAX_ROUNDS: usize = 999;

/// Сколько повторов одного и того же вызова (или блока вызовов) считается циклом.
/// Лимит раундов — потолок затрат; от топтания на месте защищает вот этот порог.
pub const DEFAULT_LOOP_REPEATS: usize = crate::loopguard::DEFAULT_LOOP_REPEATS;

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
    /// Сколько повторов одного вызова (или блока вызовов) — уже цикл.
    pub loop_repeats: usize,
    /// REPL display defaults (toggled live with /reasoning and /pretty).
    pub show_reasoning: bool,
    pub pretty: bool,
    /// Optional thinking knobs forwarded to the provider when set.
    pub enable_thinking: Option<bool>,
    pub reasoning_effort: Option<String>,
    /// llama.cpp-style switch: "on" | "off" | "auto". This is what makes local
    /// llama.cpp servers stream `reasoning_content`.
    pub reasoning_mode: Option<String>,
    /// Формат ключа `reasoning` на проводе: `auto` (по умолчанию — ключ не
    /// отправляется вовсе, только стандартный `reasoning_effort`), `string`
    /// («on»/«off» строкой, старый формат llama.cpp-серверов), `object`
    /// (OpenRouter `{"enabled": true, "effort": …}`), `none` (ничего).
    /// Строковый `reasoning` роняет Go-серверы (new-api: «cannot unmarshal
    /// string into openRouterReasoning»), поэтому по умолчанию его нет.
    pub reasoning_format: Option<String>,
    /// HTTP/2 вместо HTTP/1.1. Выключено по умолчанию: запросы прибиты к 1.1.
    pub http2: bool,
    /// Пул keep-alive reqwest: сколько секунд держать простое соединение.
    /// None — дефолт reqwest (90 с); 0 — соединения не переиспользовать
    /// (каждый запрос на новом TCP-соединении; лечит «залипшие» переиспользованные).
    pub http_pool_idle_secs: Option<u64>,
    /// Scripted provider (no network): tests and UI screenshots.
    pub fake: bool,
    /// Снимки экрана подклеиваются в контекст через OpenAI `image_url`.
    /// По умолчанию включается только если модель помечена как vision.
    pub vision: bool,
    /// Модель принимает аудио (`input_audio`); без этого флага голосовые не отправляются.
    pub audio: bool,
    /// Локальный STT-сервер (GigaAM-v4): что делать с аудио, когда модель его не принимает.
    pub stt: crate::stt::SttSettings,
    /// Поиск в сети и загрузка страниц: движки, лимиты, блок-лист (настройки GUI).
    pub web: crate::websearch::WebSettings,
    /// отмена хода: GUI жмёт «стоп» → оболочка поднимает этот флаг, и цикл
    /// прекращает чтение потока на ближайшем фрагменте, а не между раундами
    pub stop: crate::cancel::StopRef,
    /// Активный профиль (свой промпт + набор инструментов).
    pub profile_id: String,
    /// Системный промпт профиля; `None` — базовый из `prompt.rs`.
    pub profile_prompt: Option<String>,
    /// Разрешённые инструменты профиля; пустой список — все.
    pub allowed_tools: Vec<String>,
    /// MCP-серверы, включённые в профиль этого хода. Пусто — MCP не попадает в контекст.
    pub mcp_servers: Vec<crate::mcp::McpServer>,
    /// Дополнительно к системному промпту (задача 41226: инструкция про plan_set
    /// для сессий, запущенных из глобального Todo).
    pub extra_system: Option<String>,
    /// Открытые вопросы `ask_user`: GUI отвечает командой answer_question, REPL — строкой.
    pub ask: crate::ask::AskRegistry,
    /// Где ждать ответ на вопрос.
    pub responder: crate::ask::Responder,
    /// Реестр скилов (общий Arc<RwLock>): оболочка/GUI передаёт настоящий реестр;
    /// `None` — скилы выключены (тесты). Архитектурное решение: список скилов не
    /// попадает в системный промпт — модель видит их только через list_skills/load_skill.
    pub skills: Option<std::sync::Arc<std::sync::RwLock<crate::skills::SkillRegistry>>>,
    /// Реестр суб-агентов этого хода: `None` — система выключена (REPL-тесты,
    /// вложенные циклы). Оболочка подставляет хаб проекта, модель получает
    /// инструменты spawn_subagent/subagent_* и отслеживает делегатов из цикла.
    pub subagents: Option<std::sync::Arc<crate::subagents::SubagentHub>>,
    /// Готовый массив tool-схем для запроса модели (разрешённые + MCP + скилы +
    /// суб-агенты). `None` — тело запроса собирает схемы само из `allowed_tools`
    /// (вспомогательные вызовы: компакция, ассистент). Цикл агента подставляет
    /// сюда расширенный набор — иначе динамические инструменты модели не видны.
    pub extra_tools: Option<serde_json::Value>,
    /// Policy engine (этап 6): уровни инструментов — always_allow / ask /
    /// deny_patterns. Настраивается профилем; по умолчанию — см. policy.rs.
    pub policy: crate::policy::PolicyLevels,
    /// Открытые запросы подтверждения (этап 6): GUI отвечает командой
    /// answer_approval, REPL — строкой. Суб-агенты наследуют реестр родителя.
    pub approval: crate::approval::ApprovalRegistry,
    /// Сколько секунд ждать ответа на подтверждение; таймаут = отказ (deny).
    pub approval_timeout_secs: u64,
    /// Computer use без подтверждений: каждый вызов `computer` одобряется
    /// автоматически (counter к «курице и яйцу» — карточка живёт в окне Moh,
    /// а инструменту нужно другое окно). По умолчанию false: спросим один раз,
    /// дальше работают запомненные правила «на сессию»/«для этого окна».
    pub computer_auto_approve: bool,
    /// Уровень подтверждений сессии (только чтение / запись в папку проекта /
    /// фулл доступ). По умолчанию — Project; GUI переопределяет мета-строкой
    /// сессии `approval_mode` (выбор прямо в чате).
    pub approval_mode: crate::policy::ApprovalMode,
    /// Response language for the model: None/"user" — answer in the language
    /// the user writes in; "program" — the program's language (Russian).
    /// Reaches the model through the system prompt (prompt.rs).
    pub language: Option<String>,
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
    loop_repeats: Option<usize>,
    show_reasoning: Option<bool>,
    pretty: Option<bool>,
    enable_thinking: Option<bool>,
    reasoning_effort: Option<String>,
    reasoning: Option<String>,
    reasoning_format: Option<String>,
    http2: Option<bool>,
    http_pool_idle_secs: Option<u64>,
    fake: Option<bool>,
    vision: Option<bool>,
    audio: Option<bool>,
    stt: Option<crate::stt::SttSettings>,
    web: Option<crate::websearch::WebSettings>,
    profile: Option<String>,
    language: Option<String>,
    computer_auto_approve: Option<bool>,
}

/// Walks upward from cwd (then the exe's directory) looking for harness.json,
/// so `harness.exe` launched from anywhere still finds the project config.
pub fn discover_root(cwd: &Path, exe: Option<&Path>) -> PathBuf {
    for base in [
        Some(cwd.to_path_buf()),
        exe.and_then(|p| p.parent().map(Path::to_path_buf)),
    ]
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

/// Папка данных рядом с исполняемым файлом: `<exe>/.moh` (в dev — `target/debug/.moh`).
/// В ней живут проекты (`projects/<slug>-<wsid>/…`), архивы и конфигурация GUI.
pub fn data_root(exe: Option<&Path>) -> PathBuf {
    let base = exe
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(crate::workspaces::DATA_DIR)
}

/// Корень данных задачи 41226 рядом с exe: `<exe>/data` — `todo.db`, `notes.json`,
/// `config.json`. Переносимо вместе с exe; никаких `%APPDATA%`.
pub fn app_data_dir(exe: Option<&Path>) -> PathBuf {
    let base = exe
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("data")
}

/// Каталог конфигурации GUI (настройки, провайдеры, профили, список проектов, архив):
/// `<exe>/.moh/gui`. Старое место — `<root>/gui` внутри папки проекта; [`migrate_gui`]
/// переносит его один раз при старте.
pub fn gui_dir(_root: &Path, data: &Path) -> PathBuf {
    data.join("gui")
}

/// Разовая миграция `<root>/gui/*.json` → `<data>/gui/`. Если файл уже есть на новом
/// месте, новый побеждает (старый остаётся на месте как резервная копия). Возвращает
/// число перенесённых файлов.
pub fn migrate_gui(root: &Path, data: &Path) -> usize {
    let old = root.join("gui");
    let fresh = data.join("gui");
    if !old.is_dir() || old == fresh {
        return 0;
    }
    if std::fs::create_dir_all(&fresh).is_err() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&old) else {
        return 0;
    };
    let mut moved = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let dst = fresh.join(entry.file_name());
        if dst.exists() {
            continue;
        }
        if std::fs::rename(&path, &dst).is_ok() {
            moved += 1;
        } else if std::fs::copy(&path, &dst).is_ok() {
            moved += 1;
            std::fs::remove_file(&path).ok();
        }
    }
    // пустой старый каталог убираем, чтобы в папке проекта не оставался мусор
    if std::fs::read_dir(&old)
        .map(|mut d| d.next().is_none())
        .unwrap_or(false)
    {
        std::fs::remove_dir(&old).ok();
    }
    moved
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
            name: file_cfg.name.clone().unwrap_or_else(|| "Moh".into()),
            base_url: file_cfg
                .base_url
                .clone()
                .unwrap_or_else(|| "https://api.deepseek.com/v1".into()),
            model: file_cfg
                .model
                .clone()
                .unwrap_or_else(|| "deepseek-chat".into()),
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
            max_tool_rounds: file_cfg.max_tool_rounds.unwrap_or(DEFAULT_MAX_ROUNDS),
            loop_repeats: file_cfg.loop_repeats.unwrap_or(DEFAULT_LOOP_REPEATS).max(2),
            show_reasoning: file_cfg.show_reasoning.unwrap_or(true),
            pretty: file_cfg.pretty.unwrap_or(true),
            enable_thinking: file_cfg.enable_thinking,
            reasoning_effort: file_cfg.reasoning_effort,
            reasoning_mode: file_cfg.reasoning,
            reasoning_format: file_cfg.reasoning_format,
            http2: file_cfg.http2.unwrap_or(false),
            http_pool_idle_secs: file_cfg.http_pool_idle_secs,
            fake: file_cfg.fake.unwrap_or(false)
                || std::env::var("MOH_FAKE").is_ok_and(|v| v == "1" || v == "true"),
            vision: file_cfg.vision.unwrap_or(false),
            audio: file_cfg.audio.unwrap_or(false),
            stt: file_cfg.stt.clone().unwrap_or_default(),
            web: file_cfg.web.clone().unwrap_or_default(),
            stop: crate::cancel::stop_ref(),
            profile_id: file_cfg.profile.clone().unwrap_or_else(|| "codex".into()),
            profile_prompt: None,
            allowed_tools: Vec::new(),
            mcp_servers: Vec::new(),
            extra_system: None,
            ask: crate::ask::AskRegistry::new(),
            responder: crate::ask::Responder::Event,
            skills: None,
            subagents: None,
            extra_tools: None,
            policy: Default::default(),
            approval: crate::approval::ApprovalRegistry::new(),
            approval_timeout_secs: 300,
            computer_auto_approve: file_cfg.computer_auto_approve.unwrap_or(false),
            approval_mode: Default::default(),
            language: file_cfg.language.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("test-tmp")
            .join(tag);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn data_root_sits_next_to_the_exe() {
        let p = data_root(Some(Path::new("D:/app/oh-my-harness.exe")));
        assert_eq!(p, PathBuf::from("D:/app").join(crate::workspaces::DATA_DIR));
        assert_eq!(gui_dir(&PathBuf::from("D:/proj"), &p), p.join("gui"));
    }

    #[test]
    fn gui_config_moves_from_project_folder_to_exe_folder() {
        let root = tmp("gui_root");
        let data = tmp("gui_data");
        let old = root.join("gui");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{\"fake\":true}").unwrap();
        std::fs::write(old.join("workspaces.json"), "{\"workspaces\":[]}").unwrap();

        assert_eq!(migrate_gui(&root, &data), 2);
        let conf = gui_dir(&root, &data);
        assert!(conf.join("settings.json").exists());
        assert!(conf.join("workspaces.json").exists());
        assert!(!old.exists(), "пустой старый каталог убран");

        // повторный запуск: ничего не переносим, свежий конфиг не перезаписывается
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{\"fake\":false}").unwrap();
        assert_eq!(migrate_gui(&root, &data), 0);
        assert_eq!(
            std::fs::read_to_string(conf.join("settings.json")).unwrap(),
            "{\"fake\":true}",
            "новый файл важнее старого"
        );
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&data).ok();
    }
}
