//! Глобальный Todo: SQLite `todo.db` рядом с exe (`<exe>/data/todo.db`).
//! Задачи не привязаны к активному workspace: ссылка на проект — `workspace_path`.
//!
//! Семантика (задача 41226):
//! - `todo_start`: глобальный лимит `max_concurrent_tasks` (из config.json);
//!   есть слот → новая сессия в workspace проекта (через зарегистрированный
//!   «starter» оболочки), нет → в очередь (`queue_position = max+1`).
//! - `todo_stop`: обратно в `todo`, прогресс сброшен, автозапуск НЕ происходит.
//! - `todo_complete`: `done` + автозапуск следующей: при включённом
//!   «автовыполнении» (`config.json: auto_run_tasks`) — из всего списка
//!   (`next_todo`: pinned → приоритет → время), иначе из очереди (мин. queue_position).
//! - `set_pinned`: «вне очереди» — перетащенную в верх задачу запускают первой.
//!
//! Все мутации шлют события GUI через `crate::events` (`task_updated`,
//! `queue_updated`, `plan_updated`, `task_started`).

use crate::appcfg;
use crate::events;
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub const DDL: &str = "
CREATE TABLE IF NOT EXISTS task_types (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  description TEXT,
  prompt TEXT,
  workspace_path TEXT,
  task_type_id INTEGER REFERENCES task_types(id),
  model_id TEXT,
  status TEXT NOT NULL DEFAULT 'todo',
  priority TEXT DEFAULT 'normal',
  session_id TEXT,
  queued_at TEXT,
  queue_position INTEGER,
  pinned INTEGER NOT NULL DEFAULT 0,
  pinned_at TEXT,
  current_stage TEXT,
  plan_progress TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  started_at TEXT,
  finished_at TEXT
);
CREATE TABLE IF NOT EXISTS secretary_messages (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  role TEXT NOT NULL,
  content TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS session_plans (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id TEXT NOT NULL,
  title TEXT NOT NULL,
  created_at TEXT,
  updated_at TEXT
);
CREATE TABLE IF NOT EXISTS plan_steps (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_id INTEGER NOT NULL REFERENCES session_plans(id),
  position INTEGER NOT NULL,
  title TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  note TEXT,
  started_at TEXT,
  finished_at TEXT
);
";

static DB: OnceLock<Mutex<Connection>> = OnceLock::new();

/// Стартер: оболочка (Tauri) регистрирует функцию, которая для task_id создаёт
/// новую сессию в workspace проекта и возвращает session_id. Синхронная часть
/// (создание файла сессии) выполняется здесь; сам ход агент запускает фоном.
type Starter = dyn Fn(i64) -> Result<String, String> + Send + Sync + 'static;
static STARTER: OnceLock<Box<Starter>> = OnceLock::new();

/// Хук «создать проект на лету»: задача без workspace_path при запуске получает
/// проект в папке по умолчанию (оболочка), путь записывается в задачу.
type ProjectEnsure = dyn Fn(&Task) -> anyhow::Result<()> + Send + Sync + 'static;
static PROJECT_ENSURE: OnceLock<Box<ProjectEnsure>> = OnceLock::new();

pub fn set_project_ensure(f: Box<ProjectEnsure>) {
    let _ = PROJECT_ENSURE.set(f);
}

/// Задачи под проактивным наблюдением (инструмент секретаря `task_watch`):
/// оболочка шлёт уведомление на каждый апдейт шага/статуса по ним.
static WATCHED: OnceLock<Mutex<std::collections::HashSet<i64>>> = OnceLock::new();

pub fn watch_add(id: i64) {
    WATCHED
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id);
}

pub fn watch_list() -> Vec<i64> {
    WATCHED
        .get()
        .map(|m| {
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

pub fn watch_clear() {
    if let Some(m) = WATCHED.get() {
        m.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

pub fn set_starter(f: Box<Starter>) {
    STARTER.set(f).ok();
}

pub fn init(db_path: &Path) -> anyhow::Result<()> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path)?;
    conn.execute_batch(DDL)?;
    // Миграция старых todo.db: колонки «вне очереди» (pinned/pinned_at)
    let has_pinned: bool = {
        let mut st = conn.prepare("PRAGMA table_info(tasks)")?;
        let names: Vec<String> = st
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .collect();
        names.iter().any(|name| name == "pinned")
    };
    if !has_pinned {
        conn.execute_batch(
            "ALTER TABLE tasks ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0; \
             ALTER TABLE tasks ADD COLUMN pinned_at TEXT;",
        )?;
    }
    // Миграция журнала секретаря: разделён по клиентам (десктоп / мобильный сайт)
    let has_scope: bool = {
        let mut st = conn.prepare("PRAGMA table_info(secretary_messages)")?;
        let names: Vec<String> = st
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .collect();
        names.iter().any(|name| name == "scope")
    };
    if !has_scope {
        conn.execute_batch(
            "ALTER TABLE secretary_messages ADD COLUMN scope TEXT NOT NULL DEFAULT 'desktop';",
        )?;
    }
    // Начальное наполнение справочника типов
    for name in ["Баг", "Доработка", "Новая функция"] {
        conn.execute(
            "INSERT OR IGNORE INTO task_types(name, created_at) VALUES (?1, ?2)",
            params![name, Utc::now().to_rfc3339()],
        )?;
    }
    DB.set(Mutex::new(conn)).ok();
    Ok(())
}

fn conn() -> &'static Mutex<Connection> {
    DB.get()
        .expect("todo.db не инициализирован: вызови db::init при старте")
}

/// Инициализирован ли todo.db: защитные вызовы из bgjobs (этап 10 —
/// source фоновых задач), где db::init к моменту вызова не гарантирован.
pub fn is_ready() -> bool {
    DB.get().is_some()
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub prompt: Option<String>,
    pub workspace_path: Option<String>,
    pub task_type_id: Option<i64>,
    pub model_id: Option<String>,
    pub status: String,
    pub priority: Option<String>,
    pub session_id: Option<String>,
    pub queued_at: Option<String>,
    pub queue_position: Option<i64>,
    /// «вне очереди»: перетащена в верх списка — запускается первой
    pub pinned: bool,
    /// время последнего перетаскивания в верх (сортировка внутри pinned)
    pub pinned_at: Option<String>,
    pub current_stage: Option<String>,
    pub plan_progress: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    /// имя типа для UI (JOIN task_types)
    pub task_type_name: Option<String>,
}

fn map_task(r: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        prompt: r.get(3)?,
        workspace_path: r.get(4)?,
        task_type_id: r.get(5)?,
        model_id: r.get(6)?,
        status: r.get(7)?,
        priority: r.get(8)?,
        session_id: r.get(9)?,
        queued_at: r.get(10)?,
        queue_position: r.get(11)?,
        pinned: r.get::<_, i64>(12)? != 0,
        pinned_at: r.get(13)?,
        current_stage: r.get(14)?,
        plan_progress: r.get(15)?,
        created_at: r.get(16)?,
        updated_at: r.get(17)?,
        started_at: r.get(18)?,
        finished_at: r.get(19)?,
        task_type_name: r.get(20)?,
    })
}

const TASK_SELECT: &str = "SELECT t.id, t.title, t.description, t.prompt, t.workspace_path, \
t.task_type_id, t.model_id, t.status, t.priority, t.session_id, t.queued_at, t.queue_position, \
t.pinned, t.pinned_at, \
t.current_stage, t.plan_progress, t.created_at, t.updated_at, t.started_at, t.finished_at, \
tt.name FROM tasks t LEFT JOIN task_types tt ON tt.id = t.task_type_id";

fn task_type_id(c: &Connection, name: Option<&str>) -> rusqlite::Result<Option<i64>> {
    let Some(n) = name.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let existing: Option<i64> = c
        .query_row(
            "SELECT id FROM task_types WHERE name = ?1",
            params![n],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return Ok(Some(id));
    }
    c.execute(
        "INSERT INTO task_types(name, created_at) VALUES (?1, ?2)",
        params![n, now()],
    )?;
    Ok(Some(c.last_insert_rowid()))
}

pub fn add(
    title: &str,
    description: Option<&str>,
    prompt: Option<&str>,
    workspace_path: Option<&str>,
    task_type: Option<&str>,
    model_id: Option<&str>,
    priority: Option<&str>,
) -> anyhow::Result<Task> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let type_id = task_type_id(&c, task_type)?;
    let ts = now();
    c.execute(
        "INSERT INTO tasks(title, description, prompt, workspace_path, task_type_id, model_id, \
status, priority, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,'todo',?7,?8,?8)",
        params![
            title,
            description,
            prompt,
            workspace_path,
            type_id,
            model_id,
            priority.unwrap_or("normal"),
            ts
        ],
    )?;
    let id = c.last_insert_rowid();
    drop(c);
    emit_task(id);
    Ok(get(id)?.unwrap())
}

pub fn get(id: i64) -> anyhow::Result<Option<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let t = c
        .query_row(
            &format!("{TASK_SELECT} WHERE t.id = ?1"),
            params![id],
            map_task,
        )
        .ok();
    Ok(t)
}

/// Все задачи (опционально фильтр по workspace_path — «Экран проекта»).
pub fn list(workspace_path: Option<&str>) -> anyhow::Result<Vec<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let sql = match workspace_path {
        Some(_) => format!("{TASK_SELECT} WHERE t.workspace_path = ?1 ORDER BY t.id DESC"),
        None => format!("{TASK_SELECT} ORDER BY t.id DESC"),
    };
    let mut st = c.prepare(&sql)?;
    let rows: Vec<Task> = match workspace_path {
        Some(p) => st
            .query_map(params![p], map_task)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
        None => st
            .query_map([], map_task)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
    };
    Ok(rows)
}

#[derive(Debug, Default, Deserialize)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub prompt: Option<Option<String>>,
    pub workspace_path: Option<Option<String>>,
    pub task_type: Option<String>,
    pub model_id: Option<Option<String>>,
    pub priority: Option<String>,
    pub status: Option<String>,
}

/// Задача по session_id (событие plan_updated, уведомления наблюдения).
pub fn by_session(session_id: &str) -> anyhow::Result<Option<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let mut st = c.prepare(&format!(
        "{TASK_SELECT} WHERE t.session_id = ?1 ORDER BY t.id DESC LIMIT 1"
    ))?;
    let mut rows = st.query_map(params![session_id], map_task)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn update(id: i64, patch: &TaskPatch) -> anyhow::Result<Option<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let exists: Option<i64> = c
        .query_row("SELECT 1 FROM tasks WHERE id = ?1", params![id], |r| {
            r.get::<_, i64>(0)
        })
        .ok();
    if exists.is_none() {
        return Ok(None);
    }
    let type_id = patch
        .task_type
        .as_deref()
        .map(|n| task_type_id(&c, Some(n)))
        .transpose()?;
    if let Some(t) = &patch.title {
        c.execute("UPDATE tasks SET title = ?1 WHERE id = ?2", params![t, id])?;
    }
    if let Some(d) = &patch.description {
        c.execute(
            "UPDATE tasks SET description = ?1 WHERE id = ?2",
            params![d, id],
        )?;
    }
    if let Some(p) = &patch.prompt {
        c.execute("UPDATE tasks SET prompt = ?1 WHERE id = ?2", params![p, id])?;
    }
    if let Some(w) = &patch.workspace_path {
        c.execute(
            "UPDATE tasks SET workspace_path = ?1 WHERE id = ?2",
            params![w, id],
        )?;
    }
    if let Some(t) = type_id {
        c.execute(
            "UPDATE tasks SET task_type_id = ?1 WHERE id = ?2",
            params![t, id],
        )?;
    }
    if let Some(m) = &patch.model_id {
        c.execute(
            "UPDATE tasks SET model_id = ?1 WHERE id = ?2",
            params![m, id],
        )?;
    }
    if let Some(p) = &patch.priority {
        c.execute(
            "UPDATE tasks SET priority = ?1 WHERE id = ?2",
            params![p, id],
        )?;
    }
    if let Some(s) = &patch.status {
        // прямая смена статуса из kanban: done фиксирует finished_at
        if s == "done" {
            c.execute(
                "UPDATE tasks SET status='done', finished_at=?1, current_stage=NULL, plan_progress=NULL, \
queued_at=NULL, queue_position=NULL WHERE id=?2",
                params![now(), id],
            )?;
        } else if s == "todo" {
            c.execute(
                "UPDATE tasks SET status='todo', started_at=NULL, session_id=NULL, current_stage=NULL, \
plan_progress=NULL WHERE id=?1",
                params![id],
            )?;
        } else {
            c.execute("UPDATE tasks SET status=?1 WHERE id=?2", params![s, id])?;
        }
    }
    c.execute(
        "UPDATE tasks SET updated_at = ?1 WHERE id = ?2",
        params![now(), id],
    )?;
    drop(c);
    emit_task(id);
    get(id)
}

pub fn delete(id: i64) -> anyhow::Result<bool> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let n = c.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
    drop(c);
    events::emit(
        "queue_updated",
        json!({ "queue": queue_list().unwrap_or_default() }),
    );
    Ok(n > 0)
}

pub fn doing_count() -> anyhow::Result<usize> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let n: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE status='doing'", [], |r| {
        r.get(0)
    })?;
    Ok(n as usize)
}

/// Глобальная очередь: статус todo + queue_position, по позиции.
pub fn queue_list() -> anyhow::Result<Vec<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let mut st = c.prepare(&format!(
        "{TASK_SELECT} WHERE t.status='todo' AND t.queue_position IS NOT NULL \
ORDER BY t.queue_position ASC"
    ))?;
    let rows = st
        .query_map([], map_task)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn emit_task(id: i64) {
    if let Ok(Some(t)) = get(id) {
        events::emit(
            "task_updated",
            json!({
                "task_id": t.id,
                "status": t.status,
                "current_stage": t.current_stage,
                "plan_progress": t.plan_progress,
            }),
        );
    }
}

fn emit_queue() {
    events::emit(
        "queue_updated",
        json!({ "queue": queue_list().unwrap_or_default() }),
    );
}

/// Результат запуска: `started` (с session_id) или `queued` (с позицией).
pub fn start(id: i64) -> anyhow::Result<Value> {
    let max = appcfg::load().max_concurrent_tasks.max(1);
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let task = c
        .query_row(
            &format!("{TASK_SELECT} WHERE t.id = ?1"),
            params![id],
            map_task,
        )
        .ok();
    let Some(mut task) = task else {
        return Err(anyhow::anyhow!("задача не найдена: {id}"));
    };
    if task.status == "doing" {
        return Ok(json!({ "started": true, "session_id": task.session_id, "already": true }));
    }
    let doing: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE status='doing'", [], |r| {
        r.get(0)
    })?;
    if (doing as usize) >= max {
        // нет слота → в глобальную очередь
        let pos: i64 = c
            .query_row(
                "SELECT COALESCE(MAX(queue_position), 0) FROM tasks WHERE status='todo' AND queue_position IS NOT NULL",
                [],
                |r| r.get(0),
            )?;
        c.execute(
            "UPDATE tasks SET status='todo', queued_at=?1, queue_position=?2, updated_at=?3 WHERE id=?4",
            params![now(), pos + 1, now(), id],
        )?;
        drop(c);
        emit_task(id);
        emit_queue();
        return Ok(json!({ "queued": true, "position": pos + 1 }));
    }
    // есть слот: сессия создаётся стартером оболочки (нужен workspace_path)
    drop(c);
    if task.workspace_path.as_deref().unwrap_or("").is_empty() {
        // проекта нет: оболочка могла зарегистрировать хук автосоздания
        if let Some(hook) = PROJECT_ENSURE.get() {
            hook(&task)?;
            task = get(id)?.ok_or_else(|| anyhow::anyhow!("задача не найдена: {id}"))?;
        }
        if task.workspace_path.as_deref().unwrap_or("").is_empty() {
            return Err(anyhow::anyhow!(
                "нельзя запустить: у задачи нет workspace_path (задача должна ссылаться на проект)"
            ));
        }
    }
    let starter = STARTER
        .get()
        .ok_or_else(|| anyhow::anyhow!("стартер сессий не зарегистрирован"))?;
    let session_id = starter(id).map_err(anyhow::Error::msg)?;
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    c.execute(
        "UPDATE tasks SET status='doing', started_at=?1, session_id=?2, queued_at=NULL, \
queue_position=NULL, pinned=0, pinned_at=NULL, updated_at=?1 WHERE id=?3",
        params![now(), session_id, id],
    )?;
    drop(c);
    emit_task(id);
    emit_queue();
    events::emit(
        "task_started",
        json!({
            "task_id": id,
            "session_id": session_id,
            "workspace_path": task.workspace_path,
        }),
    );
    Ok(json!({ "started": true, "session_id": session_id }))
}

pub fn stop(id: i64) -> anyhow::Result<Value> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    // сессия остаётся в истории И привязана к задаче: повторный запуск продолжает
    // тот же чат (история у агента перед глазами), а не заводит новый с нуля;
    // прогресс сброшен; автозапуск не происходит
    let n = c.execute(
        "UPDATE tasks SET status='todo', started_at=NULL, current_stage=NULL, \
plan_progress=NULL, queued_at=NULL, queue_position=NULL, updated_at=?1 WHERE id=?2",
        params![now(), id],
    )?;
    drop(c);
    if n == 0 {
        return Err(anyhow::anyhow!("задача не найдена: {id}"));
    }
    emit_task(id);
    emit_queue();
    Ok(json!({ "stopped": true }))
}

pub fn complete(id: i64) -> anyhow::Result<Value> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let n = c.execute(
        "UPDATE tasks SET status='done', finished_at=?1, current_stage=NULL, plan_progress=NULL, \
queued_at=NULL, queue_position=NULL, pinned=0, pinned_at=NULL, updated_at=?1 WHERE id=?2",
        params![now(), id],
    )?;
    drop(c);
    if n == 0 {
        return Err(anyhow::anyhow!("задача не найдена: {id}"));
    }
    emit_task(id);
    emit_queue();
    // автозапуск следующей: «автовыполнение» — из всего списка (pinned → приоритет
    // → время), иначе старое поведение — из очереди (минимальная queue_position)
    let next = next_candidate()?;
    let mut auto: Option<Value> = None;
    if let Some(nid) = next {
        if let Some(starter) = STARTER.get() {
            match starter(nid) {
                Ok(sid) => {
                    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
                    let ws: Option<String> = c
                        .query_row(
                            "SELECT workspace_path FROM tasks WHERE id=?1",
                            params![nid],
                            |r| r.get(0),
                        )
                        .ok()
                        .flatten();
                    c.execute(
                        "UPDATE tasks SET status='doing', started_at=?1, session_id=?2, queued_at=NULL, \
queue_position=NULL, pinned=0, pinned_at=NULL, updated_at=?1 WHERE id=?3",
                        params![now(), sid, nid],
                    )?;
                    drop(c);
                    emit_task(nid);
                    emit_queue();
                    events::emit(
                        "task_started",
                        json!({ "task_id": nid, "session_id": sid, "workspace_path": ws }),
                    );
                    auto = Some(json!({ "task_id": nid, "session_id": sid }));
                }
                Err(e) => auto = Some(json!({ "task_id": nid, "error": e })),
            }
        }
    }
    Ok(json!({ "completed": true, "auto_started": auto }))
}

fn next_queued() -> anyhow::Result<Option<i64>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let id: Option<i64> = c
        .query_row(
            "SELECT id FROM tasks WHERE status='todo' AND queue_position IS NOT NULL \
ORDER BY queue_position ASC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    Ok(id)
}

/// Запустить следующую (если есть слот): при «автовыполнении» — первая из всего
/// списка (pinned → приоритет → время), иначе — из очереди. Снимает с очереди.
pub fn start_next() -> anyhow::Result<Value> {
    let Some(id) = next_candidate()? else {
        return Ok(json!({ "queued": false, "error": "нет задач для запуска" }));
    };
    let v = start(id)?;
    Ok(json!({ "task_id": id, "result": v }))
}

/// Переставить очередь: ordered_ids — новые позиции 1..N.
pub fn reorder_queue(ordered_ids: &[i64]) -> anyhow::Result<()> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    for (i, id) in ordered_ids.iter().enumerate() {
        c.execute(
            "UPDATE tasks SET queue_position=?1, updated_at=?2 WHERE id=?3 AND status='todo'",
            params![(i + 1) as i64, now(), id],
        )?;
    }
    drop(c);
    emit_queue();
    Ok(())
}

pub fn remove_from_queue(id: i64) -> anyhow::Result<bool> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let n = c.execute(
        "UPDATE tasks SET queued_at=NULL, queue_position=NULL, updated_at=?1 \
WHERE id=?2 AND status='todo'",
        params![now(), id],
    )?;
    drop(c);
    emit_queue();
    Ok(n > 0)
}

/// «Вне очереди»: перетащить задачу в верх списка (UI) — она запускается первой.
/// Повторный вызов `false` снимает метку. Только для задач в статусе `todo`.
pub fn set_pinned(id: i64, pinned: bool) -> anyhow::Result<Option<Task>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let ts = now();
    let n = c.execute(
        "UPDATE tasks SET pinned=?1, pinned_at=?2, updated_at=?3 \
WHERE id=?4 AND status='todo'",
        params![
            pinned as i64,
            if pinned { Some(ts) } else { None::<String> },
            now(),
            id
        ],
    )?;
    drop(c);
    if n == 0 {
        return Ok(None);
    }
    emit_task(id);
    get(id)
}

/// Следующая задача для автозапуска: весь список `todo` — сначала «вне очереди»
/// (свежие перетаскивания в верх — первыми), затем по приоритету (high → normal → low),
/// затем по времени создания. Задачи без проекта пропускаются: их всё равно
/// нельзя запустить (нет workspace_path).
pub fn next_todo() -> anyhow::Result<Option<i64>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let id: Option<i64> = c
        .query_row(
            "SELECT id FROM tasks WHERE status='todo' \
AND workspace_path IS NOT NULL AND workspace_path != '' \
ORDER BY pinned DESC, pinned_at DESC, \
CASE priority WHEN 'high' THEN 0 WHEN 'low' THEN 2 ELSE 1 END, \
created_at ASC, id ASC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    Ok(id)
}

/// Кандидат на запуск: при включённом «автовыполнении» — из всего списка
/// (next_todo), иначе старое поведение — из очереди (мин. queue_position).
fn next_candidate() -> anyhow::Result<Option<i64>> {
    if appcfg::load().auto_run_tasks {
        next_todo()
    } else {
        next_queued()
    }
}

// ── справочник типов ──────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct TaskType {
    pub id: i64,
    pub name: String,
    pub created_at: String,
}

pub fn task_types_list() -> anyhow::Result<Vec<TaskType>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let mut st = c.prepare("SELECT id, name, created_at FROM task_types ORDER BY id")?;
    let rows = st
        .query_map([], |r| {
            Ok(TaskType {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// upsert по имени: есть — ничего (id прежний), нет — вставка.
pub fn task_types_upsert(name: &str) -> anyhow::Result<TaskType> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let id: Option<i64> = c
        .query_row(
            "SELECT id FROM task_types WHERE name=?1",
            params![name],
            |r| r.get(0),
        )
        .ok();
    let id = match id {
        Some(i) => i,
        None => {
            c.execute(
                "INSERT INTO task_types(name, created_at) VALUES (?1, ?2)",
                params![name, now()],
            )?;
            c.last_insert_rowid()
        }
    };
    let t = c.query_row(
        "SELECT id, name, created_at FROM task_types WHERE id=?1",
        params![id],
        |r| {
            Ok(TaskType {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
            })
        },
    )?;
    Ok(t)
}

pub fn task_types_delete(id: i64) -> anyhow::Result<bool> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    // задачи теряют тип, но остаются
    c.execute(
        "UPDATE tasks SET task_type_id=NULL WHERE task_type_id=?1",
        params![id],
    )?;
    let n = c.execute("DELETE FROM task_types WHERE id=?1", params![id])?;
    Ok(n > 0)
}

// ── журнал секретаря ──────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct SecretaryMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub created_at: String,
    /// «desktop» | «mobile» — журнал разделён: у каждого клиента свой секретарь
    pub scope: String,
}

pub fn secretary_append(role: &str, content: &str, scope: &str) -> anyhow::Result<()> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    c.execute(
        "INSERT INTO secretary_messages(role, content, created_at, scope) VALUES (?1,?2,?3,?4)",
        params![role, content, now(), scope],
    )?;
    Ok(())
}

pub fn secretary_list(limit: Option<usize>, scope: &str) -> anyhow::Result<Vec<SecretaryMessage>> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let lim = limit.unwrap_or(200) as i64;
    let mut st = c.prepare(
        "SELECT id, role, content, created_at, scope FROM secretary_messages WHERE scope=?2 ORDER BY id DESC LIMIT ?1",
    )?;
    let mut rows = st
        .query_map(params![lim, scope], |r| {
            Ok(SecretaryMessage {
                id: r.get(0)?,
                role: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
                scope: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.reverse();
    Ok(rows)
}

pub fn secretary_clear(scope: &str) -> anyhow::Result<usize> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let n = c.execute(
        "DELETE FROM secretary_messages WHERE scope=?1",
        params![scope],
    )?;
    Ok(n)
}

// ── план сессии ───────────────────────────────────────────────────

fn plan_for_session(c: &Connection, session_id: &str) -> rusqlite::Result<Option<i64>> {
    Ok(c.query_row(
        "SELECT id FROM session_plans WHERE session_id=?1 ORDER BY id DESC LIMIT 1",
        params![session_id],
        |r| r.get(0),
    )
    .ok())
}

fn emit_plan(c: &Connection, session_id: &str) {
    let Ok(Some(pid)) = plan_for_session(c, session_id) else {
        return;
    };
    let mut st = c
        .prepare(
            "SELECT position, title, status FROM plan_steps WHERE plan_id=?1 ORDER BY position",
        )
        .ok();
    let Some(st) = st.as_mut() else {
        return;
    };
    let steps: Vec<Value> = st
        .query_map(params![pid], |r| {
            Ok(json!({
                "position": r.get::<_, i64>(0)?,
                "title": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?,
            }))
        })
        .and_then(|m| m.collect::<rusqlite::Result<Vec<_>>>())
        .unwrap_or_default();
    let doing = steps.iter().filter(|s| s["status"] == "doing").count();
    let pending = steps.iter().filter(|s| s["status"] == "pending").count();
    let done = steps.iter().filter(|s| s["status"] == "done").count();
    events::emit(
        "plan_updated",
        json!({
            "session_id": session_id,
            "steps": steps,
            "summary": { "doing": doing, "pending": pending, "done": done },
        }),
    );
}

/// Создать/заменить план сессии. Все шаги `pending`.
pub fn plan_set(session_id: &str, title: &str, steps: &[String]) -> anyhow::Result<Value> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = plan_for_session(&c, session_id)? {
        c.execute("DELETE FROM plan_steps WHERE plan_id=?1", params![old])?;
        c.execute("DELETE FROM session_plans WHERE id=?1", params![old])?;
    }
    let ts = now();
    c.execute(
        "INSERT INTO session_plans(session_id, title, created_at, updated_at) VALUES (?1,?2,?3,?3)",
        params![session_id, title, ts],
    )?;
    let pid = c.last_insert_rowid();
    for (i, s) in steps.iter().enumerate() {
        c.execute(
            "INSERT INTO plan_steps(plan_id, position, title, status) VALUES (?1,?2,?3,'pending')",
            params![pid, (i + 1) as i64, s],
        )?;
    }
    emit_plan(&c, session_id);
    Ok(json!({ "plan_id": pid, "steps": steps.len() }))
}

/// Обновить шаг. `doing` → started_at + tasks.current_stage/plan_progress;
/// `done`/`skipped` → finished_at.
pub fn plan_update_step(
    session_id: &str,
    position: i64,
    status: &str,
    note: Option<&str>,
) -> anyhow::Result<Value> {
    if !["pending", "doing", "done", "skipped"].contains(&status) {
        return Err(anyhow::anyhow!(
            "статус шага должен быть pending/doing/done/skipped"
        ));
    }
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let Some(pid) = plan_for_session(&c, session_id)? else {
        return Err(anyhow::anyhow!("план сессии не создан — вызови plan_set"));
    };
    let total: i64 = c.query_row(
        "SELECT COUNT(*) FROM plan_steps WHERE plan_id=?1",
        params![pid],
        |r| r.get(0),
    )?;
    let title: String = c
        .query_row(
            "SELECT title FROM plan_steps WHERE plan_id=?1 AND position=?2",
            params![pid, position],
            |r| r.get(0),
        )
        .map_err(|_| anyhow::anyhow!("нет шага с позицией {position} (план: 1..{total})"))?;
    let ts = now();
    match status {
        "doing" => c.execute(
            "UPDATE plan_steps SET status='doing', started_at=?1, note=COALESCE(?2, note) WHERE plan_id=?3 AND position=?4",
            params![ts, note, pid, position],
        )?,
        "done" | "skipped" => c.execute(
            "UPDATE plan_steps SET status=?1, finished_at=?2, note=COALESCE(?3, note) WHERE plan_id=?4 AND position=?5",
            params![status, ts, note, pid, position],
        )?,
        _ => c.execute(
            "UPDATE plan_steps SET status='pending', started_at=NULL, finished_at=NULL WHERE plan_id=?1 AND position=?2",
            params![pid, position],
        )?,
    };
    // обновить задачу, привязанную к сессии. В прогресс идут и пропущенные шаги:
    // иначе «skipped» (шаг нельзя выполнить — например, селф-тест выключен)
    // навсегда оставляло счётчик висеть на X/Y, а стадия — не закрываться
    let done_count: i64 = c.query_row(
        "SELECT COUNT(*) FROM plan_steps WHERE plan_id=?1 AND status IN ('done','skipped')",
        params![pid],
        |r| r.get(0),
    )?;
    let progress = format!("{done_count}/{total}");
    if status == "doing" {
        c.execute(
            "UPDATE tasks SET current_stage=?1, plan_progress=?2, updated_at=?3 WHERE session_id=?4",
            params![title, progress, ts, session_id],
        )?;
    } else if done_count >= total {
        // все шаги закрыты: стадия больше не нужна — карточка не должна висеть
        // на последнем шаге после завершения работы
        c.execute(
            "UPDATE tasks SET current_stage=NULL, plan_progress=?1, updated_at=?2 WHERE session_id=?3",
            params![progress, ts, session_id],
        )?;
    } else {
        c.execute(
            "UPDATE tasks SET plan_progress=?1, updated_at=?2 WHERE session_id=?3",
            params![progress, ts, session_id],
        )?;
    }
    c.execute(
        "UPDATE session_plans SET updated_at=?1 WHERE id=?2",
        params![ts, pid],
    )?;
    let task_ids: Vec<i64> = c
        .prepare("SELECT id FROM tasks WHERE session_id=?1")
        .and_then(|mut st| {
            st.query_map(params![session_id], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default();
    emit_plan(&c, session_id);
    drop(c);
    for tid in task_ids {
        emit_task(tid);
    }
    Ok(json!({ "updated": true, "position": position, "status": status }))
}

pub fn plan_get(session_id: &str) -> anyhow::Result<Value> {
    let c = conn().lock().unwrap_or_else(|e| e.into_inner());
    let Some(pid) = plan_for_session(&c, session_id)? else {
        return Ok(json!({ "plan": null }));
    };
    let title: String = c.query_row(
        "SELECT title FROM session_plans WHERE id=?1",
        params![pid],
        |r| r.get(0),
    )?;
    let mut st = c.prepare(
        "SELECT position, title, status, note, started_at, finished_at FROM plan_steps \
WHERE plan_id=?1 ORDER BY position",
    )?;
    let steps: Vec<Value> = st
        .query_map(params![pid], |r| {
            Ok(json!({
                "position": r.get::<_, i64>(0)?,
                "title": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?,
                "note": r.get::<_, Option<String>>(3)?,
                "started_at": r.get::<_, Option<String>>(4)?,
                "finished_at": r.get::<_, Option<String>>(5)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({ "plan": { "id": pid, "title": title, "steps": steps } }))
}

// ── диспетчер инструментов агента/секретаря ───────────────────────

/// `todo_*` и `plan_*`. `session_id` — для plan-инструментов (файл сессии).
pub fn exec_tool(name: &str, args: &Value, session_id: Option<&str>) -> anyhow::Result<String> {
    match name {
        "todo_list" => {
            let ws = args.get("workspace_path").and_then(|v| v.as_str());
            let mut tasks = list(ws)?;
            if let Some(st) = args.get("status").and_then(|v| v.as_str()) {
                tasks.retain(|t| t.status == st);
            }
            Ok(json!(tasks).to_string())
        }
        "todo_get" => {
            let id = arg_id(args)?;
            get(id)?
                .map(|t| json!(t).to_string())
                .ok_or_else(|| anyhow::anyhow!("задача не найдена: {id}"))
        }
        "todo_add" => {
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let t = add(
                title,
                args.get("description").and_then(|v| v.as_str()),
                args.get("prompt").and_then(|v| v.as_str()),
                args.get("workspace_path").and_then(|v| v.as_str()),
                args.get("task_type").and_then(|v| v.as_str()),
                args.get("model_id").and_then(|v| v.as_str()),
                args.get("priority").and_then(|v| v.as_str()),
            )?;
            Ok(json!({ "added": t.id }).to_string())
        }
        "todo_update" => {
            let id = arg_id(args)?;
            let patch: TaskPatch = serde_json::from_value(args.clone()).unwrap_or_default();
            update(id, &patch)?
                .map(|t| json!({ "updated": t.id }).to_string())
                .ok_or_else(|| anyhow::anyhow!("задача не найдена: {id}"))
        }
        "todo_delete" => {
            let id = arg_id(args)?;
            Ok(json!({ "deleted": delete(id)? }).to_string())
        }
        "task_watch" => {
            let id = arg_id(args)?;
            watch_add(id);
            Ok(
                json!({ "watching": id, "note": "оболочка будет сообщать прогресс шагов задачи" })
                    .to_string(),
            )
        }
        "todo_start" => Ok(start(arg_id(args)?)?.to_string()),
        "todo_stop" => Ok(stop(arg_id(args)?)?.to_string()),
        "todo_complete" => Ok(complete(arg_id(args)?)?.to_string()),
        "todo_queue_list" => Ok(json!(queue_list()?).to_string()),
        "todo_remove_from_queue" => {
            let id = arg_id(args)?;
            Ok(json!({ "removed": remove_from_queue(id)? }).to_string())
        }
        "plan_set" => {
            let sid = session_id
                .ok_or_else(|| anyhow::anyhow!("plan_set доступен только в сессии агента"))?;
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("План");
            let steps: Vec<String> = args
                .get("steps")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if steps.is_empty() {
                return Err(anyhow::anyhow!("steps — непустой список строк"));
            }
            Ok(plan_set(sid, title, &steps)?.to_string())
        }
        "plan_update_step" => {
            let sid = session_id.ok_or_else(|| {
                anyhow::anyhow!("plan_update_step доступен только в сессии агента")
            })?;
            let position = args
                .get("position")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| anyhow::anyhow!("нет position"))?;
            let status = args
                .get("status")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("нет status"))?;
            let note = args.get("note").and_then(|v| v.as_str());
            Ok(plan_update_step(sid, position, status, note)?.to_string())
        }
        "plan_get" => {
            let sid = session_id
                .ok_or_else(|| anyhow::anyhow!("plan_get доступен только в сессии агента"))?;
            Ok(plan_get(sid)?.to_string())
        }
        _ => Err(anyhow::anyhow!("неизвестный инструмент todo/plan: {name}")),
    }
}

fn arg_id(args: &Value) -> anyhow::Result<i64> {
    args.get("id")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| anyhow::anyhow!("нет id (целое)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fresh(tag: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("test-tmp")
            .join(tag);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("todo.db");
        // init повторно не пересоздаёт глобальный DB (OnceLock) — для тестов
        // используем отдельное соединение через прямой путь: здесь достаточно
        // одного init на процесс, тесты разделяют общую БД последовательно.
        init(&db).ok();
        db
    }

    fn unique_title() -> String {
        format!(
            "t-{}-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0),
            rand_n()
        )
    }

    fn rand_n() -> u32 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .subsec_micros()
            % 1000
    }

    #[test]
    fn task_crud() {
        fresh("db_crud");
        let t = add(
            "Сломан парсер",
            Some("описание"),
            Some("почини парсер"),
            None,
            Some("Баг"),
            None,
            Some("high"),
        )
        .unwrap();
        assert_eq!(t.status, "todo");
        assert_eq!(t.task_type_name.as_deref(), Some("Баг"));
        assert_eq!(t.priority.as_deref(), Some("high"));

        let got = get(t.id).unwrap().unwrap();
        assert_eq!(got.title, "Сломан парсер");

        update(
            t.id,
            &TaskPatch {
                title: Some("Новый заголовок".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(get(t.id).unwrap().unwrap().title, "Новый заголовок");

        assert!(delete(t.id).unwrap());
        assert!(get(t.id).unwrap().is_none());
    }

    #[test]
    fn task_types_seed_and_crud() {
        fresh("db_types");
        let types = task_types_list().unwrap();
        assert!(types.iter().any(|x| x.name == "Баг"));
        assert!(types.iter().any(|x| x.name == "Доработка"));
        assert!(types.iter().any(|x| x.name == "Новая функция"));
        let t = task_types_upsert("Рефакторинг").unwrap();
        assert_eq!(t.name, "Рефакторинг");
        assert!(task_types_delete(t.id).unwrap());
    }

    /// Один тест на всю очередь/план: DB глобальная (OnceLock), а другие тесты
    /// могут держать `doing` — очередь и лимит проверяем последовательно в одном
    /// потоке и по своим задачам, а не по глобальным счётчикам.
    #[test]
    fn queue_and_plan_flow() {
        fresh("db_flow");
        set_starter(Box::new(|id| Ok(format!("s-{id}"))));
        let a = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/flow-a"),
            None,
            None,
            None,
        )
        .unwrap();
        let b = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/flow-b"),
            None,
            None,
            None,
        )
        .unwrap();
        let c = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/flow-c"),
            None,
            None,
            None,
        )
        .unwrap();

        // старт A
        let v = start(a.id).unwrap();
        assert!(v["started"] == true || v["queued"] == true, "start A: {v}");
        let a_now = get(a.id).unwrap().unwrap();
        if a_now.status == "doing" {
            assert_eq!(
                a_now.session_id.as_deref(),
                Some(&format!("s-{}", a.id)[..])
            );
            // слот занят → B и C в очередь
            let vb = start(b.id).unwrap();
            let vc = start(c.id).unwrap();
            assert_eq!(vb["queued"], true);
            assert_eq!(vc["queued"], true);
            // порядок очереди: B раньше C; переставить → C раньше B
            reorder_queue(&[c.id, b.id]).unwrap();
            let q = queue_list().unwrap();
            let pos_c = q.iter().position(|t| t.id == c.id).unwrap();
            let pos_b = q.iter().position(|t| t.id == b.id).unwrap();
            assert!(pos_c < pos_b, "после reorder C должно быть раньше B");
            // complete A → автозапуск C (минимальная позиция)
            let v = complete(a.id).unwrap();
            assert_eq!(v["completed"], true);
            assert_eq!(get(c.id).unwrap().unwrap().status, "doing");
            assert_eq!(
                get(c.id).unwrap().unwrap().session_id.as_deref(),
                Some(&format!("s-{}", c.id)[..])
            );
            assert!(remove_from_queue(b.id).unwrap());
            assert!(!queue_list().unwrap().iter().any(|t| t.id == b.id));
            // stop C: без автозапуска, но сессия сохранена — повторный запуск
            // продолжает тот же чат, а не создаёт новый
            stop(c.id).unwrap();
            let c_now = get(c.id).unwrap().unwrap();
            assert_eq!(c_now.status, "todo");
            assert_eq!(
                c_now.session_id.as_deref(),
                Some(&format!("s-{}", c.id)[..])
            );
            assert!(c_now.started_at.is_none());
            assert!(c_now.plan_progress.is_none());
        }

        // план сессии для b (сессия фиктивная, привязка по session_id)
        let sid = format!("s-{}", b.id);
        start(b.id).ok(); // если слот свободен — doing с session_id s-b; иначе просто привяжем план
        plan_set(
            &sid,
            "План задачи",
            &["Изучить".into(), "Написать".into(), "Тесты".into()],
        )
        .unwrap();
        plan_update_step(&sid, 1, "doing", None).unwrap();
        plan_update_step(&sid, 1, "done", None).unwrap();
        plan_update_step(&sid, 2, "doing", Some("пишет фикс")).unwrap();
        let p = plan_get(&sid).unwrap();
        let steps = p["plan"]["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0]["status"], "done");
        assert_eq!(steps[1]["status"], "doing");
        assert_eq!(steps[2]["status"], "pending");
        // замена плана
        plan_set(&sid, "Новый план", &["один".to_string()]).unwrap();
        assert_eq!(
            plan_get(&sid).unwrap()["plan"]["steps"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // ошибка: шаг вне диапазона
        assert!(plan_update_step(&sid, 9, "doing", None).is_err());

        // убрать тестовые задачи с doing, чтобы не мешать другим тестам
        stop(b.id).ok();
        stop(c.id).ok();
        delete(a.id).ok();
        delete(b.id).ok();
        delete(c.id).ok();
    }

    /// Пропущенные шаги (skipped) считаются в прогрессе задачи, а когда все
    /// шаги закрыты — стадия закрывается (current_stage=NULL): карточка не
    /// висит вечно на «1/3», если часть шагов выполнить было нельзя.
    #[test]
    fn skipped_counts_in_progress() {
        fresh("db_skip");
        set_starter(Box::new(|id| Ok(format!("s-{id}"))));
        let t = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/skip-a"),
            None,
            None,
            None,
        )
        .unwrap();
        start(t.id).unwrap();
        let sid = format!("s-{}", t.id);
        plan_set(&sid, "План", &["один".into(), "два".into()]).unwrap();
        plan_update_step(&sid, 1, "done", None).unwrap();
        assert_eq!(
            get(t.id).unwrap().unwrap().plan_progress.as_deref(),
            Some("1/2")
        );
        plan_update_step(&sid, 2, "skipped", Some("нельзя выполнить")).unwrap();
        let t2 = get(t.id).unwrap().unwrap();
        assert_eq!(t2.plan_progress.as_deref(), Some("2/2"));
        assert!(
            t2.current_stage.is_none(),
            "все шаги закрыты — стадия снята"
        );
        stop(t.id).ok();
        delete(t.id).ok();
    }

    /// «Вне очереди» и порядок автозапуска: pinned первым, затем приоритет
    /// (high → normal → low), затем время создания; задачи без проекта пропускаются.
    #[test]
    fn pin_and_todo_order() {
        fresh("db_pin");
        let a = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/pin-a"),
            None,
            None,
            Some("high"),
        )
        .unwrap();
        let b = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/pin-b"),
            None,
            None,
            Some("low"),
        )
        .unwrap();
        let c = add(
            &unique_title(),
            None,
            Some("p"),
            Some("D:/proj/pin-c"),
            None,
            None,
            None,
        )
        .unwrap();
        let nows = add(
            &unique_title(),
            None,
            Some("p"),
            None,
            None,
            None,
            Some("high"),
        )
        .unwrap();

        // по умолчанию первым идёт high (A); задачи без проекта исключены
        assert_eq!(next_todo().unwrap(), Some(a.id));

        // pin B → B первый, метка на месте
        let tb = set_pinned(b.id, true).unwrap().expect("задача есть");
        assert!(tb.pinned && tb.pinned_at.is_some());
        assert_eq!(next_todo().unwrap(), Some(b.id));

        // второй pinned (C) свежее → он первый; между pinned — свежие первыми
        std::thread::sleep(std::time::Duration::from_millis(2));
        set_pinned(c.id, true).unwrap();
        assert_eq!(next_todo().unwrap(), Some(c.id));

        // снять pin с C → первым снова B (единственный pinned)
        set_pinned(c.id, false).unwrap();
        assert_eq!(next_todo().unwrap(), Some(b.id));

        // снять всё → порядок по приоритету: A (high), затем C (normal)
        set_pinned(b.id, false).unwrap();
        assert_eq!(next_todo().unwrap(), Some(a.id));

        delete(a.id).ok();
        delete(b.id).ok();
        delete(c.id).ok();
        delete(nows.id).ok();
    }

    #[test]
    fn secretary_journal() {
        fresh("db_sec");
        secretary_append("user", "привет", "desktop").unwrap();
        secretary_append("assistant", "здравствуйте", "desktop").unwrap();
        let msgs = secretary_list(None, "desktop").unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "user");
        // журнал разделён: мобильные сообщения не видны десктопу и наоборот
        assert!(secretary_list(None, "mobile").unwrap().is_empty());
        secretary_append("user", "привет с телефона", "mobile").unwrap();
        assert_eq!(secretary_list(None, "mobile").unwrap().len(), 1);
        let n = secretary_clear("desktop").unwrap();
        assert_eq!(n, 2);
        assert!(secretary_list(None, "desktop").unwrap().is_empty());
        secretary_clear("mobile").ok();
    }

    #[test]
    fn watch_registry_and_by_session() {
        fresh("watch");
        watch_clear();
        let t = add(&unique_title(), None, None, None, None, None, None).unwrap();
        // реестр наблюдения секретаря (tool task_watch): add/list/clear
        watch_add(t.id);
        assert!(watch_list().contains(&t.id), "watch_add записал задачу");
        watch_clear();
        assert!(!watch_list().contains(&t.id), "watch_clear очищает набор");
        // сессия без задачи: поиск возвращает None (по нему идут plan_updated-уведомления)
        assert!(by_session("no-such-session").unwrap().is_none());
    }
}
