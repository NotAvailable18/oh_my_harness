//! Журнал решений (этап 7 `GPT_Audit/11_security_foundation.md`).
//! Приёмка: прогон exec + write_file + MCP-вызов оставляет в audit.jsonl
//! по событию на операцию с корректным actor:
//!   - exec:        policy_decision + exec_start + exec_end;
//!   - write_file:  policy_decision + file_write;
//!   - MCP-вызов:   policy_decision (у MCP-инструментов нет start/end-пар).
//!
//! MCP-часть требует node и демо-сервер `.mcp-test`; без них проверка MCP
//! ограничивается записью policy_decision (гейт проходит до спавна сервера).

use harness::agent::{run_turn, StreamEvent};
use harness::ask::{AskRegistry, Responder};
use harness::config::Config;
use harness::mcp::McpServer;
use harness::policy::PolicyLevels;
use harness::session::Session;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    // Уникально на процесс: старый JSONL/audit.jsonl изменил бы ход теста.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("it-tmp")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Демо-сервер MCP из `.mcp-test` (тот же путь, что в тестах src/mcp.rs).
fn demo_mcp_server(dir: &Path) -> Option<McpServer> {
    let local = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".mcp-test/node_modules/@modelcontextprotocol/server-filesystem/dist/index.js");
    if !local.exists() {
        return None;
    }
    Some(McpServer {
        id: "fs".into(),
        name: "Файлы".into(),
        command: "node".into(),
        args: vec![
            local.to_string_lossy().to_string(),
            dir.to_string_lossy().to_string(),
        ],
        env: Vec::new(),
        tools: Vec::new(),
    })
}

fn cfg_for(dir: &Path, mcp: Vec<McpServer>) -> Config {
    Config {
        extra_system: None,
        name: "Test".into(),
        base_url: "http://unused.invalid/v1".into(),
        model: "scripted".into(),
        api_key: "local".into(),
        // scratch-каталог: write_file «audit-note.txt» попадает внутрь рабочей
        // папки (Allow без Ask), а MCP-серверу есть что отдавать.
        workspace: dir.to_path_buf(),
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
        mcp_servers: mcp,
        ask: AskRegistry::new(),
        responder: Responder::Event,
        skills: None,
        subagents: None,
        extra_tools: None,
        // exec в always_allow: приёмка проверяет журнал исполнения, а не flow
        // подтверждения (его покрывает tests/policy.rs).
        policy: PolicyLevels {
            always_allow: vec!["exec".into()],
            ..Default::default()
        },
        approval: harness::approval::ApprovalRegistry::new(),
        approval_timeout_secs: 30,
        computer_auto_approve: false,
        approval_mode: Default::default(),

        language: None,
    }
}

fn audit_lines(dir: &Path) -> Vec<Value> {
    match std::fs::read_to_string(dir.join("audit.jsonl")) {
        Ok(raw) => raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).expect("audit.jsonl: валидная JSON-строка"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Приёмка: один прогон exec + write_file + MCP-вызов — по событию на операцию,
/// actor у всех событий `chat:<сессия>`, у exec-событий есть длительность.
#[tokio::test(flavor = "multi_thread")]
async fn one_event_per_operation_with_correct_actor() {
    let dir = scratch("audit-run");
    // note.txt — содержимое для MCP read_file.
    std::fs::write(dir.join("note.txt"), "привет mcp").unwrap();
    let mcp = demo_mcp_server(&dir);
    let cfg = cfg_for(&dir, mcp.clone().into_iter().collect());
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut approvals = 0usize;
    let mut mcp_ok: Option<bool> = None;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Approval { .. } => approvals += 1,
            StreamEvent::ToolEnd {
                name, ok, output, ..
            } if name.starts_with("mcp__") => {
                mcp_ok = Some(ok);
                let _ = output;
            }
            _ => {}
        };
        run_turn(&cfg, &mut session, "audit-run тест", &[], &mut sink)
            .await
            .expect("run_turn без паники");
    }

    let lines = audit_lines(&dir);
    assert!(!lines.is_empty(), "audit.jsonl непустой после прогона");

    // У всех записанных событий actor одного вида.
    for v in &lines {
        let actor = v["actor"].as_str().unwrap_or("");
        assert!(
            actor.starts_with("chat:"),
            "actor «{actor}» у события {}",
            v["event"].as_str().unwrap_or("?")
        );
    }

    // exec: ровно policy_decision + exec_start + exec_end, порядок сохранён.
    let exec_events: Vec<&Value> = lines
        .iter()
        .filter(|v| v["action"].as_str() == Some("exec"))
        .collect();
    let kinds: Vec<&str> = exec_events
        .iter()
        .map(|v| v["event"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        kinds,
        vec!["policy_decision", "exec_start", "exec_end"],
        "exec: по событию на фазу, порядок сохранён: {kinds:?}"
    );
    assert_eq!(exec_events[2]["result"].as_str(), Some("ok"));
    assert!(
        exec_events[2]["ms"].is_number(),
        "exec_end содержит длительность"
    );
    assert_eq!(approvals, 0, "exec в always_allow — подтверждение не нужно");

    // write_file: policy_decision + file_write, успех; файл на месте.
    let write_events: Vec<&Value> = lines
        .iter()
        .filter(|v| v["action"].as_str() == Some("write_file"))
        .collect();
    let wkinds: Vec<&str> = write_events
        .iter()
        .map(|v| v["event"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        wkinds,
        vec!["policy_decision", "file_write"],
        "write_file: по событию на операцию: {wkinds:?}"
    );
    assert_eq!(write_events[1]["result"].as_str(), Some("ok"));
    assert!(
        dir.join("audit-note.txt").exists(),
        "файл действительно записан"
    );

    // MCP-вызов: ровно одно policy_decision (гейт до спавна сервера).
    let mcp_events: Vec<&Value> = lines
        .iter()
        .filter(|v| v["action"].as_str() == Some("mcp__fs__read_file"))
        .collect();
    assert_eq!(mcp_events.len(), 1, "MCP-вызов: ровно одно policy_decision");
    assert_eq!(mcp_events[0]["event"].as_str(), Some("policy_decision"));

    // С демон-сервером MCP-вызов действительно отработал: ответ в сессии.
    if mcp.is_some() {
        assert_eq!(mcp_ok, Some(true), "MCP read_file завершился успехом");
        let dumped = std::fs::read_to_string(&cfg.session_path).unwrap();
        assert!(
            dumped.contains("привет mcp"),
            "ответ MCP-сервера попал в сессию"
        );
    }
}

/// Секреты в аргументах не попадают в журнал открытым текстом: вместо значения
/// — маскировка, а перед policy_decision пишется secret_substitution.
#[test]
fn secrets_are_substituted_before_logging() {
    let dir = scratch("audit-secret");
    let audit = harness::audit::AuditLog::near(&dir.join("s.jsonl"));
    let args = serde_json::json!({
        "command": "echo ok",
        "env": ["API_KEY=super-secret-42"],
    });
    audit.policy_decision("chat:s", "exec", Some("exec"), &args, "allow", "");

    let raw = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(
        !raw.contains("super-secret-42"),
        "секрет не попал в журнал открытым текстом: {raw}"
    );
    let lines: Vec<Value> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let subs: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"].as_str() == Some("secret_substitution"))
        .collect();
    assert_eq!(subs.len(), 1, "secret_substitution записан: {lines:?}");
    assert_eq!(subs[0]["result"].as_str(), Some("substituted"));
    let dec = lines
        .iter()
        .find(|v| v["event"].as_str() == Some("policy_decision"))
        .expect("policy_decision есть");
    let logged = dec["args"].to_string();
    assert!(
        !logged.contains("super-secret-42"),
        "в policy_decision аргументы уже redacted: {logged}"
    );
}
