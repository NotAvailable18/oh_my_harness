//! HTTP/WS-мост для мобильного фронтенда (`ui-mobile`): те же команды, что и Tauri invoke
//! (`POST /api/<cmd>`, JSON-тело), и те же события (`moh://event`, `secretary://event`,
//! `tts_audio`, события ядра) через WebSocket `/ws`.
//!
//! Запускается вместе с moh-shell (отдельный поток + свой tokio-runtime), слушает
//! `0.0.0.0:8787` (настраивается `MOH_API_HOST`/`MOH_API_PORT`) и раздаёт собранный
//! мобильный UI из `ui-mobile/dist` в корне — телефон открывает `http://<ip-ПК>:8787`.

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::Manager;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

use crate::AppState;

// ── Шина событий: каждый `app.emit(...)` из main.rs дублируется сюда → WS-клиентам ──

static BUS: OnceLock<broadcast::Sender<Value>> = OnceLock::new();

fn bus() -> &'static broadcast::Sender<Value> {
    BUS.get_or_init(|| broadcast::channel(512).0)
}

/// Зеркало события для мобильного моста (вызывается рядом с `app.emit` в main.rs).
/// Кадр: `{"name": "moh://event", "payload": {...}}`.
pub fn bus_send(name: &str, payload: Value) {
    let _ = bus().send(json!({ "name": name, "payload": payload }));
}

// ── Запуск сервера ─────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Ctx {
    app: tauri::AppHandle,
}

/// Старт сервера в отдельном потоке: не зависит от runtime'а tauri и не блокирует окно.
pub fn start(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("moh-api".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("mobile API: runtime не поднялся — {e}");
                    return;
                }
            };
            if let Err(e) = rt.block_on(serve(app)) {
                eprintln!("mobile API остановлен: {e:#}");
            }
        })
        .ok();
}

async fn serve(app: tauri::AppHandle) -> std::io::Result<()> {
    let host = std::env::var("MOH_API_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("MOH_API_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8787);
    let router = router(Ctx { app });
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    eprintln!(
        "mobile API слушает http://{}:{}/ — мобильный UI раздаётся из dist",
        listener.local_addr()?,
        port
    );
    axum::serve(listener, router).await
}

fn router(ctx: Ctx) -> Router {
    let r = Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/ws", get(ws_upgrade))
        // проекты / воркспейсы
        .route("/api/app_root", post(h_app_root))
        .route("/api/list_workspaces", post(h_list_workspaces))
        .route("/api/add_workspace", post(h_add_workspace))
        .route("/api/remove_workspace", post(h_remove_workspace))
        .route("/api/archive_workspace", post(h_archive_workspace))
        .route("/api/list_archives", post(h_list_archives))
        .route("/api/restore_workspace", post(h_restore_workspace))
        // сессии
        .route("/api/list_sessions", post(h_list_sessions))
        .route("/api/create_session", post(h_create_session))
        .route("/api/load_session", post(h_load_session))
        .route("/api/delete_session", post(h_delete_session))
        .route("/api/archive_session", post(h_archive_session))
        .route(
            "/api/list_archived_sessions",
            post(h_list_archived_sessions),
        )
        .route("/api/restore_session", post(h_restore_session))
        .route("/api/set_session_profile", post(h_set_session_profile))
        .route("/api/set_session_model", post(h_set_session_model))
        // чат / ходы
        .route("/api/run_turn", post(h_run_turn))
        .route("/api/stop_turn", post(h_stop_turn))
        .route("/api/answer_question", post(h_answer_question))
        .route("/api/context_report", post(h_context_report))
        .route("/api/session_stats", post(h_session_stats))
        .route("/api/compact_now", post(h_compact_now))
        .route("/api/plan_get", post(h_plan_get))
        // профили
        .route("/api/list_profiles", post(h_list_profiles))
        .route("/api/save_profile", post(h_save_profile))
        .route("/api/delete_profile", post(h_delete_profile))
        // настройки
        .route("/api/get_settings", post(h_get_settings))
        .route("/api/save_settings", post(h_save_settings))
        .route("/api/fetch_models", post(h_fetch_models))
        // глобальный Todo
        .route("/api/todo_list", post(h_todo_list))
        .route("/api/todo_get", post(h_todo_get))
        .route("/api/todo_add", post(h_todo_add))
        .route("/api/todo_update", post(h_todo_update))
        .route("/api/todo_delete", post(h_todo_delete))
        .route("/api/todo_start", post(h_todo_start))
        .route("/api/todo_stop", post(h_todo_stop))
        .route("/api/todo_complete", post(h_todo_complete))
        .route("/api/todo_queue_list", post(h_todo_queue_list))
        .route("/api/todo_reorder_queue", post(h_todo_reorder_queue))
        .route("/api/todo_start_next", post(h_todo_start_next))
        .route(
            "/api/todo_remove_from_queue",
            post(h_todo_remove_from_queue),
        )
        .route("/api/todo_pin", post(h_todo_pin))
        .route("/api/task_types_list", post(h_task_types_list))
        .route("/api/task_types_upsert", post(h_task_types_upsert))
        .route("/api/task_types_delete", post(h_task_types_delete))
        // заметки
        .route("/api/notes_list", post(h_notes_list))
        .route("/api/notes_get", post(h_notes_get))
        .route("/api/notes_create", post(h_notes_create))
        .route("/api/notes_update", post(h_notes_update))
        .route("/api/notes_delete", post(h_notes_delete))
        // ассистент (секретарь): свой журнал и своя озвучка у десктопа и мобильного сайта
        .route("/api/secretary_send", post(h_secretary_send))
        .route(
            "/api/secretary_messages_list",
            post(h_secretary_messages_list),
        )
        .route(
            "/api/secretary_clear_history",
            post(h_secretary_clear_history),
        )
        .route("/api/tts_speak", post(h_tts_speak))
        .route("/api/stt_status", post(h_stt_status))
        .route("/api/stt_transcribe", post(h_stt_transcribe))
        .route("/api/app_cfg_get", post(h_app_cfg_get))
        .layer(CorsLayer::permissive())
        .with_state(ctx);
    // собранный мобильный UI (если есть) — в корне; остальное — index.html (SPA)
    match mobile_dist() {
        Some(dist) => {
            let index = dist.join("index.html");
            r.fallback_service(ServeDir::new(dist).fallback(ServeFile::new(index)))
        }
        None => r,
    }
}

/// Где искать собранный `ui-mobile/dist`: env → исходники репо → рядом с exe.
fn mobile_dist() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MOH_MOBILE_DIST") {
        let p = PathBuf::from(p);
        if p.join("index.html").is_file() {
            return Some(p);
        }
    }
    let mut candidates = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-mobile/dist")];
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("ui-mobile/dist"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("ui-mobile/dist"));
            candidates.push(dir.join("../../ui-mobile/dist"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.join("index.html").is_file())
}

// ── WebSocket: шина событий → клиент ───────────────────────────────────────────

async fn ws_upgrade(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(socket)
}

async fn socket(socket: WebSocket) {
    let mut rx = bus().subscribe();
    let (mut sink, mut stream) = socket.split();
    let forward = tokio::spawn(async move {
        while let Ok(evt) = rx.recv().await {
            // `.into()` — на String (tungstenite ≤0.24) и на Utf8Bytes (0.25+)
            if sink
                .send(Message::Text(evt.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });
    // читаем, пока клиент не отключился (пинги/клиент-сообщения нам не нужны)
    while let Some(msg) = stream.next().await {
        match msg {
            Err(_) => break,
            Ok(Message::Close(_)) => break,
            _ => {}
        }
    }
    forward.abort();
}

// ── Ошибки и разбор аргументов ─────────────────────────────────────────────────

struct ApiError(String);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": self.0 })),
        )
            .into_response()
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

fn bad(msg: impl std::fmt::Display) -> ApiError {
    ApiError(format!("{msg:#}"))
}

/// Тело запроса: пустое/битое JSON превращается в `{}` — часть команд без аргументов.
fn body_json(body: Bytes) -> Value {
    serde_json::from_slice(&body).unwrap_or_else(|_| json!({}))
}

/// Аргумент по snake_case или camelCase (мобильный мост шлет как удобно).
fn arg<'a>(v: &'a Value, snake: &str) -> Option<&'a Value> {
    if let Some(x) = v.get(snake) {
        return Some(x);
    }
    let mut camel = String::with_capacity(snake.len() + 4);
    let mut up = false;
    for c in snake.chars() {
        if c == '_' {
            up = true;
            continue;
        }
        if up {
            camel.extend(c.to_uppercase());
            up = false;
        } else {
            camel.push(c);
        }
    }
    v.get(&camel)
}

fn req_str(v: &Value, name: &str) -> Result<String, ApiError> {
    arg(v, name)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| ApiError(format!("аргумент '{name}' обязателен")))
}

fn req<T: serde::de::DeserializeOwned>(v: &Value, name: &str) -> Result<T, ApiError> {
    arg(v, name)
        .and_then(|x| serde_json::from_value::<T>(x.clone()).ok())
        .ok_or_else(|| ApiError(format!("аргумент '{name}' отсутствует или неверной формы")))
}

fn opt<T: serde::de::DeserializeOwned>(v: &Value, name: &str) -> Option<T> {
    arg(v, name).and_then(|x| serde_json::from_value(x.clone()).ok())
}

fn ok<T: serde::ser::Serialize>(v: T) -> Json<Value> {
    Json(json!(v))
}

// ── Проекты / воркспейсы ───────────────────────────────────────────────────────

async fn h_app_root(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    Ok(ok(crate::app_root(state)))
}

async fn h_list_workspaces(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    crate::list_workspaces(state).map_err(bad).map(ok)
}

async fn h_add_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let path = req_str(&b, "path")?;
    let name = opt::<String>(&b, "name");
    let icon = opt::<String>(&b, "icon");
    crate::add_workspace(state, path, name, icon)
        .map_err(bad)
        .map(ok)
}

async fn h_remove_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::remove_workspace(state, id).map_err(bad).map(ok)
}

async fn h_archive_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::archive_workspace(state, id).map_err(bad).map(ok)
}

async fn h_list_archives(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    crate::list_archives(state).map_err(bad).map(ok)
}

async fn h_restore_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::restore_workspace(state, id).map_err(bad).map(ok)
}

// ── Сессии ─────────────────────────────────────────────────────────────────────

async fn h_list_sessions(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let workspace_id = req_str(&body_json(body), "workspace_id")?;
    crate::list_sessions(state, workspace_id)
        .map_err(bad)
        .map(ok)
}

async fn h_create_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let title = opt::<String>(&b, "title");
    let profile = opt::<String>(&b, "profile");
    let provider = opt::<String>(&b, "provider");
    let model = opt::<String>(&b, "model");
    crate::create_session(state, workspace_id, title, profile, provider, model)
        .map_err(bad)
        .map(ok)
}

async fn h_load_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::load_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_delete_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::delete_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_archive_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::archive_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_list_archived_sessions(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let workspace_id = req_str(&body_json(body), "workspace_id")?;
    crate::list_archived_sessions(state, workspace_id)
        .map_err(bad)
        .map(ok)
}

async fn h_restore_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::restore_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_set_session_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let profile = req_str(&b, "profile")?;
    crate::set_session_profile(state, workspace_id, session_id, profile)
        .map_err(bad)
        .map(ok)
}

async fn h_set_session_model(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let provider_id = req_str(&b, "provider_id")?;
    let model_id = req_str(&b, "model_id")?;
    crate::set_session_model(state, workspace_id, session_id, provider_id, model_id)
        .map_err(bad)
        .map(ok)
}

// ── Чат / ходы ─────────────────────────────────────────────────────────────────

/// Ход агента: ждём завершения (прогресс — по WS `moh://event` с этим же `sid`).
async fn h_run_turn(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    // два клиона: `state` заимствует свой AppHandle, а в run_turn уходит другой —
    // иначе компилятор ругается на move заимствованного значения
    let holder = ctx.app.clone();
    let state = holder.state::<AppState>();
    let app = ctx.app.clone();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let text = req_str(&b, "text")?;
    let attachments =
        opt::<Vec<harness::attachments::Attachment>>(&b, "attachments").unwrap_or_default();
    let max_rounds = opt::<usize>(&b, "max_rounds");
    crate::run_turn(
        app,
        state,
        workspace_id,
        session_id,
        text,
        attachments,
        max_rounds,
    )
    .await
    .map_err(bad)
    .map(ok)
}

async fn h_stop_turn(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    Ok(ok(crate::stop_turn(state)))
}

async fn h_answer_question(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    let answer = req_str(&b, "answer")?;
    Ok(ok(crate::answer_question(ctx.app.clone(), state, id, answer)))
}

async fn h_context_report(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::context_report(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_session_stats(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::session_stats(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_compact_now(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::compact_now(state, workspace_id, session_id)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_plan_get(_body: Bytes) -> ApiResult {
    let b = body_json(_body);
    let session_id = req_str(&b, "session_id")?;
    crate::plan_get_cmd(session_id).await.map_err(bad).map(ok)
}

// ── Профили ────────────────────────────────────────────────────────────────────

async fn h_list_profiles(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    Ok(ok(crate::list_profiles(state)))
}

async fn h_save_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let profile = req(&body_json(body), "profile")?;
    crate::save_profile(state, profile).map_err(bad).map(ok)
}

async fn h_delete_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::delete_profile(state, id).map_err(bad).map(ok)
}

// ── Настройки ──────────────────────────────────────────────────────────────────

async fn h_get_settings(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    Ok(ok(crate::get_settings(state)))
}

async fn h_save_settings(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let settings = req(&body_json(body), "settings")?;
    crate::save_settings(state, settings).map_err(bad).map(ok)
}

async fn h_fetch_models(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let provider_id = req_str(&body_json(body), "provider_id")?;
    crate::fetch_models(state, provider_id)
        .await
        .map_err(bad)
        .map(ok)
}

// ── Глобальный Todo ────────────────────────────────────────────────────────────

async fn h_todo_list(body: Bytes) -> ApiResult {
    let workspace_path = opt::<String>(&body_json(body), "workspace_path");
    crate::todo_list(workspace_path).await.map_err(bad).map(ok)
}

async fn h_todo_get(body: Bytes) -> ApiResult {
    let id = req(&body_json(body), "id")?;
    crate::todo_get(id).await.map_err(bad).map(ok)
}

async fn h_todo_add(body: Bytes) -> ApiResult {
    let input = req(&body_json(body), "input")?;
    crate::todo_add(input).await.map_err(bad).map(ok)
}

async fn h_todo_update(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let id = req(&b, "id")?;
    let patch = req(&b, "patch")?;
    crate::todo_update(id, patch).await.map_err(bad).map(ok)
}

async fn h_todo_delete(body: Bytes) -> ApiResult {
    let id = req(&body_json(body), "id")?;
    crate::todo_delete(id).await.map_err(bad).map(ok)
}

async fn h_todo_start(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req(&body_json(body), "id")?;
    crate::todo_start(id, state).await.map_err(bad).map(ok)
}

async fn h_todo_stop(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let id = req(&body_json(body), "id")?;
    crate::todo_stop(id, state).await.map_err(bad).map(ok)
}

async fn h_todo_complete(body: Bytes) -> ApiResult {
    let id = req(&body_json(body), "id")?;
    crate::todo_complete(id).await.map_err(bad).map(ok)
}

async fn h_todo_queue_list(_body: Bytes) -> ApiResult {
    crate::todo_queue_list().await.map_err(bad).map(ok)
}

async fn h_todo_reorder_queue(body: Bytes) -> ApiResult {
    let ids = req(&body_json(body), "ids")?;
    crate::todo_reorder_queue(ids).await.map_err(bad).map(ok)
}

async fn h_todo_start_next(_body: Bytes) -> ApiResult {
    crate::todo_start_next().await.map_err(bad).map(ok)
}

async fn h_todo_remove_from_queue(body: Bytes) -> ApiResult {
    let id = req(&body_json(body), "id")?;
    crate::todo_remove_from_queue(id).await.map_err(bad).map(ok)
}

async fn h_todo_pin(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let id = req(&b, "id")?;
    let pinned = req(&b, "pinned")?;
    crate::todo_pin(id, pinned).await.map_err(bad).map(ok)
}

async fn h_task_types_list(_body: Bytes) -> ApiResult {
    crate::task_types_list().await.map_err(bad).map(ok)
}

async fn h_task_types_upsert(body: Bytes) -> ApiResult {
    let name = req_str(&body_json(body), "name")?;
    crate::task_types_upsert(name).await.map_err(bad).map(ok)
}

async fn h_task_types_delete(body: Bytes) -> ApiResult {
    let id = req(&body_json(body), "id")?;
    crate::task_types_delete(id).await.map_err(bad).map(ok)
}

// ── Заметки ────────────────────────────────────────────────────────────────────

async fn h_notes_list(body: Bytes) -> ApiResult {
    let query = opt::<String>(&body_json(body), "query");
    crate::notes_list(query).await.map_err(bad).map(ok)
}

async fn h_notes_get(body: Bytes) -> ApiResult {
    let id = req_str(&body_json(body), "id")?;
    crate::notes_get(id).await.map_err(bad).map(ok)
}

async fn h_notes_create(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let title = req_str(&b, "title")?;
    let content = req_str(&b, "content").unwrap_or_default();
    let tags = opt::<Vec<String>>(&b, "tags");
    crate::notes_create(title, content, tags)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_notes_update(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    let title = opt::<String>(&b, "title");
    let content = opt::<String>(&b, "content");
    let tags = opt::<Vec<String>>(&b, "tags");
    crate::notes_update(id, title, content, tags)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_notes_delete(body: Bytes) -> ApiResult {
    let id = req_str(&body_json(body), "id")?;
    crate::notes_delete(id).await.map_err(bad).map(ok)
}

// ── Ассистент (секретарь) и голос ───────────────────────────────────────────────

/// Ход секретаря. `scope: "mobile"` — отдельный журнал и отдельная озвучка от
/// десктопа; `tts` — явный запрос звука (единственное условие — мастер `tts_enabled`).
async fn h_secretary_send(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let app = ctx.app.clone();
    let b = body_json(body);
    let text = req_str(&b, "text")?;
    let attachments = opt::<Vec<harness::attachments::Attachment>>(&b, "attachments");
    let scope = opt::<String>(&b, "scope");
    let tts = opt::<bool>(&b, "tts");
    crate::secretary_send(app, text, attachments, scope, tts)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_secretary_messages_list(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let limit = opt::<usize>(&b, "limit");
    let scope = opt::<String>(&b, "scope");
    crate::secretary_messages_list(limit, scope)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_secretary_clear_history(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let app = ctx.app.clone();
    let scope = opt::<String>(&body_json(body), "scope");
    crate::secretary_clear_history(app, scope)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_tts_speak(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let app = ctx.app.clone();
    let b = body_json(body);
    let text = req_str(&b, "text")?;
    let scope = opt::<String>(&b, "scope");
    crate::tts_speak(app, text, scope)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_stt_status(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    crate::stt_status(state).await.map_err(bad).map(ok)
}

async fn h_stt_transcribe(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app.state::<AppState>();
    let wav_b64 = req_str(&body_json(body), "wav_b64")?;
    crate::stt_transcribe(state, wav_b64)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_app_cfg_get(_body: Bytes) -> ApiResult {
    Ok(ok(crate::app_cfg_get()))
}
