//! Защита от цикла: модель повторяет один и тот же вызов — guard предупреждает,
//! потом останавливает ход и даёт финальный итог без инструментов. Лимит раундов
//! остаётся как потолок затрат, но циклы ловятся раньше и по делу.

use harness::agent::{run_turn, StreamEvent};
use harness::config::Config;
use harness::loopguard::DEFAULT_LOOP_REPEATS;
use harness::metrics::TurnStats;
use harness::session::Session;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("it-tmp")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cfg(dir: &Path, rounds: usize, repeats: usize) -> Config {
    Config {
        extra_system: None,
        name: "Test".into(),
        base_url: "http://unused.invalid/v1".into(),
        model: "scripted".into(),
        api_key: "local".into(),
        workspace: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        session_path: dir.join("s.jsonl"),
        media_dir: dir.to_path_buf(),
        temp_dir: dir.join("temp"),
        context_budget_tokens: 8_000,
        auto_compact: true,
        compact_trigger: harness::compact::DEFAULT_TRIGGER,
        max_tokens: None,
        max_tool_rounds: rounds,
        loop_repeats: repeats,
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
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_call_warns_then_stops_as_a_loop() {
    let dir = scratch("loop-guard");
    // потолок далеко, цикл ловится по повторам
    let cfg = cfg(&dir, 40, DEFAULT_LOOP_REPEATS);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut notices: Vec<String> = Vec::new();
    let mut tool_calls = 0usize;
    let mut final_stats: Option<TurnStats> = None;

    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::ToolStart { .. } => tool_calls += 1,
            StreamEvent::TurnEnd { stats } => final_stats = Some(stats.clone()),
            _ => {}
        };
        run_turn(&cfg, &mut session, "проверка loop-guard", &[], &mut sink)
            .await
            .unwrap();
    }

    let warns: Vec<&String> = notices.iter().filter(|n| n.contains("повтор:")).collect();
    assert_eq!(warns.len(), 1, "предупреждение до остановки: {notices:?}");
    assert!(
        notices.iter().any(|n| n.contains("остановка: цикл")),
        "уведомление о цикле: {notices:?}"
    );
    assert_eq!(
        tool_calls, DEFAULT_LOOP_REPEATS,
        "остановили на третьем одинаковом вызове"
    );

    let s = final_stats.expect("метрики закрытого хода");
    assert!(s.looped, "ход остановлен защитой от цикла");
    assert!(!s.capped, "это не лимит раундов");
    assert_eq!(s.stop_reason(), "цикл: повторяющиеся вызовы");

    // предупреждение видно модели: оно лежит в истории как отдельное сообщение
    let warned = session
        .messages
        .iter()
        .filter(|m| m.get("role").and_then(serde_json::Value::as_str) == Some("user"))
        .filter(|m| {
            m.get("content")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .contains("тот же результат")
        })
        .count();
    assert_eq!(warned, 1, "модель получила предупреждение");

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn loop_threshold_can_be_two() {
    let dir = scratch("loop-guard-2");
    let cfg = cfg(&dir, 40, 2);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut notices: Vec<String> = Vec::new();
    let mut tool_calls = 0usize;

    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::ToolStart { .. } => tool_calls += 1,
            _ => {}
        };
        run_turn(&cfg, &mut session, "проверка loop-guard", &[], &mut sink)
            .await
            .unwrap();
    }

    assert_eq!(tool_calls, 2, "порог 2: останавливает на втором повторе");
    assert!(
        notices.iter().any(|n| n.contains("остановка: цикл")),
        "{notices:?}"
    );

    std::fs::remove_dir_all(&dir).ok();
}
