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

/// Открытые подтверждения: id → приёмник решения. Клонирование делит реестр
/// (суб-агенты наследуют реестр родителя: GUI отвечает по глобальному id).
#[derive(Debug, Clone, Default)]
pub struct ApprovalRegistry {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Decision>>>>,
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
    pub fn register(&self) -> (String, oneshot::Receiver<Decision>) {
        let id = self.next_id();
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id.clone(), tx);
        (id, rx)
    }

    /// Решение пользователя: true, если такой запрос действительно открыт.
    pub fn answer(&self, id: &str, allow: bool) -> bool {
        let tx = self.pending.lock().unwrap().remove(id);
        match tx {
            Some(tx) => tx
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

    /// Сколько подтверждений ждут ответа.
    pub fn open(&self) -> usize {
        self.pending.lock().unwrap().len()
    }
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

    #[test]
    fn register_answer_roundtrip() {
        let reg = ApprovalRegistry::new();
        let (id, _rx) = reg.register();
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
        let (a, _) = reg.register();
        let (b, _) = reg.register();
        assert_ne!(a, b);
        assert_eq!(reg.open(), 2);
    }

    #[tokio::test]
    async fn approved_delivers() {
        let reg = ApprovalRegistry::new();
        let (id, rx) = reg.register();
        reg.answer(&id, true);
        assert_eq!(
            wait_with(5, &crate::cancel::stop_ref(), rx).await,
            Decision::Approved
        );
    }

    #[tokio::test]
    async fn rejected_delivers() {
        let reg = ApprovalRegistry::new();
        let (id, rx) = reg.register();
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
        let (_id, rx) = reg.register();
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
        let (_id, rx) = reg.register();
        match wait_with(30, &stop, rx).await {
            Decision::Rejected { reason } => assert!(reason.contains("остановлен"), "{reason}"),
            other => panic!("ожидался отказ по стоп-флагу, получено {other:?}"),
        }
    }
}
