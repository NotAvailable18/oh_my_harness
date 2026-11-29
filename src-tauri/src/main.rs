//! Tauri 2 shell: the Rust core stays the source of truth, the frontend renders.
//! Every agent event is mirrored to the webview as `moh://event`.

use harness::agent::{self, StreamEvent};
use harness::config::discover_root;
use harness::providers::{self, GuiSettings, ModelInfo};
use harness::session::Session;
use harness::workspaces::{self, SessionMeta, Workspace, SESSIONS_DIR};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

struct AppState {
    root: PathBuf,
    /// bounds окна до «развернуть на весь экран»; Some = сейчас на весь экран
    restored: Mutex<Option<(i32, i32, u32, u32)>>,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn find_ws(state: &AppState, id: &str) -> Result<Workspace, String> {
    workspaces::load_workspaces(&state.root)
        .map_err(err)?
        .into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| format!("workspace not found: {id}"))
}

fn main_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "no window named `main`".to_string())
}

/// Кнопки-«светофор» в шапке UI: свернуть / развернуть / убрать в трей.
#[tauri::command]
fn win_minimize(app: tauri::AppHandle) -> Result<(), String> {
    main_window(&app)?.minimize().map_err(err)
}

/// «Развернуть на весь экран» без нативного maximize: у decorated:false окна Windows
/// на maximize рисует недоступные кнопки заголовка и ломает таскбар, поэтому просто
/// ставим окно в рабочую область монитора и запоминаем прежние координаты.
#[tauri::command]
fn win_toggle_maximize(state: State<AppState>, app: tauri::AppHandle) -> Result<(), String> {
    let w = main_window(&app)?;
    let mut guard = state.restored.lock().map_err(err)?;
    if let Some((x, y, width, height)) = *guard {
        *guard = None;
        drop(guard);
        w.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }))
            .map_err(err)?;
        w.set_size(tauri::Size::Physical(tauri::PhysicalSize { width, height }))
            .map_err(err)?;
        return Ok(());
    }
    let monitor = w.current_monitor().map_err(err)?.ok_or("нет монитора")?;
    let work = monitor.work_area();
    let pos = w.outer_position().map_err(err)?;
    let size = w.inner_size().map_err(err)?;
    *guard = Some((pos.x, pos.y, size.width, size.height));
    drop(guard);
    w.set_position(tauri::Position::Physical(work.position)).map_err(err)?;
    w.set_size(tauri::Size::Physical(work.size)).map_err(err)?;
    Ok(())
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

#[tauri::command]
fn win_hide(app: tauri::AppHandle) -> Result<(), String> {
    main_window(&app)?.hide().map_err(err)
}

#[tauri::command]
fn app_root(state: State<AppState>) -> String {
    state.root.display().to_string()
}

#[tauri::command]
fn list_workspaces(state: State<AppState>) -> Result<Vec<Workspace>, String> {
    workspaces::load_workspaces(&state.root).map_err(err)
}

#[tauri::command]
fn add_workspace(
    state: State<AppState>,
    path: String,
    name: Option<String>,
    icon: Option<String>,
) -> Result<Workspace, String> {
    workspaces::add_workspace(&state.root, PathBuf::from(path), name, icon).map_err(err)
}

#[tauri::command]
fn remove_workspace(state: State<AppState>, id: String) -> Result<bool, String> {
    workspaces::remove_workspace(&state.root, &id).map_err(err)
}

#[tauri::command]
fn list_sessions(state: State<AppState>, workspace_id: String) -> Result<Vec<SessionMeta>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::list_sessions(&ws).map_err(err)
}

#[tauri::command]
fn create_session(
    state: State<AppState>,
    workspace_id: String,
    title: Option<String>,
) -> Result<SessionMeta, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::create_session(&ws, title.as_deref()).map_err(err)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> GuiSettings {
    providers::load_settings(&state.root)
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: GuiSettings) -> Result<(), String> {
    providers::save_settings(&state.root, &settings).map_err(err)
}

/// Live model discovery: GET {base_url}/models, results stored back into settings.
#[tauri::command]
async fn fetch_models(state: State<'_, AppState>, provider_id: String) -> Result<Vec<ModelInfo>, String> {
    let mut settings = providers::load_settings(&state.root);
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
            p.selected_model = merged.first().map(|m| m.id.clone());
        }
    }
    providers::save_settings(&state.root, &settings).map_err(err)?;
    Ok(merged)
}

/// One agent turn; progress arrives as `moh://event`.
#[tauri::command]
async fn run_turn(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    text: String,
) -> Result<(), String> {
    let ws = find_ws(&state, &workspace_id)?;
    let settings = providers::load_settings(&state.root);
    let session_path = ws
        .path
        .join(SESSIONS_DIR)
        .join(format!("{session_id}.jsonl"));
    let cfg = settings.effective_config(ws.path.clone(), session_path.clone());
    let mut session = Session::load(session_path).map_err(err)?;

    let emit = |ev: &StreamEvent<'_>| {
        let payload: Value = match ev {
            StreamEvent::RoundStart { round } => json!({"type": "round", "round": round}),
            StreamEvent::Reasoning(s) => json!({"type": "reasoning", "text": s}),
            StreamEvent::ReasoningEnd { chars, ms } => json!({"type": "reasoning_end", "chars": chars, "ms": ms}),
            StreamEvent::Delta(s) => json!({"type": "delta", "text": s}),
            StreamEvent::ToolStart { name, arguments } => {
                json!({"type": "tool_start", "name": name, "arguments": arguments})
            }
            StreamEvent::ToolEnd { name, ok, ms, output } => {
                json!({"type": "tool_end", "name": name, "ok": ok, "ms": ms, "output": output})
            }
            StreamEvent::Notice(s) => json!({"type": "notice", "text": s}),
            StreamEvent::TurnEnd { stats } => json!({"type": "turn_end", "stats": stats}),
        };
        app.emit("moh://event", payload).ok();
    };

    let mut sink = |ev: StreamEvent<'_>| emit(&ev);
    let result = agent::run_turn(&cfg, &mut session, &text, &mut sink).await;
    app.emit(
        "moh://event",
        json!({"type": "done", "error": result.as_ref().err().map(|e| format!("{e:#}"))}),
    )
    .ok();
    result.map_err(err)
}

fn main() {
    let root = discover_root(
        &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        std::env::current_exe().ok().as_deref(),
    );
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            root,
            restored: Mutex::new(None),
        })
        // закрытие окна = спрятать в трей, приложение остаётся живым
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                window.hide().ok();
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
                    "quit" => app.exit(0),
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
            list_sessions,
            create_session,
            get_settings,
            save_settings,
            fetch_models,
            run_turn,
            win_minimize,
            win_toggle_maximize,
            win_hide,
            pick_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Moh shell");
}
