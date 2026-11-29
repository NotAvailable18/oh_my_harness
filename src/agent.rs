use crate::config::Config;
use crate::llm::{chat_stream, LlmDelta};
use crate::prompt::build_system_prompt;
use crate::session::{window_messages, Session};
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
    TurnEnd {
        prompt_tokens: usize,
        completion_tokens: usize,
        reasoning_tokens: usize,
    },
}

/// One user turn: loop model→tools→model until the model stops calling tools.
pub async fn run_turn(
    cfg: &Config,
    session: &mut Session,
    user_text: &str,
    sink: &mut dyn FnMut(StreamEvent<'_>),
) -> Result<()> {
    session.push(json!({ "role": "user", "content": user_text }))?;
    let system = build_system_prompt(cfg);

    let mut totals = (0usize, 0usize, 0usize);
    for round in 1..=cfg.max_tool_rounds {
        sink(StreamEvent::RoundStart { round });
        let history = window_messages(&session.messages, cfg.context_budget_tokens);

        let started = Instant::now();
        let mut reasoning_seen = false;
        let res = chat_stream(cfg, &system, &history, &mut |d| match d {
            LlmDelta::Reasoning(s) => {
                reasoning_seen = true;
                sink(StreamEvent::Reasoning(s));
            }
            LlmDelta::Content(s) => sink(StreamEvent::Delta(s)),
        })
        .await?;

        if reasoning_seen {
            sink(StreamEvent::ReasoningEnd {
                chars: res.reasoning.chars().count(),
                ms: elapsed_ms(started),
            });
        }
        if res.finish == "length" {
            sink(StreamEvent::Notice(
                "model response hit max tokens (finish=length)",
            ));
        }
        totals = (
            totals.0 + res.usage.prompt_tokens,
            totals.1 + res.usage.completion_tokens,
            totals.2 + res.usage.reasoning_tokens,
        );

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
            sink(StreamEvent::TurnEnd {
                prompt_tokens: totals.0,
                completion_tokens: totals.1,
                reasoning_tokens: totals.2,
            });
            return Ok(());
        }

        for call in &res.tool_calls {
            sink(StreamEvent::ToolStart {
                name: &call.name,
                arguments: &call.arguments,
            });
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
            let call_started = Instant::now();
            let out = match tools::execute(&cfg.workspace, &call.name, &args).await {
                Ok(v) => v,
                Err(e) => format!("ERROR: {e:#}"),
            };
            sink(StreamEvent::ToolEnd {
                name: &call.name,
                ok: !out.starts_with("ERROR:"),
                ms: elapsed_ms(call_started),
                output: &out,
            });
            session.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": out
            }))?;
        }
    }

    sink(StreamEvent::Notice("stopped: reached max tool rounds"));
    sink(StreamEvent::TurnEnd {
        prompt_tokens: totals.0,
        completion_tokens: totals.1,
        reasoning_tokens: totals.2,
    });
    Ok(())
}

fn elapsed_ms(t0: Instant) -> u128 {
    Duration::from_secs_f64(t0.elapsed().as_secs_f64()).as_millis()
}
