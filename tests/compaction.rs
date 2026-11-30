//! Интеграция сжатия контекста: старый хвост сворачивается в конспект, чат на
//! диске остаётся полным, а запрос к модели становится короче.

use harness::agent::{run_turn, StreamEvent};
use harness::config::Config;
use harness::session::{context_messages, read_summary, Session};
use serde_json::json;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("it-tmp")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cfg(dir: &PathBuf, budget: usize) -> Config {
    Config {
        name: "Test".into(),
        base_url: "http://unused.invalid/v1".into(),
        model: "scripted".into(),
        api_key: "local".into(),
        workspace: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        session_path: dir.join("s.jsonl"),
        media_dir: dir.clone(),
        temp_dir: dir.join("temp"),
        context_budget_tokens: budget,
        max_tokens: None,
        max_tool_rounds: 2,
        show_reasoning: true,
        pretty: false,
        enable_thinking: None,
        reasoning_effort: None,
        reasoning_mode: None,
        fake: true,
        vision: false,
        audio: false,
        profile_id: "codex".into(),
        profile_prompt: None,
        allowed_tools: Vec::new(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn long_history_is_compacted_but_the_chat_stays_full() {
    let dir = scratch("compact");
    let cfg = cfg(&dir, 2_000);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();
    for i in 0..14 {
        session.push(json!({"role": "user", "content": format!("вопрос {i} {}", "текст ".repeat(120))})).unwrap();
        session.push(json!({"role": "assistant", "content": format!("ответ {i} {}", "текст ".repeat(120))})).unwrap();
    }
    let before = session.messages.len();

    let mut notices = Vec::new();
    let mut compacted = false;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::TurnEnd { stats } => compacted = stats.compacted,
            _ => {}
        };
        run_turn(&cfg, &mut session, "и что дальше?", &[], &mut sink).await.unwrap();
    }

    let sum = read_summary(&session.messages).expect("конспект должен появиться");
    assert!(sum.covered > 0, "что-то свернуто: covered={}", sum.covered);
    assert!(notices.iter().any(|n| n.contains("контекст сжат")), "notice: {notices:?}");
    assert!(compacted, "в TurnEnd помечено сжатие");

    // чат на диске полнее, чем запрос: старые сообщения никуда не делись
    assert!(session.messages.len() > before + 1);
    let asked = context_messages(&session.messages, cfg.context_budget_tokens, Some(&sum));
    assert!(asked.len() < session.messages.len(), "запрос короче истории");
    assert!(
        asked[0]["content"].as_str().unwrap().contains("Конспект"),
        "первым идёт конспект"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn short_history_is_not_compacted() {
    let dir = scratch("compact-short");
    let cfg = cfg(&dir, 8_000);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();
    let mut notices = Vec::new();
    let mut compacted = false;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::TurnEnd { stats } => compacted = stats.compacted,
            _ => {}
        };
        run_turn(&cfg, &mut session, "короткий вопрос", &[], &mut sink).await.unwrap();
    }
    assert!(!compacted, "короткий чат не сжимается");
    assert!(!notices.iter().any(|n| n.contains("контекст сжат")));
    assert!(read_summary(&session.messages).is_none());
    std::fs::remove_dir_all(&dir).ok();
}
