//! Фоновые процессы (background jobs): агент запускает долгоживущую команду
//! (`bg_exec` — тестовый сервер, ping, Долгая сборка) и НЕ ждёт её завершения —
//! ход продолжается. stdout/stderr пишутся в файл-лог `<temp>/bg/<id>.log`;
//! вывод читается позже (`bg_output`), список — `bg_list`, остановка — `bg_stop`
//! (убивает всё дерево процесса). Реестр — в памяти процесса; логи переживают
//! рестарт, но после перезапуска приложения список пуст (сами процессы живут
//! дальше как сироты, если их не остановили).
//!
//! Диспетчер инструментов — [`exec_tool`] (вызывается из `tools.rs`); те же
//! функции отдаёт Tauri-оболочка для GUI-полоски фоновых задач в шапке сессии.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

/// Статусы фоновой задачи в реестре.
pub const ST_RUNNING: &str = "running";
pub const ST_DONE: &str = "done";
pub const ST_FAILED: &str = "failed";
pub const ST_STOPPED: &str = "stopped";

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
    /// PID корневого процесса (на Windows — по нему taskkill /T убивает дерево)
    pub pid: Option<u32>,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// код возврата после завершения (у stopped — обычно null)
    pub exit_code: Option<i32>,
    pub log_path: String,
}

struct Rec {
    info: BgJobInfo,
    child: Child,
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

/// Запустить команду в фоне: stdout/stderr → `<log_dir>/bg/<id>.log`, ход не ждёт.
/// `root` — рабочая директория процесса, `log_dir` — папка данных проекта (temp/).
/// Проверка безопасности та же, что у exec: стоп-лист деструктивных команд общий.
pub fn spawn(root: &Path, log_dir: &Path, command: &str, shell: Option<&str>) -> Result<BgJobInfo> {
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
        format!(
            "bg-{}-{}",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            s
        )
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
    cmd.current_dir(root);
    cmd.stdin(Stdio::null());
    // Один файл на stdout+stderr: клонированные хендлы делят смещение, строки
    // легают в общий лог без взаимной перезаписи.
    cmd.stdout(Stdio::from(logf.try_clone()?));
    cmd.stderr(Stdio::from(logf.try_clone()?));
    let child = cmd
        .spawn()
        .with_context(|| format!("spawn failed: {command} ({prog})"))?;
    let pid = child.id();
    let info = BgJobInfo {
        id: id.clone(),
        command: display,
        status: ST_RUNNING.to_string(),
        pid: Some(pid),
        started_at: now_rfc3339(),
        finished_at: None,
        exit_code: None,
        log_path: log.to_string_lossy().into_owned(),
    };
    jobs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, Rec { info: info.clone(), child });
    Ok(info)
}

/// Освежить статус карточки: процесс мог завершиться, пока никто не спрашивал.
fn poll(rec: &mut Rec) {
    if rec.info.status != ST_RUNNING {
        return;
    }
    match rec.child.try_wait() {
        Ok(Some(st)) => {
            rec.info.exit_code = st.code();
            rec.info.finished_at = Some(now_rfc3339());
            rec.info.status = if st.success() { ST_DONE } else { ST_FAILED }.to_string();
        }
        Ok(None) => {}
        Err(_) => {
            rec.info.status = ST_FAILED.to_string();
            rec.info.finished_at = Some(now_rfc3339());
        }
    }
}

/// Карточка задачи (со свежим статусом). None — задачи нет.
pub fn get(id: &str) -> Option<BgJobInfo> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let rec = map.get_mut(id)?;
    poll(rec);
    Some(rec.info.clone())
}

/// Все задачи процесса (свежие сверху), со свежими статусами.
pub fn list() -> Vec<BgJobInfo> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<BgJobInfo> = map
        .values_mut()
        .map(|rec| {
            poll(rec);
            rec.info.clone()
        })
        .collect();
    items.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    items
}

/// Остановить задачу: убить всё дерево процесса (иначе тестовый сервер,
/// запущенный через шелл, переживёт свой шелл). true — была в работе.
pub fn stop(id: &str) -> Result<bool> {
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let Some(rec) = map.get_mut(id) else {
        return Err(anyhow!("фоновая задача «{id}» не найдена; список — bg_list"));
    };
    poll(rec);
    if rec.info.status != ST_RUNNING {
        return Ok(false);
    }
    #[cfg(windows)]
    {
        if let Some(pid) = rec.info.pid {
            // taskkill /T — дерево: pwsh → сервер → его дети
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        // не доверять taskkill: если процесс жив — гасим напрямую
        if rec.child.try_wait().ok().flatten().is_none() {
            let _ = rec.child.kill();
            let _ = rec.child.wait();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = rec.child.kill();
        let _ = rec.child.wait();
    }
    rec.info.status = ST_STOPPED.to_string();
    rec.info.finished_at = Some(now_rfc3339());
    Ok(true)
}

/// Статус + лог задачи текстом (для инструмента `bg_output` и GUI).
pub fn output(id: &str, tail_lines: Option<usize>) -> Result<String> {
    let info = get(id).ok_or_else(|| anyhow!("фоновая задача «{id}» не найдена; список — bg_list"))?;
    let mut head = format!(
        "[задача {}] {} | pid: {} | запущена: {}",
        info.id,
        info.status,
        info.pid.map(|p| p.to_string()).unwrap_or_else(|| "—".into()),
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
                s.push_str(&format!("(показаны последние {n} строк из {})\n", lines.len()));
            }
            s.push_str(&lines[from..].join("\n"));
            s
        }
        None => text,
    };
    if body.chars().count() > OUTPUT_CAP {
        let tail: String = body.chars().skip(body.chars().count() - OUTPUT_CAP).collect();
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
pub fn exec_tool(name: &str, args: &Value, root: &Path, log_dir: &Path) -> Result<String> {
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
            match spawn(root, log_dir, &command, shell.as_deref()) {
                Ok(info) => Ok(format!(
                    "Фоновая задача запущена: id={} (pid {}). Ход не ждёт её завершения.\n\
                     Вывод: bg_output(id='{}', tail_lines?); список: bg_list; \
                     остановка: bg_stop(id='{}').\nЛог: {}",
                    info.id,
                    info.pid.map(|p| p.to_string()).unwrap_or_else(|| "—".into()),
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
            let tail = args.get("tail_lines").and_then(Value::as_u64).map(|v| v as usize);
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
        assert!(text.contains(&info.id) && text.contains(&done.status), "шапка статуса: {text}");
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

    #[test]
    fn safety_and_empty_rejected() {
        let dir = scratch("safety");
        assert!(spawn(&dir, &dir, "rm -rf /", None).is_err(), "стоп-лист общий с exec");
        assert!(spawn(&dir, &dir, "   ", None).is_err(), "пустая команда");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exec_tool_dispatch() {
        let dir = scratch("dispatch");
        // bg_exec → ответ с id; bg_list → карточка; bg_stop → остановка
        let t = exec_tool("bg_exec", &json!({"command": "echo dispatch-ok"}), &dir, &dir).unwrap();
        assert!(t.contains("Фоновая задача запущена"), "{t}");
        let id = t
            .split("id=")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .unwrap()
            .to_string();
        let l = exec_tool("bg_list", &json!({}), &dir, &dir).unwrap();
        assert!(l.contains(&id) && l.contains("dispatch-ok"), "{l}");
        let o = exec_tool("bg_output", &json!({"id": id}), &dir, &dir).unwrap();
        assert!(o.contains("dispatch-ok") || o.contains(ST_RUNNING), "{o}");
        let s = exec_tool("bg_stop", &json!({"id": id}), &dir, &dir).unwrap();
        assert!(s.contains("остановлена") || s.contains("уже не исполняется"), "{s}");
        let e = exec_tool("bg_output", &json!({"id": "bg-x"}), &dir, &dir).unwrap();
        assert!(e.contains("ERROR"), "неизвестный id — ERROR, не паника: {e}");
        let e2 = exec_tool("bg_чепуха", &json!({}), &dir, &dir).unwrap_err();
        assert!(format!("{e2:#}").contains("неизвестный инструмент"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
