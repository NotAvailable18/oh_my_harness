//! Лимит раундов: на потолке ход не обрывается — после него идёт один финальный
//! запрос без инструментов, и метрики пишутся живыми строками после каждого раунда.

use harness::agent::{run_turn, StreamEvent};
use harness::config::Config;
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

fn cfg(dir: &Path, rounds: usize) -> Config {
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
async fn round_cap_ends_with_a_text_only_wrap_up() {
    let dir = scratch("round-cap");
    let cfg = cfg(&dir, 1);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut answer = String::new();
    let mut notices: Vec<String> = Vec::new();
    let mut live_rounds: Vec<usize> = Vec::new();
    let mut last_round = 0;
    let mut last_is_final = false;
    let mut live_stats: Vec<TurnStats> = Vec::new();
    let mut final_stats: Option<TurnStats> = None;

    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::RoundStart { round, last, .. } => {
                last_round = round;
                last_is_final = last;
            }
            StreamEvent::Delta(s) => answer.push_str(s),
            StreamEvent::Notice(s) => notices.push(s.to_string()),
            StreamEvent::RoundEnd { stats, .. } => live_stats.push(stats.clone()),
            StreamEvent::TurnEnd { stats } => final_stats = Some(stats.clone()),
            _ => {}
        };
        run_turn(&cfg, &mut session, "собери Project_Docs", &[], &mut sink)
            .await
            .unwrap();
    }

    assert!(
        notices.iter().any(|n| n.contains("лимит раундов (1)")),
        "уведомление о лимите: {notices:?}"
    );
    assert_eq!(last_round, 2, "финальный запрос — раунд {last_round}");
    assert!(last_is_final, "финальный раунд помечен как last");
    assert!(answer.contains("Fake-ответ"), "итог после лимита: {answer}");
    for s in &live_stats {
        live_rounds.push(s.rounds);
        assert!(s.partial, "метрика пишется посреди хода");
    }
    assert_eq!(live_rounds, vec![1], "живая метрика после первого раунда");

    let s = final_stats.expect("метрики закрытого хода");
    assert!(s.capped, "ход оборвался на лимите");
    assert_eq!(s.stop_reason(), "лимит раундов");
    assert_eq!(s.rounds, 2, "раунд с инструментом + финальный текстовый");
    assert_eq!(s.tool_calls, 1);
    assert!(!s.partial, "итоговая строка метрик — закрытый ход");

    // на диске: частичная строка первого раунда + итоговая, и сводка считает ход один раз
    let raw = std::fs::read_to_string(&cfg.session_path).unwrap();
    assert_eq!(
        raw.lines().filter(|l| l.contains("\"turn_stats\"")).count(),
        2,
        "живая строка + итоговая"
    );
    let sum = harness::session::session_summary(&session.messages, 8_000, "scripted", "settings");
    assert_eq!(sum["turns"], 1);
    assert_eq!(harness::session::completed_turns(&session.messages), 1);

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn default_round_budget_is_enough_for_a_docs_build() {
    // раньше лимит 12 заканчивался на середине «собери информацию о проекте»;
    // const-блок: если константы понизят в будущем, тест не соберётся
    const {
        assert!(harness::config::DEFAULT_MAX_ROUNDS >= 24);
        assert!(harness::config::DEFAULT_MAX_ROUNDS >= harness::projectinfo::DOCS_ROUNDS);
    };
    let dir = scratch("docs-rounds");
    let cfg = cfg(&dir, 12);
    // GUI не может дать меньше, чем просит сборка документации
    let rounds = harness::projectinfo::DOCS_ROUNDS.max(cfg.max_tool_rounds);
    assert_eq!(rounds, harness::projectinfo::DOCS_ROUNDS);
    std::fs::remove_dir_all(&dir).ok();
}
