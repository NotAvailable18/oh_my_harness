//! Approval flow: подтверждение опасных вызовов инструментов (этап 6
//! `GPT_Audit/11_security_foundation.md`). Точное зеркало `ask.rs`: реестр
//! открытых запросов (id → приёмник решения), GUI отвечает командой
//! `answer_approval`, REPL — через stdin. Таймаут или «стоп» = отказ: ход
//! продолжается с текстом DENIED, инструмент НЕ исполняется.
//!
//! Ask-flow и approval-flow — разные механизмы: `ask_user` — вопрос модели
//! пользователю (приёмка 3), approval — подтверждение решения policy-движка.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// Решение пользователя по запросу подтверждения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Approved,
    Rejected { reason: String },
}

/// Область запомненного авто-одобрения. Counter к «курице и яйцу» computer-use:
/// карточка подтверждения живёт в окне Moh, а инструменту часто нужно окно,
/// которого там нет (свёрнуто/позади) — каждый ввод требовал клика в Moh.
/// «На сессию» снимает вопросы со всего инструмента, «для этого окна» — только
/// с вызовов к той же цели.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoScope {
    /// Все последующие вызовы этого инструмента — без подтверждения.
    Tool,
    /// Только вызовы, у которых цель (`audit::target_of`) равна запомненной.
    Target(String),
    /// Только текущий ход (запрос): совпадает с id хода, выставленным в
    /// `run_turn` (`set_turn`). Ход закончился — правило перестаёт совпадать,
    /// разрешение на запрос слетает вместе с ответом.
    Request(String),
}

/// Открытый запрос: приёмник решения + имя инструмента и его цель, зафиксированные
/// при регистрации — чтобы «запомнить» не зависело от клиента, пересылающего аргументы.
#[derive(Debug)]
struct PendingReq {
    tx: oneshot::Sender<Decision>,
    tool: String,
    target: Option<String>,
}

/// Открытые подтверждения: id → приёмник решения. Клонирование делит реестр
/// (суб-агенты наследуют реестр родителя: GUI отвечает по глобальному id).
#[derive(Debug, Clone, Default)]
pub struct ApprovalRegistry {
    pending: Arc<Mutex<HashMap<String, PendingReq>>>,
    /// Запомненные авто-правила: инструмент → области. Действуют, пока жив
    /// реестр (процесс Moh); суб-агенты наследуют тот же Arc.
    auto: Arc<Mutex<HashMap<String, Vec<AutoScope>>>>,
    /// Id текущего хода (запроса); None — хода нет. Правила `Request`
    /// совпадают только с ним.
    turn: Arc<Mutex<Option<String>>>,
    seq: Arc<AtomicUsize>,
}

impl ApprovalRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&self) -> String {
        format!("ap{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Зарегистрировать подтверждение: id (его видит GUI) и приёмник решения.
    /// Имя инструмента и его цель пишутся в запрос — они нужны для запоминания.
    pub fn register(
        &self,
        tool: &str,
        args: &serde_json::Value,
    ) -> (String, oneshot::Receiver<Decision>) {
        let id = self.next_id();
        let (tx, rx) = oneshot::channel();
        let target = crate::audit::target_of(tool, args);
        self.pending.lock().unwrap().insert(
            id.clone(),
            PendingReq {
                tx,
                tool: tool.to_string(),
                target,
            },
        );
        (id, rx)
    }

    /// Запомнить правило авто-одобрения: последующие решения Ask по этому
    /// инструменту автоматически становятся Allow (см. `auto_allowed`).
    pub fn remember_auto(&self, tool: &str, scope: AutoScope) {
        self.auto
            .lock()
            .unwrap()
            .entry(tool.to_string())
            .or_default()
            .push(scope);
    }

    /// Нужен ли этому вызову вопрос? Правило `Tool` подходит к любым аргументам;
    /// `Target` — только к аргументам с той же целью; `Request` — только пока
    /// id текущего хода равен запомненному.
    pub fn is_auto_allowed(&self, tool: &str, args: &serde_json::Value) -> bool {
        let scopes = self.auto.lock().unwrap();
        let target = crate::audit::target_of(tool, args);
        let hit = |key: &str| {
            let Some(list) = scopes.get(key) else {
                return false;
            };
            list.iter().any(|s| match s {
                AutoScope::Tool => true,
                AutoScope::Target(t) => target.as_deref() == Some(t.as_str()),
                AutoScope::Request(t) => {
                    self.turn.lock().unwrap().as_deref() == Some(t.as_str())
                }
            })
        };
        // точное имя инструмента, а для MCP-вызовов — ещё и ключ всего сервера:
        // разрешение «на ход», выданное одному вызову MCP-сервера, снимает
        // вопросы со всех его инструментов до конца хода
        hit(tool) || Self::mcp_server_key(tool).is_some_and(|s| hit(&s))
    }

    /// Ключ MCP-сервера для вызова `mcp__<server>__<tool>` → `mcp__<server>`.
    /// Позволяет правилу покрывать весь сервер, а не один инструмент.
    pub fn mcp_server_key(tool: &str) -> Option<String> {
        let rest = tool.strip_prefix("mcp__")?;
        let pos = rest.rfind("__")?;
        if pos == 0 {
            return None;
        }
        Some(format!("mcp__{}", &rest[..pos]))
    }

    /// Выставить id текущего хода (в начале `run_turn`) или вернуть
    /// предыдущий (в конце хода, страж в agent.rs). Ход без id = None.
    pub fn set_turn(&self, id: Option<String>) {
        *self.turn.lock().unwrap() = id;
    }

    /// Id текущего хода (для стража в agent.rs: сохранить и вернуть назад).
    pub fn current_turn(&self) -> Option<String> {
        self.turn.lock().unwrap().clone()
    }

    /// Решение + опциональное запоминание правила. `scope`: "session" — весь
    /// инструмент, "window" — только эта цель (окно), "turn" — только текущий
    /// запрос (ход): после ответа правило перестаёт совпадать. Правило
    /// запоминается ДО удаления запроса из реестра (цель берём из него же).
    pub fn answer_scoped(&self, id: &str, allow: bool, scope: Option<&str>) -> bool {
        if allow {
            let info = self
                .pending
                .lock()
                .unwrap()
                .get(id)
                .map(|p| (p.tool.clone(), p.target.clone()));
            if let Some((tool, target)) = info {
                match scope {
                    Some("session") | Some("always") => {
                        self.remember_auto(&tool, AutoScope::Tool)
                    }
                    Some("turn") | Some("request") => match self.turn.lock().unwrap().clone() {
                        // правило «на ход» запоминается на весь MCP-сервер:
                        // остальные его инструменты в этом ходу не спрашиваем
                        Some(t) => self.remember_auto(
                            &Self::mcp_server_key(&tool).unwrap_or_else(|| tool.clone()),
                            AutoScope::Request(t),
                        ),
                        // хода нет (странный вызов из CLI) — страхуемся правилом Tool
                        None => self.remember_auto(&tool, AutoScope::Tool),
                    },
                    Some("window") | Some("target") => {
                        if let Some(t) = target {
                            self.remember_auto(&tool, AutoScope::Target(t));
                        }
                    }
                    _ => {}
                }
            }
        }
        self.answer(id, allow)
    }

    /// Решение пользователя: true, если такой запрос действительно открыт.
    pub fn answer(&self, id: &str, allow: bool) -> bool {
        let req = self.pending.lock().unwrap().remove(id);
        match req {
            Some(req) => req
                .tx
                .send(if allow {
                    Decision::Approved
                } else {
                    Decision::Rejected {
                        reason: "пользователь отклонил".into(),
                    }
                })
                .is_ok(),
            None => false,
        }
    }

    /// Забыть правила авто-одобрения инструмента. Вызывается, когда управление
    //  компьютером прервано реальным вводом пользователя: следующий вызов
    //  `computer` снова спросит подтверждение (правила «на сессию»/«для окна»
    //  могли быть выданы под автоматический режим).
    pub fn clear_auto(&self, tool: &str) {
        self.auto.lock().unwrap().remove(tool);
    }

    /// Сколько подтверждений ждут ответа.
    pub fn open(&self) -> usize {
        self.pending.lock().unwrap().len()
    }
}

/// Нужен ли этому вызову вопрос пользователя? Counter к «курице и яйцу» (карточка
/// подтверждения живёт в окне Moh, а десктоп-инструмент может need окно не в
/// переднем плане — каждый ввод требовал клика в Moh): запомненное правило
/// «на сессию» / «для этого окна» (кнопки карточки). Вызывается ДО регистрации
/// запроса: авто-решение не светится карточкой.
pub fn auto_allowed(cfg: &crate::config::Config, tool: &str, args: &serde_json::Value) -> bool {
    cfg.approval.is_auto_allowed(tool, args)
}

/// Ждать решения: таймаут `cfg.approval_timeout_secs` (нет ответа → отказ),
/// «стоп» тоже даёт отказ — ход не должен зависать на подтверждении.
pub async fn wait(cfg: &crate::config::Config, rx: oneshot::Receiver<Decision>) -> Decision {
    wait_with(cfg.approval_timeout_secs, &cfg.stop, rx).await
}

/// Отдельная функция ради тестируемости: тот же цикл, что и в `ask.rs`
/// (шаг 300 мс, проверка stop-флага), но один запрос и дедлайн из настройки.
pub async fn wait_with(
    timeout_secs: u64,
    stop: &crate::cancel::StopRef,
    mut rx: oneshot::Receiver<Decision>,
) -> Decision {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Decision::Rejected {
                reason: format!("нет ответа за {timeout_secs} с — отклонено (таймаут)"),
            };
        }
        let step = std::time::Duration::from_millis(300).min(deadline - now);
        match tokio::time::timeout(step, &mut rx).await {
            Ok(Ok(d)) => return d,
            Ok(Err(_)) => {
                return Decision::Rejected {
                    reason: "запрос подтверждения закрыт без ответа".into(),
                }
            }
            Err(_) => {
                if stop.stopped() {
                    return Decision::Rejected {
                        reason: "ход остановлен — подтверждение отклонено".into(),
                    };
                }
            }
        }
    }
}

/// REPL: напечатать запрос с точными аргументами и прочитать строку y/n из
/// stdin. `true` — разрешить; EOF или что угодно другое — отклонить.
pub async fn confirm_stdin(tool: &str, args: &serde_json::Value, reason: &str) -> bool {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut out = tokio::io::stdout();
    let mut head = format!("\n? подтверждение: {tool}");
    if let Some(t) = crate::audit::target_of(tool, args) {
        head.push_str(": ");
        head.push_str(&t);
    }
    head.push_str(&format!(" ({reason})\n  > разрешить? [y/n] "));
    let _ = out.write_all(head.as_bytes()).await;
    let _ = out.flush().await;
    let mut line = String::new();
    let mut stdin = BufReader::new(tokio::io::stdin());
    match stdin.read_line(&mut line).await {
        Ok(0) => false,
        Ok(_) => {
            let ans = line.trim().to_lowercase();
            ans == "y" || ans == "yes" || ans == "д" || ans == "да"
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args_exec(cmd: &str) -> serde_json::Value {
        json!({ "command": cmd })
    }

    #[test]
    fn register_answer_roundtrip() {
        let reg = ApprovalRegistry::new();
        let (id, _rx) = reg.register("exec", &args_exec("echo hi"));
        assert_eq!(id, "ap1");
        assert_eq!(reg.open(), 1);
        assert!(reg.answer(&id, true));
        assert_eq!(reg.open(), 0);
        // повторный ответ на тот же id — уже не открыт
        assert!(!reg.answer(&id, true));
        // чужой id
        assert!(!reg.answer("ap99", false));
    }

    #[test]
    fn ids_are_unique() {
        let reg = ApprovalRegistry::new();
        let (a, _) = reg.register("exec", &args_exec("echo a"));
        let (b, _) = reg.register("exec", &args_exec("echo b"));
        assert_ne!(a, b);
        assert_eq!(reg.open(), 2);
    }

    #[tokio::test]
    async fn approved_delivers() {
        let reg = ApprovalRegistry::new();
        let (id, rx) = reg.register("exec", &args_exec("echo hi"));
        reg.answer(&id, true);
        assert_eq!(
            wait_with(5, &crate::cancel::stop_ref(), rx).await,
            Decision::Approved
        );
    }

    #[tokio::test]
    async fn rejected_delivers() {
        let reg = ApprovalRegistry::new();
        let (id, rx) = reg.register("exec", &args_exec("echo hi"));
        reg.answer(&id, false);
        assert_eq!(
            wait_with(5, &crate::cancel::stop_ref(), rx).await,
            Decision::Rejected {
                reason: "пользователь отклонил".into()
            }
        );
    }

    #[tokio::test]
    async fn timeout_rejects() {
        let reg = ApprovalRegistry::new();
        let (_id, rx) = reg.register("exec", &args_exec("echo hi"));
        match wait_with(0, &crate::cancel::stop_ref(), rx).await {
            Decision::Rejected { reason } => assert!(reason.contains("таймаут"), "{reason}"),
            other => panic!("ожидался отказ по таймауту, получено {other:?}"),
        }
    }

    #[tokio::test]
    async fn stop_flag_rejects() {
        let stop = crate::cancel::stop_ref();
        stop.stop();
        let reg = ApprovalRegistry::new();
        let (_id, rx) = reg.register("exec", &args_exec("echo hi"));
        match wait_with(30, &stop, rx).await {
            Decision::Rejected { reason } => assert!(reason.contains("остановлен"), "{reason}"),
            other => panic!("ожидался отказ по стоп-флагу, получено {other:?}"),
        }
    }

    // ── «курица и яйцо» (computer-use): запомненные авто-правила ──

    #[test]
    fn auto_allow_tool_scope_covers_any_args() {
        let reg = ApprovalRegistry::new();
        assert!(!reg.is_auto_allowed("computer", &json!({ "action": "click", "pid": 1 })));
        reg.remember_auto("computer", AutoScope::Tool);
        // правило Tool снимает вопросы со ВСЕХ вызовов инструмента
        assert!(reg.is_auto_allowed(
            "computer",
            &json!({ "action": "type", "pid": 2, "text": "x" })
        ));
        // чужой инструмент не тронут
        assert!(!reg.is_auto_allowed("exec", &args_exec("echo hi")));
    }

    #[test]
    fn auto_allow_target_scope_matches_only_same_target() {
        let reg = ApprovalRegistry::new();
        reg.remember_auto(
            "mcp__agent-desktop__desktop_click",
            AutoScope::Target("window=w-19220".into()),
        );
        assert!(reg.is_auto_allowed(
            "mcp__agent-desktop__desktop_click",
            &json!({ "window_id": "w-19220" })
        ));
        // другое окно — правило не действует
        assert!(!reg.is_auto_allowed(
            "mcp__agent-desktop__desktop_click",
            &json!({ "window_id": "w-6484" })
        ));
    }

    #[test]
    fn turn_rule_for_mcp_covers_whole_server() {
        let reg = ApprovalRegistry::new();
        reg.set_turn(Some("t1".into()));
        let (id, _rx) = reg.register("mcp__agent-desktop__desktop_click", &json!({}));
        assert!(reg.answer_scoped(&id, true, Some("turn")));
        // остальные инструменты того же сервера в этом ходу — без вопросов
        assert!(reg.is_auto_allowed("mcp__agent-desktop__desktop_click", &json!({})));
        assert!(reg.is_auto_allowed("mcp__agent-desktop__desktop_scroll", &json!({})));
        // чужой сервер не покрыт
        assert!(!reg.is_auto_allowed("mcp__other__desktop_click", &json!({})));
        // следующий ход — правило слетает
        reg.set_turn(Some("t2".into()));
        assert!(!reg.is_auto_allowed("mcp__agent-desktop__desktop_scroll", &json!({})));
    }

    #[test]
    fn mcp_server_key_parses_server_name() {
        assert_eq!(
            ApprovalRegistry::mcp_server_key("mcp__agent-desktop__desktop_click").as_deref(),
            Some("mcp__agent-desktop")
        );
        assert_eq!(ApprovalRegistry::mcp_server_key("exec"), None);
        assert_eq!(ApprovalRegistry::mcp_server_key("mcp__srv"), None);
    }

    #[test]
    fn answer_scoped_remembers_session_and_window_rules() {
        let reg = ApprovalRegistry::new();
        let desktop = "mcp__agent-desktop__desktop_click";
        let (id1, rx1) = reg.register(desktop, &json!({ "window_id": "w-19220" }));
        assert!(reg.answer_scoped(&id1, true, Some("session")));
        drop(rx1);
        // «на сессию»: следующий вызов того же инструмента уже без вопроса
        assert!(reg.is_auto_allowed(
            desktop,
            &json!({ "window_id": "w-999" })
        ));

        // Target-ветка на чистом реестре: «для этого окна»
        let reg2 = ApprovalRegistry::new();
        let (id3, rx3) = reg2.register(desktop, &json!({ "window_id": "w-555" }));
        assert!(reg2.answer_scoped(&id3, true, Some("window")));
        drop(rx3);
        assert!(reg2.is_auto_allowed(
            desktop,
            &json!({ "window_id": "w-555" })
        ));
        assert!(!reg2.is_auto_allowed(
            desktop,
            &json!({ "window_id": "w-556" })
        ));
        // отказ (allow=false) правила не запоминает
        let (id4, rx4) = reg2.register(
            "mcp__agent-desktop__desktop_press",
            &json!({ "window_id": "w-777" }),
        );
        assert!(reg2.answer_scoped(&id4, false, Some("session")));
        drop(rx4);
        assert!(reg2.is_auto_allowed(
            desktop,
            &json!({ "window_id": "w-555" })
        ));
    }

    /// Разрешение «на ход»: действует, пока id хода тот же; после конца хода
    /// (set_turn(None)) — слетает, следующий запрос снова спросит.
    #[test]
    fn answer_turn_scoped_dies_with_the_turn() {
        let reg = ApprovalRegistry::new();
        reg.set_turn(Some("t-1".into()));
        let (id1, rx1) = reg.register("exec", &json!({ "command": "echo hi" }));
        assert!(reg.answer_scoped(&id1, true, Some("turn")));
        drop(rx1);
        assert!(reg.is_auto_allowed("exec", &json!({ "command": "echo ho" })));
        // конец хода: разрешение на запрос слетает
        reg.set_turn(None);
        assert!(!reg.is_auto_allowed("exec", &json!({ "command": "echo ho" })));
        // следующий ход снова требует решения
        let (_id2, rx2) = reg.register("exec", &json!({ "command": "echo again" }));
        assert!(!reg.is_auto_allowed("exec", &json!({ "command": "echo again" })));
        drop(rx2);
    }
}
