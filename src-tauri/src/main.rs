//! Tauri 2 shell: the Rust core stays the source of truth, the frontend renders.
//! Every agent event is mirrored to the webview as `moh://event`.

use harness::agent::{self, StreamEvent};
use harness::config::{data_root, discover_root, gui_dir, migrate_gui, Config};
use harness::providers::{self, GuiSettings, ModelInfo};
use harness::profiles::{self, Profile};
use harness::session::{Session, session_model, session_profile, session_provider};
use harness::tools;
use harness::workspaces::{self, ArchivedWorkspace, ProjectDirs, SessionMeta, Workspace};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

mod browser_win;

struct AppState {
    root: PathBuf,
    /// папка данных рядом с exe: `<exe>/.moh/projects/<проект>/{sessions,media,temp}`
    data: PathBuf,
    /// конфигурация GUI рядом с exe: `<exe>/.moh/gui` (настройки, профили, список проектов, архив)
    conf: PathBuf,
    /// активная нативная запись микрофона (cpal)
    mic: std::sync::Mutex<Option<harness::mic::MicRecorder>>,
    /// отмена хода: «стоп» в GUI поднимает этот флаг, цикл смотрит на него
    /// на каждом фрагменте потока, а не только между раундами
    stop: harness::cancel::StopRef,
    /// открытые вопросы `ask_user`: GUI отвечает командой answer_question
    ask: harness::ask::AskRegistry,
}

/// Пути данных проекта (созданы; старые данные из папки проекта переезжают сюда).
fn project(state: &AppState, ws: &Workspace) -> ProjectDirs {
    workspaces::ensure_project(&state.data, ws)
}

/// Файл сессии: новый (рядом с exe) или старый (внутри папки проекта).
fn session_file(dirs: &ProjectDirs, ws: &Workspace, session_id: &str) -> PathBuf {
    let name = format!("{session_id}.jsonl");
    let fresh = dirs.sessions.join(&name);
    if fresh.exists() {
        return fresh;
    }
    workspaces::legacy_sessions_dir(ws).join(&name)
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn find_ws(state: &AppState, id: &str) -> Result<Workspace, String> {
    workspaces::load_workspaces(&state.conf)
        .map_err(err)?
        .into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| format!("workspace not found: {id}"))
}

fn main_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "no window named `main`".to_string())
}

/// свернуть / развернуть (нативные кнопки в заголовке); команды оставлены для UI и тестов
#[tauri::command]
fn win_minimize(app: tauri::AppHandle) -> Result<(), String> {
    main_window(&app)?.minimize().map_err(err)
}

#[tauri::command]
fn win_toggle_maximize(app: tauri::AppHandle) -> Result<(), String> {
    let w = main_window(&app)?;
    if w.is_maximized().unwrap_or(false) {
        w.unmaximize()
    } else {
        w.maximize()
    }
    .map_err(err)
}

/// Нативный пикер папок Windows через tauri-plugin-dialog.
/// Blocking-вызов уводим на отдельный блок-поток, чтобы не вешать async-рантайм.
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || handle.dialog().file().blocking_pick_folder())
        .await
        .map_err(err)?;
    Ok(match picked {
        Some(tauri_plugin_dialog::FilePath::Path(p)) => Some(p.display().to_string()),
        _ => None,
    })
}

/// Начать нативную запись микрофона (cpal → WAV PCM16), без разрешений WebView.
#[tauri::command]
fn mic_start(state: State<AppState>) -> Result<(), String> {
    let mut slot = state.mic.lock().map_err(err)?;
    if slot.is_some() {
        return Ok(());
    }
    *slot = Some(harness::mic::start().map_err(err)?);
    Ok(())
}

/// Остановить запись и вернуть WAV в base64 + длительность.
#[tauri::command]
fn mic_stop(state: State<AppState>) -> Result<harness::mic::Recording, String> {
    let mut slot = state.mic.lock().map_err(err)?;
    let mut rec = slot.take().ok_or_else(|| "запись не идёт".to_string())?;
    Ok(harness::mic::stop(&mut rec))
}

#[tauri::command]
fn win_hide(app: tauri::AppHandle) -> Result<(), String> {
    main_window(&app)?.hide().map_err(err)
}

/// Файлы проекта для правой панели: список с типами (text/image/other).
#[tauri::command]
fn project_files(state: State<AppState>, workspace_id: String, limit: Option<usize>) -> Result<Vec<harness::files::FileEntry>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    Ok(harness::files::list(&ws.path, limit.unwrap_or(harness::files::MAX_FILES)))
}

/// Текстовый файл проекта для просмотра (с подсветкой в панели).
#[tauri::command]
fn read_text(
    state: State<AppState>,
    workspace_id: String,
    rel: String,
    max_chars: Option<usize>,
) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let kind = harness::files::kind_of(&rel);
    let (text, truncated) = harness::files::read_text(
        &ws.path,
        &rel,
        max_chars.unwrap_or(harness::files::MAX_CHARS),
    )
    .map_err(err)?;
    Ok(json!({ "rel": rel, "text": text, "truncated": truncated, "kind": kind }))
}

/// Вкладки браузера через CDP (порт 9222).
#[tauri::command]
async fn browser_tabs(base: Option<String>) -> Result<Value, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    let tabs = harness::browser::tabs(&b).await.map_err(err)?;
    Ok(json!(tabs))
}

#[tauri::command]
async fn browser_open(url: String, base: Option<String>) -> Result<Value, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    let t = harness::browser::open(&b, &url).await.map_err(err)?;
    Ok(json!(t))
}

/// Снимок окна браузера как data: URL для показа в панели.
#[tauri::command]
async fn browser_shot(state: State<'_, AppState>, title: Option<String>, workspace_id: String) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let t = title.unwrap_or_else(|| "Chrome".to_string());
    let shot = harness::browser::screenshot(&dirs.temp, "temp", &t).map_err(err)?;
    let bytes = std::fs::read(&shot.path).map_err(err)?;
    Ok(json!({
        "rel": shot.rel,
        "data": harness::browser::png_data_url(&bytes),
        "width": shot.width,
        "height": shot.height
    }))
}

/// Что на странице: заголовок, текст и ссылки. Это то, чего не хватало —
/// по HTTP CDP страницу прочитать нельзя, нужен WebSocket.
#[tauri::command]
async fn browser_read(id: String, base: Option<String>) -> Result<Value, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    let page = harness::browser::read_page(&b, &id).await.map_err(err)?;
    Ok(json!(page))
}

#[tauri::command]
async fn browser_navigate(id: String, url: String, base: Option<String>) -> Result<bool, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    harness::browser::navigate(&b, &id, &url).await.map_err(err)
}

/// Выполнить выражение во вкладке: history.back(), location.reload() и т. п.
#[tauri::command]
async fn browser_eval(id: String, expr: String, base: Option<String>) -> Result<String, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    harness::browser::eval_string(&b, &id, &expr).await.map_err(err)
}

#[tauri::command]
async fn browser_activate(id: String, base: Option<String>) -> Result<bool, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    harness::browser::call(&b, &format!("json/activate/{id}")).await.map_err(err)
}

#[tauri::command]
async fn browser_close(id: String, base: Option<String>) -> Result<bool, String> {
    let b = base.unwrap_or_else(|| harness::browser::DEFAULT_CDP.to_string());
    harness::browser::call(&b, &format!("json/close/{id}")).await.map_err(err)
}

/// «Стоп» в GUI: поднимаем флаг — цикл и чтение SSE смотрят на него на каждом
/// фрагменте, поэтому ход прекращается сразу, а не когда дочитается ответ.
#[tauri::command]
fn stop_turn(state: State<AppState>) -> bool {
    state.stop.stop();
    true
}

/// Ответ на вопрос `ask_user`: GUI присылает выбранный вариант (или несколько) либо
/// свой текст. false — такого открытого вопроса нет: ход уже закрыт или остановлен.
#[tauri::command]
fn answer_question(state: State<AppState>, id: String, answer: String) -> bool {
    state.ask.answer(&id, &answer)
}

#[tauri::command]
fn app_root(state: State<AppState>) -> String {
    state.root.display().to_string()
}

/// Статус STT-сервера. Provider показываем фактический (что реально поднял
/// onnxruntime), а не тот, который выбран в настройках: CPU-библиотека
/// молча работает на CPU, даже когда в поле написано cuda.
#[tauri::command]
async fn stt_status(state: State<'_, AppState>) -> Result<Value, String> {
    let settings = providers::load_settings(&state.conf);
    match harness::stt::health(&settings.stt).await {
        Ok(h) => Ok(json!({
            "ok": h.ok, "engine": h.engine, "provider": h.provider,
            "model": h.model, "loaded": h.loaded, "error": ""
        })),
        Err(e) => Ok(json!({
            "ok": false, "engine": "", "provider": "", "model": "",
            "loaded": false, "error": err(e)
        })),
    }
}

/// Один WAV (base64) → текст. Режим insert в композере зовит именно это.
#[tauri::command]
async fn stt_transcribe(state: State<'_, AppState>, wav_b64: String) -> Result<Value, String> {
    let settings = providers::load_settings(&state.conf);
    if !settings.stt.enabled {
        return Err("STT выключен: включи его в Settings → STT".to_string());
    }
    let t = harness::stt::transcribe_b64(&settings.stt, &wav_b64)
        .await
        .map_err(err)?;
    Ok(json!({
        "text": t.text,
        "ms": t.ms,
        "device": t.device,
        "engine": t.engine,
        "segments": t.segments
            .iter()
            .map(|s| json!({ "start": s.start, "end": s.end, "text": s.text }))
            .collect::<Vec<_>>()
    }))
}

#[tauri::command]
fn list_workspaces(state: State<AppState>) -> Result<Vec<Workspace>, String> {
    workspaces::load_workspaces(&state.conf).map_err(err)
}

#[tauri::command]
fn add_workspace(
    state: State<AppState>,
    path: String,
    name: Option<String>,
    icon: Option<String>,
) -> Result<Workspace, String> {
    workspaces::add_workspace(&state.conf, PathBuf::from(path), name, icon).map_err(err)
}

#[tauri::command]
fn remove_workspace(state: State<AppState>, id: String) -> Result<bool, String> {
    workspaces::remove_workspace(&state.conf, &id).map_err(err)
}

/// Проект в архив: папка данных проекта переезжает в `<root>/archive/…`, папка
/// пользователя не трогается.
#[tauri::command]
fn archive_workspace(state: State<AppState>, id: String) -> Result<ArchivedWorkspace, String> {
    workspaces::archive_workspace(&state.conf, &state.data, &id).map_err(err)
}

#[tauri::command]
fn list_archives(state: State<AppState>) -> Result<Vec<ArchivedWorkspace>, String> {
    workspaces::load_archives(&state.conf).map_err(err)
}

/// Вернуть проект из архива (сессии сливаются обратно, свежие не перезаписываются).
#[tauri::command]
fn restore_workspace(state: State<AppState>, id: String) -> Result<Workspace, String> {
    workspaces::restore_workspace(&state.conf, &state.data, &id).map_err(err)
}

#[tauri::command]
fn list_sessions(state: State<AppState>, workspace_id: String) -> Result<Vec<SessionMeta>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::list_sessions(&state.data, &ws).map_err(err)
}

/// Удалить сессию: файл jsonl стирается. Медиа остаётся — на него могут
/// ссылаться другие чаты этого проекта.
#[tauri::command]
fn delete_session(state: State<AppState>, workspace_id: String, session_id: String) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::delete_session(&state.data, &ws, &session_id).map_err(err)
}

/// Сессию в архив проекта: файл переезжает в `archive_sessions/`, из списка пропадает.
#[tauri::command]
fn archive_session(state: State<AppState>, workspace_id: String, session_id: String) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::archive_session(&state.data, &ws, &session_id).map_err(err)
}

/// Архивированные сессии проекта (для раздела «Архив сессий» в сайдбаре).
#[tauri::command]
fn list_archived_sessions(state: State<AppState>, workspace_id: String) -> Result<Vec<SessionMeta>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::list_archived_sessions(&state.data, &ws).map_err(err)
}

/// Вернуть сессию из архива.
#[tauri::command]
fn restore_session(state: State<AppState>, workspace_id: String, session_id: String) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::restore_session(&state.data, &ws, &session_id).map_err(err)
}

/// Таймлайн сессии для GUI: сообщения, раздумья, вызовы инструментов с выводами
/// и сохранённое медиа (для предпросмотра картинок и голоса).
#[tauri::command]
fn load_session(state: State<AppState>, workspace_id: String, session_id: String) -> Result<Vec<Value>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let path = session_file(&dirs, &ws, &session_id);
    let session = Session::load(path).map_err(err)?;
    // media лежит в корне папки данных: `<exe>/.moh/projects/<проект>/media/…`
    Ok(harness::session::timeline_blocks(&session.messages, &dirs.root))
}

/// Превью PNG из папки данных проекта (`temp/…png` после screenshot-инструмента)
/// или из старой папки `<проект>/shots`. `None`, если файла нет или он крупнее лимита.
#[tauri::command]
fn read_image(state: State<AppState>, workspace_id: String, rel: String) -> Result<Option<String>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let clean = rel.replace('\\', "/").trim_start_matches('/').to_string();
    if clean.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err("путь должен указывать внутрь проекта".into());
    }
    let dirs = project(&state, &ws);
    for base in [dirs.root.as_path(), ws.path.as_path()] {
        if let Some(url) = harness::screenshots::png_data_url(&base.join(&clean), 4 * 1024 * 1024) {
            return Ok(Some(url));
        }
    }
    Ok(None)
}

#[tauri::command]
fn create_session(
    state: State<AppState>,
    workspace_id: String,
    title: Option<String>,
    profile: Option<String>,
    provider: Option<String>,
    model: Option<String>,
) -> Result<SessionMeta, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let profiles = profiles::load_profiles(&state.conf);
    let chosen = profile
        .or_else(|| Some(providers::load_settings(&state.conf).profile_id))
        .filter(|p| profiles::find(&profiles, Some(p)).is_some());
    workspaces::create_session(&state.data, &ws, title.as_deref(), chosen.as_deref(), provider.as_deref(), model.as_deref())
        .map_err(err)
}

/// Список профилей (встроенные + пользовательские).
#[tauri::command]
fn list_profiles(state: State<AppState>) -> Vec<Profile> {
    profiles::load_profiles(&state.conf)
}

/// Профиль ещё не начатого чата: меняется, пока в сессии нет сообщений.
#[tauri::command]
fn set_session_profile(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    profile: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_profile(&state.data, &ws, &session_id, &profile).map_err(err)
}

/// Привязать модель к сессии. В отличие от профиля — можно в любой момент:
/// следующий ход этого чата пойдёт уже новой моделью, другие сессии не затрагиваются.
#[tauri::command]
fn set_session_model(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    provider_id: String,
    model_id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_model(&state.data, &ws, &session_id, &provider_id, &model_id).map_err(err)
}

#[tauri::command]
fn save_profile(state: State<AppState>, profile: Profile) -> Result<Profile, String> {
    profiles::upsert_profile(&state.conf, profile).map_err(err)
}

#[tauri::command]
fn delete_profile(state: State<AppState>, id: String) -> Result<bool, String> {
    profiles::delete_profile(&state.conf, &id).map_err(err)
}

/// Реестр MCP-серверов (`<conf>/mcp.json`): список, добавление, удаление.
#[tauri::command]
fn list_mcp(state: State<AppState>) -> Vec<harness::mcp::McpServer> {
    harness::mcp::load_servers(&state.conf).unwrap_or_default()
}

#[tauri::command]
fn save_mcp(state: State<AppState>, server: harness::mcp::McpServer) -> Result<harness::mcp::McpServer, String> {
    harness::mcp::upsert_server(&state.conf, server).map_err(err)
}

#[tauri::command]
fn delete_mcp(state: State<AppState>, id: String) -> Result<bool, String> {
    harness::mcp::delete_server(&state.conf, &id).map_err(err)
}

/// tools/list по-настоящему: поднимает сервер, спрашивает его и сохраняет список —
/// именно этот список потом попадает в контекст включённого профиля.
#[tauri::command]
async fn mcp_tools(state: State<'_, AppState>, id: String) -> Result<Vec<harness::mcp::McpTool>, String> {
    let servers = harness::mcp::load_servers(&state.conf).map_err(err)?;
    let server = match harness::mcp::find(&servers, &id) {
        Some(s) => s.clone(),
        None => return Err("сервер не найден".to_string()),
    };
    let tools = harness::mcp::list_tools(&server).await.map_err(err)?;
    let mut updated = servers;
    for s in &mut updated {
        if s.id == id {
            s.tools = tools.clone();
        }
    }
    harness::mcp::save_servers(&state.conf, &updated).map_err(err)?;
    Ok(tools)
}

/// Серверы, включённые в профиль хода: пусто — MCP не занимает контекст.
fn mcp_for(conf: &std::path::Path, profiles: &[Profile], profile_id: &str) -> Vec<harness::mcp::McpServer> {
    let servers = harness::mcp::load_servers(conf).unwrap_or_default();
    let mcp = profiles::find(profiles, Some(profile_id)).map(|p| p.mcp.clone()).unwrap_or_default();
    harness::mcp::enabled_servers(&servers, &mcp)
}

/// Имена всех инструментов ядра — для чекбоксов в редакторе профиля.
#[tauri::command]
fn list_tools() -> Vec<String> {
    tools::all_names()
}

/// Конфиг хода + загруженная сессия для одной и той же пары (проект, сессия).
/// Привязка сессии (провайдер/модель/профиль из мета-строки) важнее глобальных
/// настроек: выбранная в чате модель принадлежит чату, а не всем сессиям.
fn apply_session_binding(settings: &mut GuiSettings, messages: &[Value]) {
    if let Some(p) = session_provider(messages) {
        settings.active_provider = p;
    }
    if let Some(m) = session_model(messages) {
        settings.selected_model = Some(m);
    }
    if let Some(p) = session_profile(messages) {
        settings.profile_id = p;
    }
}

fn session_ctx(
    state: &State<'_, AppState>,
    workspace_id: &str,
    session_id: &str,
) -> Result<(Config, Session), String> {
    let ws = find_ws(state, workspace_id)?;
    let dirs = project(state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    let session_path = session_file(&dirs, &ws, session_id);
    let session = Session::load(session_path.clone()).map_err(err)?;
    apply_session_binding(&mut settings, &session.messages);
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg = settings.effective_config(ws.path.clone(), session_path, &profiles, state.stop.clone());
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    Ok((cfg, session))
}

/// Сводка по сессии для нижней панели: метрики записанных ходов (ходы, шаги, токены,
/// время модели/инструментов) плюс бюджет и модель.
#[tauri::command]
fn session_stats(state: State<AppState>, workspace_id: String, session_id: String) -> Result<Value, String> {
    let (cfg, session) = session_ctx(&state, &workspace_id, &session_id)?;
    let mut settings = providers::load_settings(&state.conf);
    apply_session_binding(&mut settings, &session.messages);
    let source = providers::context_source(settings.active_model());
    Ok(harness::session::session_summary(
        &session.messages,
        cfg.context_budget_tokens,
        &cfg.model,
        source,
    ))
}

/// Ручное сжатие контекста (`/compact` в композере): независимо от порога.
#[tauri::command]
async fn compact_now(
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<Value, String> {
    let (cfg, mut session) = session_ctx(&state, &workspace_id, &session_id)?;
    let existing = harness::session::read_summary(&session.messages);
    let sum = harness::compact::force_compact(&cfg, &session.messages, existing.as_ref())
        .await
        .ok_or_else(|| "сжимать нечего: история короткая или конспект не получился".to_string())?;
    session
        .push(harness::session::compact_line(&sum.text, sum.covered, sum.count))
        .map_err(err)?;
    Ok(json!({
        "covered": sum.covered,
        "count": sum.count,
        "summaryTokens": harness::session::estimate_tokens(&sum.text),
    }))
}

/// Что занимает контекст: системный промпт, схемы инструментов, история (+конспект
/// сжатия), бюджет и модель. Для нижней панели метрик.
#[tauri::command]
fn context_report(state: State<AppState>, workspace_id: String, session_id: String) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    let session_path = session_file(&dirs, &ws, &session_id);
    let session = Session::load(session_path.clone()).map_err(err)?;
    apply_session_binding(&mut settings, &session.messages);
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg = settings.effective_config(ws.path.clone(), session_path, &profiles, state.stop.clone());
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    let system = harness::prompt::build_system_prompt(&cfg);
    let schemas = tools::schemas_for(&cfg.allowed_tools);
    let summary = harness::session::read_summary(&session.messages);
    let mut rep = harness::session::breakdown(&system, &schemas, &session.messages, summary.as_ref());
    rep["budget"] = json!(cfg.context_budget_tokens);
    // откуда бюджет: окно активной модели или настройка
    rep["budgetSource"] = json!(providers::context_source(settings.active_model()));
    rep["model"] = json!(cfg.model);
    rep["messages_total"] = json!(session.messages.iter().filter(|m| !harness::session::is_meta(m)).count());
    Ok(rep)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> GuiSettings {
    providers::load_settings(&state.conf)
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: GuiSettings) -> Result<(), String> {
    providers::save_settings(&state.conf, &settings).map_err(err)
}

/// Live model discovery: GET {base_url}/models, results stored back into settings.
#[tauri::command]
async fn fetch_models(state: State<'_, AppState>, provider_id: String) -> Result<Vec<ModelInfo>, String> {
    let mut settings = providers::load_settings(&state.conf);
    let provider = settings
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .cloned()
        .ok_or_else(|| format!("provider not found: {provider_id}"))?;
    let fetched = providers::fetch_models(&provider).await.map_err(err)?;
    let merged = providers::merge_models(&provider.models, fetched);
    if let Some(p) = settings.providers.iter_mut().find(|p| p.id == provider_id) {
        p.models = merged.clone();
        if p.selected_model.as_deref().is_none_or(|m| !merged.iter().any(|x| x.id == m)) {
            // активная — первая живая; «остановленные» (missing) в конец
            p.selected_model = merged
                .iter()
                .find(|m| !m.missing)
                .or(merged.first())
                .map(|m| m.id.clone());
        }
    }
    providers::save_settings(&state.conf, &settings).map_err(err)?;
    Ok(merged)
}

/// Один ход: текст + вложения, прогресс приходит как `moh://event`.
/// `provider_id`/`model_id` — собрать конфиг с другой моделью, не с активной.
/// `max_rounds` — потолок раундов для этой задачи (сборка документации просит свой).
async fn run_text(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    text: String,
    attachments: Vec<harness::attachments::Attachment>,
    provider_id: Option<String>,
    model_id: Option<String>,
    max_rounds: Option<usize>,
) -> Result<(), String> {
    // новый ход: прошлый «стоп» не должен переноситься на этот
    state.stop.reset();
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    let session_path = session_file(&dirs, &ws, &session_id);
    let mut session = Session::load(session_path.clone()).map_err(err)?;
    // привязка сессии: модель/провайдер/профиль из мета-строки важнее глобальных настроек
    apply_session_binding(&mut settings, &session.messages);
    // явный выбор (сборка Project_Docs) перекрывает привязку этого хода
    if let Some(p) = provider_id {
        settings.active_provider = p;
    }
    if let Some(m) = model_id {
        settings.selected_model = Some(m);
    }
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg = settings.effective_config(ws.path.clone(), session_path, &profiles, state.stop.clone());
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    // все файлы хода — в папке данных проекта рядом с exe
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    if let Some(r) = max_rounds {
        cfg.max_tool_rounds = r.max(cfg.max_tool_rounds);
    }

    let emit = |ev: &StreamEvent<'_>| {
        let payload: Value = match ev {
            StreamEvent::RoundStart { round, max_rounds, last } => json!({
                "type": "round",
                "round": round,
                "max": max_rounds,
                "last": last
            }),
            StreamEvent::Reasoning(s) => json!({"type": "reasoning", "text": s}),
            StreamEvent::ReasoningEnd { chars, ms } => json!({"type": "reasoning_end", "chars": chars, "ms": ms}),
            StreamEvent::Delta(s) => json!({"type": "delta", "text": s}),
            StreamEvent::ToolStart { name, arguments } => {
                json!({"type": "tool_start", "name": name, "arguments": arguments})
            }
            StreamEvent::ToolEnd { name, ok, ms, output } => {
                json!({"type": "tool_end", "name": name, "ok": ok, "ms": ms, "output": output})
            }
            StreamEvent::RoundEnd { round, stats } => json!({
                "type": "round_end",
                "round": round,
                "stats": stats
            }),
            StreamEvent::Notice(s) => json!({"type": "notice", "text": s}),
            StreamEvent::Question { id, items } => json!({
                "type": "question",
                "id": id,
                "items": items
            }),
            StreamEvent::CompactStart { messages } => json!({"type": "compact_start", "messages": messages}),
            StreamEvent::CompactEnd {
                messages,
                freed_tokens,
                summary_tokens,
                ms,
            } => json!({
                "type": "compact_end",
                "messages": messages,
                "freed_tokens": freed_tokens,
                "summary_tokens": summary_tokens,
                "ms": ms
            }),
            StreamEvent::TurnEnd { stats } => json!({"type": "turn_end", "stats": stats}),
        };
        app.emit("moh://event", payload).ok();
    };

    let mut sink = |ev: StreamEvent<'_>| emit(&ev);
    let result = agent::run_turn(&cfg, &mut session, &text, &attachments, &mut sink).await;
    app.emit(
        "moh://event",
        json!({"type": "done", "error": result.as_ref().err().map(|e| format!("{e:#}"))}),
    )
    .ok();
    result.map_err(err)
}

/// Обычный ход из композера: `attachments` — файлы/голос, собранные GUI (base64).
#[tauri::command]
async fn run_turn(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    text: String,
    attachments: Vec<harness::attachments::Attachment>,
    max_rounds: Option<usize>,
) -> Result<(), String> {
    run_text(
        app,
        state,
        workspace_id,
        session_id,
        text,
        attachments,
        None,
        None,
        max_rounds,
    )
    .await
}

/// Что известно о проекте для панели «проект открыт, чат не выбран»: README-фрагмент,
/// стек, карта файлов, команды запуска, скриншоты и `Project_Docs/`.
#[tauri::command]
fn project_info(state: State<AppState>, workspace_id: String) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    serde_json::to_value(harness::projectinfo::collect(&ws.path, &dirs.temp)).map_err(err)
}

/// «Собрать информацию о проекте»: обычный ход агента, который изучает проект и
/// пишет `Project_Docs/`. Прогресс — те же `moh://event`, GUI показывает его в чате.
/// Модель для сборки выбирается в панели проекта (по умолчанию — активная);
/// раундов на сборку всегда хватает (`DOCS_ROUNDS`).
#[tauri::command]
async fn build_project_docs(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> Result<(), String> {
    run_text(
        app,
        state,
        workspace_id,
        session_id,
        harness::projectinfo::BUILD_PROMPT.to_string(),
        Vec::new(),
        provider_id,
        model_id,
        Some(harness::projectinfo::DOCS_ROUNDS),
    )
    .await
}

fn main() {
    let exe = std::env::current_exe().ok();
    let root = discover_root(
        &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        exe.as_deref(),
    );
    let data = data_root(exe.as_deref());
    std::fs::create_dir_all(&data).ok();
    // старый GUI-конфиг лежал в папке проекта (`<root>/gui`): переезжает рядом с exe
    migrate_gui(&root, &data);
    let conf = gui_dir(&root, &data);
    std::fs::create_dir_all(&conf).ok();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            root,
            data,
            conf,
            mic: std::sync::Mutex::new(None),
            stop: harness::cancel::stop_ref(),
            ask: harness::ask::AskRegistry::new(),
        })
        // закрытие окна = спрятать в трей, приложение остаётся живым;
        // браузерное окно пристёгнуто к панели и закрывается как обычное
        .on_window_event(|window, event| {
            if window.label() == browser_win::LABEL {
                return;
            }
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    browser_win::redock(window.app_handle());
                }
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    window.hide().ok();
                }
                _ => {}
            }
        })
        .setup(|app| {
            let toggle = MenuItem::with_id(app, "toggle", "Показать / скрыть окно", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&toggle, &sep, &quit])?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("нет иконки приложения"))?;
            TrayIconBuilder::with_id("moh-tray")
                .icon(icon)
                .menu(&menu)
                .tooltip("Moh — harness")
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "quit" => {
                        // WebView2 печатает «Failed to unregister class Chrome_WidgetWin_0
                        // (error 1412)», если процесс выходит при живых webview:
                        // сначала гасим окна, потом выходим.
                        let wins: Vec<tauri::WebviewWindow> =
                            app.webview_windows().values().cloned().collect();
                        for w in &wins {
                            w.hide().ok();
                        }
                        for w in wins {
                            w.close().ok();
                        }
                        app.exit(0);
                    }
                    "toggle" => {
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                w.hide().ok();
                            } else {
                                w.show().ok();
                                w.set_focus().ok();
                            }
                        }
                    }
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_root,
            list_workspaces,
            add_workspace,
            remove_workspace,
            archive_workspace,
            list_archives,
            restore_workspace,
            list_sessions,
            delete_session,
            archive_session,
            list_archived_sessions,
            restore_session,
            load_session,
            read_image,
            project_files,
            read_text,
            browser_tabs,
            browser_open,
            browser_read,
            browser_navigate,
            browser_eval,
            browser_activate,
            browser_close,
            browser_shot,
            browser_win::browser_win_open,
            browser_win::browser_win_navigate,
            browser_win::browser_win_history,
            browser_win::browser_win_reload,
            browser_win::browser_win_devtools,
            browser_win::browser_win_slot,
            browser_win::browser_win_info,
            browser_win::browser_win_close,
            create_session,
            get_settings,
            save_settings,
            list_profiles,
            set_session_profile,
            set_session_model,
            save_profile,
            delete_profile,
            list_mcp,
            save_mcp,
            delete_mcp,
            mcp_tools,
            list_tools,
            context_report,
            session_stats,
            compact_now,
            project_info,
            build_project_docs,
            fetch_models,
            run_turn,
            win_minimize,
            win_toggle_maximize,
            win_hide,
            mic_start,
            mic_stop,
            stt_status,
            stt_transcribe,
            stop_turn,
            answer_question,
            pick_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Moh shell");
}
