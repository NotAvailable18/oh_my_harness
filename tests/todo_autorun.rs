//! «Автовыполнение» todo-списка: при `config.json: auto_run_tasks = true`
//! завершение задачи автоматически запускает следующую из ВСЕГО списка
//! (сначала «вне очереди»/pinned, затем приоритет, затем время создания),
//! а не только из очереди с queue_position.
//!
//! Отдельный процесс = свои todo.db и config.json — никаких конфликтов глобального
//! DB с другими тестами. Поведение «выключено» (автозапуск только из очереди)
//! покрыто юнит-тестом `db::tests::queue_and_plan_flow`.

use harness::{appcfg, db};

#[test]
fn auto_run_chain_priority_and_pinned() {
    // scratch внутри target/: в песочнице процессы из workspace-каталога не
    // могут создавать каталоги вне workspace, а %TEMP% — как раз вне.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("todo-autorun-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    appcfg::init(&dir);
    let mut cfg = appcfg::load();
    cfg.auto_run_tasks = true;
    cfg.max_concurrent_tasks = 1;
    appcfg::save(&cfg).unwrap();
    db::init(&dir.join("todo.db")).unwrap();
    db::set_starter(Box::new(|id| Ok(format!("s-{id}"))));

    let a = db::add(
        "A high",
        None,
        Some("p"),
        Some("D:/proj/a"),
        None,
        None,
        Some("high"),
    )
    .unwrap();
    let b = db::add(
        "B low",
        None,
        Some("p"),
        Some("D:/proj/b"),
        None,
        None,
        Some("low"),
    )
    .unwrap();
    let c = db::add(
        "C normal",
        None,
        Some("p"),
        Some("D:/proj/c"),
        None,
        None,
        None,
    )
    .unwrap();

    // старт A: слот свободен → doing
    let v = db::start(a.id).unwrap();
    assert_eq!(v["started"], true, "start A: {v}");

    // B и C без слота → в очередь (queue_position)
    let vb = db::start(b.id).unwrap();
    let vc = db::start(c.id).unwrap();
    assert_eq!(vb["queued"], true, "start B: {vb}");
    assert_eq!(vc["queued"], true, "start C: {vc}");

    // complete A → автозапуск из всего списка: C (normal) обгоняет B (low),
    // несмотря на очередь
    let v = db::complete(a.id).unwrap();
    assert_eq!(v["completed"], true);
    let auto = v["auto_started"]["task_id"].as_i64();
    assert_eq!(
        auto,
        Some(c.id),
        "автозапуск должен взять C (приоритет), получен {auto:?}"
    );
    assert_eq!(db::get(c.id).unwrap().unwrap().status, "doing");

    // «вне очереди»: pin B → complete C запускает именно B (несмотря на low)
    assert!(db::set_pinned(b.id, true).unwrap().unwrap().pinned);
    let v = db::complete(c.id).unwrap();
    assert_eq!(v["auto_started"]["task_id"].as_i64(), Some(b.id));
    let b_now = db::get(b.id).unwrap().unwrap();
    assert_eq!(b_now.status, "doing");
    // запуск снимает метку «вне очереди»
    assert!(!b_now.pinned && b_now.pinned_at.is_none());

    // уборка
    db::stop(b.id).ok();
    db::delete(a.id).ok();
    db::delete(b.id).ok();
    db::delete(c.id).ok();
}
