//! Интеграция сжатия контекста: старый хвост сворачивается в конспект, чат на
//! диске остаётся полным, а запрос к модели становится короче.

use harness::agent::{run_turn, StreamEvent};
use harness::config::Config;
use harness::session::{context_messages, read_summary, Session};
use serde_json::json;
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

fn cfg(dir: &Path, budget: usize) -> Config {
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
        context_budget_tokens: budget,
        auto_compact: true,
        compact_trigger: harness::compact::DEFAULT_TRIGGER,
        max_tokens: None,
        max_tool_rounds: 2,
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
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn long_history_is_compacted_but_the_chat_stays_full() {
    let dir = scratch("compact");
    let cfg = cfg(&dir, 2_000);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();
    for i in 0..14 {
        session
            .push(
                json!({"role": "user", "content": format!("вопрос {i} {}", "текст ".repeat(120))}),
            )
            .unwrap();
        session.push(json!({"role": "assistant", "content": format!("ответ {i} {}", "текст ".repeat(120))})).unwrap();
    }
    let before = session.messages.len();

    let mut notices = Vec::new();
    let mut compacted = false;
    let mut started = 0usize;
    let mut freed = 0usize;
    let mut end_messages = 0usize;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::CompactStart { messages } => started = messages,
            StreamEvent::CompactEnd {
                messages,
                freed_tokens,
                ..
            } => {
                end_messages = messages;
                freed = freed_tokens;
            }
            StreamEvent::TurnEnd { stats } => compacted = stats.compacted,
            _ => {}
        };
        run_turn(&cfg, &mut session, "и что дальше?", &[], &mut sink)
            .await
            .unwrap();
    }

    let sum = read_summary(&session.messages).expect("конспект должен появиться");
    assert!(sum.covered > 0, "что-то свернуто: covered={}", sum.covered);
    assert!(compacted, "в TurnEnd помечено сжатие");
    assert!(
        started > 0,
        "GUI получил CompactStart: {started} сообщений кандидатом"
    );
    assert!(end_messages > 0, "GUI получил CompactEnd");
    assert!(freed > 0, "освобождено токенов: {freed}");

    // чат на диске полнее, чем запрос: старые сообщения никуда не делись
    assert!(session.messages.len() > before + 1);
    let asked = context_messages(&session.messages, cfg.context_budget_tokens, Some(&sum));
    assert!(
        asked.len() < session.messages.len(),
        "запрос короче истории"
    );
    assert!(
        asked[0]["content"].as_str().unwrap().contains("Конспект"),
        "первым идёт конспект"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn auto_compact_off_and_high_threshold_skip_the_work() {
    let dir = scratch("compact-off");
    let mut c1 = cfg(&dir, 2_000);
    c1.auto_compact = false;
    let mut session = Session::load(c1.session_path.clone()).unwrap();
    for i in 0..14 {
        session
            .push(
                json!({"role": "user", "content": format!("вопрос {i} {}", "текст ".repeat(120))}),
            )
            .unwrap();
        session.push(json!({"role": "assistant", "content": format!("ответ {i} {}", "текст ".repeat(120))})).unwrap();
    }
    let mut compacted = false;
    {
        let mut sink = |ev: StreamEvent<'_>| {
            if let StreamEvent::TurnEnd { stats } = ev {
                compacted = stats.compacted
            }
        };
        run_turn(&c1, &mut session, "и что дальше?", &[], &mut sink)
            .await
            .unwrap();
    }
    assert!(!compacted, "автосжатие выключено — ничего не сжимается");
    assert!(read_summary(&session.messages).is_none());

    // порог respected: тот же чат не сжимается при 95% и сжимается при 5%
    let dir2 = scratch("compact-threshold");
    let mut c2 = cfg(&dir2, 2_000);
    c2.compact_trigger = 0.95;
    let mut s2 = Session::load(c2.session_path.clone()).unwrap();
    for i in 0..6 {
        s2.push(json!({"role": "user", "content": format!("вопрос {i} {}", "текст ".repeat(30))}))
            .unwrap();
        s2.push(
            json!({"role": "assistant", "content": format!("ответ {i} {}", "текст ".repeat(30))}),
        )
        .unwrap();
    }
    assert!(
        harness::compact::maybe_compact(&c2, "с", &json!([]), &s2.messages, None)
            .await
            .is_none(),
        "95% бюджета не достигнуто"
    );
    let mut c3 = c2.clone();
    c3.compact_trigger = 0.05;
    assert!(
        harness::compact::maybe_compact(&c3, "с", &json!([]), &s2.messages, None)
            .await
            .is_some(),
        "при 5% сжатие начинается"
    );
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&dir2).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn manual_compact_works_below_the_threshold() {
    let dir = scratch("compact-manual");
    let c3 = cfg(&dir, 8_000);
    let mut session = Session::load(c3.session_path.clone()).unwrap();
    for i in 0..10 {
        session
            .push(json!({"role": "user", "content": format!("вопрос {i} {}", "текст ".repeat(40))}))
            .unwrap();
        session.push(json!({"role": "assistant", "content": format!("ответ {i} {}", "текст ".repeat(40))})).unwrap();
    }
    // ниже порога автосжатие молчит
    assert!(harness::compact::maybe_compact(
        &c3,
        "системный промпт",
        &json!([]),
        &session.messages,
        None
    )
    .await
    .is_none());
    // а ручной вызов сжимает
    let sum = harness::compact::force_compact(&c3, &session.messages, None)
        .await
        .expect("ручное сжатие должно дать конспект");
    assert!(sum.count > 0);
    session
        .push(harness::session::compact_line(
            &sum.text,
            sum.covered,
            sum.count,
        ))
        .unwrap();
    let asked = context_messages(&session.messages, c3.context_budget_tokens, Some(&sum));
    assert!(
        asked.iter().all(|m| m.get("role").is_some()),
        "служебные строки не идут в запрос"
    );
    assert!(asked.len() < session.messages.len());
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn short_history_is_not_compacted() {
    let dir = scratch("compact-short");
    let cfg = cfg(&dir, 8_000);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();
    let mut notices = Vec::new();
    let mut compacted = false;
    let mut started = 0usize;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::CompactStart { messages } => started = messages,
            StreamEvent::TurnEnd { stats } => compacted = stats.compacted,
            _ => {}
        };
        run_turn(&cfg, &mut session, "короткий вопрос", &[], &mut sink)
            .await
            .unwrap();
    }
    assert!(!compacted, "короткий чат не сжимается");
    assert_eq!(started, 0, "CompactStart не приходит, если сжимать нечего");
    assert!(!notices.iter().any(|n| n.contains("контекст сжат")));
    assert!(read_summary(&session.messages).is_none());
    std::fs::remove_dir_all(&dir).ok();
}
