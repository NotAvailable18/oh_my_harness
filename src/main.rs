use anyhow::Result;
use harness::{agent, compact, config, render, screenshots, session};
use std::io::Write;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, BufReader};

/// `harness shot` — снимок без агента: для скриншотов интерфейса и смоук-теста Phase 3.
async fn shot_mode(args: &[String]) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = config::discover_root(&cwd, std::env::current_exe().ok().as_deref());
    let mut req = screenshots::ShotRequest::default();

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--target" if i + 1 < args.len() => {
                req.target = args[i + 1].clone();
                i += 2;
            }
            "--window" if i + 1 < args.len() => {
                req.target = "window".into();
                req.title = Some(args[i + 1].clone());
                i += 2;
            }
            "--pid" if i + 1 < args.len() => {
                req.target = "window".into();
                req.pid = Some(args[i + 1].parse::<i64>()?);
                i += 2;
            }
            "--monitor" if i + 1 < args.len() => {
                req.target = "screen".into();
                req.monitor = Some(args[i + 1].parse::<usize>()?);
                i += 2;
            }
            "--label" if i + 1 < args.len() => {
                req.label = Some(args[i + 1].clone());
                i += 2;
            }
            "--help" | "-h" => {
                println!(
                    "usage: harness shot [--target screen|window|list] [--window TITLE] [--pid N] [--monitor N] [--label NAME]"
                );
                return Ok(());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return Ok(());
            }
        }
    }
    if req.target.is_empty() {
        req.target = "screen".into();
    }
    if req.target == "list" {
        println!("{}", screenshots::window_list()?);
        return Ok(());
    }
    let shot = tokio::task::spawn_blocking(move || {
        screenshots::capture(&root.join("shots"), "shots", &req)
    })
    .await??;
    println!(
        "saved {} ({}x{}, {} КБ) — {}",
        shot.rel,
        shot.width,
        shot.height,
        shot.bytes / 1024,
        shot.subject
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("shot") {
        return shot_mode(&args).await;
    }
    let cwd = std::env::current_dir()?;
    let mut root: Option<PathBuf> = None;
    let mut session_override: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--root" if i + 1 < args.len() => {
                root = Some(PathBuf::from(args[i + 1].clone()));
                i += 2;
            }
            "--session" if i + 1 < args.len() => {
                session_override = Some(PathBuf::from(args[i + 1].clone()));
                i += 2;
            }
            "--help" | "-h" => {
                println!("usage: harness [--root DIR] [--session FILE]");
                println!("  slash commands in the REPL: /status /reset /exit");
                println!("  harness shot [--target screen|window|list] [--window TITLE] [--pid N]");
                return Ok(());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return Ok(());
            }
        }
    }

    // Without --root: find the project by walking up from cwd, then from the exe.
    let root = root
        .unwrap_or_else(|| config::discover_root(&cwd, std::env::current_exe().ok().as_deref()));
    let mut cfg = config::Config::load(root.clone(), session_override)?;
    // REPL спрашивает пользователя через stdin (GUI — командой answer_question)
    cfg.responder = harness::ask::Responder::Stdin;
    // профили/настройки GUI живут рядом с exe (`<exe>/.moh/gui`), старое место — `<root>/gui`
    let data = config::data_root(std::env::current_exe().ok().as_deref());
    config::migrate_gui(&root, &data);
    // реестр фоновых задач `<exe>/data/bgjobs.json` — список переживает рестарт REPL
    harness::bgjobs::init(&config::app_data_dir(
        std::env::current_exe().ok().as_deref(),
    ));
    // реестр проектов для инструмента агента project_list
    harness::workspaces::init(&config::gui_dir(&root, &data));
    let profiles = harness::profiles::load_profiles(&config::gui_dir(&root, &data));
    if let Some(p) = harness::profiles::find(&profiles, Some(&cfg.profile_id)) {
        cfg.profile_prompt = p.prompt.clone();
        cfg.allowed_tools = p.tools.clone();
        if let Some(pol) = p.policy.clone() {
            cfg.policy = pol;
        }
        let servers =
            harness::mcp::load_servers(&config::gui_dir(&root, &data)).unwrap_or_default();
        cfg.mcp_servers = harness::mcp::enabled_servers(&servers, &p.mcp);
    }
    let mut session = session::Session::load(cfg.session_path.clone())?;
    // Реестр скилов: в REPL только глобальные (`<data>/skills`); проектные скилы —
    // концепция GUI-оболочки (активный проект).
    cfg.skills = Some(std::sync::Arc::new(std::sync::RwLock::new(
        harness::skills::SkillRegistry::scan(&data, None),
    )));
    // Суб-агенты: хаб рядом с данными (`<exe>/.moh/subagents`) — чаты и реестр
    // переживают рестарт REPL; статус виден инструментом subagent_status.
    cfg.subagents = Some(std::sync::Arc::new(harness::subagents::SubagentHub::new(
        data.join("subagents"),
    )));

    println!(
        "{} · model {} · {}",
        cfg.name,
        cfg.model,
        cfg.base_url.trim_end_matches('/')
    );
    println!("workspace: {}", cfg.workspace.display());
    println!(
        "session:   {} ({} msgs, ≈{} est tokens)",
        cfg.session_path.display(),
        session.messages.len(),
        session
            .messages
            .iter()
            .map(|m| session::estimate_tokens(&m.to_string()))
            .sum::<usize>()
    );
    if cfg.api_key.is_empty() {
        println!("warning: API key empty (set the env var from harness.json api_key_env)");
    }
    println!("type /help for commands, /exit to quit");

    let mut renderer =
        render::Renderer::new(cfg.pretty && render::color_supported(), cfg.show_reasoning);

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    loop {
        print!("> ");
        std::io::stdout().flush().ok();
        let line = match lines.next_line().await? {
            None => break,
            Some(l) => l.trim().to_string(),
        };
        if line.is_empty() {
            continue;
        }
        match line.as_str() {
            "/exit" | "/quit" => break,
            "/reset" => {
                session.reset()?;
                println!("session cleared");
                continue;
            }
            "/help" => {
                println!("/status    model, message count, token estimate");
                println!(
                    "/reasoning toggle the thinking block (currently {})",
                    if renderer.show_reasoning() {
                        "on"
                    } else {
                        "off"
                    }
                );
                println!(
                    "/pretty    toggle ANSI colour (currently {})",
                    if renderer.color_enabled() {
                        "on"
                    } else {
                        "off"
                    }
                );
                println!(
                    "/compact   сжать старую часть разговора в конспект (чат остаётся полным)"
                );
                println!("/skills    список доступных скилов");
                println!("/skill NAME загрузить тело скила в контекст");
                println!("/reset     clear the session");
                println!("/exit      quit");
                continue;
            }
            "/skills" => {
                if let Some(lock) = &cfg.skills {
                    if let Ok(reg) = lock.read() {
                        let list = reg.list_for_profile(&cfg.allowed_tools);
                        if list.is_empty() {
                            println!("доступных скилов нет (.moh/skills/<name>/SKILL.md)");
                        } else {
                            for m in &list {
                                println!(
                                    "{} — {} [{}]{}",
                                    m.name,
                                    m.description,
                                    m.scope.label(),
                                    if m.trusted {
                                        " · trusted"
                                    } else {
                                        " · untrusted"
                                    }
                                );
                            }
                            println!("загрузить тело: /skill <имя>");
                        }
                    }
                }
                continue;
            }
            "/reasoning" => {
                let on = renderer.toggle_reasoning();
                println!("reasoning display: {}", if on { "on" } else { "off" });
                continue;
            }
            "/pretty" => {
                let on = renderer.toggle_color();
                println!("colour: {}", if on { "on" } else { "off" });
                continue;
            }
            "/compact" => {
                let existing = session::read_summary(&session.messages);
                match compact::force_compact(&cfg, &session.messages, existing.as_ref()).await {
                    Some(s) => {
                        session.push(session::compact_line(&s.text, s.covered, s.count))?;
                        println!(
                            "контекст сжат: {} сообщений → конспект ~{} ток. (чат на диске полный)",
                            s.count,
                            session::estimate_tokens(&s.text)
                        );
                    }
                    None => println!("сжимать нечего: история короткая или конспект не получился"),
                }
                continue;
            }
            "/status" => {
                println!(
                    "model={} msgs={} est_tokens≈{}",
                    cfg.model,
                    session.messages.len(),
                    session
                        .messages
                        .iter()
                        .map(|m| session::estimate_tokens(&m.to_string()))
                        .sum::<usize>()
                );
                continue;
            }
            _ => {}
        }

        let mut sink = |ev: agent::StreamEvent| {
            print!("{}", renderer.text(ev));
            std::io::stdout().flush().ok();
        };

        match agent::run_turn(&cfg, &mut session, &line, &[], &mut sink).await {
            Ok(()) => {
                print!("{}", renderer.finalize());
                std::io::stdout().flush().ok();
            }
            Err(e) => eprintln!("\n[error] {e:#}"),
        }
    }
    Ok(())
}
