//! Система суб-агентов: главная модель делегирует задачу, ядро запускает
//! отдельный агентный цикл (своя JSONL-сессия, свой набор инструментов), а
//! главная модель отслеживает всё через инструменты `subagent_*`:
//! статус, чат суб-агента, отправка сообщений (общение между ними) и ожидание
//! итога. Реестр переживает рестарт: `registry.json` рядом с чатами.
//!
//! Архитектура та же, что у скилов: хаб живёт в `cfg.subagents`, схемы
//! инструментов добавляются в запрос только когда хаб есть, диспетч — в `agent.rs`.

use crate::config::Config;
use crate::llm::chat_stream_opts;
use crate::session::Session;
use crate::tools::{self, ToolOutcome};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Статусы суб-агента в реестре.
pub const ST_RUNNING: &str = "running";
pub const ST_DONE: &str = "done";
pub const ST_FAILED: &str = "failed";
pub const ST_STOPPED: &str = "stopped";

/// Потолок раундов одного суб-агента: делегирование — не марафон.
pub const MAX_ROUNDS: usize = 40;

/// Имена инструментов системы суб-агентов (диспетч в agent.rs).
pub const TOOL_NAMES: [&str; 6] = [
    "spawn_subagent",
    "subagent_status",
    "subagent_chat",
    "subagent_send",
    "subagent_wait",
    "subagent_stop",
];

/// Инструкция командной работы: подклеивается оболочкой к системному промпту
/// хода (через `extra_system`), когда в чате включена «командная работа».
/// Описание инструментов уже даёт `prompt.rs` — здесь именно роль координатора.
pub const TEAM_WORK_NOTE: &str = "\
Командная работа в этом чате включена: ты координатор. Делегируй суб-агентам
(spawn_subagent) самодостаточные подзадачи, остальное делай сам. В задаче для
суб-агента чётко формулируй, что нужно сделать и где брать результат. Держи
разумное число параллельных делегатов (лимит виден в subagent_status); итоги
отслеживай через subagent_wait/subagent_status, застрявшего подталкивай
сообщением (subagent_send) или останавливай (subagent_stop) и доделывай сам.
Финальный ответ пользователю собирай с учётом итогов всех суб-агентов.";

/// Карточка суб-агента для реестра и GUI (serde — для registry.json и команд).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentInfo {
    pub id: String,
    /// короткое имя/заголовок (дала модель или первая строка задачи)
    pub name: String,
    /// полная задача, с которой суб-агента запустили
    pub task: String,
    /// running | done | failed | stopped
    pub status: String,
    /// имя JSONL-чата суб-агента (лежит в папке хаба)
    pub chat_file: String,
    pub created_at: String,
    pub finished_at: Option<String>,
    /// итоговый ответ (done)
    pub result: Option<String>,
    /// текст ошибки (failed)
    pub error: Option<String>,
    pub rounds: usize,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    /// сколько строк уже в чате (для «есть что смотреть»)
    pub messages: usize,
    /// id сессии главной модели, которая запустила суб-агента (дерево в сайдбаре;
    /// у старых записей реестра нет — None)
    #[serde(default)]
    pub parent_session: Option<String>,
}

/// Опциональный эмиттер событий GUI (хаб не знает про Tauri): payload вида
/// `{"event": "spawned"|"updated"|"done"|"failed"|"stopped", "id": …, "info": …}`.
pub type SubagentEmitter = Arc<dyn Fn(Value) + Send + Sync>;

/// Своя модель суб-агента, разрешённая оболочкой из настроек провайдеров:
/// запрос идёт на `base_url`/ключ владельца, флаги — из карточки модели.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentModel {
    pub provider_name: String,
    pub base_url: String,
    pub api_key: String,
    pub model_id: String,
    /// модель принимает картинки (скриншоты подкладываются в контекст)
    pub vision: bool,
    /// модель принимает аудио
    pub audio: bool,
    /// лимит генерации модели
    pub max_output: Option<usize>,
    /// уже посчитанный бюджет контекста (окно модели с резервом)
    pub context_budget: Option<usize>,
}

/// Настройки суб-агентов на ход: оболочка применяет их к хаб через
/// [`SubagentHub::set_opts`] (источник — вкладка «Суб-агенты» в config.json).
#[derive(Debug, Clone)]
pub struct SubagentOpts {
    /// Максимум одновременно исполняющихся суб-агентов; 0 — спавн запрещён.
    pub max_concurrent: usize,
    /// Уровень рассуждений: None — как у основной модели чата.
    pub reasoning_effort: Option<String>,
    /// Своя модель: None — та же, что в чате.
    pub model: Option<SubagentModel>,
}

impl Default for SubagentOpts {
    fn default() -> Self {
        Self {
            max_concurrent: 3,
            reasoning_effort: None,
            model: None,
        }
    }
}

struct Entry {
    info: Mutex<SubagentInfo>,
    /// отмена именно этого суб-агента (`subagent_stop`)
    stop: crate::cancel::StopRef,
    /// просыпается при смене статуса: `subagent_wait` не поллит
    notify: Arc<tokio::sync::Notify>,
    /// сообщения от главной модели, ещё не принятые циклом суб-агента
    inbox: Mutex<Vec<String>>,
    /// конфиг суб-агента: сохранён при спавне, чтобы GUI мог возобновить
    /// завершившегося суб-агента сообщением (resume)
    cfg: Mutex<Option<Config>>,
}

/// Реестр суб-агентов одного проекта. Живёт в `<data>/projects/<проект>/subagents`:
/// там же чаты (`sub-….jsonl`) и `registry.json`.
pub struct SubagentHub {
    dir: PathBuf,
    inner: Mutex<HashMap<String, Arc<Entry>>>,
    emitter: Mutex<Option<SubagentEmitter>>,
    /// счётчик для уникальных id без зависимости от uuid
    seq: Mutex<u32>,
    /// настройки, применённые оболочкой на этот ход (лимит, рассуждения, модель)
    opts: Mutex<SubagentOpts>,
}

fn now_rfc3339() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Config derives Debug — хаб показываем как путь (содержимое реестра не нужно).
impl std::fmt::Debug for SubagentHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubagentHub")
            .field("dir", &self.dir)
            .field("agents", &self.inner.lock().map(|m| m.len()).unwrap_or(0))
            .finish()
    }
}

impl SubagentHub {
    /// Хаб в папке `dir` (создаётся при необходимости). Реестр с диска
    /// подхватывается; записи, зависшие в `running` (процесс умер), помечаются
    /// `failed` — после рестарта доводить их нечем.
    pub fn new(dir: PathBuf) -> Self {
        std::fs::create_dir_all(&dir).ok();
        let hub = Self {
            dir,
            inner: Mutex::new(HashMap::new()),
            emitter: Mutex::new(None),
            seq: Mutex::new(0),
            opts: Mutex::new(SubagentOpts::default()),
        };
        hub.load_registry();
        hub
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn set_emitter(&self, em: SubagentEmitter) {
        *self.emitter.lock().unwrap_or_else(|e| e.into_inner()) = Some(em);
    }

    /// Настройки хаба (последние применённые оболочкой).
    pub fn opts(&self) -> SubagentOpts {
        self.opts.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Применить настройки (лимит одновременных, рассуждения, своя модель):
    /// оболочка вызывает это на каждый ход из config.json — хаб не знает про GUI.
    pub fn set_opts(&self, opts: SubagentOpts) {
        *self.opts.lock().unwrap_or_else(|e| e.into_inner()) = opts;
    }

    /// Сколько суб-агентов сейчас в работе (для лимита `max_concurrent`).
    fn running_count(&self) -> usize {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.values()
            .filter(|e| {
                e.info
                    .lock()
                    .map(|i| i.status == ST_RUNNING)
                    .unwrap_or(false)
            })
            .count()
    }

    fn emit(&self, event: &str, info: &SubagentInfo) {
        let em = self
            .emitter
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(em) = em {
            em(json!({ "event": event, "id": info.id, "info": info }));
        }
    }

    /// Этап 6: запрос подтверждения от policy-движка суб-агента — в GUI как
    /// событие типа "approval" с точными аргументами и id суб-агента.
    pub fn emit_approval(
        &self,
        aid: &str,
        tool: &str,
        args: &Value,
        reason: &str,
        subagent_id: &str,
    ) {
        let em = self
            .emitter
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(em) = em {
            em(json!({
                "type": "approval",
                "id": aid,
                "tool": tool,
                "args": args,
                "reason": reason,
                "subagent": subagent_id,
            }));
        }
    }

    fn load_registry(&self) {
        let path = self.dir.join("registry.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(arr) = v.get("subagents").and_then(Value::as_array) {
            for item in arr {
                let Ok(mut info) = serde_json::from_value::<SubagentInfo>(item.clone()) else {
                    continue;
                };
                if info.status == ST_RUNNING {
                    info.status = ST_FAILED.to_string();
                    info.error = Some("процесс перезапустился, ход суб-агента оборван".into());
                    info.finished_at = Some(now_rfc3339());
                }
                map.insert(
                    info.id.clone(),
                    Arc::new(Entry {
                        info: Mutex::new(info),
                        stop: crate::cancel::stop_ref(),
                        notify: Arc::new(tokio::sync::Notify::new()),
                        inbox: Mutex::new(Vec::new()),
                        cfg: Mutex::new(None),
                    }),
                );
            }
        }
    }

    fn persist(&self) {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut items: Vec<SubagentInfo> = map
            .values()
            .filter_map(|e| e.info.lock().ok().map(|i| i.clone()))
            .collect();
        drop(map);
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let arr: Vec<Value> = items
            .iter()
            .filter_map(|i| serde_json::to_value(i).ok())
            .collect();
        std::fs::create_dir_all(&self.dir).ok();
        if let Ok(raw) = serde_json::to_string_pretty(&json!({ "subagents": arr })) {
            std::fs::write(self.dir.join("registry.json"), raw).ok();
        }
    }

    fn next_id(&self) -> String {
        let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq += 1;
        format!(
            "sub-{}-{}",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            seq
        )
    }

    /// Запустить суб-агента: своя сессия, свой цикл, фон. Возврат — карточка
    /// со статусом `running`; итог приходят через `subagent_wait`/события GUI.
    pub fn spawn(
        self: &Arc<Self>,
        parent: &Config,
        task: String,
        name: Option<String>,
    ) -> Result<SubagentInfo> {
        let task = task.trim().to_string();
        if task.is_empty() {
            return Err(anyhow!("задача суб-агента пуста"));
        }
        let opts = self.opts.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let running = self.running_count();
        if running >= opts.max_concurrent {
            return Err(anyhow!(
                "лимит одновременных суб-агентов: уже исполняется {} из {}. \
                 Освободи слот (subagent_wait/subagent_stop) или увеличь лимит \
                 в настройках «Суб-агенты».",
                running,
                opts.max_concurrent
            ));
        }
        let id = self.next_id();
        let chat_file = self.dir.join(format!("{id}.jsonl"));
        let name = name
            .map(|n| n.trim().chars().take(60).collect::<String>())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| task.chars().take(60).collect::<String>());

        // конфиг суб-агента: тот же провайдер/воркспейс, но своя сессия и урезанный
        // набор инструментов — ask_user и вложенные суб-агенты ему не положены
        let mut cfg = parent.clone();
        cfg.session_path = chat_file.clone();
        cfg.subagents = None; // один уровень делегирования
        cfg.stop = crate::cancel::stop_ref();
        cfg.ask = crate::ask::AskRegistry::new();
        cfg.skills = None;
        cfg.extra_system = None;
        cfg.max_tool_rounds = parent.max_tool_rounds.min(MAX_ROUNDS);
        cfg.allowed_tools = parent
            .allowed_tools
            .iter()
            .filter(|t| t.as_str() != "ask_user")
            .cloned()
            .collect();
        // настройки суб-агентов: уровень рассуждений и своя модель (переопределяют
        // наследование от чата, если заданы во вкладке «Суб-агенты»)
        if let Some(eff) = opts.reasoning_effort {
            cfg.reasoning_effort = Some(eff);
        }
        if let Some(m) = opts.model {
            if !m.provider_name.is_empty() {
                cfg.name = m.provider_name;
            }
            if !m.base_url.is_empty() {
                cfg.base_url = m.base_url;
            }
            if !m.api_key.is_empty() {
                cfg.api_key = m.api_key;
            }
            if !m.model_id.is_empty() {
                cfg.model = m.model_id;
            }
            cfg.vision = m.vision;
            cfg.audio = m.audio;
            if m.max_output.is_some() {
                cfg.max_tokens = m.max_output;
            }
            if let Some(budget) = m.context_budget {
                if budget > 0 {
                    cfg.context_budget_tokens = budget;
                }
            }
        }

        let info = SubagentInfo {
            id: id.clone(),
            name,
            task: task.clone(),
            status: ST_RUNNING.to_string(),
            chat_file: format!("{id}.jsonl"),
            created_at: now_rfc3339(),
            finished_at: None,
            result: None,
            error: None,
            rounds: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            messages: 0,
            // сессия главной модели, запустившая суб-агента: дерево в сайдбаре
            parent_session: parent
                .session_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned()),
        };
        let entry = Arc::new(Entry {
            info: Mutex::new(info.clone()),
            stop: cfg.stop.clone(),
            notify: Arc::new(tokio::sync::Notify::new()),
            inbox: Mutex::new(Vec::new()),
            cfg: Mutex::new(Some(cfg.clone())),
        });
        {
            let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(id.clone(), entry.clone());
        }
        self.persist();
        self.emit("spawned", &info);

        // Прогрев self-test: headless chrome поднимается заранее, пока суб-агент
        // ещё не начал раунды, — первый вызов self_test_browser не ждёт запуска
        // (раньше каждый суб-агент тратил время на «браузер не запущен»).
        if tools::is_allowed(&cfg.allowed_tools, "self_test_browser") {
            let out = cfg.temp_dir.clone();
            tokio::spawn(async move {
                crate::shell_bridge::self_test_warm(out).await;
            });
        }

        let hub = self.clone();
        tokio::spawn(async move {
            hub_run(hub, entry, cfg, Some(task)).await;
        });
        Ok(info)
    }

    /// Карточки всех суб-агентов (свежие сверху).
    pub fn list(&self) -> Vec<SubagentInfo> {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut items: Vec<SubagentInfo> = map
            .values()
            .filter_map(|e| e.info.lock().ok().map(|i| i.clone()))
            .collect();
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        items
    }

    pub fn get(&self, id: &str) -> Option<SubagentInfo> {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.get(id)
            .and_then(|e| e.info.lock().ok().map(|i| i.clone()))
    }

    fn entry(&self, id: &str) -> Result<Arc<Entry>> {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.get(id)
            .cloned()
            .ok_or_else(|| anyhow!("суб-агент «{id}» не найден; список — subagent_status"))
    }

    /// Сообщение от главной модели суб-агенту: ляжет в его очередь и будет
    /// принято перед следующим раундом (общение между ними).
    pub fn send(&self, id: &str, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Err(anyhow!("пустое сообщение"));
        }
        let entry = self.entry(id)?;
        {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            if info.status != ST_RUNNING {
                return Err(anyhow!(
                    "суб-агент «{id}» уже не исполняется (статус: {})",
                    info.status
                ));
            }
        }
        entry
            .inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(text.to_string());
        Ok(())
    }

    /// Сообщение GUI суб-агенту: исполняющемуся — в очередь (inbox), завершившемуся
    /// — возобновить цикл с этим сообщением (resume). Возврат: true — цикл
    /// возобновлён, false — сообщение легло в очередь работающего.
    pub async fn send_or_resume(self: &Arc<Self>, id: &str, text: &str) -> Result<bool> {
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err(anyhow!("пустое сообщение"));
        }
        let entry = self.entry(id)?;
        let running = {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            info.status == ST_RUNNING
        };
        if running {
            self.send(id, &text)?;
            return Ok(false);
        }
        let cfg = entry
            .cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| {
                anyhow!("суб-агент «{id}»: конфиг потерян — возобновление невозможно")
            })?;
        let mut cfg = cfg;
        // старый «стоп» не переносится: возобновлённый цикл стартует чистым
        entry.stop.reset();
        cfg.stop = entry.stop.clone();
        {
            let mut i = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            i.status = ST_RUNNING.to_string();
            i.finished_at = None;
            i.error = None;
        }
        // сообщение пользователя ложится в чат суб-агента и становится входом
        let path = {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            self.dir.join(&info.chat_file)
        };
        let mut session = Session::load(path)?;
        session.push(json!({
            "role": "user",
            "content": format!("[Сообщение от пользователя] {text}")
        }))?;
        drop(session);
        self.persist();
        let live = entry.info.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.emit("updated", &live);
        let hub = self.clone();
        tokio::spawn(async move {
            hub_run(hub, entry, cfg, None).await;
        });
        Ok(true)
    }

    /// Чат суб-агента как обычный таймлайн GUI: карточка + блоки (то же, что
    /// loadSession у сессии главной модели). `data_dir` — корень данных проекта.
    pub fn open(&self, id: &str, data_dir: &Path) -> Result<Value> {
        let entry = self.entry(id)?;
        let info = entry.info.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let path = self.dir.join(&info.chat_file);
        let session = Session::load(path)?;
        Ok(json!({
            "info": info,
            "blocks": crate::session::timeline_blocks(&session.messages, data_dir),
        }))
    }

    /// Чат суб-агента текстом (для модели): user/assistant/tool по строкам.
    /// `tail` — последние N строк; None — весь чат (каждая реплика с потолком).
    pub fn chat(&self, id: &str, tail: Option<usize>) -> Result<String> {
        let entry = self.entry(id)?;
        let path = {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            self.dir.join(&info.chat_file)
        };
        let session = Session::load(path)?;
        Ok(chat_lines(&session.messages, tail)
            .iter()
            .map(|l| l["text"].as_str().unwrap_or("").to_string())
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// Чат суб-агента структурами (для GUI): реплики с типом, карточки рисуются
    /// как в чате. Тот же `tail`, что у текстового варианта.
    pub fn chat_json(&self, id: &str, tail: Option<usize>) -> Result<Value> {
        let entry = self.entry(id)?;
        let path = {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            self.dir.join(&info.chat_file)
        };
        let session = Session::load(path)?;
        Ok(json!({ "id": id, "lines": chat_lines(&session.messages, tail) }))
    }

    /// Статус+итог текстом: один суб-агент или весь список — для инструмента
    /// `subagent_status` (отслеживание всего основной моделью). Список
    /// заканчивается строкой настроек: модель видит, под какими правилами работает.
    pub fn status_text(&self, id: Option<&str>) -> String {
        match id {
            Some(id) => match self.get(id) {
                Some(i) => one_line(&i, true),
                None => format!("ERROR: суб-агент «{id}» не найден"),
            },
            None => {
                let items = self.list();
                let mut out = if items.is_empty() {
                    "Суб-агентов нет. Запусти: spawn_subagent(task)".to_string()
                } else {
                    let mut out = format!("Суб-агентов: {}\n", items.len());
                    for i in &items {
                        out.push_str(&one_line(i, false));
                        out.push('\n');
                    }
                    out
                };
                out.push_str(&self.opts_line());
                out.trim_end().to_string()
            }
        }
    }

    /// Строка настроек для `subagent_status`: лимит, уровень рассуждений, модель.
    fn opts_line(&self) -> String {
        let o = self.opts.lock().unwrap_or_else(|e| e.into_inner());
        format!(
            "\nНастройки: максимум одновременных — {}; уровень рассуждений — {}; модель — {}.",
            o.max_concurrent,
            o.reasoning_effort.as_deref().unwrap_or("как у основной"),
            match &o.model {
                Some(m) => format!("{} (провайдер «{}»)", m.model_id, m.provider_name),
                None => "та же, что в чате".to_string(),
            }
        )
    }

    /// Дождаться итога: готовый статус — сразу, иначе сон до уведомления или
    /// таймаута. Возврат — текст для модели (статус + итог/ошибка/прогресс).
    ///
    /// `stop` — стоп-флаг хода главной модели: пока wait висит, «стоп» из GUI
    /// иначе не виден (цикл agent.rs проверяет флаг только между инструментами).
    /// При остановке суб-агент гасится тем же флагом, а wait возвращает управление.
    pub async fn wait(
        &self,
        id: &str,
        timeout: Option<Duration>,
        stop: Option<&crate::cancel::StopRef>,
    ) -> Result<String> {
        let entry = self.entry(id)?;
        let deadline = timeout.map(|t| Instant::now() + t);
        loop {
            if let Some(s) = stop {
                if s.stopped() {
                    // «стоп» главного хода: гасим и суб-агента, возвращаем ход
                    entry.stop.stop();
                    let info = entry.info.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    return Ok(format!(
                        "остановлено по запросу: суб-агент «{id}» тоже останавливается \
                         (статус был: {}). Инструменты недоступны — подведи итог.",
                        info.status
                    ));
                }
            }
            {
                let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
                if info.status != ST_RUNNING {
                    return Ok(one_line(&info, true));
                }
            }
            let slept = match deadline {
                Some(dl) => {
                    let left = dl.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
                        return Ok(format!(
                            "TIMEOUT: суб-агент «{id}» ещё исполняется (раундов: {}). \
                             Проверь позже: subagent_status(id='{id}'); чат — subagent_chat.",
                            info.rounds
                        ));
                    }
                    left
                }
                None => Duration::from_millis(250),
            };
            // сон с просыпом на смену статуса; без таймаута — порция 250 мс,
            // иначе wait без deadline висел бы до конца хода
            let _ = tokio::time::timeout(
                slept.min(Duration::from_millis(250)),
                entry.notify.notified(),
            )
            .await;
        }
    }

    /// Остановить суб-агента: цикл заметит флаг на ближайшем шаге.
    pub fn stop(&self, id: &str) -> Result<bool> {
        let entry = self.entry(id)?;
        let running = {
            let info = entry.info.lock().unwrap_or_else(|e| e.into_inner());
            info.status == ST_RUNNING
        };
        if !running {
            return Ok(false);
        }
        entry.stop.stop();
        Ok(true)
    }

    /// Диспетчер инструментов `subagent_*` из цикла главной модели (agent.rs).
    pub async fn call_tool(
        self: &Arc<Self>,
        parent: &Config,
        name: &str,
        args: &Value,
    ) -> ToolOutcome {
        let arg = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let outcome = match name {
            "spawn_subagent" => match self.spawn(
                parent,
                arg("task"),
                Some(arg("name")).filter(|n| !n.is_empty()),
            ) {
                Ok(info) => format!(
                    "Суб-агент запущен: id={} имя «{}».\n\
                     Он работает в фоне. Отслеживание: subagent_status(id='{id}'); \
                     итог — subagent_wait(id='{id}', timeout_s=…). Чат — subagent_chat(id='{id}').",
                    info.id,
                    info.name,
                    id = info.id
                ),
                Err(e) => format!("ERROR: {e:#}"),
            },
            "subagent_status" => {
                let id = arg("id");
                self.status_text(if id.is_empty() { None } else { Some(&id) })
            }
            "subagent_chat" => {
                let id = arg("id");
                if id.is_empty() {
                    "ERROR: укажи id суб-агента".to_string()
                } else {
                    let tail = args.get("tail").and_then(Value::as_u64).map(|v| v as usize);
                    match self.chat(&id, tail) {
                        Ok(text) => {
                            if text.trim().is_empty() {
                                format!("Чат суб-агента «{id}» пуст (реплик ещё не было).")
                            } else {
                                text
                            }
                        }
                        Err(e) => format!("ERROR: {e:#}"),
                    }
                }
            }
            "subagent_send" => {
                let id = arg("id");
                let msg = arg("message");
                if id.is_empty() || msg.is_empty() {
                    "ERROR: нужны id и message".to_string()
                } else {
                    match self.send(&id, &msg) {
                        Ok(()) => format!(
                            "Сообщение доставлено суб-агенту «{id}»: он примет его перед \
                            следующим раундом."
                        ),
                        Err(e) => format!("ERROR: {e:#}"),
                    }
                }
            }
            "subagent_wait" => {
                let id = arg("id");
                if id.is_empty() {
                    "ERROR: укажи id суб-агента".to_string()
                } else {
                    let timeout_s = args.get("timeout_s").and_then(Value::as_u64);
                    let dur = timeout_s.map(|s| Duration::from_secs(s.max(1)));
                    match self.wait(&id, dur, Some(&parent.stop)).await {
                        Ok(text) => text,
                        Err(e) => format!("ERROR: {e:#}"),
                    }
                }
            }
            "subagent_stop" => {
                let id = arg("id");
                match self.stop(&id) {
                    Ok(true) => format!("Суб-агент «{id}» останавливается."),
                    Ok(false) => format!("Суб-агент «{id}» уже не исполняется."),
                    Err(e) => format!("ERROR: {e:#}"),
                }
            }
            _ => format!("ERROR: неизвестный инструмент суб-агентов «{name}»"),
        };
        ToolOutcome {
            text: outcome,
            truncated: false,
        }
    }
}

/// Цикл суб-агента: упрощённый вариант agent::run_turn — без скилов, сжатия и
/// вопросов пользователю; зато с очередью входящих от главной модели.
/// `initial` — задача при первом запуске; при возобновлении (resume) — None,
/// а входом служит сообщение пользователя, уже записанное в чат.
async fn hub_run(hub: Arc<SubagentHub>, entry: Arc<Entry>, cfg: Config, initial: Option<String>) {
    let mut session = match Session::load(cfg.session_path.clone()) {
        Ok(s) => s,
        Err(e) => {
            finish(
                &hub,
                &entry,
                &cfg,
                ST_FAILED,
                String::new(),
                Some(format!("не удалось открыть сессию суб-агента: {e:#}")),
            );
            return;
        }
    };
    // задача — первое сообщение: суб-агент «проснулся» с ней
    let task = match initial {
        Some(t) => {
            let _ = session.push(json!({
                "role": "user",
                "content": format!("[Задача от главной модели]\n{t}")
            }));
            t
        }
        None => entry
            .info
            .lock()
            .map(|i| i.task.clone())
            .unwrap_or_default(),
    };

    let system = subagent_system(&cfg, &task);
    let cap = cfg.max_tool_rounds.max(1);
    let mut guard = crate::loopguard::LoopGuard::new(cfg.loop_repeats);
    let mut prompt_tokens = 0usize;
    let mut completion_tokens = 0usize;
    let session_id = cfg
        .session_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());

    let mut status = ST_DONE.to_string();
    let mut result = String::new();
    let mut error: Option<String> = None;

    for round in 1..=cap {
        if entry.stop.stopped() {
            status = ST_STOPPED.to_string();
            result = "остановлен главной моделью (subagent_stop)".into();
            break;
        }
        // входящие от главной модели: перед каждым раундом
        let inbox: Vec<String> = {
            let mut q = entry.inbox.lock().unwrap_or_else(|e| e.into_inner());
            q.drain(..).collect()
        };
        for msg in inbox {
            if session
                .push(json!({
                    "role": "user",
                    "content": format!("[Сообщение от главной модели] {msg}")
                }))
                .is_err()
            {
                error = Some("запись чата суб-агента не удалась".into());
            }
        }

        let history =
            crate::session::context_messages(&session.messages, cfg.context_budget_tokens, None);
        let res = match chat_stream_opts(&cfg, &system, &history, &mut |_| {}, true).await {
            Ok(r) => r,
            Err(e) => {
                status = ST_FAILED.to_string();
                error = Some(format!("{e:#}"));
                break;
            }
        };
        prompt_tokens += res.usage.prompt_tokens;
        completion_tokens += res.usage.completion_tokens;
        // карточка в реестре: живой прогресс виден через subagent_status и GUI
        update_info(&entry, |i| {
            i.rounds = round;
            i.prompt_tokens = prompt_tokens;
            i.completion_tokens = completion_tokens;
            i.messages = session.messages.len();
        });
        hub.persist();
        let live = entry.info.lock().unwrap_or_else(|e| e.into_inner()).clone();
        hub.emit("updated", &live);

        let mut msg = json!({ "role": "assistant", "content": res.text });
        if !res.tool_calls.is_empty() {
            let calls: Vec<Value> = res
                .tool_calls
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "type": "function",
                        "function": { "name": c.name, "arguments": c.arguments }
                    })
                })
                .collect();
            msg["tool_calls"] = json!(calls);
        }
        if session.push(msg).is_err() {
            status = ST_FAILED.to_string();
            error = Some("запись чата суб-агента не удалась".into());
            break;
        }

        if res.tool_calls.is_empty() {
            result = res.text;
            break;
        }

        let mut interrupted = false;
        for call in &res.tool_calls {
            if entry.stop.stopped() {
                status = ST_STOPPED.to_string();
                result = "остановлен главной моделью (subagent_stop)".into();
                interrupted = true;
                break;
            }
            let call_started = Instant::now();
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
            let outcome = if !tools::is_allowed(&cfg.allowed_tools, &call.name) {
                ToolOutcome {
                    text: format!("ERROR: инструмент «{}» не разрешён суб-агенту", call.name),
                    truncated: false,
                }
            } else {
                // Policy engine (этап 6): единая точка решения и для суб-агентов.
                // Реестр подтверждений наследуется от родителя (Arc внутри),
                // поэтому GUI отвечает по глобальному id; событие уходит через хаб.
                let verdict = crate::policy::decide(
                    &call.name,
                    &args,
                    &cfg.workspace,
                    &cfg.policy,
                    cfg.approval_mode,
                );
                // Как в agent.rs: фулл-доступ — выход разрешён, внешняя
                // запись/чтение — после карточки или запомненного правила.
                let mut escape = cfg.approval_mode == crate::policy::ApprovalMode::Full;
                let audit = crate::audit::AuditLog::near(&cfg.session_path);
                crate::audit::set_session_audit(audit.clone());
                let subagent_id = entry.info.lock().map(|i| i.id.clone()).unwrap_or_default();
                let actor = format!("subagent:{subagent_id}");
                let target = crate::audit::target_of(&call.name, &args);
                let denied: Option<String> = match verdict {
                    crate::policy::Verdict::Deny { reason } => {
                        audit.policy_decision(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            &args,
                            "deny",
                            &reason,
                        );
                        Some(reason)
                    }
                    crate::policy::Verdict::Ask { reason } => {
                        // Запомненное правило или `computer_auto_approve` — без карточки.
                        if crate::approval::auto_allowed(&cfg, &call.name, &args) {
                            escape = true;
                            audit.policy_decision(
                                &actor,
                                &call.name,
                                target.as_deref(),
                                &args,
                                "allow",
                                "auto-allow: запомненное правило или computer_auto_approve",
                            );
                            None
                        } else {
                            audit.policy_decision(
                                &actor,
                                &call.name,
                                target.as_deref(),
                                &args,
                                "ask",
                                &reason,
                            );
                            let (aid, rx) = cfg.approval.register(&call.name, &args);
                            audit.approval_request(&actor, &call.name, &aid, &args, &reason);
                            hub.emit_approval(&aid, &call.name, &args, &reason, &subagent_id);
                            if cfg.responder == crate::ask::Responder::Stdin {
                                let allow =
                                    crate::approval::confirm_stdin(&call.name, &args, &reason)
                                        .await;
                                cfg.approval.answer(&aid, allow);
                            }
                            match crate::approval::wait(&cfg, rx).await {
                                crate::approval::Decision::Approved => {
                                    escape = true;
                                    audit.approval_result(
                                        &actor, &call.name, &aid, "approved", "",
                                    );
                                    None
                                }
                                crate::approval::Decision::Rejected { reason } => {
                                    audit.approval_result(
                                        &actor,
                                        &call.name,
                                        &aid,
                                        "rejected",
                                        &reason,
                                    );
                                    Some(reason)
                                }
                            }
                        }
                    }
                    crate::policy::Verdict::Allow => {
                        audit.policy_decision(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            &args,
                            "allow",
                            "",
                        );
                        None
                    }
                };
                if let Some(reason) = denied {
                    ToolOutcome {
                        text: format!("ERROR: DENIED: {reason}"),
                        truncated: false,
                    }
                } else {
                    // Этап 7: те же operational-события, actor — суб-агент.
                    let is_exec = matches!(call.name.as_str(), "exec" | "bg_exec");
                    let is_write = matches!(
                        call.name.as_str(),
                        "write_file" | "edit_file" | "restore_file"
                    );
                    if is_exec {
                        audit.exec_start(&actor, &call.name, target.as_deref());
                    }
                    let outcome = match tools::execute_in_out_session(
                        &cfg.workspace,
                        &cfg.temp_dir,
                        &cfg.media_dir,
                        "temp",
                        &call.name,
                        &args,
                        &cfg.stt,
                        &cfg.web,
                        session_id.as_deref(),
                        // Этап 3: у суб-агента свой флаг остановки (entry.stop).
                        Some(&entry.stop),
                        escape,
                    )
                    .await
                    {
                        Ok(v) => v,
                        Err(e) => ToolOutcome {
                            text: format!("ERROR: {e:#}"),
                            truncated: false,
                        },
                    };
                    let op_ok = !outcome.text.starts_with("ERROR:");
                    if is_exec {
                        audit.exec_end(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            op_ok,
                            call_started.elapsed().as_millis(),
                        );
                    } else if is_write {
                        audit.file_write(&actor, &call.name, target.as_deref(), op_ok);
                    }
                    outcome
                }
            };
            let out = outcome.text;
            let ok = !out.starts_with("ERROR:");
            let _ = session.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": out
            }));
            let _ = session.push(crate::session::tool_call_line(
                &call.name,
                args.clone(),
                ok,
                0,
                outcome.truncated,
                None,
            ));
            if matches!(
                guard.see(&call.name, &args, &out),
                crate::loopguard::Verdict::Loop
            ) {
                status = ST_STOPPED.to_string();
                result = "остановлен: цикл — тот же вызов повторяется с тем же результатом".into();
                interrupted = true;
                break;
            }
        }
        update_info(&entry, |i| {
            i.messages = session.messages.len();
        });
        if interrupted {
            break;
        }
        if round >= cap {
            // лимит раундов: итог — последний ответ без инструментов
            status = ST_DONE.to_string();
            result = session
                .messages
                .iter()
                .rev()
                .find(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
                .map(|m| text_of(m.get("content")))
                .unwrap_or_default();
            break;
        }
    }

    if error.is_none() && status == ST_DONE && result.trim().is_empty() {
        status = ST_FAILED.to_string();
        error = Some("суб-агент закончил без ответа".into());
    }
    // Суб-агент закончил: снять флаг «Moh управляет компьютером», если поднимал.
    crate::computer_control::end(Some("subagent_done"));
    finish(&hub, &entry, &cfg, &status, result, error);
}

/// Финализация: карточка, registry.json, событие GUI, пробуждение wait'еров.
fn finish(
    hub: &Arc<SubagentHub>,
    entry: &Arc<Entry>,
    cfg: &Config,
    status: &str,
    result: String,
    error: Option<String>,
) {
    update_info(entry, |i| {
        i.status = status.to_string();
        if status == ST_DONE {
            i.result = Some(result);
        }
        if let Some(e) = error {
            i.error = Some(e);
        }
        i.finished_at = Some(now_rfc3339());
    });
    hub.persist();
    let info = entry.info.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let event = match status {
        ST_DONE => "done",
        ST_STOPPED => "stopped",
        _ => "failed",
    };
    hub.emit(event, &info);
    entry.notify.notify_waiters();
    // Завершивший суб-агент не оставляет headless chrome висеть: если он имел
    // инструмент self_test_browser — гасим браузер. Следующий вызов поднимет
    // его сам (run() стартует при первом использовании).
    if tools::is_allowed(&cfg.allowed_tools, "self_test_browser") {
        let out = cfg.temp_dir.clone();
        tokio::spawn(async move {
            crate::shell_bridge::self_test_close(out).await;
        });
    }
}

fn update_info(entry: &Arc<Entry>, f: impl FnOnce(&mut SubagentInfo)) {
    if let Ok(mut i) = entry.info.lock() {
        f(&mut i);
    }
}

/// Системный промпт суб-агента: своя роль, задача, правила приёма сообщений.
fn subagent_system(parent: &Config, task: &str) -> String {
    let tools_line = {
        let allowed = tools::allowed_names(&parent.allowed_tools);
        if allowed.is_empty() {
            "Инструменты: нет (работай текстом).".to_string()
        } else {
            format!("Доступные инструменты: {}.", allowed.join(", "))
        }
    };
    format!(
        "Ты — САБ-АГЕНТ (subagent) системы Moh. Ты работаешь над одной задачей \
         главной модели и отчитываешься итогом.\n\n\
         Задача:\n{task}\n\n\
         {tools_line}\n\n\
         Rules:\n\
         - Выполняй задачу сам, не задавай вопросов: данных нет — используй разумное \
         допущение и отметь его в итоге.\n\
         - Отвечай на языке задачи. В конце дай чёткий итог: что сделано, где результат \
         (файлы, команды), что не получилось.\n\
         - Если придёт «[Сообщение от главной модели]» — учти его в следующей части работы.\n\
         - Работай в воркспейсе {root}; пути относительные.",
        root = parent.workspace.display(),
    )
}

/// Одна строка про суб-агента: статус, прогресс, итог (обрезанный).
fn one_line(i: &SubagentInfo, full: bool) -> String {
    let mut s = format!(
        "[{}] «{}» — {} (раундов: {}, сообщений: {})",
        i.status, i.name, i.id, i.rounds, i.messages
    );
    if let Some(res) = &i.result {
        let cap = if full { 2000 } else { 160 };
        let brief: String = res.chars().take(cap).collect();
        s.push_str(&format!("\n  итог: {}", brief.replace('\n', " ")));
    }
    if let Some(e) = &i.error {
        s.push_str(&format!("\n  ошибка: {}", e.replace('\n', " ")));
    }
    s
}

/// Чат суб-агента в текст для модели: обёртка над [`chat_lines`] — юнит-тесты
/// проверяют формат; модельный путь идёт через `SubagentHub::chat`.
#[cfg(test)]
fn render_chat(messages: &[Value], tail: Option<usize>) -> String {
    chat_lines(messages, tail)
        .iter()
        .map(|l| l["text"].as_str().unwrap_or("").to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Структурированные строки чата для GUI: `kind` — user/assistant/tool/toolcall.
fn chat_lines(messages: &[Value], tail: Option<usize>) -> Vec<Value> {
    let mut lines: Vec<Value> = Vec::new();
    for m in messages {
        if crate::session::is_service(m) {
            if m.get("type").and_then(Value::as_str) == Some("tool_call") {
                let name = m.get("name").and_then(Value::as_str).unwrap_or("?");
                let ok = m.get("ok").and_then(Value::as_bool).unwrap_or(false);
                lines.push(json!({
                    "kind": "toolcall",
                    "name": name,
                    "ok": ok,
                    "text": format!("инструмент {name} {}", if ok { "✓" } else { "✗" })
                }));
            }
            continue;
        }
        match m.get("role").and_then(Value::as_str) {
            Some("user") => {
                let text = text_of(m.get("content"));
                if !text.trim().is_empty() {
                    lines.push(json!({"kind": "user", "text": clip(&text, 4000)}));
                }
            }
            Some("assistant") => {
                let text = text_of(m.get("content"));
                if !text.trim().is_empty() {
                    lines.push(json!({"kind": "assistant", "text": clip(&text, 4000)}));
                }
            }
            Some("tool") => {
                let text = text_of(m.get("content"));
                lines.push(json!({"kind": "tool", "text": clip(&text, 800)}));
            }
            _ => {}
        }
    }
    if let Some(n) = tail {
        let n = n.max(1);
        if lines.len() > n {
            let head = json!({"kind": "head", "text": format!("(показаны последние {n} строк из {})", lines.len())});
            let mut out = vec![head];
            out.extend(lines[lines.len() - n..].iter().cloned());
            return out;
        }
    }
    lines
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("sub-tmp")
            .join(format!("{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn chat_render_skips_service_and_keeps_replies() {
        let msgs = vec![
            json!({"type":"meta","model":"m"}),
            json!({"role":"user","content":"[Задача от главной модели]\nсделай X"}),
            json!({"role":"assistant","content":"готово, X сделан"}),
            json!({"type":"tool_call","name":"read_file","ok":true}),
            json!({"role":"tool","tool_call_id":"c1","content":"вывод"}),
        ];
        let text = render_chat(&msgs, None);
        assert!(text.contains("[Задача от главной модели]"));
        assert!(text.contains("готово, X сделан"));
        assert!(text.contains("инструмент read_file ✓"));
        assert!(text.contains("вывод"));
        assert!(!text.contains("meta"));
        let lines = chat_lines(&msgs, None);
        assert_eq!(lines[0]["kind"], json!("user"));
        assert_eq!(lines[2]["kind"], json!("toolcall"));
    }

    #[test]
    fn tail_keeps_last_lines_only() {
        let msgs: Vec<Value> = (0..10)
            .map(|i| json!({"role":"assistant","content":format!("реплика {i}")}))
            .collect();
        let text = render_chat(&msgs, Some(3));
        assert!(text.contains("показаны последние 3"));
        assert!(text.contains("реплика 9"));
        assert!(!text.contains("реплика 6"));
    }

    #[test]
    fn registry_reload_marks_running_as_failed() {
        let dir = scratch("registry");
        std::fs::write(
            dir.join("registry.json"),
            r#"{"subagents":[{"id":"sub-x","name":"x","task":"t","status":"running",
                "chat_file":"sub-x.jsonl","created_at":"2026-01-01T00:00:00+04:00",
                "finished_at":null,"result":null,"error":null,"rounds":1,
                "prompt_tokens":0,"completion_tokens":0,"messages":2}]}"#,
        )
        .unwrap();
        let hub = SubagentHub::new(dir.clone());
        let items = hub.list();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, ST_FAILED);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn status_text_shows_settings_line() {
        let dir = scratch("opts-line");
        let hub = SubagentHub::new(dir.clone());
        // дефолт: 3 одновременных, рассуждения как у основной, модель та же
        assert_eq!(hub.opts().max_concurrent, 3);
        let text = hub.status_text(None);
        assert!(text.contains("максимум одновременных — 3"), "{text}");
        assert!(
            text.contains("уровень рассуждений — как у основной"),
            "{text}"
        );
        assert!(text.contains("модель — та же, что в чате"), "{text}");
        // применённые настройки видны основной модели через subagent_status
        hub.set_opts(SubagentOpts {
            max_concurrent: 5,
            reasoning_effort: Some("high".to_string()),
            model: Some(SubagentModel {
                provider_name: "Провайдер X".into(),
                base_url: "http://x.invalid/v1".into(),
                api_key: "k".into(),
                model_id: "mdl".into(),
                vision: false,
                audio: false,
                max_output: None,
                context_budget: None,
            }),
        });
        let text = hub.status_text(None);
        assert!(text.contains("максимум одновременных — 5"), "{text}");
        assert!(text.contains("уровень рассуждений — high"), "{text}");
        assert!(text.contains("mdl (провайдер «Провайдер X»)"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
