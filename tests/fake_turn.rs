//! End-to-end agent turn against the scripted provider: no network, no live model.
//! Exercises reasoning → tool call → answer and the metrics that come with it.

use harness::agent::{run_turn, StreamEvent};
use harness::config::Config;
use harness::session::Session;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    // Unique per process: a stale JSONL from an earlier run would change the turn.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("it-tmp")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test(flavor = "multi_thread")]
async fn fake_turn_streams_everything() {
    let dir = scratch("fake-turn");
    let cfg = Config {
        extra_system: None,
        name: "Test".into(),
        base_url: "http://unused.invalid/v1".into(),
        model: "scripted".into(),
        api_key: "local".into(),
        workspace: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        session_path: dir.join("s.jsonl"),
        media_dir: dir.clone(),
        temp_dir: dir.join("temp"),
        context_budget_tokens: 8_000,
        auto_compact: true,
        compact_trigger: harness::compact::DEFAULT_TRIGGER,
        max_tokens: None,
        max_tool_rounds: 4,
        loop_repeats: harness::loopguard::DEFAULT_LOOP_REPEATS,
        show_reasoning: true,
        pretty: false,
        enable_thinking: None,
        reasoning_effort: None,
        reasoning_mode: None,
        reasoning_format: None,
        http2: false,
        http_pool_idle_secs: None,
        fake: true,
        vision: false,
        audio: false,
        stt: Default::default(),
        web: Default::default(),
        stop: harness::cancel::stop_ref(),
        profile_id: "codex".into(),
        profile_prompt: None,
        allowed_tools: Vec::new(),
        mcp_servers: Vec::new(),
        ask: harness::ask::AskRegistry::new(),
        responder: harness::ask::Responder::Event,
        skills: None,
        subagents: None,
        extra_tools: None,
        policy: Default::default(),
        approval: harness::approval::ApprovalRegistry::new(),
        approval_timeout_secs: 5,
        computer_auto_approve: false,
        approval_mode: Default::default(),

        language: None,
    };
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut reasoning = String::new();
    let mut answer = String::new();
    let mut tool_names = vec![];
    let mut tool_ok: Option<bool> = None;
    let mut rounds = 0;
    let mut stats_rounds = 0;
    let mut tok_per_sec = 0.0;

    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::RoundStart { round, .. } => rounds = round,
            StreamEvent::Reasoning(s) => reasoning.push_str(s),
            StreamEvent::Delta(s) => answer.push_str(s),
            StreamEvent::ToolStart { name, .. } => tool_names.push(name.to_string()),
            StreamEvent::ToolEnd { ok, .. } => tool_ok = Some(ok),
            StreamEvent::TurnEnd { stats } => {
                stats_rounds = stats.rounds;
                tok_per_sec = stats.answer_tok_per_sec();
            }
            _ => {}
        };
        run_turn(&cfg, &mut session, "покажи проект", &[], &mut sink)
            .await
            .unwrap();
    }

    assert!(
        reasoning.contains("fake-режиме"),
        "reasoning streamed: {reasoning}"
    );
    assert_eq!(tool_names, vec!["read_file".to_string()]);
    assert_eq!(tool_ok, Some(true));
    assert!(answer.contains("Fake-ответ"), "answer streamed: {answer}");
    assert_eq!(rounds, 2, "two model rounds");
    assert_eq!(stats_rounds, 2);
    assert!(tok_per_sec > 0.0, "answer speed measured");

    // reasoning is stored for replay but stripped from the request window
    let window = harness::session::window_messages(&session.messages, 8_000);
    let assistants: Vec<_> = window
        .iter()
        .filter(|m| m.get("role").and_then(|r| r.as_str()) == Some("assistant"))
        .collect();
    assert_eq!(assistants.len(), 2);
    assert!(
        assistants.iter().all(|m| m.get("reasoning").is_none()),
        "reasoning never leaves the process"
    );

    // the JSONL on disk keeps thinking for later replay
    let raw = std::fs::read_to_string(&cfg.session_path).unwrap();
    assert!(raw.contains("\"reasoning\""));
    std::fs::remove_dir_all(&dir).ok();
}
