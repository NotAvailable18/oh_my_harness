//! Инструмент `ask_user`: вопросы уходят одним событием, ответы приходят в реестр.
//! Тест отвечает сам — без сети и без GUI.

use harness::agent::{run_turn, StreamEvent};
use harness::ask::{await_answers, compose, parse_questions, AskRegistry, Responder};
use harness::config::Config;
use harness::session::Session;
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

fn cfg_for(dir: &Path, ask: AskRegistry) -> Config {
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
        auto_compact: false,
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
        ask,
        responder: Responder::Event,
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

/// Вопрос → ответ, как это делает GUI: событие поймали, ответ положили в реестр.
#[tokio::test(flavor = "multi_thread")]
async fn several_questions_travel_as_one_event() {
    let dir = scratch("ask-user");
    let ask = AskRegistry::new();
    let cfg = cfg_for(&dir, ask.clone());
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut outputs: Vec<String> = Vec::new();
    let mut asked: Vec<(String, Vec<String>, bool)> = Vec::new();
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Question { id, items } => {
                assert_eq!(items.len(), 2, "модель спрашивает сразу два уточнения");
                assert!(!id.is_empty(), "событие несёт id вызова");
                for (i, q) in items.iter().enumerate() {
                    assert!(!q.id.is_empty(), "у каждого вопроса свой id");
                    asked.push((q.id.clone(), q.options.to_vec(), q.multi));
                    // ответ приходит из GUI-команды: «2» — второй вариант
                    let answer = if i == 0 { "2" } else { "карточку" };
                    assert!(ask.answer(&q.id, answer));
                }
            }
            StreamEvent::ToolEnd {
                name: "ask_user",
                output,
                ..
            } => outputs.push(output.to_string()),
            _ => {}
        };
        run_turn(&cfg, &mut session, "ask-user тест", &[], &mut sink)
            .await
            .unwrap();
    }

    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].1, vec!["первый".to_string(), "второй".to_string()]);
    assert!(asked[0].2, "первый вопрос с мультивыбором");
    assert_eq!(
        asked[1].1,
        vec!["карточку".to_string(), "сайдбар".to_string()]
    );
    assert!(!asked[1].2, "второй — один выбор");
    assert_eq!(
        outputs,
        vec![
            "1. Какой вариант?\n   ответ: второй\n2. Что доработать?\n   ответ: карточку"
                .to_string()
        ],
        "ответы собраны списком по номерам"
    );
    assert_eq!(ask.open(), 0, "оба вопроса закрыты");
}

/// «Стоп» в GUI снимает ожидание: ход не висит, пока ждёт ответ.
#[tokio::test(flavor = "multi_thread")]
async fn stop_flag_cancels_a_waiting_question() {
    let dir = scratch("ask-stop");
    let ask = AskRegistry::new();
    let cfg = cfg_for(&dir, ask.clone());
    let mut items = parse_questions(&json!({
        "questions": [{ "question": "v", "options": ["a"] }, { "question": "w", "options": ["b"] }]
    }))
    .unwrap();

    let mut rxs = Vec::new();
    for q in &mut items {
        let (id, rx) = cfg.ask.register();
        q.id = id; // id выдаёт реестр, как это делает агент
        rxs.push(rx);
    }
    assert_eq!(items[0].id, "q1");
    assert_eq!(items[1].id, "q2");
    // отвечен только первый — второй ждёт, но стоп важнее ожидания
    assert!(cfg.ask.answer(&items[0].id, "1"), "реестр отвечает");

    cfg.stop.stop();
    let got = await_answers(&cfg, &items, &mut rxs).await.unwrap();
    assert_eq!(got[0], "a", "то, что отвечено, не теряется");
    assert_eq!(got[1], "", "второй вопрос остался без ответа");
    assert_eq!(
        compose(&items, &got),
        "1. v\n   ответ: a",
        "пропущенный ответ не попадает в текст"
    );
    assert_eq!(cfg.ask.open(), 1, "второй вопрос всё ещё числится открытым");
}
