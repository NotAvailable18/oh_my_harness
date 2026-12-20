//! `config.json` рядом с exe (`<exe>/data/config.json`): настройки глобального
//! Todo/TTS/STT из задачи 41226. Атомарная запись (temp + rename).
//! Всё переносимо: никаких `%APPDATA%`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCfg {
    /// Глобальный лимит активных задач на весь харнесс (по умолчанию 1:
    /// локальные модели работают в один поток).
    #[serde(default = "default_max")]
    pub max_concurrent_tasks: usize,
    #[serde(default = "default_true")]
    pub tts_enabled: bool,
    #[serde(default)]
    pub tts_muted: bool,
    /// Пауза тишины, после которой запись микрофона останавливается сама (VAD
    /// идея из local_ai_assist: RMS-энергия + silence streak).
    #[serde(default = "default_auto_stop")]
    pub stt_auto_stop_ms: u64,
    /// TTS-сервер (OpenAI-совместимый, как в local_ai_assist): POST {base}/v1/audio/speech.
    #[serde(default = "default_tts_base")]
    pub tts_base_url: String,
    #[serde(default)]
    pub tts_model: Option<String>,
    #[serde(default)]
    pub tts_voice: Option<String>,
    /// Модель секретаря (id модели из любого провайдера GUI). None — модель,
    /// выбранная в основных настройках (active_provider/selected_model).
    #[serde(default)]
    pub secretary_model: Option<String>,
    /// Как секретарь обрабатывает голосовые записи:
    /// `auto` — модель слышит аудио → слать её модели как есть; иначе расшифровать
    /// STT-сервером и вставить текст в поле; `insert` — всегда расшифровать и
    /// вставить текст; `tool` — слать запись вложением, агент расшифрует сам
    /// инструментом `transcribe`; `off` — не обрабатывать (только вложением).
    #[serde(default = "default_sec_stt_mode")]
    pub secretary_stt_mode: String,
    /// после остановки записи сразу отправлять запись, не дожидаясь кнопки «отправить»
    #[serde(default)]
    pub secretary_auto_send_voice: bool,
    /// Инструменты секретаря (имена из каталога ядра). None — дефолтный набор
    /// (проекты, Todo, заметки, transcribe); Some(list) — ровно этот список;
    /// пустой список — секретарь без инструментов.
    #[serde(default)]
    pub secretary_tools: Option<Vec<String>>,
    /// Автовыполнение todo-списка: по завершении задачи следующая запускается
    /// автоматически из всего списка (сначала «вне очереди», затем приоритет,
    /// затем время создания). Выключено — автозапуск только из очереди.
    #[serde(default)]
    pub auto_run_tasks: bool,
    /// Флоат-ассистент: true — окно флоата создаётся сразу при старте приложения
    /// (живёт у правого края: свёрнутая полоска ↔ панель ↔ иконка-уведомление);
    /// false — флоат не создавать вообще.
    #[serde(default = "default_true")]
    pub float_enabled: bool,
    /// Настройки суб-агентов: лимит одновременных, уровень рассуждений,
    /// своя модель (вкладка «Суб-агенты» в настройках).
    #[serde(default)]
    pub subagents: SubagentCfg,
}

/// Ссылка на модель провайдера для суб-агентов (id из настроек провайдеров).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubagentModelRef {
    pub provider_id: String,
    pub model_id: String,
}

/// Настройки суб-агентов: сколько одновременно, уровень рассуждений и своя
/// модель. Отдельный блок, чтобы старые config.json парсились без изменений.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubagentCfg {
    /// Максимум одновременно запущенных суб-агентов; 0 — спавн запрещён.
    #[serde(default = "default_subagent_max")]
    pub max_concurrent: usize,
    /// Уровень рассуждений суб-агентов: None — как у основной модели;
    /// иначе "low" / "medium" / "high".
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    /// Своя модель для суб-агентов. None — та же, что в чате.
    #[serde(default)]
    pub model: Option<SubagentModelRef>,
}

impl Default for SubagentCfg {
    fn default() -> Self {
        Self {
            max_concurrent: default_subagent_max(),
            reasoning_effort: None,
            model: None,
        }
    }
}

fn default_subagent_max() -> usize {
    3
}

fn default_sec_stt_mode() -> String {
    "auto".to_string()
}

fn default_max() -> usize {
    1
}
fn default_true() -> bool {
    true
}
fn default_auto_stop() -> u64 {
    700
}
fn default_tts_base() -> String {
    "http://127.0.0.1:8080".to_string()
}

impl Default for AppCfg {
    fn default() -> Self {
        Self {
            max_concurrent_tasks: default_max(),
            tts_enabled: true,
            tts_muted: false,
            stt_auto_stop_ms: default_auto_stop(),
            tts_base_url: default_tts_base(),
            tts_model: None,
            tts_voice: None,
            secretary_model: None,
            secretary_stt_mode: default_sec_stt_mode(),
            secretary_auto_send_voice: false,
            secretary_tools: None,
            auto_run_tasks: false,
            float_enabled: true,
            subagents: SubagentCfg::default(),
        }
    }
}

/// Дефолтные инструменты секретаря: проекты, глобальный Todo, заметки,
/// расшифровка голоса. Редактор настроек показывает этот набор, пока в
/// config.json не сохранён явный список.
pub const DEFAULT_SECRETARY_TOOLS: &[&str] = &[
    "project_list",
    "todo_list",
    "todo_get",
    "todo_add",
    "todo_update",
    "todo_delete",
    "todo_start",
    "todo_stop",
    "todo_complete",
    "todo_queue_list",
    "todo_remove_from_queue",
    "task_watch",
    "profile_save",
    "note_list",
    "note_get",
    "note_create",
    "note_update",
    "note_delete",
    "transcribe",
];

pub fn default_secretary_tools() -> Vec<String> {
    DEFAULT_SECRETARY_TOOLS
        .iter()
        .map(|t| (*t).to_string())
        .collect()
}

static CFG_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Путь `config.json`: инициализация один раз (оболочка передаёт `<exe>/data`).
pub fn init(data_dir: &Path) -> PathBuf {
    let path = data_dir.join("config.json");
    std::fs::create_dir_all(data_dir).ok();
    CFG_PATH.set(path.clone()).ok();
    path
}

fn path() -> PathBuf {
    CFG_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("config.json"))
}

/// Прочитать настройки; битый или отсутствующий файл → defaults (не валит приложение).
pub fn load() -> AppCfg {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secretary_tools_roundtrip_and_old_files_parse() {
        // дефолт: None — «пользователь ничего не менял»
        let cfg = AppCfg::default();
        assert_eq!(cfg.secretary_tools, None);
        let raw = serde_json::to_string(&cfg).unwrap();
        let back: AppCfg = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.secretary_tools, None);
        // явный список сохраняется и читается
        let cfg = AppCfg {
            secretary_tools: Some(vec!["note_list".to_string()]),
            ..AppCfg::default()
        };
        let raw = serde_json::to_string(&cfg).unwrap();
        let back: AppCfg = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.secretary_tools, Some(vec!["note_list".to_string()]));
        // пустой список — «ни одного инструмента», не путать с None
        let back: AppCfg = serde_json::from_str(r#"{"secretary_tools":[]}"#).unwrap();
        assert_eq!(back.secretary_tools, Some(vec![]));
        // старый файл без поля — тоже парсится
        let back: AppCfg = serde_json::from_str(r#"{"tts_enabled":false}"#).unwrap();
        assert_eq!(back.secretary_tools, None);
        assert!(!back.tts_enabled);
        // дефолтный набор содержит рабочие инструменты секретаря
        let d = default_secretary_tools();
        assert!(d.contains(&"todo_start".to_string()));
        assert!(d.contains(&"transcribe".to_string()));
    }

    #[test]
    fn subagent_cfg_roundtrip_and_old_files_parse() {
        // дефолты: 3 одновременных, без своего модели и уровня рассуждений
        let cfg = AppCfg::default();
        assert_eq!(cfg.subagents, SubagentCfg::default());
        assert_eq!(cfg.subagents.max_concurrent, 3);
        let raw = serde_json::to_string(&cfg).unwrap();
        let back: AppCfg = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.subagents, SubagentCfg::default());
        // явные значения сохраняются и читаются
        let cfg = AppCfg {
            subagents: SubagentCfg {
                max_concurrent: 1,
                reasoning_effort: Some("high".to_string()),
                model: Some(SubagentModelRef {
                    provider_id: "prov".to_string(),
                    model_id: "mdl".to_string(),
                }),
            },
            ..AppCfg::default()
        };
        let raw = serde_json::to_string(&cfg).unwrap();
        let back: AppCfg = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.subagents.max_concurrent, 1);
        assert_eq!(back.subagents.reasoning_effort.as_deref(), Some("high"));
        let m = back.subagents.model.as_ref().unwrap();
        assert_eq!(m.provider_id, "prov");
        assert_eq!(m.model_id, "mdl");
        // старый файл без поля subagents — дефолты
        let back: AppCfg = serde_json::from_str(r#"{"float_enabled":false}"#).unwrap();
        assert_eq!(back.subagents, SubagentCfg::default());
    }
}

/// Сохранить атомарно: temp + rename.
pub fn save(cfg: &AppCfg) -> anyhow::Result<()> {
    let p = path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(cfg)?)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}
