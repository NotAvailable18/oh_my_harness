use crate::config::Config;
use crate::llm::{chat_stream_opts, ChatResult, LlmDelta};
use crate::metrics::TurnStats;
use crate::prompt::build_system_prompt;
use crate::session::Session;
use crate::tools;
use anyhow::Result;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Что happened inside one user turn, in order, for whatever renders it
/// (REPL today, Tauri timeline in Phase 2).
#[derive(Debug)]
pub enum StreamEvent<'a> {
    /// `max_rounds` — потолок хода (GUI показывает «раунд N из M»),
    /// `last` — финальный запрос без инструментов после лимита.
    RoundStart {
        round: usize,
        max_rounds: usize,
        last: bool,
    },
    Reasoning(&'a str),
    ReasoningEnd {
        chars: usize,
        ms: u128,
    },
    Delta(&'a str),
    ToolStart {
        name: &'a str,
        arguments: &'a str,
    },
    ToolEnd {
        name: &'a str,
        ok: bool,
        ms: u128,
        output: &'a str,
    },
    Notice(&'a str),
    /// Вопрос (или несколько сразу) пользователю (`ask_user`): id вызова и вопросы с их
    /// id — по ним приходит ответ. «Свой вариант» добавляет интерфейс, не модель.
    Question {
        id: &'a str,
        items: &'a [crate::ask::Question],
    },
    /// Policy-движок просит подтверждение вызова инструмента (этап 6): GUI
    /// показывает ТОЧНЫЕ аргументы и причину. Ответ приходит командой
    /// `answer_approval` (по id); таймаут или «стоп» = отказ, ход продолжается
    /// с текстом DENIED. Отдельный механизм от `Question` (`ask_user`).
    Approval {
        id: &'a str,
        tool: &'a str,
        args: &'a Value,
        reason: &'a str,
    },
    /// Ядро начало сжимать контекст (служебный запрос к модели-конспектору).
    CompactStart {
        messages: usize,
    },
    /// Сжатие готово: сколько сообщений свернуто и сколько токенов освобождено.
    CompactEnd {
        messages: usize,
        freed_tokens: usize,
        summary_tokens: usize,
        ms: u128,
    },
    /// Раунд закрыт: метрики хода на этот момент. Панель метрик обновляется
    /// сразу, не дожидаясь конца хода.
    RoundEnd {
        round: usize,
        stats: &'a TurnStats,
    },
    /// Full turn accounting: phases, tokens, speeds.
    TurnEnd {
        stats: &'a TurnStats,
    },
    /// Медиа, прикреплённое агентом через attach_file в этом ходу: GUI привязывает
    /// его к последнему ответу — живой аналог мета-строки сессии при replay.
    /// items — полные вложения (kind/name/mime/size/data base64), прочитанные из media/.
    AgentMedia {
        items: Vec<Value>,
    },
}

/// Один запрос к модели: раздумья закрываются, как только начинается ответ.
/// `send_tools` — false на финальном запросе, когда лимит раундов исчерпан.
async fn stream_round(
    cfg: &Config,
    system: &str,
    history: &[Value],
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
    send_tools: bool,
) -> Result<ChatResult> {
    let mut reasoning_open = false;
    let res = chat_stream_opts(
        cfg,
        system,
        history,
        &mut |d| match d {
            LlmDelta::Reasoning(s) => {
                reasoning_open = true;
                sink(StreamEvent::Reasoning(s));
            }
            LlmDelta::Content(s) => {
                if reasoning_open {
                    sink(StreamEvent::ReasoningEnd {
                        chars: s.chars().count(),
                        ms: 0,
                    });
                    reasoning_open = false;
                }
                sink(StreamEvent::Delta(s));
            }
        },
        send_tools,
    )
    .await?;

    if reasoning_open {
        sink(StreamEvent::ReasoningEnd {
            chars: res.reasoning.chars().count(),
            ms: res.metrics.reasoning_ms,
        });
    }
    Ok(res)
}

/// Добавить раунд в метрики хода (токены, время, контекст последнего запроса).
fn account(stats: &mut TurnStats, res: &ChatResult) {
    stats.add_round(&res.metrics);
    stats.finish = res.finish.clone();
    stats.context_tokens = res.metrics.prompt_tokens;
}

/// Один пользовательский ход: loop model→tools→model пока модель не перестанет
/// вызывать инструменты. `attachments` — файлы/голос из GUI; неподдерживаемые
/// уходят в Notice, а не молча.
pub async fn run_turn(
    cfg: &Config,
    session: &mut Session,
    user_text: &str,
    attachments: &[crate::attachments::Attachment],
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    // Страховка: предыдущий ход мог закончиться аварийно (путь с ошибкой мимо
    // finish_turn) — флаг computer-use снимаем в начале каждого хода.
    crate::computer_control::end(Some("turn_start"));
    // Разрешения «на ход»: правила с scope=turn живут ровно этот run_turn.
    // Страж сохраняет id предыдущего хода (суб-агент свой ставит и снимает,
    // родительский после этого снова действует) и в конце хода гасит его —
    // разрешение на запрос слетает вместе с ответом.
    let turn_id = format!(
        "t-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let prev_turn = cfg.approval.current_turn();
    cfg.approval.set_turn(Some(turn_id));
    struct TurnGuard<'a> {
        reg: &'a crate::approval::ApprovalRegistry,
        prev: Option<String>,
    }
    impl Drop for TurnGuard<'_> {
        fn drop(&mut self) {
            self.reg.set_turn(self.prev.clone());
        }
    }
    let _turn_guard = TurnGuard {
        reg: &cfg.approval,
        prev: prev_turn,
    };
    // `/skill <name>` — загрузка скила в контекст без вызова модели (GUI тоже
    // ведёт команду сюда: единая точка для REPL и оболочки).
    let trimmed = user_text.trim();
    eprintln!(
        "[turn] start model={} profile={} text={}",
        cfg.model,
        cfg.profile_id,
        crate::redact::redact(trimmed)
            .chars()
            .take(40)
            .collect::<String>()
    );
    if trimmed == "/skill" || trimmed.starts_with("/skill ") {
        let name = trimmed.trim_start_matches("/skill").trim().to_string();
        return skill_command(cfg, session, &name, sink).await;
    }
    // STT: если модель аудио не принимает и режим insert — расшифровываем заранее.
    // Транскрипт ложится в текст вложения, media-файл при этом остаётся в сессии.
    let mut atts: Vec<crate::attachments::Attachment> = attachments.to_vec();
    for i in crate::stt::needs_transcription(&cfg.stt, cfg.audio, &atts) {
        let b64 = atts[i].data.as_deref().unwrap_or("").to_string();
        match crate::stt::transcribe_b64(&cfg.stt, &b64).await {
            Ok(t) => {
                atts[i].text = Some(t.text.clone());
                let note = format!("STT {}: {} мс на {}", atts[i].name, t.ms, t.device);
                sink(StreamEvent::Notice(&note));
            }
            Err(e) => {
                let note = format!("STT не расшифровал {}: {e:#}", atts[i].name);
                sink(StreamEvent::Notice(&note));
            }
        }
    }
    let (content, skipped) =
        crate::attachments::user_content(user_text, &atts, cfg.vision, cfg.audio);
    if !skipped.is_empty() {
        let note = format!(
            "вложения не отправлены (модель {} их не принимает): {}",
            cfg.model,
            skipped.join(", ")
        );
        sink(StreamEvent::Notice(&note));
    }
    // медиа сохраняем сразу: в режиме tool агент должен знать путь к файлу
    let saved = crate::attachments::save_media(&cfg.media_dir, &atts);
    // аудио, которое модель не слышит и транскрипта нет (режим tool): путь к
    // сохранённому файлу — агент расшифрует его инструментом transcribe
    let mut content = content;
    if !cfg.audio && cfg.stt.enabled && cfg.allowed_tools.iter().any(|t| t == "transcribe") {
        let mut hints: Vec<String> = Vec::new();
        for a in &atts {
            if !a.is_audio() || a.text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                continue;
            }
            if let Some((rel, _)) = saved.iter().find(|(_, n)| *n == a.name) {
                hints.push(format!(
                    "Аудио «{}» сохранено в сессию: {} — расшифруй инструментом transcribe, если нужно",
                    a.name,
                    cfg.media_dir.join(rel).display()
                ));
            }
        }
        if !hints.is_empty() {
            if let Some(arr) = content.as_array_mut() {
                arr.extend(
                    hints
                        .into_iter()
                        .map(|h| json!({"type": "text", "text": h})),
                );
            }
        }
    }
    // Скилы: синхронизируем загруженный набор с реестром — смена проекта или
    // удаление файла скила выгружает всё, что больше не resolve'ится.
    if let Some(lock) = &cfg.skills {
        let reg = lock
            .read()
            .map_err(|_| anyhow::anyhow!("реестр скилов отравлен"))?;
        let loaded = crate::session::skills_loaded(&session.messages);
        let kept: Vec<String> = loaded
            .iter()
            .filter(|n| reg.resolve(n).is_some())
            .cloned()
            .collect();
        if kept.len() != loaded.len() {
            for g in loaded.iter().filter(|n| !kept.contains(n)) {
                let note = format!("скил «{g}» выгружен: недоступен в текущем проекте");
                sink(StreamEvent::Notice(&note));
            }
            session.push(crate::session::skills_line(&kept))?;
        }
    }
    session.push(json!({ "role": "user", "content": content }))?;
    // служебная строка `meta` в запрос не попадает — только для GUI-истории
    if !saved.is_empty() {
        session.push(json!({
            "type": "meta",
            "media": saved.iter().map(|(p, n)| json!({ "path": p, "name": n })).collect::<Vec<_>>()
        }))?;
        let note = format!(
            "сохранено в сессию: {}",
            saved
                .iter()
                .map(|(p, _)| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        sink(StreamEvent::Notice(&note));
    }
    let system = build_system_prompt(cfg);
    eprintln!(
        "[turn] user pushed, system={} симв.",
        system.chars().count()
    );
    let turn_started = Instant::now();
    // номер хода в сессии: частичные строки метрик принадлежат ему же
    let turn_id = crate::session::completed_turns(&session.messages) + 1;
    let mut stats = TurnStats {
        turn_id,
        ..Default::default()
    };
    let cap = cfg.max_tool_rounds.max(1);
    // id сессии для plan-инструментов — имя файла jsonl (`s-…`)
    let session_id = cfg
        .session_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());
    // Защита от топтания на месте: тот же вызов с тем же результат n раз подряд.
    let mut guard = crate::loopguard::LoopGuard::new(cfg.loop_repeats);
    let mut looped = false;

    // Скилы: снапшот реестра (клон — не держим lock через await'ы раундов).
    // list_skills/load_skill регистрируются только когда для профиля есть хотя бы
    // один скил: в системном промпте и schemas() их нет — нулевая цена always-on.
    let reg_snap: Option<crate::skills::SkillRegistry> = match &cfg.skills {
        Some(lock) => lock.read().map(|r| r.clone()).ok(),
        None => None,
    };
    let mut tool_schemas =
        crate::mcp::merged(&tools::schemas_for(&cfg.allowed_tools), &cfg.mcp_servers);
    let skills_available = reg_snap
        .as_ref()
        .is_some_and(|r| !r.list_for_profile(&cfg.allowed_tools).is_empty());
    if skills_available {
        if let Some(arr) = tool_schemas.as_array_mut() {
            arr.extend(
                tools::skill_schemas()
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            );
        }
    }
    // Суб-агенты: схемы добавляются только когда у хода есть хаб — модель не
    // видит инструментов, которые этот ход выполнить не может.
    if cfg.subagents.is_some() {
        if let Some(arr) = tool_schemas.as_array_mut() {
            arr.extend(
                tools::subagent_schemas()
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            );
        }
    }
    // Запрос собирает tools из cfg: передаём полный набор схем (разрешённые +
    // MCP + скилы + суб-агенты). Без этого chat_body отправлял только
    // schemas_for(allowed_tools) и динамические инструменты модели не видел.
    let mut cfg_req = cfg.clone();
    cfg_req.extra_tools = Some(tool_schemas.clone());
    let cfg = &cfg_req;
    let loaded_names = crate::session::skills_loaded(&session.messages);
    stats.skills_loaded = reg_snap
        .as_ref()
        .map(|r| {
            loaded_names
                .iter()
                .filter(|n| r.resolve(n).is_some())
                .count()
        })
        .unwrap_or(0);
    stats.skills_tokens = reg_snap
        .as_ref()
        .map(|r| r.loaded_tokens(&loaded_names))
        .unwrap_or(0);
    // Сжатие контекста: старая часть уходит в конспект, чат на диске не трогается.
    // Порог мог превысить только фиксированный оверхед (система + схемы) — тогда
    // сжимать нечего и CompactStart не показываем.
    let existing = crate::session::read_summary(&session.messages);
    let should = crate::compact::should_compact(cfg, &system, &tool_schemas, &session.messages);
    let can_cut = crate::compact::can_cut(cfg, &session.messages, existing.as_ref());
    eprintln!("[turn] compact should={should} can_cut={can_cut}");
    if should && crate::compact::can_cut(cfg, &session.messages, existing.as_ref()) {
        let from = existing.as_ref().map(|s| s.covered).unwrap_or(0);
        let candidates = session.messages[from..]
            .iter()
            .filter(|m| !crate::session::is_service(m))
            .count();
        sink(StreamEvent::CompactStart {
            messages: candidates,
        });
        let t0 = Instant::now();
        match crate::compact::run_compact(
            cfg,
            &session.messages,
            existing.as_ref(),
            crate::compact::KEEP_GROUPS,
        )
        .await
        {
            Some(sum) => {
                let freed = crate::session::estimate_tokens(
                    session.messages[from..sum.covered.min(session.messages.len())]
                        .iter()
                        .filter(|m| !crate::session::is_service(m))
                        .map(|m| m.to_string())
                        .collect::<String>()
                        .as_str(),
                );
                session.push(crate::session::compact_line(
                    &sum.text,
                    sum.covered,
                    sum.count,
                ))?;
                stats.compacted = true;
                sink(StreamEvent::CompactEnd {
                    messages: sum.count,
                    freed_tokens: freed,
                    summary_tokens: crate::session::estimate_tokens(&sum.text),
                    ms: elapsed_ms(t0),
                });
            }
            None => sink(StreamEvent::Notice(
                "сжатие не удалось: история слишком короткая или конспект пустой",
            )),
        }
    }

    // Медиа, прикреплённое агентом через attach_file в этом ходу: в конце хода
    // запишется служебной мета-строкой — GUI рисует вложение под ответом.
    let mut agent_media: Vec<(String, String)> = Vec::new();

    // остановка по запросу пользователя: итоговый «финальный раунд» не делаем,
    // иначе после стопа вылезали лишние плашки «лимит раундов» и сам раунд
    let mut stopped_by_user = false;
    for round in 1..=cap {
        // стоп между инструментами уже объявлен внутри раунда — второй раз не дублируем
        if stopped_by_user {
            break;
        }
        if cfg.stop.stopped() {
            sink(StreamEvent::Notice("ход остановлен по запросу (до раунда)"));
            stopped_by_user = true;
            break;
        }
        sink(StreamEvent::RoundStart {
            round,
            max_rounds: cap,
            last: false,
        });
        let history = crate::session::context_messages(
            &session.messages,
            cfg.context_budget_tokens,
            crate::session::read_summary(&session.messages).as_ref(),
        );

        eprintln!("[turn] round {round} start history={}", history.len());
        let res = stream_round(cfg, &system, &history, sink, true).await?;
        eprintln!("[turn] round {round} done finish={}", res.finish);
        if res.finish == "length" {
            sink(StreamEvent::Notice(
                "model response hit max tokens (finish=length)",
            ));
        }
        account(&mut stats, &res);

        // `reasoning` is display/replay state: session.rs keeps it on disk and
        // strips it from every request body.
        session.push(assistant_message(&res))?;

        if res.finish == "cancelled" {
            sink(StreamEvent::Notice("ход остановлен по запросу"));
            push_agent_media(session, &agent_media, &cfg.media_dir, sink)?;
            finish_turn(session, &mut stats, turn_started, sink)?;
            return Ok(());
        }

        if res.tool_calls.is_empty() {
            push_agent_media(session, &agent_media, &cfg.media_dir, sink)?;
            finish_turn(session, &mut stats, turn_started, sink)?;
            return Ok(());
        }

        for call in &res.tool_calls {
            if cfg.stop.stopped() {
                sink(StreamEvent::Notice(
                    "ход остановлен по запросу: инструменты не выполняются",
                ));
                stopped_by_user = true;
                break;
            }
            sink(StreamEvent::ToolStart {
                name: &call.name,
                arguments: &call.arguments,
            });
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
            let call_started = Instant::now();
            // профиль может запрещать инструменты: отказ вместо исполнения
            let outcome = if crate::mcp::split_tool(&call.name).is_some() {
                // MCP-инструмент: сервер берётся из включённых в профиль.
                // MCP-вызовы не проходят через decide, поэтому решение принимает
                // decide_mcp по режиму подтверждений сессии (Full — всё проходит;
                // read-only имена — проходят; действия — Ask с карточкой GUI).
                let audit = crate::audit::AuditLog::near(&cfg.session_path);
                crate::audit::set_session_audit(audit.clone());
                let actor = format!("chat:{}", session_id.as_deref().unwrap_or("repl"));
                let target = crate::audit::target_of(&call.name, &args);
                let mcp_denied: Option<String> =
                    match crate::policy::decide_mcp(&call.name, cfg.approval_mode) {
                        crate::policy::Verdict::Allow => {
                            audit.policy_decision(&actor, &call.name, target.as_deref(), &args, "allow", "");
                            None
                        }
                        crate::policy::Verdict::Ask { reason } => {
                            // Запомненное правило («на сессию»/«для этого окна»):
                            // карточка пользователю не показывается.
                            if crate::approval::auto_allowed(&cfg, &call.name, &args) {
                                audit.policy_decision(
                                    &actor,
                                    &call.name,
                                    target.as_deref(),
                                    &args,
                                    "allow",
                                    "auto-allow: запомненное правило",
                                );
                                None
                            } else {
                                audit.policy_decision(&actor, &call.name, target.as_deref(), &args, "ask", &reason);
                                let (aid, rx) = cfg.approval.register(&call.name, &args);
                                audit.approval_request(&actor, &call.name, &aid, &args, &reason);
                                sink(StreamEvent::Approval {
                                    id: &aid,
                                    tool: &call.name,
                                    args: &args,
                                    reason: &reason,
                                });
                                if cfg.responder == crate::ask::Responder::Stdin {
                                    let allow =
                                        crate::approval::confirm_stdin(&call.name, &args, &reason)
                                            .await;
                                    cfg.approval.answer(&aid, allow);
                                }
                                match crate::approval::wait(cfg, rx).await {
                                    crate::approval::Decision::Approved => {
                                        audit.approval_result(&actor, &call.name, &aid, "approved", "");
                                        None
                                    }
                                    crate::approval::Decision::Rejected { reason } => {
                                        audit.approval_result(&actor, &call.name, &aid, "rejected", &reason);
                                        Some(reason)
                                    }
                                }
                            }
                        }
                        crate::policy::Verdict::Deny { reason } => {
                            audit.policy_decision(&actor, &call.name, target.as_deref(), &args, "deny", &reason);
                            Some(reason)
                        }
                    };
                if let Some(reason) = mcp_denied {
                    tools::ToolOutcome {
                        text: format!("ERROR: DENIED: {reason}"),
                        truncated: false,
                    }
                } else {
                // Кооперативный таймаут (по мотивам DSH guard/timeout-policy):
                // молча зависший MCP-сервер не должен вешать ход — модель получает
                // структурированную ошибку и может выбрать другой путь.
                // Оверлей «Moh управляет»: вызовы agent-desktop поднимают флаг
                // (цель — инструмент + окно из аргументов); конец хода снимает его.
                if crate::mcp::split_tool(&call.name).map(|(s, _)| s == "agent-desktop") == Some(true) {
                    let win = args
                        .get("window")
                        .or_else(|| args.get("window_id"))
                        .or_else(|| args.get("app"))
                        .and_then(Value::as_str);
                    let ctl_target = match win {
                        Some(w) => format!("{} — {w}", call.name.trim_start_matches("mcp__agent-desktop__")),
                        None => call.name.trim_start_matches("mcp__agent-desktop__").to_string(),
                    };
                    crate::computer_control::begin(Some(ctl_target));
                }
                const MCP_CALL_TIMEOUT_SECS: u64 = 120;
                match tokio::time::timeout(
                    Duration::from_secs(MCP_CALL_TIMEOUT_SECS),
                    crate::mcp::call_by_name_full(&cfg.mcp_servers, &call.name, &args),
                )
                .await
                {
                    Ok(Ok(res)) => {
                        // Image-блоки (скриншоты agent-desktop): файл в media/ —
                        // превью в чате (событие AgentMedia + мета-строка сессии),
                        // на vision-моделях — следующим сообщением как image_url.
                        for (mime, b64) in &res.images {
                            use base64::Engine;
                            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                            else {
                                continue;
                            };
                            let ext = if mime.contains("jpeg") { "jpg" } else { "png" };
                            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f");
                            let fname = format!("{stamp}_{}.{}", call.name.trim_start_matches("mcp__"), ext);
                            let rel = format!("media/{fname}");
                            if std::fs::write(cfg.media_dir.join(&fname), &bytes).is_ok() {
                                agent_media.push((rel.clone(), fname.clone()));
                                if cfg.vision {
                                    let url = crate::screenshots::png_data_url_resized(
                                        &cfg.media_dir.join(&fname),
                                        2_000_000,
                                    )
                                    .unwrap_or_else(|| format!("data:{mime};base64,{b64}"));
                                    let _ = session.push(json!({
                                        "role": "user",
                                        "content": [
                                            {"type": "text", "text": format!("Скриншот из «{}».", call.name)},
                                            {"type": "image_url", "image_url": {"url": url}}
                                        ]
                                    }));
                                }
                            }
                        }
                        tools::ToolOutcome {
                            text: res.text,
                            truncated: false,
                        }
                    },
                    Ok(Err(e)) => tools::ToolOutcome {
                        text: format!("ERROR: {e:#}"),
                        truncated: false,
                    },
                    Err(_) => tools::ToolOutcome {
                        text: format!(
                            "ERROR: TOOL_TIMEOUT: MCP-инструмент «{}» не ответил за {}с — попробуй позже или используй другой инструмент",
                            call.name, MCP_CALL_TIMEOUT_SECS
                        ),
                        truncated: false,
                    },
                }
                }
            } else if call.name == "list_skills" || call.name == "load_skill" {
                // Скилы: read-only мета-инструменты реестра — проверка профиля
                // (is_allowed) их не касается; видимость фильтрует requires_tools.
                match &reg_snap {
                    None => tools::ToolOutcome {
                        text: "ERROR: скилы недоступны в этой сборке".into(),
                        truncated: false,
                    },
                    Some(reg) => {
                        if call.name == "list_skills" {
                            tools::ToolOutcome {
                                text: crate::skills::call_list(reg, &cfg.allowed_tools),
                                truncated: false,
                            }
                        } else {
                            let name = args
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string();
                            let mut loaded = crate::session::skills_loaded(&session.messages);
                            let before = loaded.clone();
                            let text = crate::skills::call_load(
                                reg,
                                &cfg.allowed_tools,
                                &name,
                                &mut loaded,
                            );
                            if loaded != before {
                                session.push(crate::session::skills_line(&loaded))?;
                            }
                            tools::ToolOutcome {
                                text,
                                truncated: false,
                            }
                        }
                    }
                }
            } else if crate::subagents::TOOL_NAMES.contains(&call.name.as_str()) {
                // Суб-агенты: диспетч в реестре хаба (spawn/status/chat/send/wait/stop).
                // Как у скилов — проверка профиля их не касается: видимость даёт хаб.
                match &cfg.subagents {
                    None => tools::ToolOutcome {
                        text: "ERROR: система суб-агентов недоступна в этом ходу".into(),
                        truncated: false,
                    },
                    Some(hub) => hub.call_tool(cfg, &call.name, &args).await,
                }
            } else if !crate::tools::is_allowed(&cfg.allowed_tools, &call.name) {
                tools::ToolOutcome {
                    text: format!(
                        "ERROR: инструмент «{}» не разрешён профилем «{}»",
                        call.name, cfg.profile_id
                    ),
                    truncated: false,
                }
            } else if call.name == "ask_user" {
                // вопрос (или несколько сразу): GUI (или REPL) отвечает, цикл ждёт
                match crate::ask::parse_questions(&args) {
                    Err(e) => tools::ToolOutcome {
                        text: format!("ERROR: {e:#}"),
                        truncated: false,
                    },
                    Ok(parsed) => {
                        let mut items: Vec<crate::ask::Question> = parsed;
                        let mut rxs = Vec::with_capacity(items.len());
                        for q in items.iter_mut() {
                            let (qid, rx) = cfg.ask.register();
                            q.id = qid;
                            rxs.push(rx);
                        }
                        sink(StreamEvent::Question {
                            id: &call.id,
                            items: &items,
                        });
                        match crate::ask::await_answers(cfg, &items, &mut rxs).await {
                            Ok(answers) => tools::ToolOutcome {
                                text: crate::ask::compose(&items, &answers),
                                truncated: false,
                            },
                            Err(e) => tools::ToolOutcome {
                                text: format!("ERROR: {e:#}"),
                                truncated: false,
                            },
                        }
                    }
                }
            } else {
                // Policy engine (этап 6): единая точка решения перед исполнением.
                // Deny → инструмент не исполняется; Ask → GUI показывает ТОЧНЫЕ
                // аргументы, таймаут/стоп = отказ. Каждое решение — в audit.jsonl.
                let verdict =
                    crate::policy::decide(&call.name, &args, &cfg.workspace, &cfg.policy, cfg.approval_mode);
                // Выход за workspace разрешён: фулл-доступ сразу, внешняя
                // запись/чтение — после карточки или запомненного правила.
                let mut escape = cfg.approval_mode == crate::policy::ApprovalMode::Full;
                let audit = crate::audit::AuditLog::near(&cfg.session_path);
                crate::audit::set_session_audit(audit.clone());
                let actor = format!("chat:{}", session_id.as_deref().unwrap_or("repl"));
                let target = crate::audit::target_of(&call.name, &args);
                let denied: Option<String> = match verdict {
                    crate::policy::Verdict::Deny { reason } => {
                        audit.policy_decision(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            &args,
                            "deny",
                            &reason,
                        );
                        Some(reason)
                    }
                    crate::policy::Verdict::Ask { reason } => {
                        // Запомненное правило («на сессию»/«для этого окна») или
                        // `computer_auto_approve`: карточка пользователю не показывается.
                        if crate::approval::auto_allowed(&cfg, &call.name, &args) {
                            escape = true;
                            audit.policy_decision(
                                &actor,
                                &call.name,
                                target.as_deref(),
                                &args,
                                "allow",
                                "auto-allow: запомненное правило или computer_auto_approve",
                            );
                            None
                        } else {
                            audit.policy_decision(
                                &actor,
                                &call.name,
                                target.as_deref(),
                                &args,
                                "ask",
                                &reason,
                            );
                            let (aid, rx) = cfg.approval.register(&call.name, &args);
                            audit.approval_request(&actor, &call.name, &aid, &args, &reason);
                            sink(StreamEvent::Approval {
                                id: &aid,
                                tool: &call.name,
                                args: &args,
                                reason: &reason,
                            });
                            // REPL отвечает через stdin; реестр получает то же решение,
                            // поэтому путь ожидания и аудит для REPL/GUI один.
                            if cfg.responder == crate::ask::Responder::Stdin {
                                let allow =
                                    crate::approval::confirm_stdin(&call.name, &args, &reason)
                                        .await;
                                cfg.approval.answer(&aid, allow);
                            }
                            match crate::approval::wait(cfg, rx).await {
                                crate::approval::Decision::Approved => {
                                    escape = true;
                                    audit.approval_result(
                                        &actor, &call.name, &aid, "approved", "",
                                    );
                                    None
                                }
                                crate::approval::Decision::Rejected { reason } => {
                                    audit.approval_result(
                                        &actor,
                                        &call.name,
                                        &aid,
                                        "rejected",
                                        &reason,
                                    );
                                    Some(reason)
                                }
                            }
                        }
                    }
                    crate::policy::Verdict::Allow => {
                        audit.policy_decision(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            &args,
                            "allow",
                            "",
                        );
                        None
                    }
                };
                if let Some(reason) = denied {
                    tools::ToolOutcome {
                        text: format!("ERROR: DENIED: {reason}"),
                        truncated: false,
                    }
                } else {
                    // Этап 7: по одному событию на операцию — exec_start/exec_end
                    // для команд, file_write для записи файлов.
                    let is_exec = matches!(call.name.as_str(), "exec" | "bg_exec");
                    let is_write = matches!(
                        call.name.as_str(),
                        "write_file" | "edit_file" | "restore_file"
                    );
                    if is_exec {
                        audit.exec_start(&actor, &call.name, target.as_deref());
                    }
                    let outcome = match tools::execute_in_out_session(
                        &cfg.workspace,
                        &cfg.temp_dir,
                        &cfg.media_dir,
                        "temp",
                        &call.name,
                        &args,
                        &cfg.stt,
                        &cfg.web,
                        session_id.as_deref(),
                        // Этап 3: stop во время исполняющегося exec убивает дерево
                        // процессов и возвращает cancelled (а не timed out / успех).
                        Some(&cfg.stop),
                        escape,
                    )
                    .await
                    {
                        Ok(v) => v,
                        Err(e) => tools::ToolOutcome {
                            text: format!("ERROR: {e:#}"),
                            truncated: false,
                        },
                    };
                    let op_ok = !outcome.text.starts_with("ERROR:");
                    if is_exec {
                        audit.exec_end(
                            &actor,
                            &call.name,
                            target.as_deref(),
                            op_ok,
                            elapsed_ms(call_started),
                        );
                    } else if is_write {
                        audit.file_write(&actor, &call.name, target.as_deref(), op_ok);
                    }
                    outcome
                }
            };
            let out = outcome.text;
            let ok = !out.starts_with("ERROR:");
            // прикреплённое агентом медиа запоминаем: в конце хода — мета-строка сессии
            if call.name == "attach_file" && ok {
                if let Some(pair) = attach_media_out(&out) {
                    agent_media.push(pair);
                }
            }
            let ms = elapsed_ms(call_started);
            stats.tools_ms += ms;
            stats.tool_calls += 1;
            if !ok {
                stats.tool_errors += 1;
            }
            // Этап 2 (redact): секреты не попадают ни в таймлайн UI, ни в сессию —
            // представление и запись проходят через маскировку. loopguard ниже
            // сравнивает сырой результат: чистка не должна ломать детект повторов.
            let out_disp = crate::redact::redact(&out);
            sink(StreamEvent::ToolEnd {
                name: &call.name,
                ok,
                ms,
                output: &out_disp,
            });
            // Observability: каждый вызов инструмента — служебной JSONL-строкой
            // (модель её не увидит; GUI игнорирует неизвестный тип в таймлайне).
            let err_brief = if ok {
                None
            } else {
                Some(
                    out.lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect::<String>(),
                )
            };
            // подпись цикла — без маркера кэша чтения: повторный read_file с тем же
            // файлом это тот же результат, а не «изменившийся вывод»
            let sig_out = out.strip_prefix("(cached)\n").unwrap_or(&out);
            let verdict = guard.see(&call.name, &args, sig_out);
            session.push(crate::session::tool_call_line(
                &call.name,
                args.clone(),
                ok,
                ms as u64,
                outcome.truncated,
                err_brief.as_deref(),
            ))?;
            session.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": out_disp
            }))?;
            match verdict {
                crate::loopguard::Verdict::First => {}
                crate::loopguard::Verdict::Repeat(n) => {
                    // предупреждаем модель, а не обрываем ход: повтор тот же, значит
                    // бесполезен — либо меняй аргументы, либо сворачивай
                    let warn = format!(
                        "Ты уже выполнял «{}» с теми же аргументами ({}-й раз) и получил тот же результат. Не повторяй: меняй аргументы или подводи итог.",
                        call.name, n
                    );
                    session.push(json!({ "role": "user", "content": warn }))?;
                    sink(StreamEvent::Notice(&format!(
                        "повтор: {} — тот же вызов {}-й раз подряд (порог цикла {})",
                        call.name,
                        n,
                        guard.loop_at()
                    )));
                }
                crate::loopguard::Verdict::Loop => {
                    looped = true;
                    sink(StreamEvent::Notice(&format!(
                        "остановка: цикл — «{}» повторяется {} раз подряд с тем же результатом",
                        call.name,
                        guard.loop_at()
                    )));
                    break;
                }
            }
            // Phase 3: снимки MCP-инструментов (desktop_screenshot) приходят картинками
            // в ответе сразу; нативный `screenshot` удалён вместе с computer use.
            // Снимок самопроверки (headless Chrome): лежит в temp-каталоге проекта,
            // относительный путь read_file не найдёт. На vision-моделях прикладываем
            // его к следующему раунду — иначе агент «не нашёл сам скрин» и не может
            // проверить вёрстку глазами.
            if call.name == "self_test_browser" && cfg.vision && ok {
                if let Some(path) = selftest_shot_path(&out) {
                    let p = std::path::Path::new(path);
                    if p.is_file() {
                        if let Some(url) = crate::screenshots::png_data_url_resized(p, 2_000_000) {
                            session.push(json!({
                                "role": "user",
                                "content": [
                                    {"type": "text", "text": format!("Снимок самопроверки {path} (headless Chrome).")},
                                    {"type": "image_url", "image_url": {"url": url}}
                                ]
                            }))?;
                        }
                    }
                }
            }
        }

        // Живой учёт хода: метрики пишутся служебной строкой после каждого раунда,
        // поэтому панель (и повторное открытие сессии) видит токены до конца хода.
        stats.partial = true;
        session.push(crate::session::turn_stats_line(&stats))?;
        sink(StreamEvent::RoundEnd {
            round,
            stats: &stats,
        });

        if looped {
            break;
        }
    }

    // Ход остановлен: цикл (топтание на месте) или потолок раундов. Один финальный
    // запрос без инструментов, иначе ход обрывается без итога — как раз то, что
    // происходило на «собери информацию о проекте».
    if stopped_by_user {
        push_agent_media(session, &agent_media, &cfg.media_dir, sink)?;
        finish_turn(session, &mut stats, turn_started, sink)?;
        return Ok(());
    }
    let note = if looped {
        stats.looped = true;
        sink(StreamEvent::Notice(&format!(
            "остановка: цикл — {} вызовов подряд дали тот же результат (порог {})",
            guard.seen(),
            guard.loop_at()
        )));
        format!(
            "Ты повторяешь один и тот же вызов {} раз подряд и получаешь тот же результат. Инструменты больше не выполняются — подведи итог тем, что уже сделано.",
            guard.loop_at()
        )
    } else {
        stats.capped = true;
        sink(StreamEvent::Notice(&format!(
            "остановка: лимит раундов ({cap}) — итоговый ответ без инструментов"
        )));
        "Лимит раундов исчерпан, инструменты больше не выполняются. Подведи итог тем, что уже сделано.".to_string()
    };
    let mut history = crate::session::context_messages(
        &session.messages,
        cfg.context_budget_tokens,
        crate::session::read_summary(&session.messages).as_ref(),
    );
    history.push(json!({ "role": "user", "content": note }));
    sink(StreamEvent::RoundStart {
        round: stats.rounds + 1,
        max_rounds: cap,
        last: true,
    });
    let res = stream_round(cfg, &system, &history, sink, false).await?;
    account(&mut stats, &res);
    if !res.tool_calls.is_empty() {
        // вызов в финальном запросе не исполняется: раундов больше нет
        sink(StreamEvent::Notice(
            "модель вызвала инструмент в финальном запросе — он не выполнен",
        ));
    }
    session.push(assistant_message(&res))?;
    // медиа, прикреплённое агентом через attach_file: служебная строка после ответа —
    // GUI привяжет её к этому answer-блоку и нарисует вложение под ответом
    push_agent_media(session, &agent_media, &cfg.media_dir, sink)?;

    finish_turn(session, &mut stats, turn_started, sink)?;
    Ok(())
}

/// `/skill <name>`: резолвим скил, проверяем совместимость с профилем и кладем
/// тело в контекст. Вызова модели нет: тело становится частью истории (сообщение
/// пользователя), со следующего хода модель его видит. Набор загруженных скилов
/// хранится служебной строкой `skills` — переживает рестарт через JSONL-replay.
async fn skill_command(
    cfg: &Config,
    session: &mut Session,
    name: &str,
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    let Some(lock) = &cfg.skills else {
        sink(StreamEvent::Notice("скилы недоступны в этой сборке"));
        return Ok(());
    };
    let reg = lock
        .read()
        .map_err(|_| anyhow::anyhow!("реестр скилов отравлен"))?;
    if name.is_empty() {
        sink(StreamEvent::Notice(
            "использование: /skill <имя> — список скилов: /skills или инструмент list_skills",
        ));
        return Ok(());
    }
    let Some(meta) = reg.resolve(name) else {
        let note = format!("скил «{name}» не найден или недоступен в текущем проекте");
        sink(StreamEvent::Notice(&note));
        return Ok(());
    };
    if !meta.visible_for(&cfg.allowed_tools) {
        let missing: Vec<String> = meta
            .requires_tools
            .iter()
            .filter(|t| !crate::tools::is_allowed(&cfg.allowed_tools, t))
            .cloned()
            .collect();
        let note = format!(
            "скил «{name}» несовместим с профилем «{}»: не хватает инструментов: {}",
            cfg.profile_id,
            missing.join(", ")
        );
        sink(StreamEvent::Notice(&note));
        return Ok(());
    }
    match reg.load_body(name) {
        Err(e) => {
            let note = format!("не удалось загрузить скил «{name}»: {e}");
            sink(StreamEvent::Notice(&note));
        }
        Ok(body) => {
            let mut loaded = crate::session::skills_loaded(&session.messages);
            if !loaded.iter().any(|n| n == name) {
                loaded.push(name.to_string());
                session.push(crate::session::skills_line(&loaded))?;
            }
            let tokens = crate::session::estimate_tokens(&body);
            session.push(json!({
                "role": "user",
                "content": format!("[Скил «{name}» — тело SKILL.md загружено в контекст]\n\n{body}")
            }))?;
            let note = format!(
                "скил «{name}» загружен (~{tokens} токенов); после сжатия будет перечислен в конспекте"
            );
            sink(StreamEvent::Notice(&note));
        }
    }
    Ok(())
}

/// Путь к PNG из ответа `self_test_browser` (action=screenshot): первая строка
/// «скриншот сохранён: <путь>». Формат держит self_test_browser.rs.
fn selftest_shot_path(out: &str) -> Option<&str> {
    out.lines()
        .next()
        .and_then(|l| l.strip_prefix("скриншот сохранён: "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Из вывода `attach_file`: (относительный путь медиа, исходное имя файла).
/// Формат держит tools.rs: «Файл прикреплён: <имя> (<вид>) — путь: …\nСохранено: media/…».
/// Без сохранённого медиа (текст или ошибка) — None.
fn attach_media_out(out: &str) -> Option<(String, String)> {
    let rel = out
        .lines()
        .find_map(|l| l.strip_prefix("Сохранено: ").map(str::trim))?;
    let first = out.lines().next()?.strip_prefix("Файл прикреплён: ")?;
    let (name, _) = first.rsplit_once(" (")?;
    if rel.is_empty() || name.is_empty() {
        return None;
    }
    Some((rel.to_string(), name.to_string()))
}

/// Служебная `meta`-строка для медиа, прикреплённого агентом через attach_file:
/// в запрос не попадает (нет `role`), GUI привязывает её к последнему ответу
/// (session.rs::timeline_blocks) — вложение рисуется под ответом агента.
/// Заодно событие AgentMedia: GUI рисует вложение под ответом и в живом ходу,
/// не дожидаясь повторного открытия сессии.
fn push_agent_media(
    session: &mut Session,
    media: &[(String, String)],
    media_dir: &std::path::Path,
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    if media.is_empty() {
        return Ok(());
    }
    session.push(json!({
        "type": "meta",
        "media": media
            .iter()
            .map(|(p, n)| json!({ "path": p, "name": n }))
            .collect::<Vec<_>>()
    }))?;
    let items: Vec<Value> = media
        .iter()
        .filter_map(|(rel, name)| agent_media_item(media_dir, rel, name))
        .collect();
    if !items.is_empty() {
        sink(StreamEvent::AgentMedia { items });
    }
    Ok(())
}

/// Файл media/ → вложение для события AgentMedia: тот же вид, что строит
/// timeline_blocks при replay (kind/mime по расширению, base64). None — файла
/// нет или расширение неизвестно: GUI тогда ничего не привяжет, как и в истории.
fn agent_media_item(media_dir: &std::path::Path, rel: &str, name: &str) -> Option<Value> {
    use base64::Engine;
    let file = media_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let bytes = std::fs::read(&file).ok()?;
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime = crate::session::mime_of_ext(&ext)?;
    Some(json!({
        "kind": if mime.starts_with("audio") { "audio" } else { "image" },
        "name": name,
        "mime": mime,
        "size": bytes.len(),
        "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
    }))
}

/// Строка ассистента для JSONL: раздумья остаются на диске для реплея.
fn assistant_message(res: &ChatResult) -> Value {
    let mut msg = json!({ "role": "assistant", "content": res.text });
    if !res.reasoning.is_empty() {
        msg["reasoning"] = json!(res.reasoning);
    }
    if !res.tool_calls.is_empty() {
        let calls: Vec<Value> = res
            .tool_calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    "function": { "name": c.name, "arguments": c.arguments }
                })
            })
            .collect();
        msg["tool_calls"] = json!(calls);
    }
    msg
}

/// Итог хода: метрики пишутся в JSONL служебной строкой (`turn_stats`), чтобы GUI
/// восстанавливал сводку при открытии старой сессии; затем событие TurnEnd.
fn finish_turn(
    session: &mut Session,
    stats: &mut TurnStats,
    t0: Instant,
    sink: &mut (dyn FnMut(StreamEvent<'_>) + Send),
) -> Result<()> {
    stats.total_ms = elapsed_ms(t0);
    stats.partial = false;
    session.push(crate::session::turn_stats_line(stats))?;
    // Конец computer-use: снять флаг «Moh управляет компьютером» (оверлей GUI).
    crate::computer_control::end(Some("turn_end"));
    sink(StreamEvent::TurnEnd { stats });
    Ok(())
}

fn elapsed_ms(t0: Instant) -> u128 {
    Duration::from_secs_f64(t0.elapsed().as_secs_f64()).as_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selftest_shot_path_parses_first_line_only() {
        let out = "скриншот сохранён: D:\\app\\.moh\\projects\\p\\temp\\shot.png\nразмер: 42 КБ\nфайл лежит в temp-каталоге проекта (вне workspace)";
        assert_eq!(
            selftest_shot_path(out),
            Some("D:\\app\\.moh\\projects\\p\\temp\\shot.png")
        );
        // другие ответы инструмента — не снимок
        assert_eq!(selftest_shot_path("открыто: http://x"), None);
        assert_eq!(selftest_shot_path("скриншот сохранён: \nразмер"), None);
    }

    #[test]
    fn attach_media_out_parses_saved_media() {
        let out = "Файл прикреплён: shot.png (image) — путь: C:\\p\\shot.png\nСохранено: media/20260101-000000.000_shot.png";
        assert_eq!(
            attach_media_out(out),
            Some((
                "media/20260101-000000.000_shot.png".to_string(),
                "shot.png".to_string()
            ))
        );
        // текст и ошибка — медиа нет
        assert_eq!(
            attach_media_out("Файл прикреплён: a.rs (text) — путь: C:\\a.rs"),
            None
        );
        assert_eq!(attach_media_out("ERROR: файл не прикреплён"), None);
    }

    #[test]
    fn push_agent_media_writes_meta_line_and_emits_event() {
        use base64::Engine;
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/agent-media");
        std::fs::create_dir_all(dir.join("media")).unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")
            .unwrap();
        std::fs::write(dir.join("media").join("20260101-000000.000_shot.png"), &png).unwrap();
        let mut session = Session::load(dir.join("s.jsonl")).unwrap();
        let mut events: Vec<Vec<Value>> = Vec::new();
        push_agent_media(
            &mut session,
            &[(
                "media/20260101-000000.000_shot.png".to_string(),
                "shot.png".to_string(),
            )],
            &dir,
            &mut |ev| {
                if let StreamEvent::AgentMedia { items } = ev {
                    events.push(items.clone());
                }
            },
        )
        .unwrap();
        // мета-строка сессии — для replay, событие — для живого хода
        let meta = session.messages.last().unwrap();
        assert_eq!(meta["type"], "meta");
        assert_eq!(meta["media"][0]["name"], "shot.png");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].len(), 1);
        assert_eq!(events[0][0]["kind"], "image");
        assert_eq!(events[0][0]["mime"], "image/png");
        assert_eq!(events[0][0]["name"], "shot.png");
        assert!(events[0][0]["data"].as_str().unwrap().len() > 8);
        // пустое медиа — ни строки, ни события
        let before = session.messages.len();
        let mut events2: Vec<Vec<Value>> = Vec::new();
        push_agent_media(&mut session, &[], &dir, &mut |ev| {
            if let StreamEvent::AgentMedia { items } = ev {
                events2.push(items);
            }
        })
        .unwrap();
        assert_eq!(session.messages.len(), before);
        assert!(events2.is_empty());
    }
}
