//! Профили агента: свой системный промпт + разрешённые инструменты.
//!
//! Реестр лежит в `<root>/gui/profiles.json`. Встроенные профили всегда присутствуют
//! и не удаляются; пользовательские можно править и удалять. Профиль привязывается к
//! сессии при её создании — смена возможна только «до начала чата» (см. `agent.rs`,
//! `workspaces::create_session`).

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Имя встроенного профиля по умолчанию.
pub const DEFAULT_PROFILE: &str = "codex";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// короткое описание для пикера
    #[serde(default)]
    pub description: String,
    /// кастомный системный промпт; `None` — базовый промпт из `prompt.rs`
    #[serde(default)]
    pub prompt: Option<String>,
    /// разрешённые инструменты; пустой список — все инструменты ядра
    #[serde(default)]
    pub tools: Vec<String>,
    /// MCP-серверы, включённые именно в этот профиль: пусто — MCP не занимает контекст
    #[serde(default)]
    pub mcp: Vec<String>,
    /// Уровни policy-движка (этап 6): always_allow / ask / deny_patterns.
    /// `None` — дефолтные уровни из `policy.rs`.
    #[serde(default)]
    pub policy: Option<crate::policy::PolicyLevels>,
    /// встроенный профиль нельзя удалить
    #[serde(default)]
    pub builtin: bool,
}

fn builtin(name: &str, description: &str, tools: Vec<&str>, prompt: Option<&str>) -> Profile {
    Profile {
        id: name.to_string(),
        name: match name {
            "codex" => "Кодер".into(),
            "chat" => "Собеседник".into(),
            "review" => "Ревьюер".into(),
            other => other.into(),
        },
        description: description.to_string(),
        prompt: prompt.map(str::to_string),
        tools: tools.iter().map(|t| t.to_string()).collect(),
        mcp: Vec::new(),
        policy: None,
        builtin: true,
    }
}

/// Три базовых профиля: полный доступ, болталка без правок, ревью только чтение.
pub fn default_profiles() -> Vec<Profile> {
    vec![
        builtin(
            "codex",
            "Полный доступ: читает, пишет, исполняет, снимает экран",
            vec![],
            None,
        ),
        builtin(
            "chat",
            "Отвечает и смотрит экран, но ничего не меняет в проекте",
            vec![
                "read_file",
                "list_dir",
                "screenshot",
                "transcribe",
                "attach_file",
                "self_test_browser",
                "preview_html",
            ],
            Some(
                "Ты — собеседник. Отвечай по делу, без лишних рассуждений вслух.\n\
                 Проект не редактируй: читай файлы и снимай экран, если это нужно для ответа.\n\
                 Если задача требует правок — скажи, какой профиль для этого нужен.",
            ),
        ),
        builtin(
            "review",
            "Только чтение: аудит кода, никаких изменений и команд",
            vec!["read_file", "list_dir"],
            Some(
                "Ты — ревьюер. Ищи баги, чтение только. Не предлагай патчи без просьбы;\n\
                 форматируй замечания списком: файл:строка — что не так — чем это грозит.",
            ),
        ),
    ]
}

/// Реестр профилей: `<exe>/.moh/gui/profiles.json`. `conf` — каталог конфигурации GUI.
pub fn registry_path(conf: &Path) -> PathBuf {
    conf.join("profiles.json")
}

fn read_file(conf: &Path) -> Result<Vec<Profile>> {
    let path = registry_path(conf);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let items: Vec<Profile> =
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(items)
}

/// Встроенные + пользовательские. Запись в файл переопределяет встроенный профиль
/// с тем же id (промпт/инструменты правятся, флаг `builtin` сохраняется).
pub fn load_profiles(conf: &Path) -> Vec<Profile> {
    let file = read_file(conf).unwrap_or_default();
    let mut out = default_profiles();
    for p in file {
        if let Some(slot) = out.iter_mut().find(|b| b.id == p.id) {
            let flag = slot.builtin;
            *slot = Profile { builtin: flag, ..p };
        } else {
            out.push(p);
        }
    }
    out
}

/// Сохраняет всё, что отличается от встроенных по умолчанию (или переопределяет их).
pub fn save_profiles(conf: &Path, items: &[Profile]) -> Result<()> {
    let path = registry_path(conf);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let defaults = default_profiles();
    let keep: Vec<&Profile> = items
        .iter()
        .filter(|p| {
            defaults
                .iter()
                .find(|d| d.id == p.id)
                .map(|d| {
                    d.prompt != p.prompt
                        || d.tools != p.tools
                        || d.name != p.name
                        || d.description != p.description
                })
                .unwrap_or(true)
        })
        .collect();
    std::fs::write(&path, serde_json::to_string_pretty(&keep)?)?;
    Ok(())
}

fn valid_id(id: &str) -> Result<()> {
    let ok = id.len() >= 2
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(anyhow!(
            "id профиля: строчные буквы/цифры/-/_, начинать с буквы"
        ))
    }
}

/// Добавить или обновить профиль.
pub fn upsert_profile(conf: &Path, profile: Profile) -> Result<Profile> {
    valid_id(&profile.id)?;
    if profile.name.trim().is_empty() {
        return Err(anyhow!("нужно название профиля"));
    }
    let mut items = read_file(conf)?;
    match items.iter_mut().find(|p| p.id == profile.id) {
        Some(slot) => *slot = profile.clone(),
        None => items.push(profile.clone()),
    }
    save_profiles(conf, &items)?;
    Ok(profile)
}

pub fn delete_profile(conf: &Path, id: &str) -> Result<bool> {
    if default_profiles().iter().any(|b| b.id == id) {
        return Err(anyhow!("встроенный профиль удалить нельзя"));
    }
    let mut items = read_file(conf)?;
    let before = items.len();
    items.retain(|p| p.id != id);
    save_profiles(conf, &items)?;
    Ok(items.len() < before)
}

/// Каталог конфигурации GUI: инициализируется один раз при старте оболочки,
/// чтобы инструмент агента `profile_save` писал в тот же реестр, что и настройки.
static CONF: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn init(conf: &Path) {
    let _ = CONF.set(conf.to_path_buf());
}

fn conf() -> Result<&'static Path> {
    CONF.get()
        .map(|p| p.as_path())
        .ok_or_else(|| anyhow!("реестр профилей не инициализирован"))
}

/// Инструмент агента `profile_save`: создать/обновить профиль. Диалог с пользователем
/// (цель, постоянные правила, набор инструментов) модель ведёт через `ask_user` —
/// здесь только валидация и запись в реестр.
pub fn exec_tool(args: &serde_json::Value) -> Result<String> {
    exec_tool_with(conf()?, args)
}

pub fn exec_tool_with(conf: &Path, args: &serde_json::Value) -> Result<String> {
    let id = args
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let description = args
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let prompt = args
        .get("prompt")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let list = |key: &str| -> Vec<String> {
        args.get(key)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    // неизвестные имена инструментов отбрасываем с пометкой: профиль не должен
    // содержать тулзов, которых в ядре нет
    let known = crate::tools::all_names();
    let (tools, unknown): (Vec<String>, Vec<String>) =
        list("tools").into_iter().partition(|t| known.contains(t));
    let profile = Profile {
        id,
        name,
        description,
        prompt,
        tools,
        mcp: list("mcp"),
        policy: None,
        builtin: false,
    };
    let saved = upsert_profile(conf, profile)?;
    crate::events::emit(
        "profiles_changed",
        serde_json::json!({"id": saved.id, "name": saved.name}),
    );
    let mut msg = format!("профиль «{}» ({}) сохранён.", saved.name, saved.id);
    msg.push_str(&format!(
        " инструменты: {}.",
        if saved.tools.is_empty() {
            "все ядра".to_string()
        } else {
            saved.tools.join(", ")
        }
    ));
    if !saved.mcp.is_empty() {
        msg.push_str(&format!(" mcp: {}.", saved.mcp.join(", ")));
    }
    if !unknown.is_empty() {
        msg.push_str(&format!(
            " неизвестные инструменты не добавлены: {}.",
            unknown.join(", ")
        ));
    }
    Ok(msg)
}

pub fn find<'a>(profiles: &'a [Profile], id: Option<&str>) -> Option<&'a Profile> {
    let want = id.unwrap_or(DEFAULT_PROFILE);
    profiles
        .iter()
        .find(|p| p.id == want)
        .or_else(|| profiles.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(name);
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn defaults_are_present_and_custom_roundtrips() {
        let root = tmp("profiles");
        std::fs::remove_file(registry_path(&root)).ok();
        let all = load_profiles(&root);
        assert_eq!(all.len(), 3);
        assert!(all.iter().any(|p| p.id == DEFAULT_PROFILE));

        upsert_profile(
            &root,
            Profile {
                id: "ops".into(),
                name: "Оператор".into(),
                description: "только exec и снимки".into(),
                prompt: Some("делай".into()),
                tools: vec!["exec".into(), "screenshot".into()],
                mcp: vec!["fs".into()],
                policy: None,
                builtin: false,
            },
        )
        .unwrap();
        assert_eq!(load_profiles(&root).len(), 4);
        assert_eq!(
            find(&load_profiles(&root), Some("ops"))
                .unwrap()
                .tools
                .len(),
            2
        );
        assert_eq!(
            find(&load_profiles(&root), Some("ops")).unwrap().mcp,
            vec!["fs".to_string()],
            "список MCP сохраняется вместе с профилем"
        );
        assert!(delete_profile(&root, "ops").unwrap());
        assert_eq!(load_profiles(&root).len(), 3);
        assert!(delete_profile(&root, "codex").is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn builtin_profile_can_be_overridden() {
        let root = tmp("profiles-override");
        std::fs::remove_file(registry_path(&root)).ok();
        let mut chat = default_profiles()
            .into_iter()
            .find(|p| p.id == "chat")
            .unwrap();
        chat.prompt = Some("свой текст".into());
        chat.tools = vec!["read_file".into()];
        upsert_profile(&root, chat).unwrap();
        let loaded = load_profiles(&root);
        let chat = loaded.iter().find(|p| p.id == "chat").unwrap();
        assert_eq!(chat.prompt.as_deref(), Some("свой текст"));
        assert_eq!(chat.tools, vec!["read_file".to_string()]);
        assert!(chat.builtin, "встроенный остаётся несъёмным");
        // возврат к базовому: те же значения, что в коде → запись уходит из файла
        let base = default_profiles()
            .into_iter()
            .find(|p| p.id == "chat")
            .unwrap();
        upsert_profile(&root, base).unwrap();
        assert_eq!(std::fs::read_to_string(registry_path(&root)).unwrap(), "[]");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn agent_profile_save_tool_roundtrip() {
        let root = tmp("profiles-agent");
        std::fs::remove_file(registry_path(&root)).ok();
        let out = exec_tool_with(
            &root,
            &serde_json::json!({
                "id": "ue5",
                "name": "Unreal Engine",
                "description": "разработка UE5",
                "prompt": "работаем через MCP ue5",
                "tools": ["exec", "read_file", "nope"],
                "mcp": ["ue5"]
            }),
        )
        .unwrap();
        assert!(out.contains("Unreal Engine"), "в ответе — название профиля");
        let all = load_profiles(&root);
        let p = find(&all, Some("ue5")).unwrap();
        assert_eq!(p.tools, vec!["exec".to_string(), "read_file".to_string()]);
        assert_eq!(p.mcp, vec!["ue5".to_string()]);
        assert_eq!(p.prompt.as_deref(), Some("работаем через MCP ue5"));
        assert!(!p.builtin);
        assert!(out.contains("nope"), "неизвестные тулзы сообщаются");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn id_validation() {
        assert!(valid_id("gui-test").is_ok());
        assert!(valid_id("Bad").is_err());
        assert!(valid_id("1x").is_err());
    }
}
