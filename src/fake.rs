//! Scripted provider (`fake: true` in settings): no network, deterministic stream.
//! Used by UI tests and screenshots — the whole pipeline (reasoning → tool → answer
//! → metrics) runs exactly as with a live model.

use crate::llm::{ChatResult, LlmDelta, ToolCall, Usage};
use crate::metrics::{ProviderTimings, RoundMetrics};
use serde_json::Value;
use std::time::{Duration, Instant};

const PACING: Duration = Duration::from_millis(35);

async fn drip(
    on_delta: &mut (dyn FnMut(&LlmDelta) + Send),
    kind: fn(String) -> LlmDelta,
    parts: &[&str],
) {
    for p in parts {
        on_delta(&kind(p.to_string()));
        tokio::time::sleep(PACING).await;
    }
}

/// How many model rounds already happened in this session.
fn rounds_done(history: &[Value]) -> usize {
    history
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
        .count()
}

pub async fn chat_fake(
    system: &str,
    history: &[Value],
    on_delta: &mut (dyn FnMut(&LlmDelta) + Send),
) -> ChatResult {
    let round = rounds_done(history);
    let started = Instant::now();

    // запрос конспектора (сжатие контекста) — свой скрипт, без tool_calls
    if system.contains("сжимаешь историю") {
        let answer = "Контекст сжат в конспект: обсуждали структуру ядра, прочитан README, \
решение — GUI подключается к тому же ядру через IPC. Дальше отвечают по этому конспекту.";
        let refs: Vec<&str> = answer.split_inclusive(' ').collect();
        drip(on_delta, LlmDelta::Content, &refs).await;
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let prompt_tokens =
            (system.len() + history.iter().map(|m| m.to_string().len()).sum::<usize>()) / 4 + 40;
        return ChatResult {
            text: answer.to_string(),
            reasoning: String::new(),
            tool_calls: Vec::new(),
            finish: "stop".to_string(),
            usage: Usage {
                prompt_tokens,
                completion_tokens: answer_tokens(answer),
                reasoning_tokens: 0,
                cached_tokens: 0,
            },
            metrics: RoundMetrics {
                provider: Some(ProviderTimings {
                    prompt_ms: 90.0,
                    predicted_ms: elapsed_ms,
                    prompt_per_second: 30.0,
                    predicted_per_second: 38.0,
                }),
                ..Default::default()
            },
        };
    }

    // Скрипт суб-агента (системный промпт из subagents.rs): раунд 0 — вызов
    // инструмента (проверяем, что цикл суб-агента действительно исполняет),
    // раунд 1 — итог; если главная модель успела отправить сообщение, итог его
    // упоминает (проверка общения между ними).
    if system.contains("САБ-АГЕНТ") {
        let round = rounds_done(history);
        if round == 0 {
            drip(
                on_delta,
                LlmDelta::Reasoning,
                &["Задача ясна. ", "Выполняю ", "инструмент."],
            )
            .await;
            return ChatResult {
                text: String::new(),
                reasoning: "Задача ясна. Выполняю инструмент.".into(),
                tool_calls: vec![ToolCall {
                    id: "fake-sub-call-1".into(),
                    name: "write_file".into(),
                    arguments:
                        "{\"path\":\"subagent-done.txt\",\"content\":\"выполнено суб-агентом\"}"
                            .into(),
                }],
                finish: "tool_calls".to_string(),
                usage: Usage {
                    prompt_tokens: 200,
                    completion_tokens: 30,
                    reasoning_tokens: 12,
                    cached_tokens: 0,
                },
                metrics: RoundMetrics::default(),
            };
        }
        let heard = history.iter().any(|m| {
            m.get("role").and_then(Value::as_str) == Some("user")
                && m.get("content")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.contains("[Сообщение от главной модели]"))
        });
        let answer = if heard {
            "Саб-агент отчитался: сообщение принято, файл записан, задача выполнена."
        } else {
            "Саб-агент отчитался: файл записан, задача выполнена."
        };
        drip(
            on_delta,
            LlmDelta::Content,
            &answer.split_inclusive(' ').collect::<Vec<_>>(),
        )
        .await;
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        return ChatResult {
            text: answer.to_string(),
            reasoning: String::new(),
            tool_calls: Vec::new(),
            finish: "stop".to_string(),
            usage: Usage {
                prompt_tokens: 300,
                completion_tokens: answer_tokens(answer),
                reasoning_tokens: 0,
                cached_tokens: 0,
            },
            metrics: RoundMetrics {
                provider: Some(ProviderTimings {
                    prompt_ms: 60.0,
                    predicted_ms: elapsed_ms,
                    prompt_per_second: 40.0,
                    predicted_per_second: 45.0,
                }),
                ..Default::default()
            },
        };
    }

    let mut text = String::new();
    let reasoning;
    let mut calls = Vec::new();
    let finish;

    // Скрипт для проверки защиты от цикла: модель повторяет один и тот же вызов
    // подряд, пока её не остановит guard.
    let looping = history.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains("loop-guard"))
    });

    // скрипт для `ask_user`: модель задаёт вопрос и ждёт ответ (тест отвечает сам)
    let asking = history.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains("ask-user"))
    });

    // Policy engine (этап 6): модель вызывает exec — тест проверяет Ask/Deny-потоки.
    // «policy-exec» — безопасная команда (Ask → подтверждено → исполняется);
    // «policy-deny» — `format c:` из стоп-листа check_exec_safety (Deny до всегда-allow).
    let policy_exec = history.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains("policy-exec"))
    });
    let policy_deny = history.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains("policy-deny"))
    });

    // Этап 7: «audit-run» — за один ход модель вызывает exec + write_file +
    // MCP-инструмент; тест проверяет, что в журнале по событию на операцию.
    let audit_run = history.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains("audit-run"))
    });

    if round == 0 || looping {
        let parts: [&str; 3] = if looping {
            ["Тот же вызов ", "с тем же ", "результатом."]
        } else if asking {
            ["Не хватает данных, ", "спрошу сразу ", "два уточнения."]
        } else {
            ["Пользователь ", "спрашивает в fake-режиме. ", "Проверю "]
        };
        drip(on_delta, LlmDelta::Reasoning, &parts).await;
        reasoning = parts.concat();
        // tool_calls arrive without a content delta
        let scripted: Vec<(&str, &str)> = if audit_run {
            vec![
                ("exec", "{\"command\":\"echo hi\"}"),
                (
                    "write_file",
                    "{\"path\":\"audit-note.txt\",\"content\":\"этап 7\"}",
                ),
                ("mcp__fs__read_file", "{\"path\":\"note.txt\"}"),
            ]
        } else if asking {
            vec![(
                "ask_user",
                "{\"questions\":[{\"question\":\"Какой вариант?\",\"options\":[\"первый\",\"второй\"],\"multi\":true},{\"question\":\"Что доработать?\",\"options\":[\"карточку\",\"сайдбар\"]}]}",
            )]
        } else if policy_exec {
            vec![("exec", "{\"command\":\"echo hi\"}")]
        } else if policy_deny {
            vec![("exec", "{\"command\":\"format c:\"}")]
        } else {
            vec![("read_file", "{\"path\":\"README.md\",\"limit\":6}")]
        };
        for (i, (name, args)) in scripted.iter().enumerate() {
            calls.push(ToolCall {
                id: format!("fake-call-{}-{}", round + 1, i + 1),
                name: name.to_string(),
                arguments: args.to_string(),
            });
        }
        finish = "tool_calls";
    } else {
        let parts = [
            "Файл прочитан. ",
            "Соберу короткий ответ ",
            "по структуре проекта.",
        ];
        drip(on_delta, LlmDelta::Reasoning, &parts).await;
        reasoning = parts.concat();
        let answer = "Fake-ответ: это Rust-ядро харнесса — `src/` с агентным циклом, SSE-парсером, JSONL-сессиями, инструментами и рендером. GUI на Tauri 2 подключается к этому же ядру через IPC.";
        // chunk by chars, never mid-multibyte
        let chars: Vec<char> = answer.chars().collect();
        let third = chars.len() / 3;
        let parts: [String; 3] = [
            chars[..third].iter().collect(),
            chars[third..2 * third].iter().collect(),
            chars[2 * third..].iter().collect(),
        ];
        let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
        drip(on_delta, LlmDelta::Content, &refs).await;
        text = answer.to_string();
        finish = "stop";
    }

    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let prompt_tokens =
        (system.len() + history.iter().map(|m| m.to_string().len()).sum::<usize>()) / 4 + 120;
    let reasoning_tokens = if round == 0 { 26 } else { 18 };
    let completion_tokens = if round == 0 {
        reasoning_tokens + 24
    } else {
        reasoning_tokens + answer_tokens(&text)
    };

    ChatResult {
        text,
        reasoning,
        tool_calls: calls,
        finish: finish.to_string(),
        usage: Usage {
            prompt_tokens,
            completion_tokens,
            reasoning_tokens,
            cached_tokens: prompt_tokens / 2,
        },
        metrics: RoundMetrics {
            provider: Some(ProviderTimings {
                prompt_ms: 180.0,
                predicted_ms: elapsed_ms,
                prompt_per_second: 24.0,
                predicted_per_second: 41.5,
            }),
            ..Default::default()
        },
    }
}

fn answer_tokens(text: &str) -> usize {
    text.chars().count() / 4
}
