//! Policy Engine и Approval flow (этап 6 `GPT_Audit/11_security_foundation.md`).
//! Приёмки: (1) exec вне always-allow проходит через Ask — в журнале
//! «запрошено/подтверждено» с точными аргументами; (2) Deny не достигает
//! исполнителя; (3) `ask_user` остаётся отдельным механизмом (никаких approval-
//! событий). Плюс: таймаут подтверждения = отказ, ход продолжается.

use harness::agent::{run_turn, StreamEvent};
use harness::ask::{AskRegistry, Responder};
use harness::config::Config;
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

fn cfg_for(dir: &Path, approval_timeout_secs: u64) -> Config {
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
        ask: AskRegistry::new(),
        responder: Responder::Event,
        skills: None,
        subagents: None,
        extra_tools: None,
        policy: Default::default(),
        approval: harness::approval::ApprovalRegistry::new(),
        approval_timeout_secs,
        computer_auto_approve: false,
        approval_mode: Default::default(),

        language: None,
    }
}

/// Прочитать audit.jsonl рядом с сессией. Файл может отсутствовать — это
/// законно: журнал пишется только решениями policy-движка (ask_user мимо него).
fn audit_lines(dir: &Path) -> Vec<Value> {
    match std::fs::read_to_string(dir.join("audit.jsonl")) {
        Ok(raw) => raw
            .lines()
            .map(|l| serde_json::from_str(l).expect("audit.jsonl: валидная JSON-строка"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn has_content(messages: &[Value], needle: &str) -> bool {
    messages.iter().any(|m| {
        m.get("content")
            .and_then(Value::as_str)
            .is_some_and(|c| c.contains(needle))
    })
}

/// Приёмка 1: exec вне always-allow → Ask; подтверждение из «GUI» (sink отвечает
/// в реестр до ожидания); инструмент исполняется; в журнале — запрошено и
/// подтверждено с ТОЧНЫМИ аргументами и корректным actor.
#[tokio::test(flavor = "multi_thread")]
async fn exec_goes_through_ask_and_runs_after_approval() {
    let dir = scratch("policy-ask");
    // в Project-режиме exec уже авто-одобрен политикой; Ask на команду живёт
    // в режиме «только чтение» — на него тест и переключён
    let mut cfg = cfg_for(&dir, 30);
    cfg.approval_mode = harness::policy::ApprovalMode::Read;
    let approval = cfg.approval.clone();
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut approvals: Vec<(String, String, Value, String)> = Vec::new();
    let mut tool_ok: Option<bool> = None;
    let mut tool_output = String::new();
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Approval {
                id,
                tool,
                args,
                reason,
            } => {
                approvals.push((
                    id.to_string(),
                    tool.to_string(),
                    args.clone(),
                    reason.to_string(),
                ));
                // как GUI: решение приходит командой answer_approval до таймаута
                assert!(approval.answer(id, true), "подтверждение открыто");
            }
            StreamEvent::ToolEnd {
                name: "exec",
                ok,
                output,
                ..
            } => {
                tool_ok = Some(ok);
                tool_output = output.to_string();
            }
            _ => {}
        };
        run_turn(
            &cfg,
            &mut session,
            "policy-exec: выполни команду",
            &[],
            &mut sink,
        )
        .await
        .unwrap();
    }

    // Ask был ровно один, с точными аргументами команды
    assert_eq!(approvals.len(), 1, "exec вне always-allow → один Ask");
    let (aid, tool, args, reason) = &approvals[0];
    assert_eq!(tool, "exec");
    assert_eq!(args["command"], "echo hi");
    assert!(!reason.is_empty(), " Ask несёт причину");
    assert_eq!(tool_ok, Some(true), "после подтверждения exec исполнен");
    assert!(
        tool_output.contains("hi"),
        "вывод工具的 виден: {tool_output}"
    );
    assert_eq!(approval.open(), 0, "подтверждение закрыто");

    // Журнал: policy_decision(ask) → approval_request → approval_result(approved)
    let lines = audit_lines(&dir);
    let decisions: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"] == "policy_decision" && v["action"] == "exec")
        .collect();
    assert_eq!(decisions.len(), 1, "одно решение политики на вызов");
    assert_eq!(decisions[0]["result"], "ask");
    assert_eq!(decisions[0]["target"], "echo hi", "цель — точная команда");
    assert_eq!(decisions[0]["args"]["command"], "echo hi");
    assert!(
        decisions[0]["actor"]
            .as_str()
            .is_some_and(|a| a.starts_with("chat:")),
        "actor: {}",
        decisions[0]["actor"]
    );
    let requests: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"] == "approval_request")
        .collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["target"], aid.as_str());
    assert_eq!(requests[0]["args"]["command"], "echo hi");
    let results: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"] == "approval_result")
        .collect();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["result"], "approved");
    assert_eq!(results[0]["target"], aid.as_str());
}

/// Приёмка 2: `format c:` — стоп-лист check_exec_safety → Deny ДО исполнителя.
/// Approval-события нет вовсе; в журнале только решение deny; ход продолжается.
#[tokio::test(flavor = "multi_thread")]
async fn dangerous_exec_is_denied_before_execution() {
    let dir = scratch("policy-deny");
    let cfg = cfg_for(&dir, 30);
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut approvals = 0;
    let mut answers = String::new();
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Approval { .. } => approvals += 1,
            StreamEvent::Delta(s) => answers.push_str(s),
            _ => {}
        };
        run_turn(
            &cfg,
            &mut session,
            "policy-deny: выполни format",
            &[],
            &mut sink,
        )
        .await
        .unwrap();
    }

    assert_eq!(approvals, 0, "deny не доходит до подтверждения");
    assert!(
        has_content(&session.messages, "DENIED"),
        "инструмент вернул DENIED вместо исполнения"
    );
    assert!(
        has_content(&session.messages, "exec policy"),
        "причина — стоп-лист exec"
    );
    assert!(
        answers.contains("Fake-ответ"),
        "ход продолжается после deny"
    );

    // Журнал: только решение политики (deny), без запросов подтверждения
    let lines = audit_lines(&dir);
    let decisions: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"] == "policy_decision" && v["action"] == "exec")
        .collect();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["result"], "deny");
    assert_eq!(decisions[0]["target"], "format c:");
    assert!(decisions[0]["reason"]
        .as_str()
        .is_some_and(|r| r.contains("exec policy")));
    assert!(
        !lines.iter().any(|v| v["event"] == "approval_request"),
        "deny не порождает approval_request"
    );
    assert!(
        !lines.iter().any(|v| v["event"] == "approval_result"),
        "deny не порождает approval_result"
    );
}

/// Таймаут подтверждения = отказ: ход не зависает, инструмент не исполняется,
/// в журнале — «отклонено» с причиной таймаута.
#[tokio::test(flavor = "multi_thread")]
async fn approval_timeout_denies_and_turn_continues() {
    let dir = scratch("policy-timeout");
    let mut cfg = cfg_for(&dir, 1); // 1 с — тест не должен ждать долго
    cfg.approval_mode = harness::policy::ApprovalMode::Read;
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut approvals = 0;
    let mut answers = String::new();
    {
        // «GUI» молчит: подтверждение висит до дедлайна
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Approval { .. } => approvals += 1,
            StreamEvent::Delta(s) => answers.push_str(s),
            _ => {}
        };
        run_turn(
            &cfg,
            &mut session,
            "policy-exec: выполни команду",
            &[],
            &mut sink,
        )
        .await
        .unwrap();
    }

    assert_eq!(approvals, 1, "Ask всё же был — просто без ответа");
    assert!(has_content(&session.messages, "DENIED"), "таймаут → DENIED");
    assert!(
        has_content(&session.messages, "таймаут"),
        "причина — таймаут"
    );
    assert!(answers.contains("Fake-ответ"), "ход продолжается");

    let lines = audit_lines(&dir);
    let results: Vec<&Value> = lines
        .iter()
        .filter(|v| v["event"] == "approval_result")
        .collect();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["result"], "rejected");
    assert!(results[0]["reason"]
        .as_str()
        .is_some_and(|r| r.contains("таймаут")));
}

/// Приёмка 3: `ask_user` — отдельный механизм: вопросы идут событием Question,
/// confirm-событий нет, журнал решений по ask_user не пишется.
#[tokio::test(flavor = "multi_thread")]
async fn ask_user_stays_separate_from_approval() {
    let dir = scratch("policy-ask-user");
    let ask = AskRegistry::new();
    let mut cfg = cfg_for(&dir, 5);
    cfg.ask = ask.clone();
    let mut session = Session::load(cfg.session_path.clone()).unwrap();

    let mut approvals = 0;
    let mut questions = 0;
    {
        let mut sink = |ev: StreamEvent<'_>| match ev {
            StreamEvent::Approval { .. } => approvals += 1,
            StreamEvent::Question { items, .. } => {
                questions += items.len();
                for q in items.iter() {
                    assert!(ask.answer(&q.id, "1"));
                }
            }
            _ => {}
        };
        run_turn(&cfg, &mut session, "ask-user тест", &[], &mut sink)
            .await
            .unwrap();
    }

    assert_eq!(questions, 2, "ask_user сработал как обычно");
    assert_eq!(approvals, 0, "ask_user не проходит через policy-гейт");
    // Журнал либо отсутствует, либо в нём нет решений по ask_user
    let lines = audit_lines(&dir);
    assert!(
        !lines
            .iter()
            .any(|v| v["event"] == "policy_decision" && v["action"] == "ask_user"),
        "ask_user не попадает в журнал решений"
    );
}
