//! Прямой прогон хода против живого прокси: ловим переполнение стека без GUI.
use harness::{agent, config::Config};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let session_path = std::env::temp_dir().join("probe-turn.jsonl");
    let cfg = Config {
        name: "probe".into(),
        base_url: "http://127.0.0.1:8080/v1".into(),
        model: "swift-qwen4-IQ3_S".into(),
        api_key: "no".into(),
        workspace: std::path::PathBuf::from(r"D:\AI\Documents\blender_project"),
        session_path: session_path.clone(),
        media_dir: std::env::temp_dir(),
        temp_dir: std::env::temp_dir(),
        context_budget_tokens: 16000,
        auto_compact: false,
        compact_trigger: 0.85,
        max_tokens: None,
        max_tool_rounds: 6,
        loop_repeats: 3,
        show_reasoning: true,
        pretty: false,
        enable_thinking: None,
        reasoning_effort: Some("high".into()),
        reasoning_mode: Some("auto".into()),
        reasoning_format: None,
        http2: false,
        http_pool_idle_secs: Some(0),
        fake: false,
        vision: false,
        audio: false,
        stt: harness::stt::SttSettings::default(),
        web: harness::websearch::WebSettings::default(),
        stop: Arc::new(harness::cancel::StopFlag::default()),
        profile_id: "codex".into(),
        profile_prompt: None,
        allowed_tools: vec!["list_dir".into(), "exec".into(), "list_skills".into()],
        mcp_servers: vec![],
        extra_system: None,
        ask: harness::ask::AskRegistry::default(),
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
    let session = harness::session::Session::load(session_path.clone()).unwrap_or(
        harness::session::Session {
            path: session_path.clone(),
            messages: vec![],
        },
    );
    let mut session = session;
    let sink = &mut |ev: agent::StreamEvent<'_>| {
        eprintln!("[ev] {ev:?}");
    };
    let res = agent::run_turn(&cfg, &mut session, "привет", &[], sink).await;
    eprintln!("[done] ok={}", res.is_ok());
    Ok(())
}
