//! Журнал решений (audit log) — этап 6 `GPT_Audit/11_security_foundation.md`:
//! каждое решение policy-движка и каждое подтверждение пишутся в `audit.jsonl` рядом
//! с сессией (JSON Lines). Этап 7 расширил журнал событиями secret_substitution,
//! exec_start/exec_end, file_write, mcp_server_added, config_changed; UI-панель
//! «Журнал решений» с фильтрами — во вкладке настроек.
//!
//! Аргументы пишутся ПОСЛЕ redaction (секреты не попадают в журнал).
//! Запись под глобальным мьютексом: несколько потоков (чат, суб-агенты) пишут
//! в один файл. Ошибки записи не мешают ходу — журнал не должен ронять ход.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Глобальная сериализация дозаписи: все AuditLog в процессе пишут по очереди.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Журнал текущей сессии (этап 10b): `tools.rs` пишет `computer_action` без
/// изменения сигнатур execute. Устанавливается при создании сессии (agent.rs,
/// subagents.rs); до установки — None, записи молча пропускаются.
static SESSION_AUDIT: OnceLock<Mutex<Option<AuditLog>>> = OnceLock::new();

fn session_slot() -> &'static Mutex<Option<AuditLog>> {
    SESSION_AUDIT.get_or_init(|| Mutex::new(None))
}

/// Установить журнал текущей сессии (вызывается при создании сессии).
pub fn set_session_audit(audit: AuditLog) {
    *session_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(audit);
}

/// Журнал текущей сессии, если установлен.
pub fn session() -> Option<AuditLog> {
    session_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Журнал одной сессии: файл `<каталог сессии>/audit.jsonl`.
#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
    session_id: String,
}

impl AuditLog {
    /// Журнал рядом с сессией: каталог и имя берутся из пути сессии.
    pub fn near(session_path: &Path) -> Self {
        let dir = session_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let session_id = session_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "session".into());
        Self {
            path: dir.join("audit.jsonl"),
            session_id,
        }
    }

    /// Путь файла журнала (для тестов и отладки).
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn record(&self, event: Value) {
        let ts = chrono::Utc::now().timestamp_millis();
        let mut ev = event;
        if let Some(map) = ev.as_object_mut() {
            map.insert("ts".into(), json!(ts));
            map.insert("session_id".into(), json!(self.session_id));
        }
        let Ok(line) = serde_json::to_string(&ev) else {
            return;
        };
        // ошибки записи молча пропускаем: журнал не должен ронять ход
        let _ = self.append(line);
    }

    fn append(&self, line: String) -> std::io::Result<()> {
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)?;
        writeln!(f, "{line}")
    }

    /// Решение policy-движка: result = "allow" | "ask" | "deny".
    /// Если в аргументах есть секреты (redact их маскирует), перед решением
    /// пишется событие `secret_substitution` (этап 7).
    pub fn policy_decision(
        &self,
        actor: &str,
        action: &str,
        target: Option<&str>,
        args: &Value,
        result: &str,
        reason: &str,
    ) {
        let redacted = crate::redact::redact_value(args);
        if redacted != *args {
            self.record(json!({
                "event": "secret_substitution",
                "actor": actor,
                "action": action,
                "target": target,
                "result": "substituted",
            }));
        }
        self.record(json!({
            "event": "policy_decision",
            "actor": actor,
            "action": action,
            "target": target,
            "args": redacted,
            "result": result,
            "reason": reason,
        }));
    }

    /// Запрошено подтверждение (ask): аргументы уже redact-нутые.
    pub fn approval_request(
        &self,
        actor: &str,
        action: &str,
        id: &str,
        args: &Value,
        reason: &str,
    ) {
        self.record(json!({
            "event": "approval_request",
            "actor": actor,
            "action": action,
            "target": id,
            "args": crate::redact::redact_value(args),
            "reason": reason,
        }));
    }

    /// Итог подтверждения: result = "approved" | "rejected".
    pub fn approval_result(&self, actor: &str, action: &str, id: &str, result: &str, reason: &str) {
        self.record(json!({
            "event": "approval_result",
            "actor": actor,
            "action": action,
            "target": id,
            "result": result,
            "reason": reason,
        }));
    }

    // --- Этап 7: operational-события. Каждое — по одному на операцию,
    // аргументы (target) уже извлечены и не содержат секретов (redact выше).

    /// Начало исполнения команды (exec/bg_exec).
    pub fn exec_start(&self, actor: &str, action: &str, target: Option<&str>) {
        self.record(json!({
            "event": "exec_start",
            "actor": actor,
            "action": action,
            "target": target,
        }));
    }

    /// Завершение исполнения команды: result = "ok" | "error", ms — длительность.
    pub fn exec_end(&self, actor: &str, action: &str, target: Option<&str>, ok: bool, ms: u128) {
        self.record(json!({
            "event": "exec_end",
            "actor": actor,
            "action": action,
            "target": target,
            "result": if ok { "ok" } else { "error" },
            "ms": ms,
        }));
    }

    /// Запись файла (write_file/edit_file): result = "ok" | "error".
    pub fn file_write(&self, actor: &str, action: &str, target: Option<&str>, ok: bool) {
        self.record(json!({
            "event": "file_write",
            "actor": actor,
            "action": action,
            "target": target,
            "result": if ok { "ok" } else { "error" },
        }));
    }

    /// Действие Computer Use (этап 10b): result = "dispatched" | "verified" |
    /// "failed" | "uncertain" — статус Action Verifier, не «успех по умолчанию».
    pub fn computer_action(
        &self,
        actor: &str,
        action: &str,
        target: Option<&str>,
        result: &str,
        detail: &str,
    ) {
        self.record(json!({
            "event": "computer_action",
            "actor": actor,
            "action": action,
            "target": target,
            "result": result,
            "detail": detail,
        }));
    }

    /// Добавлен/обновлён MCP-сервер (глобальный журнал, session_id "global").
    pub fn mcp_server_added(&self, actor: &str, target: &str) {
        self.record(json!({
            "event": "mcp_server_added",
            "actor": actor,
            "target": target,
        }));
    }

    /// Изменена конфигурация (настройки/профиль; глобальный журнал).
    pub fn config_changed(&self, actor: &str, target: &str) {
        self.record(json!({
            "event": "config_changed",
            "actor": actor,
            "target": target,
        }));
    }

    /// Все события журнала в порядке записи (для UI-панели «Журнал решений»).
    pub fn events(&self) -> Vec<Value> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }
}

/// Цель операции для журнала: путь файла, URL или команда — что видно в карточке.
pub fn target_of(tool: &str, args: &Value) -> Option<String> {
    match tool {
        "write_file" | "edit_file" | "restore_file" | "read_file" | "list_dir" | "attach_file" => {
            args.get("path").and_then(Value::as_str).map(str::to_string)
        }
        "web_fetch" | "preview_html" | "self_test_browser" => {
            args.get("url").and_then(Value::as_str).map(str::to_string)
        }
        "exec" | "bg_exec" => args
            .get("command")
            .and_then(Value::as_str)
            .map(str::to_string),
        // computer-use: цель — окно. Нужна для правил авто-одобрения «для этого
        // окна» (approval::AutoScope). Нормализуем к pid: одно и то же окно через
        // pid и через заголовок должно давать одно правило. Без аргументов окна —
        // окно в переднем плане (тот же resolve, что у tools::computer_action):
        // иначе правилу «для этого окна» нечего запомнить — target=None, и
        // answer_scoped молча теряет правило.
        "computer" => {
            if let Some(pid) = args.get("pid").and_then(Value::as_i64) {
                Some(format!("pid={pid}"))
            } else if let Some(t) = args
                .get("window")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                match crate::computer_use::resolve_window(None, Some(t)) {
                    Some(w) if w.pid != 0 => Some(format!("pid={}", w.pid)),
                    _ => Some(format!("window={t}")),
                }
            } else {
                crate::computer_use::foreground_target()
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp_log(tag: &str) -> AuditLog {
        let dir = std::env::temp_dir().join(format!("ohm-audit-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let session = dir.join("chat-sess-1.jsonl");
        std::fs::write(&session, "").unwrap();
        AuditLog::near(&session)
    }

    fn read_lines(log: &AuditLog) -> Vec<Value> {
        let raw = std::fs::read_to_string(log.path()).unwrap();
        raw.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn near_uses_session_directory_and_stem() {
        let log = tmp_log("near");
        assert_eq!(
            log.path(),
            std::env::temp_dir()
                .join(format!("ohm-audit-near-{}", std::process::id()))
                .join("audit.jsonl")
        );
        assert_eq!(log.session_id, "chat-sess-1");
    }

    #[test]
    fn policy_decision_appends_json_line() {
        let log = tmp_log("decision");
        log.policy_decision(
            "chat:sess",
            "exec",
            Some("echo hi"),
            &json!({"command": "echo hi"}),
            "ask",
            "команда вне списка",
        );
        let lines = read_lines(&log);
        assert_eq!(lines.len(), 1);
        let e = &lines[0];
        assert_eq!(e["event"], "policy_decision");
        assert_eq!(e["actor"], "chat:sess");
        assert_eq!(e["action"], "exec");
        assert_eq!(e["target"], "echo hi");
        assert_eq!(e["result"], "ask");
        assert_eq!(e["reason"], "команда вне списка");
        assert!(e["ts"].as_i64().unwrap() > 0);
        assert_eq!(e["session_id"], "chat-sess-1");
    }

    #[test]
    fn args_are_redacted_in_log() {
        let log = tmp_log("redact");
        log.policy_decision(
            "chat:s",
            "exec",
            None,
            &json!({"command": "export KEY=sk-secret-123", "api_key": "sk-secret-123"}),
            "allow",
            "",
        );
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(
            !raw.contains("sk-secret-123"),
            "секрет не должен попасть в журнал"
        );
    }

    #[test]
    fn approval_events_are_recorded() {
        let log = tmp_log("approval");
        log.approval_request(
            "chat:s",
            "exec",
            "ap1",
            &json!({"command": "ls"}),
            "причина",
        );
        log.approval_result("chat:s", "exec", "ap1", "approved", "");
        let lines = read_lines(&log);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["event"], "approval_request");
        assert_eq!(lines[0]["target"], "ap1");
        assert_eq!(lines[1]["event"], "approval_result");
        assert_eq!(lines[1]["result"], "approved");
    }

    #[test]
    fn target_of_extracts_path_url_command() {
        assert_eq!(
            target_of("write_file", &json!({"path": "a.txt"})).as_deref(),
            Some("a.txt")
        );
        assert_eq!(
            target_of("web_fetch", &json!({"url": "https://x"})).as_deref(),
            Some("https://x")
        );
        assert_eq!(
            target_of("exec", &json!({"command": "ls"})).as_deref(),
            Some("ls")
        );
        assert_eq!(target_of("read_file", &json!({})), None);
    }

    #[test]
    fn target_of_computer_normalizes_window_and_falls_back() {
        assert_eq!(
            target_of("computer", &json!({"action": "click", "pid": 42})).as_deref(),
            Some("pid=42")
        );
        // заголовок не в списке окон → fallback на заголовок (детерминировано в тестах)
        assert_eq!(
            target_of(
                "computer",
                &json!({"action": "click", "window": "мoh-нет-такого-окна-xyz"})
            )
            .as_deref(),
            Some("window=мoh-нет-такого-окна-xyz")
        );
        // без аргументов → окно в переднем плане или None; формат корректный, без паники
        if let Some(t) = target_of("computer", &json!({"action": "click"})) {
            assert!(t.starts_with("pid=") || t.starts_with("window="), "{t}");
        }
    }
}
