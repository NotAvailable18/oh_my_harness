//! Инструмент `ask_user`: модель спрашивает пользователя и ждёт ответа.
//!
//! Один вопрос или несколько сразу (`questions`). Варианты даёт модель, «свой вариант» всегда
//! последний — его добавляет интерфейс, а не модель. Без вариантов — просто поле для ответа.
//! Ядро не знает, кто отвечает: GUI присылает ответы командой `answer_question`, REPL читает
//! строки с stdin.

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::AsyncBufReadExt;
use tokio::sync::oneshot;

/// Последний пункт — всегда свой вариант.
pub const CUSTOM_LABEL: &str = "свой вариант";

/// Сколько ждать ответа: человек мог отойти, но висящий навсегда ход хуже.
pub const ANSWER_TIMEOUT_SECS: u64 = 600;

/// Сколько вопросов можно задать сразу. Больше — уже допрос, а не уточнение.
pub const MAX_QUESTIONS: usize = 6;

/// Где ждать ответ.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Responder {
    /// GUI: вопрос — событие в таймлайн, ответ приходит командой `answer_question`.
    #[default]
    Event,
    /// REPL: вопрос печатается, ответ читается строкой с stdin.
    Stdin,
}

/// Вопрос с id, по которому придёт ответ.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    pub id: String,
    pub question: String,
    pub options: Vec<String>,
    pub multi: bool,
}

fn norm_options(v: &Value) -> Vec<String> {
    let mut options: Vec<String> = Vec::new();
    if let Some(arr) = v.get("options").and_then(|v| v.as_array()) {
        for v in arr {
            let Some(s) = v.as_str() else { continue };
            let s = s.trim().to_string();
            if s.is_empty() || s == CUSTOM_LABEL || options.contains(&s) {
                continue;
            }
            options.push(s);
        }
    }
    options
}

/// Один вопрос из аргументов вызова: пустые и повторяющиеся варианты убираем,
/// «свой вариант» моделью не добавляется — он всегда последний и принадлежит интерфейсу.
pub fn parse_question(args: &Value) -> Result<Question> {
    let question = args
        .get("question")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if question.is_empty() {
        return Err(anyhow!("в ask_user нужен текст вопроса"));
    }
    Ok(Question {
        id: String::new(),
        question,
        options: norm_options(args),
        multi: args.get("multi").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// Один вопрос или несколько сразу: `questions: [{question, options, multi}, …]`,
/// либо одиночный `question` + `options` + `multi`. id выдаёт реестр.
pub fn parse_questions(args: &Value) -> Result<Vec<Question>> {
    if let Some(arr) = args.get("questions").and_then(|v| v.as_array()) {
        let mut out: Vec<Question> = Vec::new();
        for v in arr {
            let q = v
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if q.is_empty() {
                continue;
            }
            out.push(Question {
                id: String::new(),
                question: q,
                options: norm_options(v),
                multi: v.get("multi").and_then(|v| v.as_bool()).unwrap_or(false),
            });
        }
        if out.is_empty() {
            return Err(anyhow!("в ask_user нужен хотя бы один вопрос с текстом"));
        }
        if out.len() > MAX_QUESTIONS {
            out.truncate(MAX_QUESTIONS);
        }
        return Ok(out);
    }
    Ok(vec![parse_question(args)?])
}

/// Ответ пользователя → текст для модели. «2» или «1, 3» — это номера вариантов
/// (так отвечает REPL), остальное — свой вариант текстом. Для multi — через запятую.
pub fn resolve_answer(raw: &str, q: &Question) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if q.options.is_empty() {
        return raw.to_string();
    }
    let parts: Vec<String> = raw
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
        return raw.to_string();
    }
    let picked: Vec<String> = parts
        .iter()
        .filter_map(|p| {
            let n = p.parse::<usize>().ok()?;
            if n >= 1 && n <= q.options.len() {
                Some(q.options[n - 1].clone())
            } else {
                None
            }
        })
        .collect();
    if picked.is_empty() {
        return raw.to_string();
    }
    picked.join(", ")
}

/// Что уходит модели: один вопрос — просто ответ, несколько — списком, чтобы было
/// понятно, какой ответ к чему относится. Пустые ответы пропускаются.
pub fn compose(items: &[Question], answers: &[String]) -> String {
    if items.len() == 1 {
        return answers.first().cloned().unwrap_or_default();
    }
    items
        .iter()
        .enumerate()
        .filter_map(|(i, q)| {
            let a = answers.get(i).map(|a| a.trim()).unwrap_or("");
            if a.is_empty() {
                return None;
            }
            Some(format!("{}. {}\n   ответ: {}", i + 1, q.question, a))
        })
        .collect::<Vec<String>>()
        .join("\n")
}

/// Открытые вопросы: id → приёмник ответа.
#[derive(Debug, Clone, Default)]
pub struct AskRegistry {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<String>>>>,
    seq: Arc<AtomicUsize>,
}

impl AskRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&self) -> String {
        format!("q{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Зарегистрировать вопрос: id (его видит GUI) и приёмник ответа.
    pub fn register(&self) -> (String, oneshot::Receiver<String>) {
        let id = self.next_id();
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id.clone(), tx);
        (id, rx)
    }

    /// Ответ пользователя: true, если такой вопрос действительно открыт.
    pub fn answer(&self, id: &str, text: &str) -> bool {
        let tx = self.pending.lock().unwrap().remove(id);
        match tx {
            Some(tx) => tx.send(text.to_string()).is_ok(),
            None => false,
        }
    }

    /// Сколько вопросов ждут ответа.
    pub fn open(&self) -> usize {
        self.pending.lock().unwrap().len()
    }
}

/// Ждать ответы: REPL — строка на каждый вопрос, GUI — приёмники из реестра
/// (с проверкой стоп-флага, чтобы «стоп» не утонул в ожидании).
pub async fn await_answers(
    cfg: &crate::config::Config,
    items: &[Question],
    rxs: &mut [oneshot::Receiver<String>],
) -> Result<Vec<String>> {
    if cfg.responder == Responder::Stdin {
        let mut out: Vec<String> = Vec::new();
        for (i, q) in items.iter().enumerate() {
            println!("\n? {}. {}", i + 1, q.question);
            if q.options.is_empty() {
                println!("  (нет вариантов — просто напиши ответ)");
            } else {
                for (n, o) in q.options.iter().enumerate() {
                    println!("  {}. {}", n + 1, o);
                }
                println!("  {}. {}", q.options.len() + 1, CUSTOM_LABEL);
            }
            if q.multi && !q.options.is_empty() {
                println!("  (можно несколько номеров через запятую)");
            }
            print!("  > ");
            std::io::stdout().flush().ok();
            let mut line = String::new();
            let mut stdin = tokio::io::BufReader::new(tokio::io::stdin());
            if stdin.read_line(&mut line).await? == 0 {
                out.push(String::new());
                continue;
            }
            out.push(resolve_answer(&line, q));
        }
        return Ok(out);
    }

    let deadline =
        tokio::time::Instant::now() + std::time::Duration::from_secs(ANSWER_TIMEOUT_SECS);
    let mut out: Vec<String> = vec![String::new(); items.len()];
    for (i, mut rx) in rxs.iter_mut().enumerate() {
        loop {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Ok(out);
            }
            let step = std::time::Duration::from_millis(300).min(deadline - now);
            match tokio::time::timeout(step, &mut rx).await {
                Ok(Ok(text)) => {
                    out[i] = resolve_answer(&text, &items[i]);
                    break;
                }
                Ok(Err(_)) => break,
                // ждали без ответа: «стоп» важнее ожидания, но то, что уже отвечено, остаётся
                Err(_) => {
                    if cfg.stop.stopped() {
                        return Ok(out);
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn question_is_validated_and_deduped() {
        let q = parse_question(&json!({
            "question": "Какой вариант?",
            "options": ["один", "  один  ", "", "другой", CUSTOM_LABEL],
            "multi": true
        }))
        .unwrap();
        assert_eq!(q.question, "Какой вариант?");
        assert_eq!(q.options, vec!["один".to_string(), "другой".to_string()]);
        assert!(q.multi);
        // без вариантов — только поле для ответа
        let plain = parse_question(&json!({ "question": "Сроки?" })).unwrap();
        assert!(plain.options.is_empty() && !plain.multi);
        assert!(parse_question(&json!({ "question": "  " })).is_err());
    }

    #[test]
    fn several_questions_at_once() {
        let items = parse_questions(&json!({
            "questions": [
                { "question": "Что доработать?", "options": ["карточку", "сайдбар"], "multi": true },
                { "question": "Один вопрос", "options": ["да", "нет"] },
                { "question": "  " },
                { "question": "Третий" }
            ]
        }))
        .unwrap();
        assert_eq!(items.len(), 3, "пустые вопросы убираются");
        assert_eq!(
            items[0].options,
            vec!["карточку".to_string(), "сайдбар".to_string()]
        );
        assert!(items[0].multi && !items[1].multi);
        assert_eq!(items[2].question, "Третий");
        // одиночная форма тоже работает
        let one = parse_questions(&json!({ "question": "v", "options": ["a"] })).unwrap();
        assert_eq!(one.len(), 1);
        assert!(parse_questions(&json!({ "questions": [{ "question": " " }] })).is_err());
        let many = parse_questions(&json!({
            "questions": (0..10).map(|i| json!({ "question": format!("v{i}") })).collect::<Vec<_>>()
        }))
        .unwrap();
        assert_eq!(many.len(), MAX_QUESTIONS, "потолок вопросов на один вызов");
    }

    #[test]
    fn answers_compose_per_question() {
        let items = parse_questions(&json!({
            "questions": [{ "question": "A" }, { "question": "B", "options": ["x", "y"] }]
        }))
        .unwrap();
        let out = compose(
            &items,
            &["первое".to_string(), resolve_answer("2", &items[1])],
        );
        assert_eq!(out, "1. A\n   ответ: первое\n2. B\n   ответ: y");
        // пропущенный ответ не попадает в текст
        let partial = compose(&items, &["".to_string(), "y".to_string()]);
        assert!(!partial.contains("1. A"));
        // один вопрос — ответ без обёртки
        let single = parse_questions(&json!({ "question": "v" })).unwrap();
        assert_eq!(
            compose(&single, &["просто ответ".to_string()]),
            "просто ответ"
        );
    }

    #[test]
    fn numbers_become_options_and_free_text_stays_custom() {
        let q = parse_question(&json!({ "question": "v", "options": ["a", "b"] })).unwrap();
        assert_eq!(resolve_answer("2", &q), "b");
        assert_eq!(resolve_answer("1, 2", &q), "a, b");
        assert_eq!(
            resolve_answer("9", &q),
            "9",
            "несуществующий номер — как написано"
        );
        assert_eq!(resolve_answer("свой текст", &q), "свой текст");
        let plain = parse_question(&json!({ "question": "v" })).unwrap();
        assert_eq!(resolve_answer("просто ответ", &plain), "просто ответ");
        assert_eq!(resolve_answer("   ", &q), "");
    }

    #[test]
    fn registry_answers_only_open_questions() {
        let reg = AskRegistry::new();
        let (id, rx) = reg.register();
        assert_eq!(reg.open(), 1);
        assert!(!reg.answer("q99", "не тот id"));
        assert!(reg.answer(&id, "ответ"));
        assert_eq!(rx.blocking_recv().unwrap(), "ответ");
        assert_eq!(reg.open(), 0);
        assert!(!reg.answer(&id, "повтор"), "вопрос уже закрыт");
    }

    #[test]
    fn ids_are_unique_per_registry() {
        let reg = AskRegistry::new();
        let (a, rx1) = reg.register();
        let (b, rx2) = reg.register();
        assert_ne!(a, b);
        reg.answer(&a, "1");
        reg.answer(&b, "2");
        assert_eq!(rx1.blocking_recv().unwrap(), "1");
        assert_eq!(rx2.blocking_recv().unwrap(), "2");
    }
}
