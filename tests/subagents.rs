//! Система суб-агентов end-to-end против scripted-провайдера: spawn → исполнение
//! инструментов → отслеживание (статус/ожидание) → просмотр чата → общение
//! (сообщение главной модели) → реестр на диске. Без сети и живой модели.

use harness::config::Config;
use harness::subagents::{SubagentHub, SubagentOpts, ST_DONE, ST_RUNNING};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    // Unique per process: a stale JSONL/registry from an earlier run would change the turn.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("it-tmp")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cfg_for(dir: &Path, allowed: Vec<&str>) -> Config {
    Config {
        extra_system: None,
        name: "Test".into(),
        base_url: "http://unused.invalid/v1".into(),
        model: "scripted".into(),
        api_key: "local".into(),
        workspace: dir.to_path_buf(),
        session_path: dir.join("main.jsonl"),
        media_dir: dir.to_path_buf(),
        temp_dir: dir.join("temp"),
        context_budget_tokens: 8_000,
        auto_compact: false,
        compact_trigger: harness::compact::DEFAULT_TRIGGER,
        max_tokens: None,
        max_tool_rounds: 6,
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
        allowed_tools: allowed.iter().map(|t| t.to_string()).collect(),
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

/// Ждём итог с потолком: fake-цикл короткий, но тест не должен висеть вечно.
async fn wait_done(hub: &SubagentHub, id: &str) -> String {
    let t0 = Instant::now();
    loop {
        let text = hub
            .wait(id, Some(Duration::from_secs(2)), None)
            .await
            .unwrap();
        if !text.starts_with("TIMEOUT") {
            return text;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "суб-агент так и не завершился"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn spawn_runs_tools_and_reports_result() {
    let dir = scratch("sub-spawn");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file", "read_file"]);

    let info = hub
        .spawn(&cfg, "создай файл отчёта и отчитайся".into(), None)
        .unwrap();
    assert_eq!(info.status, ST_RUNNING);

    let status = wait_done(&hub, &info.id).await;
    assert!(status.contains("[done]"), "статус итога: {status}");

    let got = hub.get(&info.id).unwrap();
    assert_eq!(got.status, ST_DONE);
    assert_eq!(got.rounds, 2, "раунд с инструментом + раунд итога");
    let result = got.result.clone().unwrap_or_default();
    assert!(result.contains("задача выполнена"), "итог: {result}");
    assert!(
        dir.join("subagent-done.txt").exists(),
        "инструмент суб-агента действительно исполнился"
    );

    // просмотр чата: задача, вызов инструмента и итог видны основной модели
    let chat = hub.chat(&info.id, None).unwrap();
    assert!(chat.contains("[Задача от главной модели]"));
    assert!(chat.contains("инструмент write_file ✓"));
    assert!(chat.contains("задача выполнена"));
    let chat_json = hub.chat_json(&info.id, None).unwrap();
    assert!(chat_json["lines"].as_array().unwrap().len() >= 3);

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn parent_message_is_delivered_and_heard() {
    let dir = scratch("sub-msg");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file"]);

    let info = hub
        .spawn(&cfg, "выполни задачу".into(), Some("отчётчик".into()))
        .unwrap();
    assert_eq!(info.name, "отчётчик");
    // сообщение сразу после запуска: fake-цикл успевает принять его до итога
    hub.send(&info.id, "учти: отчитайся словами «сообщение принято»")
        .unwrap();

    let status = wait_done(&hub, &info.id).await;
    assert!(status.contains("[done]"), "статус: {status}");
    let result = hub.get(&info.id).unwrap().result.unwrap_or_default();
    assert!(
        result.contains("сообщение принято"),
        "суб-агент услышал сообщение главной модели: {result}"
    );
    let chat = hub.chat(&info.id, None).unwrap();
    assert!(chat.contains("[Сообщение от главной модели]"));

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn status_text_tracks_everything_and_registry_survives_restart() {
    let dir = scratch("sub-registry");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file"]);

    let info = hub.spawn(&cfg, "задача А".into(), None).unwrap();
    // пока исполняется — статус running виден без ожидания
    let running = hub.status_text(None);
    assert!(running.contains(ST_RUNNING) || running.contains(ST_DONE));
    let one = hub.status_text(Some(&info.id));
    assert!(one.contains(&info.id));

    wait_done(&hub, &info.id).await;
    let all = hub.status_text(None);
    assert!(all.contains("[done]"), "список отслеживает итог: {all}");
    let one = hub.status_text(Some(&info.id));
    assert!(one.contains("итог:"), "подробный статус с итогом: {one}");

    // «рестарт»: новый хаб в той же папке видит реестр и статусы с диска
    let hub2 = SubagentHub::new(dir.join("subagents"));
    let items = hub2.list();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, info.id);
    assert_eq!(items[0].status, ST_DONE);
    assert!(items[0]
        .result
        .clone()
        .unwrap_or_default()
        .contains("задача выполнена"));
    // registry.json валиден и содержит карточку
    let raw = std::fs::read_to_string(dir.join("subagents").join("registry.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["subagents"][0]["id"], json!(info.id));

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn send_to_finished_and_unknown_ids_are_rejected() {
    let dir = scratch("sub-errors");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file"]);

    let info = hub.spawn(&cfg, "быстрая задача".into(), None).unwrap();
    wait_done(&hub, &info.id).await;

    let e = hub.send(&info.id, "позднее сообщение").unwrap_err();
    assert!(
        format!("{e:#}").contains("уже не исполняется"),
        "завершённому сообщение не уходит: {e:#}"
    );
    let e = hub.send("sub-нет-такого", "текст").unwrap_err();
    assert!(
        format!("{e:#}").contains("не найден"),
        "неизвестный id: {e:#}"
    );
    // stop по завершённому — не ошибка, просто «уже не исполняется»
    assert!(!hub.stop(&info.id).unwrap());
    // пустая задача не запускается
    assert!(hub.spawn(&cfg, "   ".into(), None).is_err());

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn wait_is_interrupted_by_the_turn_stop_flag() {
    let dir = scratch("sub-stop");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file"]);

    let info = hub.spawn(&cfg, "долгая задача".into(), None).unwrap();
    // «стоп» главного хода поднят до ожидания: wait должен вернуть управление
    // сразу, а не висеть до итога суб-агента, и погасить его же
    let stop = harness::cancel::stop_ref();
    stop.stop();
    let text = hub.wait(&info.id, None, Some(&stop)).await.unwrap();
    assert!(
        text.contains("остановлено по запросу"),
        "wait прерван стоп-флагом хода: {text}"
    );

    // суб-агент гасится тем же стопом: его цикл увидит флаг и остановится
    let t0 = Instant::now();
    loop {
        let s = hub.get(&info.id).unwrap().status;
        if s != ST_RUNNING {
            assert_eq!(s, "stopped");
            break;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "суб-агент не остановился"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn max_concurrent_is_enforced_and_slot_frees_up() {
    let dir = scratch("sub-max");
    let hub = Arc::new(SubagentHub::new(dir.join("subagents")));
    let cfg = cfg_for(&dir, vec!["write_file"]);

    // лимит 0: спавн запрещён вовсе (настройки «Суб-агенты»)
    hub.set_opts(SubagentOpts {
        max_concurrent: 0,
        ..Default::default()
    });
    let e = hub.spawn(&cfg, "задача".into(), None).unwrap_err();
    assert!(
        format!("{e:#}").contains("лимит одновременных"),
        "при нулевом лимите спавн запрещён: {e:#}"
    );

    // лимит 1: пока первый в работе, второй отклоняется
    hub.set_opts(SubagentOpts {
        max_concurrent: 1,
        ..Default::default()
    });
    let a = hub.spawn(&cfg, "первая задача".into(), None).unwrap();
    let e = hub.spawn(&cfg, "вторая задача".into(), None).unwrap_err();
    assert!(
        format!("{e:#}").contains("лимит одновременных"),
        "занятый слот не отдаётся: {e:#}"
    );

    // после итога слот освобождается
    wait_done(&hub, &a.id).await;
    let b = hub.spawn(&cfg, "вторая задача".into(), None).unwrap();
    wait_done(&hub, &b.id).await;
    assert_eq!(hub.get(&b.id).unwrap().status, ST_DONE);

    std::fs::remove_dir_all(&dir).ok();
}
