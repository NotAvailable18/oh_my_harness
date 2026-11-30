use crate::config::Config;
use crate::llm::{chat_stream, LlmDelta};
use crate::metrics::TurnStats;
use crate::prompt::build_system_prompt;
use crate::session::Session;
use crate::tools;
use anyhow::Result;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// What happened inside one user turn, in order, for whatever renders it
/// (REPL today, Tauri timeline in Phase 2).
#[derive(Debug)]
pub enum StreamEvent<'a> {
    RoundStart { round: usize },
    Reasoning(&'a str),
    ReasoningEnd { chars: usize, ms: u128 },
    Delta(&'a str),
    ToolStart {
        name: &'a str,
        arguments: &'a str,
    },
    ToolEnd {
        name: &'a str,
        ok: bool,
        ms: u128,
        output: &'a str,
    },
    Notice(&'a str),
    /// Ядро начало сжимать контекст (служебный запрос к модели-конспектору).
    CompactStart { messages: usize },
    /// Сжатие готово: сколько сообщений свернуто и сколько токенов освобождено.
    CompactEnd {
        messages: usize,
        freed_tokens: usize,
        summary_tokens: usize,
        ms: u128,
    },
    /// Full turn accounting: phases, tokens, speeds.
    TurnEnd { stats: &'a TurnStats },
}

/// One user turn: loop model→tools→model until the model stops calling tools.
/// `attachments` — файлы/голос из GUI; неподдерживаемые уходят в Notice, а не молча.
pub async fn run_turn(
    cfg: &Config,
    session: &mut Session,
    user_text: &str,
    attachments: &[crate::attachments::Attachment],
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    let (content, skipped) =
        crate::attachments::user_content(user_text, attachments, cfg.vision, cfg.audio);
    if !skipped.is_empty() {
        let note = format!(
            "вложения не отправлены (модель {} их не принимает): {}",
            cfg.model,
            skipped.join(", ")
        );
        sink(StreamEvent::Notice(&note));
    }
    session.push(json!({ "role": "user", "content": content }))?;
    // медиа (картинки/аудио) сохраняем в папке данных проекта: предпросмотр,
    // воспроизведение, выгрузка. В запрос это не попадает — служебная строка типа `meta`.
    let saved = crate::attachments::save_media(&cfg.media_dir, attachments);
    if !saved.is_empty() {
        session.push(json!({
            "type": "meta",
            "media": saved.iter().map(|(p, n)| json!({ "path": p, "name": n })).collect::<Vec<_>>()
        }))?;
        let note = format!("сохранено в сессию: {}", saved.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(", "));
        sink(StreamEvent::Notice(&note));
    }
    let system = build_system_prompt(cfg);
    let turn_started = Instant::now();
    let mut stats = TurnStats::default();

    // Сжатие контекста: старая часть уходит в конспект, чат на диске не трогается.
    let tool_schemas = tools::schemas_for(&cfg.allowed_tools);
    let existing = crate::session::read_summary(&session.messages);
    if crate::compact::should_compact(cfg, &system, &tool_schemas, &session.messages) {
        let from = existing.as_ref().map(|s| s.covered).unwrap_or(0);
        let candidates = session.messages[from..]
            .iter()
            .filter(|m| !crate::session::is_service(m))
            .count();
        sink(StreamEvent::CompactStart { messages: candidates });
        let t0 = Instant::now();
        match crate::compact::run_compact(cfg, &session.messages, existing.as_ref(), crate::compact::KEEP_GROUPS).await
        {
            Some(sum) => {
                let freed = crate::session::estimate_tokens(
                    &session.messages[from..sum.covered.min(session.messages.len())]
                        .iter()
                        .filter(|m| !crate::session::is_service(m))
                        .map(|m| m.to_string())
                        .collect::<String>()
                        .as_str(),
                );
                session.push(crate::session::compact_line(&sum.text, sum.covered, sum.count))?;
                stats.compacted = true;
                sink(StreamEvent::CompactEnd {
                    messages: sum.count,
                    freed_tokens: freed,
                    summary_tokens: crate::session::estimate_tokens(&sum.text),
                    ms: elapsed_ms(t0),
                });
            }
            None => sink(StreamEvent::Notice(
                "сжатие не удалось: история слишком короткая или конспект пустой",
            )),
        }
    }

    for round in 1..=cfg.max_tool_rounds {
        sink(StreamEvent::RoundStart { round });
        let history = crate::session::context_messages(
            &session.messages,
            cfg.context_budget_tokens,
            crate::session::read_summary(&session.messages).as_ref(),
        );

        // Reasoning closes as soon as the answer starts (or when the stream ends).
        let mut reasoning_open = false;
        let res = chat_stream(cfg, &system, &history, &mut |d| match d {
            LlmDelta::Reasoning(s) => {
                reasoning_open = true;
                sink(StreamEvent::Reasoning(s));
            }
            LlmDelta::Content(s) => {
                if reasoning_open {
                    sink(StreamEvent::ReasoningEnd {
                        chars: s.chars().count(),
                        ms: 0,
                    });
                    reasoning_open = false;
                }
                sink(StreamEvent::Delta(s));
            }
        })
        .await?;

        if reasoning_open {
            sink(StreamEvent::ReasoningEnd {
                chars: res.reasoning.chars().count(),
                ms: res.metrics.reasoning_ms,
            });
        }
        if res.finish == "length" {
            sink(StreamEvent::Notice(
                "model response hit max tokens (finish=length)",
            ));
        }
        stats.add_round(&res.metrics);
        stats.finish = res.finish.clone();
        stats.context_tokens = res.metrics.prompt_tokens;

        // `reasoning` is display/replay state: session.rs keeps it on disk and
        // strips it from every request body.
        let mut msg = json!({ "role": "assistant", "content": res.text });
        if !res.reasoning.is_empty() {
            msg["reasoning"] = json!(res.reasoning);
        }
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
        session.push(msg)?;

        if res.tool_calls.is_empty() {
            finish_turn(session, &mut stats, turn_started, sink)?;
            return Ok(());
        }

        for call in &res.tool_calls {
            sink(StreamEvent::ToolStart {
                name: &call.name,
                arguments: &call.arguments,
            });
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
            let call_started = Instant::now();
            // профиль может запрещать инструменты: отказ вместо исполнения
            let out = if !crate::tools::is_allowed(&cfg.allowed_tools, &call.name) {
                format!(
                    "ERROR: инструмент «{}» не разрешён профилем «{}»",
                    call.name, cfg.profile_id
                )
            } else {
                match tools::execute_in(&cfg.workspace, &cfg.temp_dir, "temp", &call.name, &args).await {
                    Ok(v) => v,
                    Err(e) => format!("ERROR: {e:#}"),
                }
            };
            let ms = elapsed_ms(call_started);
            stats.tools_ms += ms;
            stats.tool_calls += 1;
            if out.starts_with("ERROR:") {
                stats.tool_errors += 1;
            }
            sink(StreamEvent::ToolEnd {
                name: &call.name,
                ok: !out.starts_with("ERROR:"),
                ms,
                output: &out,
            });
            session.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": out
            }))?;
            // Phase 3: на vision-моделях снимок уходит следующим сообщением как image_url.
            if call.name == "screenshot" && cfg.vision && !out.starts_with("ERROR:") {
                if let Some(rel) = out.split_whitespace().find(|t| t.starts_with("shots/")) {
                    let path = cfg.workspace.join(rel.trim_end_matches(','));
                    if let Some(url) = crate::screenshots::png_data_url(&path, 2_000_000) {
                        session.push(json!({
                            "role": "user",
                            "content": [
                                {"type": "text", "text": format!("Снимок {rel}, снят инструментом screenshot.")},
                                {"type": "image_url", "image_url": {"url": url}}
                            ]
                        }))?;
                    }
                }
            }
        }
    }

    sink(StreamEvent::Notice("stopped: reached max tool rounds"));
    finish_turn(session, &mut stats, turn_started, sink)?;
    Ok(())
}

/// Итог хода: метрики пишутся в JSONL служебной строкой (`turn_stats`), чтобы GUI
/// восстанавливал сводку при открытии старой сессии; затем событие TurnEnd.
fn finish_turn(
    session: &mut Session,
    stats: &mut TurnStats,
    t0: Instant,
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    stats.total_ms = elapsed_ms(t0);
    session.push(crate::session::turn_stats_line(stats))?;
    sink(StreamEvent::TurnEnd { stats });
    Ok(())
}

fn elapsed_ms(t0: Instant) -> u128 {
    Duration::from_secs_f64(t0.elapsed().as_secs_f64()).as_millis()
}
