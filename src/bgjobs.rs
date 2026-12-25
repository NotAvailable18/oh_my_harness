//! Фоновые процессы (background jobs): агент запускает долгоживущую команду
//! (`bg_exec` — тестовый сервер, ping, Долгая сборка) и НЕ ждёт её завершения —
//! ход продолжается. stdout/stderr пишутся в файл-лог `<temp>/bg/<id>.log`;
//! вывод читается позже (`bg_output`), список — `bg_list`, остановка — `bg_stop`
//! (убивает всё дерево процесса). Реестр — в памяти процесса; логи переживают
//! рестарт, но и реестр продублирован на диск (`<data>/bgjobs.json`, init задаёт
//! папку данных): после перезапуска или аварийного вылета список восстанавливается —
//! жившие процессы видны как «сироты» (останавливаются по PID), мёртвые — как готовые.
//!
//! Диспетчер инструментов — [`exec_tool`] (вызывается из `tools.rs`); те же
//! функции отдаёт Tauri-оболочка для GUI-полоски фоновых задач в шапке сессии.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

/// Статусы фоновой задачи в реестре.
pub const ST_RUNNING: &str = "running";
pub const ST_DONE: &str = "done";
pub const ST_FAILED: &str = "failed";
pub const ST_STOPPED: &str = "stopped";

/// Происхождение задачи (этап 10): из какого чата (сессии) запущен процесс и
/// какой GUI-задаче он принадлежит (tasks.session_id). Хранится в реестре и
/// показывается в UI: список «Фон» и вкладка «Процессы». Старые реестры без
/// поля читаются пустым значением (#[serde(default)]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct JobSource {
    pub session_id: Option<String>,
    pub task_id: Option<i64>,
}

/// Потолок вывода в ответе: логи серверов могут быть мегабайтами, модели
/// достаточно хвоста. `bg_output(tail_lines)` режет по строкам, этот потолок —
/// по символам, когда tail не задан.
pub const OUTPUT_CAP: usize = 20_000;

/// Карточка фоновой задачи (serde — для GUI-команд Tauri).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BgJobInfo {
    pub id: String,
    /// команда целиком (как её отдала модель)
    pub command: String,
    /// running | done | failed | stopped
    pub status: String,
    /// PID корневого процесса. Этап 3: дерево убивает job-объект; PID нужен
    /// только для taskkill сирот после перезапуска (хендла уже нет).
    pub pid: Option<u32>,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// код возврата после завершения (у stopped — обычно null)
    pub exit_code: Option<i32>,
    pub log_path: String,
    /// происхождение процесса: чат/сессия и номер GUI-задачи (этап 10)
    #[serde(default)]
    pub source: JobSource,
}

struct Rec {
    info: BgJobInfo,
    /// None — «сирота», восстановленный из реестра после перезапуска: процесс
    /// не наш потомок, его можно проверить только по PID и убить только по PID.
    child: Option<Child>,
    /// Этап 3: job-объект с KILL_ON_JOB_CLOSE. Держится открытым, пока задача
    /// считается нашей (есть хендл потомка): stop() закрывает его — ОС убивает
    /// всё дерево без taskkill. None — job не создался либо сирота после
    /// рестарта (тогда остаётся taskkill по PID).
    job: Option<crate::job::JobHandle>,
}

static JOBS: OnceLock<Mutex<HashMap<String, Rec>>> = OnceLock::new();
static SEQ: OnceLock<Mutex<u32>> = OnceLock::new();

fn jobs() -> &'static Mutex<HashMap<String, Rec>> {
    JOBS.get_or_init(Default::default)
}

fn seq() -> &'static Mutex<u32> {
    SEQ.get_or_init(Default::default)
}

fn now_rfc3339() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Путь файла реестра: `init(data_dir)` при старте ставит `<data>/bgjobs.json`.
/// Без init сохранение идёт рядом с исполняемым файлом (тесты, встроенное
/// использование) — реестр не должен теряться ни при каком сценарии.
static REG_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Инициализация при старте: реестр в `<data>/bgjobs.json` + восстановление
/// задач с диска. Оболочка (GUI и REPL) вызывает один раз при запуске.
pub fn init(data_dir: &Path) {
    std::fs::create_dir_all(data_dir).ok();
    let path = data_dir.join("bgjobs.json");
    if REG_PATH.set(path.clone()).is_ok() {
        load_into(&path);
    }
}

fn registry_path() -> PathBuf {
    REG_PATH.get().cloned().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.join("bgjobs.json")))
            .unwrap_or_else(|| PathBuf::from("bgjobs.json"))
    })
}

/// Записать реестр на диск: tmp → rename, чтобы вылет в момент записи не оставил
/// полуфайл. Вызывается под локом JOBS — файл маленький, I/O под локом допустим.
fn save_registry_locked(map: &HashMap<String, Rec>) {
    let mut infos: Vec<BgJobInfo> = map.values().map(|r| r.info.clone()).collect();
    infos.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let path = registry_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let Ok(json) = serde_json::to_string_pretty(&infos) else {
        return;
    };
    // суффикс из счётчика: параллельные вызовы не воюют за одно tmp-имя
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{n}.tmp"));
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// Жив ли процесс — для «сирот», восстановленных после перезапуска. На Windows
/// через tasklist, на unix — `kill -0`. Переиспользование PID после рестарта —
/// принятый малый риск.
fn pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let Ok(out) = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .creation_flags(0x0800_0000)
            .output()
        else {
            return false;
        };
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        text.contains(&pid.to_string())
    }
    #[cfg(not(windows))]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

/// Разрешение статуса записи реестра после перезапуска: running + мёртвый процесс
/// → done (ушёл, пока нас не было; код возврата неизвестен); running + живой
/// процесс → остаётся running — сирота: wait() по нему не выйдет, а остановить
/// можно по PID.
fn restore_info(info: BgJobInfo) -> BgJobInfo {
    let mut info = info;
    if info.status == ST_RUNNING {
        match info.pid {
            Some(pid) if !pid_alive(pid) => {
                info.status = ST_DONE.to_string();
                info.finished_at = Some(now_rfc3339());
            }
            _ => {}
        }
    }
    info
}

/// Прочитать реестр с диска и слить в память (существующее не перетираем).
fn load_into(path: &Path) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(infos) = serde_json::from_str::<Vec<BgJobInfo>>(&raw) else {
        return;
    };
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    // новые id не должны столкнуться с восстановленными: сеем счётчик по максимальному суффиксу
    let mut max_seq = 0u32;
    for info in infos {
        if let Some(n) = info
            .id
            .rsplit('-')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
        {
            max_seq = max_seq.max(n);
        }
        let info = restore_info(info);
        map.entry(info.id.clone()).or_insert(Rec {
            info,
            child: None,
            job: None,
        });
    }
    drop(map);
    let mut s = seq().lock().unwrap_or_else(|e| e.into_inner());
    *s = (*s).max(max_seq);
}

/// Запустить команду в фоне: stdout/stderr → `<log_dir>/bg/<id>.log`, ход не ждёт.
/// `root` — рабочая директория процесса, `log_dir` — папка данных проекта (temp/).
/// Проверка безопасности та же, что у exec: стоп-лист деструктивных команд общий.
pub fn spawn(root: &Path, log_dir: &Path, command: &str, shell: Option<&str>) -> Result<BgJobInfo> {
    spawn_with_env(root, log_dir, command, shell, None, &JobSource::default())
}

/// Этап 2 (redact): `env` — секреты через окружение, а не в командной строке
/// (argv виден в списке процессов; значения в истории маскируются).
pub fn spawn_with_env(
    root: &Path,
    log_dir: &Path,
    command: &str,
    shell: Option<&str>,
    env: Option<&Value>,
    source: &JobSource,
) -> Result<BgJobInfo> {
    let command = command.trim().to_string();
    if command.is_empty() {
        return Err(anyhow!("пустая команда"));
    }
    crate::tools::check_exec_safety(&command).map_err(anyhow::Error::msg)?;
    let dir = log_dir.join("bg");
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let id = {
        let mut s = seq().lock().unwrap_or_else(|e| e.into_inner());
        *s += 1;
        format!("bg-{}-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"), s)
    };
    let log = dir.join(format!("{id}.log"));
    let logf = std::fs::File::create(&log).with_context(|| format!("create {}", log.display()))?;

    // Тот же выбор шелла и UTF-8-обёртка, что у exec: фоновая команда — обычный
    // командный ход, только без ожидания и с логом на диске.
    #[cfg(windows)]
    let (prog, flags) = crate::tools::pick_shell_windows(shell);
    #[cfg(not(windows))]
    let (prog, flags) = ("sh", vec!["-c"]);
    // в карточке хранится команда как её отдала модель — без шелл-обёртки UTF-8
    let display = command.clone();
    let mut cmd = Command::new(prog);
    for f in flags {
        cmd.arg(f);
    }
    #[cfg(windows)]
    let command = if prog.contains("powershell") || prog == "pwsh" {
        format!(
            "try {{ [Console]::OutputEncoding=[System.Text.Encoding]::UTF8 }} catch {{}}; {command}"
        )
    } else {
        command.clone()
    };
    cmd.arg(&command);
    if let Some(map) = env.and_then(Value::as_object) {
        for (k, v) in map {
            if let Some(v) = v.as_str() {
                cmd.env(k.as_str(), v);
            }
        }
    }
    cmd.current_dir(root);
    cmd.stdin(Stdio::null());
    // Один файл на stdout+stderr: клонированные хендлы делят смещение, строки
    // легают в общий лог без взаимной перезаписи.
    cmd.stdout(Stdio::from(logf.try_clone()?));
    cmd.stderr(Stdio::from(logf.try_clone()?));
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: без моргающей консоли
                                     // Этап 3: job-объект создаём ДО spawn: членство в job потомки наследуют в
                                     // момент создания процесса, поэтому привязка должна случиться до первого
                                     // внука. На не-Windows — заглушка (no-op).
    let job = crate::job::JobHandle::create();
    let child = cmd
        .spawn()
        .with_context(|| format!("spawn failed: {command} ({prog})"))?;
    let pid = child.id(); // std::process::Child::id() → u32 (rustc 1.99)
    if let Some(j) = &job {
        j.assign(pid);
    }
    let info = BgJobInfo {
        id: id.clone(),
        command: display,
        status: ST_RUNNING.to_string(),
        pid: Some(pid),
        started_at: now_rfc3339(),
        finished_at: None,
        exit_code: None,
        log_path: log.to_string_lossy().into_owned(),
        source: source.clone(),
    };
    {
        let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            id,
            Rec {
                info: info.clone(),
                child: Some(child),
                job,
            },
        );
        save_registry_locked(&map);
    }
    Ok(info)
}

/// Освежить статус карточки: процесс мог завершиться, пока никто не спрашивал.
/// true — статус изменился (вызывающий дописывает реестр на диск).
fn poll(rec: &mut Rec) -> bool {
    if rec.info.status != ST_RUNNING {
        return false;
    }
    match rec.child.as_mut() {
        Some(child) => match child.try_wait() {
            Ok(Some(st)) => {
                rec.info.exit_code = st.code();
                rec.info.finished_at = Some(now_rfc3339());
                rec.info.status = if st.success() { ST_DONE } else { ST_FAILED }.to_string();
                true
            }
            Ok(None) => false,
            Err(_) => {
                rec.info.status = ST_FAILED.to_string();
                rec.info.finished_at = Some(now_rfc3339());
                true
            }
        },
        // Сирота после перезапуска: хендла нет — проверяем живость по PID.
        // Мёртвый → done (код возврата неизвестен, процесс ушёл, пока нас не было).
        None => {
            let dead = rec.info.pid.map(|p| !pid_alive(p)).unwrap_or(true);
            if dead {
                rec.info.status = ST_DONE.to_string();
                rec.info.finished_at = Some(now_rfc3339());
                true
            } else {
                false
            }
        }
    }
}

/// Карточка задачи (со свежим статусом). None — задачи нет.
pub fn get(id: &str) -> Option<BgJobInfo> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let changed = {
        let rec = map.get_mut(id)?;
        poll(rec)
    };
    if changed {
        save_registry_locked(&map);
    }
    map.get(id).map(|r| r.info.clone())
}

/// Все задачи процесса (свежие сверху), со свежими статусами.
pub fn list() -> Vec<BgJobInfo> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let mut changed = false;
    for rec in map.values_mut() {
        if poll(rec) {
            changed = true;
        }
    }
    if changed {
        save_registry_locked(&map);
    }
    let mut items: Vec<BgJobInfo> = map.values().map(|r| r.info.clone()).collect();
    items.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    items
}

/// Остановить задачу: убить всё дерево процесса (иначе тестовый сервер,
/// запущенный через шелл, переживёт свой шелл). Этап 3: свои задачи глушатся
/// job-объектом (закрытие хендла — ОС снимает дерево, без taskkill); taskkill
/// остаётся для сирот после перезапуска и как запасной путь, если job не
/// создался. true — была в работе.
pub fn stop(id: &str) -> Result<bool> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    if !map.contains_key(id) {
        return Err(anyhow!(
            "фоновая задача «{id}» не найдена; список — bg_list"
        ));
    }
    let changed = {
        let rec = map.get_mut(id).expect("проверено выше");
        poll(rec)
    };
    let running = map
        .get(id)
        .map(|r| r.info.status == ST_RUNNING)
        .unwrap_or(false);
    if !running {
        if changed {
            save_registry_locked(&map);
        }
        return Ok(false);
    }
    #[cfg(windows)]
    {
        // Этап 3: дерево убивает job-объект — закрытие хендла снимает всё
        // дерево средствами ОС. taskkill остаётся только сиротам после
        // перезапуска (хендла нет) и как запасной путь, если job не создался.
        let killed_by_job = {
            let rec = map.get_mut(id).expect("проверено выше");
            rec.job.as_mut().map(|j| j.kill_tree()).unwrap_or(false)
        };
        if !killed_by_job {
            if let Some(pid) = map.get(id).and_then(|r| r.info.pid) {
                // сирота после рестарта либо job не создался — taskkill по PID
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .creation_flags(0x0800_0000)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        // подкоманду снимаем ОС; kill/wait — страховка и реаппинг корня
        let rec = map.get_mut(id).expect("проверено выше");
        if let Some(child) = rec.child.as_mut() {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    #[cfg(not(windows))]
    {
        let orphan = {
            let rec = map.get_mut(id).expect("проверено выше");
            match rec.child.as_mut() {
                Some(child) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    false
                }
                None => true,
            }
        };
        if orphan {
            if let Some(pid) = map.get(id).and_then(|r| r.info.pid) {
                let _ = Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
    {
        let rec = map.get_mut(id).expect("проверено выше");
        rec.info.status = ST_STOPPED.to_string();
        rec.info.finished_at = Some(now_rfc3339());
    }
    save_registry_locked(&map);
    Ok(true)
}

/// Статус + лог задачи текстом (для инструмента `bg_output` и GUI).
pub fn output(id: &str, tail_lines: Option<usize>) -> Result<String> {
    let info =
        get(id).ok_or_else(|| anyhow!("фоновая задача «{id}» не найдена; список — bg_list"))?;
    let mut head = format!(
        "[задача {}] {} | pid: {} | запущена: {}",
        info.id,
        info.status,
        info.pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "—".into()),
        info.started_at
    );
    if let Some(code) = info.exit_code {
        head.push_str(&format!(" | код возврата: {code}"));
    }
    head.push_str(&format!(" | лог: {}", info.log_path));
    let bytes = std::fs::read(&info.log_path).unwrap_or_default();
    let text = crate::tools::decode_console(&bytes);
    let mut body = match tail_lines {
        Some(n) => {
            let n = n.max(1);
            let lines: Vec<&str> = text.lines().collect();
            let from = lines.len().saturating_sub(n);
            let mut s = String::new();
            if lines.len() > n {
                s.push_str(&format!(
                    "(показаны последние {n} строк из {})\n",
                    lines.len()
                ));
            }
            s.push_str(&lines[from..].join("\n"));
            s
        }
        None => text,
    };
    if body.chars().count() > OUTPUT_CAP {
        let tail: String = body
            .chars()
            .skip(body.chars().count() - OUTPUT_CAP)
            .collect();
        body = format!("(…обрезано до последних {OUTPUT_CAP} символов…)\n{tail}");
    }
    if body.trim().is_empty() {
        body = "(лог пуст — процесс ещё ничего не вывел)".into();
    }
    Ok(format!("{head}\n{body}"))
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

/// Диспетчер инструментов `bg_*` из цикла главной модели (tools.rs) и REPL.
/// `root` — workspace процесса, `log_dir` — папка данных проекта (temp/).
/// `session_id` — чат, из которого вызван инструмент: происходит в
/// `BgJobInfo.source` (этап 10), вместе с номером GUI-задачи по сессии.
pub fn exec_tool(
    name: &str,
    args: &Value,
    root: &Path,
    log_dir: &Path,
    session_id: Option<&str>,
) -> Result<String> {
    let arg = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    match name {
        "bg_exec" => {
            let command = arg("command");
            let shell_arg = arg("shell");
            let shell = if shell_arg.is_empty() {
                None
            } else {
                Some(shell_arg)
            };
            let env_map = args.get("env");
            // Этап 10: происхождение процесса — сессия и GUI-задача (по
            // tasks.session_id). db может быть не инициализирован (тесты) —
            // тогда task_id остаётся пустым, сессия пишется всегда.
            let source = JobSource {
                session_id: session_id.map(str::to_string),
                task_id: session_id
                    .filter(|_| crate::db::is_ready())
                    .and_then(|s| crate::db::by_session(s).ok().flatten())
                    .map(|t| t.id),
            };
            match spawn_with_env(root, log_dir, &command, shell.as_deref(), env_map, &source) {
                Ok(info) => Ok(format!(
                    "Фоновая задача запущена: id={} (pid {}). Ход не ждёт её завершения.\n\
                     Вывод: bg_output(id='{}', tail_lines?); список: bg_list; \
                     остановка: bg_stop(id='{}').\nЛог: {}",
                    info.id,
                    info.pid
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "—".into()),
                    info.id,
                    info.id,
                    info.log_path
                )),
                Err(e) => Err(e),
            }
        }
        "bg_output" => {
            let id = arg("id");
            if id.is_empty() {
                return Ok("ERROR: укажи id задачи (список — bg_list)".to_string());
            }
            let tail = args
                .get("tail_lines")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            match output(&id, tail) {
                Ok(text) => Ok(text),
                Err(e) => Ok(format!("ERROR: {e:#}")),
            }
        }
        "bg_list" => {
            let items = list();
            if items.is_empty() {
                return Ok("Фоновых задач нет.".to_string());
            }
            let mut out = format!("Фоновых задач: {}\n", items.len());
            for i in &items {
                out.push_str(&format!(
                    "[{}] {} «{}» (pid: {}, запущена: {}{})\n",
                    i.status,
                    i.id,
                    clip(&i.command, 80),
                    i.pid.map(|p| p.to_string()).unwrap_or_else(|| "—".into()),
                    i.started_at,
                    i.exit_code
                        .map(|c| format!(", код возврата: {c}"))
                        .unwrap_or_default()
                ));
            }
            Ok(out.trim_end().to_string())
        }
        "bg_stop" => {
            let id = arg("id");
            if id.is_empty() {
                return Ok("ERROR: укажи id задачи (список — bg_list)".to_string());
            }
            match stop(&id) {
                Ok(true) => Ok(format!(
                    "Фоновая задача «{id}» остановлена (дерево процессов убито)."
                )),
                Ok(false) => Ok(format!("Фоновая задача «{id}» уже не исполняется.")),
                Err(e) => Ok(format!("ERROR: {e:#}")),
            }
        }
        _ => Err(anyhow!("неизвестный инструмент фоновых задач «{name}»")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use std::time::Duration;

    fn scratch(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("bg-tmp")
            .join(format!("{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Ждём завершения задачи с потолком: шелл стартует ~0.3–1 с, тест не должен висеть.
    fn wait_done(id: &str) -> BgJobInfo {
        for _ in 0..200 {
            let info = get(id).unwrap();
            if info.status != ST_RUNNING {
                return info;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("задача {id} так и не завершилась");
    }

    #[test]
    fn spawn_completes_and_log_readable() {
        let dir = scratch("echo");
        let info = spawn(&dir, &dir, "echo hello-bg-test", None).unwrap();
        assert_eq!(info.status, ST_RUNNING);
        assert!(info.pid.is_some());
        let done = wait_done(&info.id);
        assert_eq!(done.status, ST_DONE, "код возврата 0 → done");
        let text = output(&info.id, None).unwrap();
        assert!(text.contains("hello-bg-test"), "лог содержит вывод: {text}");
        assert!(
            text.contains(&info.id) && text.contains(&done.status),
            "шапка статуса: {text}"
        );
        // задача видна в списке
        assert!(list().iter().any(|i| i.id == info.id));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn failed_exit_code_recorded() {
        let dir = scratch("fail");
        // команда с ненулевым кодом: статус failed, код возврата виден
        #[cfg(windows)]
        let cmd = "cmd /C exit 3";
        #[cfg(not(windows))]
        let cmd = "sh -c 'exit 3'";
        let info = spawn(&dir, &dir, cmd, None).unwrap();
        let done = wait_done(&info.id);
        assert_eq!(done.status, ST_FAILED);
        // Точное значение зависит от шелла: powershell 5.1 не прокидывает код
        // возврата нативной команды (даёт 1) — важно, что статус failed и код записан.
        assert!(done.exit_code.is_some(), "код возврата записан: {done:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tail_lines_keep_last_n() {
        let dir = scratch("tail");
        let info = spawn(&dir, &dir, "echo line-a; echo line-b; echo line-c", None).unwrap();
        wait_done(&info.id);
        let text = output(&info.id, Some(2)).unwrap();
        assert!(text.contains("показаны последние 2"), "{text}");
        assert!(text.contains("line-b") && text.contains("line-c"), "{text}");
        assert!(!text.contains("line-a"), "первая строка отсечена: {text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn stop_kills_running_job() {
        let dir = scratch("stop");
        #[cfg(windows)]
        let cmd = "Start-Sleep -Seconds 60";
        #[cfg(not(windows))]
        let cmd = "sleep 60";
        let info = spawn(&dir, &dir, cmd, None).unwrap();
        assert_eq!(get(&info.id).unwrap().status, ST_RUNNING);
        assert!(stop(&info.id).unwrap(), "исполнявшуюся гасим");
        assert_eq!(get(&info.id).unwrap().status, ST_STOPPED);
        assert!(!stop(&info.id).unwrap(), "повторный стоп — не ошибка");
        assert!(stop("bg-нет-такой").is_err(), "неизвестный id — ошибка");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Этап 3 (acceptance): stop убивает ВЕСЬ дерево без taskkill — закрытие
    /// job-хендла снимает и шелл, и внука (cmd → ping). Дерево исчезает ≤ 2 с.
    #[cfg(windows)]
    #[test]
    fn stop_kills_grandchildren_via_job() {
        let dir = scratch("jobtree");
        let pidfile = dir.join("tree_pid.txt");
        let script = format!(
            "$p = Start-Process cmd.exe -ArgumentList '/c ping -t 127.0.0.1' -PassThru -WindowStyle Hidden; Set-Content '{}' $p.Id; Wait-Process -Id $p.Id",
            pidfile.display()
        );
        let info = spawn(&dir, &dir, &script, Some("powershell")).unwrap();
        // Ждём PID внука: команда пишет его сразу после Start-Process.
        let grandchild = {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Ok(text) = std::fs::read_to_string(&pidfile) {
                    if let Ok(pid) = text.trim().parse::<u32>() {
                        break pid;
                    }
                }
                assert!(
                    get(&info.id).unwrap().status == ST_RUNNING,
                    "шелл умер раньше времени"
                );
                if std::time::Instant::now() >= deadline {
                    panic!("внук не записал свой PID");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        assert!(pid_alive(grandchild), "внук жив до stop()");
        assert!(stop(&info.id).unwrap(), "исполнявшуюся гасим");
        // Acceptance-критерий: дерево исчезает в течение 2 с после stop().
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while pid_alive(grandchild) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!pid_alive(grandchild), "внук пережил stop()");
        assert_eq!(get(&info.id).unwrap().status, ST_STOPPED);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn safety_and_empty_rejected() {
        let dir = scratch("safety");
        assert!(
            spawn(&dir, &dir, "rm -rf /", None).is_err(),
            "стоп-лист общий с exec"
        );
        assert!(spawn(&dir, &dir, "   ", None).is_err(), "пустая команда");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exec_tool_dispatch() {
        let dir = scratch("dispatch");
        // bg_exec → ответ с id; bg_list → карточка; bg_stop → остановка
        let t = exec_tool(
            "bg_exec",
            &json!({"command": "echo dispatch-ok"}),
            &dir,
            &dir,
            None,
        )
        .unwrap();
        assert!(t.contains("Фоновая задача запущена"), "{t}");
        let id = t
            .split("id=")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .unwrap()
            .to_string();
        let l = exec_tool("bg_list", &json!({}), &dir, &dir, None).unwrap();
        assert!(l.contains(&id) && l.contains("dispatch-ok"), "{l}");
        let o = exec_tool("bg_output", &json!({"id": id}), &dir, &dir, None).unwrap();
        assert!(o.contains("dispatch-ok") || o.contains(ST_RUNNING), "{o}");
        let s = exec_tool("bg_stop", &json!({"id": id}), &dir, &dir, None).unwrap();
        assert!(
            s.contains("остановлена") || s.contains("уже не исполняется"),
            "{s}"
        );
        let e = exec_tool("bg_output", &json!({"id": "bg-x"}), &dir, &dir, None).unwrap();
        assert!(
            e.contains("ERROR"),
            "неизвестный id — ERROR, не паника: {e}"
        );
        let e2 = exec_tool("bg_чепуха", &json!({}), &dir, &dir, None).unwrap_err();
        assert!(format!("{e2:#}").contains("неизвестный инструмент"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Этап 10: происхождение задачи. bg-задача из чата «chat-a» помечена
    /// source.session_id = "chat-a"; source доезжает до JSON (его получает
    /// GUI), а старый реестр без поля читается пустым значением.
    #[test]
    fn exec_tool_records_source_of_chat() {
        let dir = scratch("source");
        let t = exec_tool(
            "bg_exec",
            &json!({"command": "echo source-test"}),
            &dir,
            &dir,
            Some("chat-a"),
        )
        .unwrap();
        let id = t
            .split("id=")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .expect("id в ответе")
            .to_string();
        let info = get(&id).expect("задача в реестре");
        assert_eq!(
            info.source.session_id.as_deref(),
            Some("chat-a"),
            "источник — чат, запустивший задачу"
        );
        // db в тесте не инициализирован — task_id пуст, это ожидаемо
        assert_eq!(info.source.task_id, None);
        // source доезжает до JSON (GUI получает его через bg_list)
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(v["source"]["session_id"], json!("chat-a"));
        // без сессии источник пуст, но задача работает
        let t2 = exec_tool(
            "bg_exec",
            &json!({"command": "echo no-source"}),
            &dir,
            &dir,
            None,
        )
        .unwrap();
        let id2 = t2
            .split("id=")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .expect("id в ответе")
            .to_string();
        let info2 = get(&id2).expect("задача в реестре");
        assert_eq!(info2.source, JobSource::default());
        // старый реестр без поля source читается пустым значением
        let old: BgJobInfo = serde_json::from_str(
            r#"{"id":"bg-old","command":"c","status":"done","pid":null,"started_at":"","finished_at":null,"exit_code":null,"log_path":"l"}"#,
        )
        .unwrap();
        assert_eq!(old.source, JobSource::default());
        stop(&id).ok();
        stop(&id2).ok();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn registry_survives_restart() {
        let dir = scratch("registry");
        // Реестр в папку scratch: init() один раз на процесс тестов, поэтому
        // путь задаём до первого spawn и проверяем файл напрямую.
        init(&dir);
        let reg = dir.join("bgjobs.json");
        let info = spawn(&dir, &dir, "echo persist-check", None).unwrap();
        let done = wait_done(&info.id);
        assert_eq!(done.status, ST_DONE);
        // файл реестра на диске: задача есть, статус завершён
        let raw = std::fs::read_to_string(&reg).expect("реестр записан на диск");
        let parsed: Vec<BgJobInfo> = serde_json::from_str(&raw).unwrap();
        let card = parsed
            .iter()
            .find(|i| i.id == info.id)
            .expect("задача в реестре");
        assert_eq!(card.status, ST_DONE);
        assert!(card.log_path.ends_with(".log"));

        // «рестарт»: мёртвый PID → done, живой (наш процесс) → остаётся сиротой
        let mut ghost = card.clone();
        ghost.id = "bg-ghost-dead".into();
        ghost.status = ST_RUNNING.to_string();
        ghost.pid = Some(u32::MAX - 1); // заведомо мёртвый
        let restored = restore_info(ghost);
        assert_eq!(restored.status, ST_DONE, "мёртвый процесс → done");
        let mut alive = card.clone();
        alive.id = "bg-ghost-alive".into();
        alive.status = ST_RUNNING.to_string();
        alive.pid = Some(std::process::id()); // тестовый процесс жив
        let restored2 = restore_info(alive);
        assert_eq!(
            restored2.status, ST_RUNNING,
            "живой процесс → сирота running"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
