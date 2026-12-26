//! HTTP/WS-мост для мобильного фронтенда (`ui-mobile`) и Android-приложения.
//!
//! Два слушателя (раздел 2.1 плана):
//! - **LAN**: HTTPS на `MOH_API_HOST:MOH_API_PORT` (по умолчанию `0.0.0.0:8787`) — сознательное
//!   решение дизайна (часть Android-компаньона). Маршруты `/api/*`, `/ws` и раздача `ui-mobile/dist`.
//!   Все `/api/*`, кроме `health` и `pair/complete`, требуют `Authorization: Bearer`; за Bearer-
//!   проверкой — per-device rate limit (token bucket, 60 запросов/мин, 61-й → 429). Заголовок
//!   `Origin` проверяется (`origin_guard`): localhost-origin и same-origin разрешены, чужой → 403;
//!   Origin отсутствует — нативный клиент (его гейтит Bearer); флаг `MOH_ALLOW_LAN_ORIGINS=1`
//!   разрешает любые origin. Тело запроса ограничено 2 MiB (`DefaultBodyLimit`).
//!   Host на этом слушателе не проверяется: сервер доступен по IP, по `10.0.2.2` из эмулятора и по
//!   любым именам LAN, защита — токен.
//! - **Admin**: HTTP на `127.0.0.1:MOH_ADMIN_PORT` (по умолчанию 8788). Только loopback. Страница
//!   `/pair` и `/admin/*`; каждый admin-запрос несёт `X-Moh-Admin` и Host `localhost:<порт>` или
//!   `127.0.0.1:<порт>`. Admin-маршруты в LAN-роутер не монтируются. Секрет admin-API вшит только
//!   в localhost-копию `/pair`; LAN-копия отдаёт ту же страницу без секрета.
//!
//! Команды (`POST /api/<cmd>`, JSON) и события (`moh://event`, `secretary://event`, …) — те же, что у
//! Tauri invoke/emit. События уходят по WS кадрами `{seq, ts, name, payload}`.

use anyhow::anyhow;
use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use axum_server::tls_rustls::RustlsConfig;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tauri::Manager;
use tokio::sync::{broadcast, mpsc};
use tower_http::services::{ServeDir, ServeFile};

use crate::pairing::{now_ms, PairError, Pairing, Revoke};
use crate::tls::{self, TlsIdentity};
use crate::AppState;

// ── Шина событий: каждый `app.emit(...)` из main.rs дублируется сюда → WS-клиентам ──

/// Кадр шины. `seq` монотонен, `text` — уже сериализованный JSON `{seq, ts, name, payload}`.
#[derive(Clone, Debug)]
pub struct Frame {
    pub seq: u64,
    pub text: Arc<str>,
}

static BUS: OnceLock<broadcast::Sender<Frame>> = OnceLock::new();
/// Последний выданный seq. Выдача и отправка в канал идут под одним замком,
/// поэтому порядок seq совпадает с порядком кадров в канале.
static SEQ: Mutex<u64> = Mutex::new(0);
const BUS_CAPACITY: usize = 512;

fn bus() -> &'static broadcast::Sender<Frame> {
    BUS.get_or_init(|| broadcast::channel(BUS_CAPACITY).0)
}

fn encode_frame(seq: u64, name: &str, payload: Value) -> Frame {
    let text = json!({ "seq": seq, "ts": now_ms(), "name": name, "payload": payload }).to_string();
    Frame {
        seq,
        text: text.into(),
    }
}

/// Зеркало события для мобильного моста (вызывается рядом с `app.emit` в main.rs).
/// Кадр: `{"seq": u64, "ts": ms, "name": "moh://event", "payload": {...}}`.
pub fn bus_send(name: &str, payload: Value) {
    let mut last = SEQ.lock().unwrap_or_else(|e| e.into_inner());
    *last += 1;
    let _ = bus().send(encode_frame(*last, name, payload));
}

// ── Запуск ─────────────────────────────────────────────────────────────────────

/// Состояние, общее для обоих слушателей. Поля приватны модулю; тесты строят его напрямую.
pub struct Hub {
    pairing: Pairing,
    /// секрет admin-API: случайный на каждый запуск, вшит в HTML `/pair`
    admin_secret: String,
    lan_port: u16,
    admin_port: u16,
    /// `<data>/tls`: сюда пишет перевыпуск сертификата
    tls_dir: PathBuf,
    /// живой конфиг rustls LAN-слушателя (None в тестах)
    tls: Option<RustlsConfig>,
    /// отпечаток текущего сертификата (меняется при перевыпуске)
    fingerprint: RwLock<String>,
    computer_name: String,
}

impl Hub {
    fn fingerprint(&self) -> String {
        self.fingerprint
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Живой hub процесса: Tauri-команды вкладки «Телефон» читают его отсюда
/// (в state приложения hub не кладётся — он живёт в потоке `moh-api`).
static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

fn hub() -> anyhow::Result<Arc<Hub>> {
    HUB.get()
        .cloned()
        .ok_or_else(|| anyhow!("мобильный мост ещё не запущен"))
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

fn env_port(name: &str, default: u16) -> u16 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

/// Порт admin-слушателя: `MOH_ADMIN_PORT`, по умолчанию 8788.
pub fn admin_port() -> u16 {
    env_port("MOH_ADMIN_PORT", 8788)
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Moh".to_string())
}

fn random_hex(n: usize) -> anyhow::Result<String> {
    let mut bytes = vec![0u8; n];
    getrandom::getrandom(&mut bytes).map_err(|e| anyhow!("CSPRNG недоступен: {e}"))?;
    Ok(tls::hex_lower(&bytes))
}

async fn serve(app: tauri::AppHandle) -> anyhow::Result<()> {
    let host = std::env::var("MOH_API_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let lan_port = env_port("MOH_API_PORT", 8787);
    let admin_port = admin_port();
    // данные рядом с exe — тот же каталог, что у todo.db и config.json
    let data = app.state::<AppState>().app_data.clone();
    let tls_dir = data.join("tls");
    let ident: TlsIdentity = tls::load_or_create(&tls_dir)?;
    let tls_cfg = RustlsConfig::from_config(tls::server_config(&ident)?);
    let hub = Arc::new(Hub {
        pairing: Pairing::open(data.join("devices.json"))?,
        admin_secret: random_hex(32)?,
        lan_port,
        admin_port,
        tls_dir,
        tls: Some(tls_cfg.clone()),
        fingerprint: RwLock::new(ident.fingerprint.clone()),
        computer_name: computer_name(),
    });
    let _ = HUB.set(hub.clone());
    let lan_addr = tokio::net::lookup_host((host.as_str(), lan_port))
        .await?
        .next()
        .ok_or_else(|| anyhow!("адрес {host}:{lan_port} не разрешился"))?;
    let admin_listener = tokio::net::TcpListener::bind(("127.0.0.1", admin_port)).await?;
    eprintln!(
        "mobile API: https://{lan_addr}/ (отпечаток {}), админка http://127.0.0.1:{admin_port}/pair",
        ident.fingerprint
    );
    let lan = lan_router(
        Ctx {
            app: Some(app),
            hub: hub.clone(),
        },
        mobile_dist(),
    );
    let admin = admin_router(hub);
    // анонс в LAN (раздел 2.8): сбой анонса не мешает слушателям, см. crate::mdns::start
    crate::mdns::start(&ident.fingerprint, lan_port, &computer_name());
    let served = tokio::select! {
        r = axum_server::bind_rustls(lan_addr, tls_cfg).serve(lan.into_make_service()) => r,
        r = axum::serve(admin_listener, admin) => r,
    };
    crate::mdns::shutdown();
    served?;
    Ok(())
}

#[derive(Clone)]
struct Ctx {
    /// приложение Tauri; None только в тестах роутера, где состояние ядра не нужно
    app: Option<tauri::AppHandle>,
    hub: Arc<Hub>,
}

impl Ctx {
    fn app(&self) -> Result<&tauri::AppHandle, ApiError> {
        self.app
            .as_ref()
            .ok_or_else(|| ApiError("ядро ещё не запущено".to_string()))
    }
}

/// LAN-роутер. Публичны: health, сопряжение, WS (сам проверяет токен), статика.
/// Остальной `/api/*` — за `require_bearer` (route_layer: неизвестные пути остаются 404).
fn lan_router(ctx: Ctx, dist: Option<PathBuf>) -> Router {
    let protected =
        protected_routes().route_layer(middleware::from_fn_with_state(ctx.clone(), require_bearer));
    let r = Router::new()
        .route("/api/health", get(h_health))
        .route("/api/pair/complete", post(h_pair_complete))
        // страница сопряжения доступна и с LAN-порт: телефон открывает её в браузере и сканирует QR
        .route("/pair", get(lan_pair_page))
        .route("/ws", get(ws_upgrade))
        .merge(protected)
        // этап 9: Origin-check всего LAN-роутера (чужой origin → 403; без Origin —
        // нативный клиент, его гейтит Bearer) и явный лимит тела запроса
        .layer(middleware::from_fn(origin_guard))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(ctx);
    // собранный мобильный UI (если есть) — в корне; остальное — index.html (SPA)
    match dist {
        Some(dist) => {
            let index = dist.join("index.html");
            r.fallback_service(ServeDir::new(dist).fallback(ServeFile::new(index)))
        }
        None => r,
    }
}

/// Маршруты, которые требуют Bearer-токен.
fn protected_routes() -> Router<Ctx> {
    Router::new()
        .route("/api/pair/forget", post(h_pair_forget))
        .route("/api/pending_asks", post(h_pending_asks))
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
        .route("/api/set_session_subagents", post(h_set_session_subagents))
        // чат / ходы
        .route("/api/run_turn", post(h_run_turn))
        .route("/api/stop_turn", post(h_stop_turn))
        .route("/api/answer_question", post(h_answer_question))
        .route("/api/answer_approval", post(h_answer_approval))
        .route("/api/pending_approvals", post(h_pending_approvals))
        .route("/api/audit_events", post(h_audit_events))
        .route("/api/context_report", post(h_context_report))
        .route("/api/session_stats", post(h_session_stats))
        .route("/api/compact_now", post(h_compact_now))
        .route("/api/plan_get", post(h_plan_get))
        // фоновые задачи (агент запускает их через bg_exec): список/лог/останов
        .route("/api/bg_list", post(h_bg_list))
        .route("/api/bg_output", post(h_bg_output))
        .route("/api/bg_stop", post(h_bg_stop))
        // суб-агенты: реестр проекта, чат делегата, останов
        .route("/api/subagents_list", post(h_subagents_list))
        .route("/api/subagents_chat", post(h_subagents_chat))
        .route("/api/subagents_stop", post(h_subagents_stop))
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
        .route("/api/app_cfg_set", post(h_app_cfg_set))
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

// ── Авторизация LAN ───────────────────────────────────────────────────────────

/// Кто прошёл Bearer-проверку: кладётся middleware в extensions запроса.
#[derive(Clone, Debug)]
struct Caller {
    device_id: String,
}

/// Токен из `Authorization: Bearer <token>`.
fn bearer_of(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let mut parts = value.splitn(2, ' ');
    let scheme = parts.next()?;
    let token = parts.next()?.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then(|| token.to_string())
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "unauthorized" })),
    )
        .into_response()
}

async fn require_bearer(State(ctx): State<Ctx>, mut req: Request, next: Next) -> Response {
    match bearer_of(req.headers()).and_then(|t| ctx.hub.pairing.authenticate(&t, now_ms())) {
        Some(device_id) => {
            // этап 9: per-device rate limit (token bucket) — до входа в обработчик
            if !rate_allow(&device_id) {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({ "error": "rate_limited" })),
                )
                    .into_response();
            }
            req.extensions_mut().insert(Caller { device_id });
            next.run(req).await
        }
        None => unauthorized(),
    }
}

// ── Origin-check и rate limit (этап 9) ─────────────────────────────────────────

/// Явный лимит тела запроса: 2 MiB (дефолт axum снимается, значение зафиксировано).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Токен-бакет: ёмкость 60, пополнение 1/сек → 60 запросов в минуту на устройство.
const RATE_CAPACITY: f64 = 60.0;
const RATE_REFILL_PER_SEC: f64 = 1.0;
/// device_id → (токены, момент последней сверки).
static RATE_BUCKETS: LazyLock<Mutex<HashMap<String, (f64, Instant)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Токен-бакет на устройство: true — запрос разрешён (списан 1 токен), false — 429.
fn rate_allow(device_id: &str) -> bool {
    let mut map = RATE_BUCKETS.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let (tokens, last) = map.get(device_id).copied().unwrap_or((RATE_CAPACITY, now));
    let elapsed = now.saturating_duration_since(last).as_secs_f64();
    let tokens = (tokens + elapsed * RATE_REFILL_PER_SEC).min(RATE_CAPACITY);
    if tokens < 1.0 {
        map.insert(device_id.to_string(), (tokens, now));
        return false;
    }
    map.insert(device_id.to_string(), (tokens - 1.0, now));
    true
}

/// Origin-проверка LAN-роутера. Нет `Origin` — нативный клиент (его гейтит Bearer);
/// `MOH_ALLOW_LAN_ORIGINS=1` — разрешить все; иначе allowlist: localhost-origin и
/// same-origin (мобильный UI раздаётся этим же слушателем). Чужой origin → 403.
async fn origin_guard(req: Request, next: Next) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if origin.is_empty()
        || std::env::var("MOH_ALLOW_LAN_ORIGINS")
            .map(|v| v == "1")
            .unwrap_or(false)
    {
        return next.run(req).await;
    }
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let same_origin = origin == format!("https://{host}") || origin == format!("http://{host}");
    let origin_host = origin
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(origin)
        .split(['/', ':'])
        .next()
        .unwrap_or("");
    let local = origin_host == "localhost" || origin_host == "127.0.0.1" || origin_host == "[::1]";
    if same_origin || local {
        next.run(req).await
    } else {
        (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "bad_origin" })),
        )
            .into_response()
    }
}

// ── Публичные и парные маршруты LAN ───────────────────────────────────────────

async fn h_health(State(ctx): State<Ctx>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "app": "moh",
        "name": ctx.hub.computer_name,
        "version": env!("CARGO_PKG_VERSION"),
        "pairing": true,
    }))
}

fn valid_device_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

/// Имя устройства с телефона: без управляющих символов, до 100 знаков.
fn clean_device_name(name: &str) -> String {
    let t: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    if t.is_empty() {
        "Телефон".to_string()
    } else {
        t
    }
}

/// `POST /api/pair/complete` (публичный): код → токен.
async fn h_pair_complete(State(ctx): State<Ctx>, body: Bytes) -> Response {
    let b = body_json(body);
    let code = opt::<String>(&b, "code").unwrap_or_default();
    let device_id = opt::<String>(&b, "device_id").unwrap_or_default();
    let device_name = opt::<String>(&b, "device_name").unwrap_or_default();
    if !valid_device_id(&device_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "bad_request", "field": "device_id" })),
        )
            .into_response();
    }
    let name = clean_device_name(&device_name);
    match ctx.hub.pairing.complete(&code, &device_id, &name, now_ms()) {
        Ok(p) => Json(json!({ "device_id": p.device_id, "token": p.token })).into_response(),
        Err(PairError::BadCode { attempts_left }) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "bad_code", "attempts_left": attempts_left })),
        )
            .into_response(),
        Err(PairError::Expired) => {
            (StatusCode::GONE, Json(json!({ "error": "expired" }))).into_response()
        }
        Err(PairError::Locked) => (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "locked" })),
        )
            .into_response(),
        Err(PairError::Storage(e)) => {
            eprintln!("сопряжение: не записан devices.json: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "storage" })),
            )
                .into_response()
        }
    }
}

/// `POST /api/pair/forget` (Bearer): устройство отзывает собственный токен.
async fn h_pair_forget(State(ctx): State<Ctx>, Extension(caller): Extension<Caller>) -> ApiResult {
    ctx.hub.pairing.revoke(&caller.device_id).map_err(bad)?;
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/pending_asks {session_id}` (Bearer): открытые `ask_user` сессии (раздел 2.7).
async fn h_pending_asks(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let sid = req_str(&body_json(body), "session_id")?;
    let state = ctx.app()?.state::<AppState>();
    let map = state.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
    Ok(ok(map.get(&sid).cloned().unwrap_or_default()))
}

/// `POST /api/audit_events {workspace_id?, session_id?, event?}` (Bearer):
/// журнал решений (этап 7). Без пары (проект, сессия) — только глобальный журнал.
async fn h_audit_events(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let opt = |k: &str| {
        b.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    crate::audit_events_for(&state, opt("workspace_id"), opt("session_id"), opt("event"))
        .map_err(bad)
        .map(ok)
}

// ── WebSocket: шина событий → клиент ──────────────────────────────────────────

/// Пауза между ping-кадрами сервера.
const PING_EVERY: Duration = Duration::from_secs(20);
/// Без pong дольше этого сокет закрывается.
const PONG_TIMEOUT: Duration = Duration::from_secs(60);
/// Код закрытия при отзыве устройства.
const CLOSE_REVOKED: u16 = 4401;

#[derive(Deserialize)]
struct WsQuery {
    access_token: Option<String>,
}

/// `GET /ws`: токен — `Authorization: Bearer` (предпочтительно) или `?access_token=`
/// (оставлено для совместимости со старыми клиентами, в т.ч. Android-компаньоном).
/// Токен в лог не пишется: у слушателя нет журнала запросов, `eprintln` печатает
/// только отпечаток сертификата. Origin проверяет `origin_guard` (слой LAN-роутера).
async fn ws_upgrade(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let token = bearer_of(&headers).or(q.access_token);
    let Some(device_id) = token.and_then(|t| ctx.hub.pairing.authenticate(&t, now_ms())) else {
        return unauthorized();
    };
    // подписка до апгрейда: кадры между ответом 101 и стартом цикла не теряются
    let bus_rx = bus().subscribe();
    let revoke_rx = ctx.hub.pairing.subscribe();
    ws.on_upgrade(move |socket| run_socket(socket, device_id, bus_rx, revoke_rx))
}

fn close_frame(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }))
}

/// Цикл доставки одного клиента: кадры шины → исходящая очередь.
///
/// Возвращается, когда шина закрыта, устройство отозвано (4401 уже в очереди) или писатель умер.
/// Если клиент отстал, цикл не останавливается: клиенту уходит `moh://lagged {missed}`,
/// затем поток продолжается с актуальных кадров.
pub async fn pump_bus(
    mut rx: broadcast::Receiver<Frame>,
    mut revoked: broadcast::Receiver<Revoke>,
    device_id: String,
    out: mpsc::Sender<Message>,
) {
    let mut last_seq = 0u64;
    let mut revoke_open = true;
    loop {
        tokio::select! {
            biased;
            rev = revoked.recv(), if revoke_open => match rev {
                Ok(Revoke::All) => {
                    let _ = out.send(close_frame(CLOSE_REVOKED, "revoked")).await;
                    return;
                }
                Ok(Revoke::Device(id)) if id == device_id => {
                    let _ = out.send(close_frame(CLOSE_REVOKED, "revoked")).await;
                    return;
                }
                Ok(Revoke::Device(_)) => {}
                // пропуск сообщения об отзыве недопустим: закрываем, клиент переподключится и получит 401
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let _ = out.send(close_frame(CLOSE_REVOKED, "revoked")).await;
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => revoke_open = false,
            },
            frame = rx.recv() => match frame {
                Ok(f) => {
                    last_seq = f.seq;
                    if out.send(Message::Text(f.text.to_string())).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    // маркер для клиента: по нему он перезапрашивает состояние; seq — последний доставленный
                    let lag = encode_frame(last_seq, "moh://lagged", json!({ "missed": missed }));
                    if out.send(Message::Text(lag.text.to_string())).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// Сессия WS: pump шины, ping/pong и отдельный писатель в сокет.
async fn run_socket(
    socket: WebSocket,
    device_id: String,
    bus_rx: broadcast::Receiver<Frame>,
    revoke_rx: broadcast::Receiver<Revoke>,
) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<Message>(256);
    // единственный писатель: всё, что уходит клиенту, проходит через очередь
    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if sink.send(msg).await.is_err() {
                break;
            }
        }
    });
    let mut pump = tokio::spawn(pump_bus(bus_rx, revoke_rx, device_id, out_tx.clone()));
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING_EVERY, PING_EVERY);
    let mut last_pong = Instant::now();
    loop {
        tokio::select! {
            msg = stream.next() => match msg {
                Some(Ok(Message::Pong(_))) => last_pong = Instant::now(),
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if last_pong.elapsed() > PONG_TIMEOUT {
                    let _ = out_tx.send(close_frame(1001, "ping timeout")).await;
                    break;
                }
                if out_tx.send(Message::Ping(Vec::new())).await.is_err() {
                    break;
                }
            }
            _ = &mut pump => break,
        }
    }
    pump.abort();
    drop(out_tx);
    // даём писателю дослать финальный close-кадр, но не дольше двух секунд
    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
}

// ── Admin-слушатель 127.0.0.1 ──────────────────────────────────────────────────

/// Admin-роутер: страница `/pair` и `/admin/*`. Монтируется только на loopback-слушатель.
fn admin_router(hub: Arc<Hub>) -> Router {
    let api = Router::new()
        .route("/admin/offer", post(admin_offer))
        .route("/admin/revoke_offer", post(admin_revoke_offer))
        .route("/admin/devices", get(admin_devices))
        .route("/admin/revoke", post(admin_revoke))
        .route("/admin/regenerate_cert", post(admin_regenerate))
        .route_layer(middleware::from_fn_with_state(
            hub.clone(),
            admin_secret_guard,
        ));
    Router::new()
        .route("/pair", get(admin_pair_page))
        .merge(api)
        // Host проверяется для всех admin-маршрутов, включая страницу (защита от DNS rebinding)
        .layer(middleware::from_fn_with_state(
            hub.clone(),
            admin_host_guard,
        ))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(hub)
}

/// Принимаем только `localhost:<порт>` и `127.0.0.1:<порт>`; остальное — 421.
async fn admin_host_guard(State(hub): State<Arc<Hub>>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let port = hub.admin_port;
    if host == format!("localhost:{port}") || host == format!("127.0.0.1:{port}") {
        next.run(req).await
    } else {
        (
            StatusCode::MISDIRECTED_REQUEST,
            Json(json!({ "error": "bad_host" })),
        )
            .into_response()
    }
}

/// Заголовок `X-Moh-Admin` должен совпасть с секретом процесса (сравнение за постоянное время).
async fn admin_secret_guard(State(hub): State<Arc<Hub>>, req: Request, next: Next) -> Response {
    let given = req
        .headers()
        .get("x-moh-admin")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if bool::from(given.as_bytes().ct_eq(hub.admin_secret.as_bytes())) {
        next.run(req).await
    } else {
        unauthorized()
    }
}

async fn admin_pair_page(State(hub): State<Arc<Hub>>) -> Html<String> {
    Html(
        include_str!("pair_page.html")
            .replace("__ADMIN_SECRET__", &hub.admin_secret)
            .replace("__ADMIN_PORT__", &hub.admin_port.to_string()),
    )
}

/// Та же страница на LAN-порту. Секрет admin-API сюда НЕ вшивается (этап 9):
/// admin-действия доступны только localhost-слушателю; страница без секрета
/// отключает кнопки и подсказывает открыть `/pair` на самом ПК.
async fn lan_pair_page(State(ctx): State<Ctx>) -> Html<String> {
    Html(
        include_str!("pair_page.html")
            .replace("__ADMIN_SECRET__", "")
            .replace("__ADMIN_PORT__", &ctx.hub.admin_port.to_string()),
    )
}

/// Пары `moh://pair?v=1&h=<ip>&p=<порт>&c=<код>&fp=<отпечаток>` для каждого LAN-адреса.
pub fn pair_url(host: &str, port: u16, code: &str, fingerprint: &str) -> String {
    format!("moh://pair?v=1&h={host}&p={port}&c={code}&fp={fingerprint}")
}

/// QR-код в SVG (сервер рисует сам, на странице без внешних ресурсов).
fn qr_svg_of(data: &str) -> anyhow::Result<String> {
    let code = qrcode::QrCode::new(data.as_bytes())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .build())
}

/// IPv4-адреса интерфейсов ПК для LAN: без loopback, link-local и unspecified.
pub fn lan_ipv4_addresses() -> Vec<Ipv4Addr> {
    let ips: Vec<IpAddr> = if_addrs::get_if_addrs()
        .map(|v| v.into_iter().map(|i| i.ip()).collect())
        .unwrap_or_default();
    select_lan_v4(&ips)
}

/// Отбор LAN-адресов: частные (10/8, 172.16/12, 192.168/16) раньше прочих, затем по значению.
pub fn select_lan_v4(ips: &[IpAddr]) -> Vec<Ipv4Addr> {
    fn is_private(a: &Ipv4Addr) -> bool {
        let o = a.octets();
        o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)
    }
    let mut out: Vec<Ipv4Addr> = ips
        .iter()
        .filter_map(|ip| match ip {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() => {
                Some(*v4)
            }
            _ => None,
        })
        .collect();
    out.sort_by_key(|a| (!is_private(a), *a));
    out.dedup();
    out
}

/// `POST /admin/offer`: новый код сопряжения (старый гаснет), адреса и QR.
async fn admin_offer(State(hub): State<Arc<Hub>>) -> ApiResult {
    offer_json(&hub).map(Json).map_err(bad)
}

/// Тело offer-а: новый код, LAN-адреса и QR на каждый адрес. Общее тело для
/// admin-роутера (`POST /admin/offer`) и Tauri-команды `phone_offer`.
fn offer_json(h: &Hub) -> anyhow::Result<Value> {
    let offer = h.pairing.new_offer(now_ms())?;
    let fingerprint = h.fingerprint();
    let addresses: Vec<String> = lan_ipv4_addresses().iter().map(|a| a.to_string()).collect();
    let qr: Vec<String> = addresses
        .iter()
        .map(|a| pair_url(a, h.lan_port, &offer.code, &fingerprint))
        .collect();
    let mut qr_svg = Vec::with_capacity(qr.len());
    for u in &qr {
        qr_svg.push(qr_svg_of(u)?);
    }
    Ok(json!({
        "code": offer.code,
        "expires_at": offer.expires_at,
        "ttl_s": 0,
        "fingerprint": fingerprint,
        "port": h.lan_port,
        "addresses": addresses,
        "qr": qr,
        "qr_svg": qr_svg,
    }))
}

/// `GET /admin/devices`: список без хэшей токенов.
async fn admin_devices(State(hub): State<Arc<Hub>>) -> Json<Value> {
    Json(json!(hub.pairing.list()))
}

/// `POST /admin/revoke {device_id}`: отзыв; сокеты устройства закрываются с кодом 4401.
async fn admin_revoke(State(hub): State<Arc<Hub>>, body: Bytes) -> Response {
    let id = match req_str(&body_json(body), "device_id") {
        Ok(id) => id,
        Err(e) => return e.into_response(),
    };
    match hub.pairing.revoke(&id) {
        Ok(true) => Json(json!({ "ok": true })).into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({ "error": "not_found" }))).into_response(),
        Err(e) => bad(e).into_response(),
    }
}

/// `POST /admin/revoke_offer`: снять текущий код сопряжения без сопряжения.
async fn admin_revoke_offer(State(hub): State<Arc<Hub>>) -> Json<Value> {
    Json(json!({ "ok": hub.pairing.revoke_offer() }))
}

/// `POST /admin/regenerate_cert`: новый сертификат, живой конфиг обновляется, все устройства отозваны.
async fn admin_regenerate(State(hub): State<Arc<Hub>>) -> ApiResult {
    let ident = tls::regenerate(&hub.tls_dir).map_err(bad)?;
    if let Some(cfg) = &hub.tls {
        cfg.reload_from_config(tls::server_config(&ident).map_err(bad)?);
    }
    *hub.fingerprint.write().unwrap_or_else(|e| e.into_inner()) = ident.fingerprint.clone();
    // TXT `fp` анонса обновляется вместе с сертификатом (раздел 2.8)
    crate::mdns::republish(&ident.fingerprint);
    hub.pairing.revoke_all().map_err(bad)?;
    Ok(Json(
        json!({ "ok": true, "fingerprint": ident.fingerprint }),
    ))
}

// ── Tauri-команды: вкладка «Телефон» в настройках десктопа ─────────────────
// Зеркало admin-API моста (`/admin/offer`, `/admin/devices`, `/admin/revoke`,
// `/admin/regenerate_cert`), но без HTTP-секрета: вызывает только само окно Moh.

/// Статус моста: жив ли, порт LAN, отпечаток сертификата, адреса и число устройств.
#[tauri::command]
pub fn phone_status() -> Result<Value, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    Ok(json!({
        "running": true,
        "lan_port": h.lan_port,
        "fingerprint": h.fingerprint(),
        "addresses": lan_ipv4_addresses().iter().map(|a| a.to_string()).collect::<Vec<_>>(),
        "devices": h.pairing.list().len(),
    }))
}

/// Новый код сопряжения: тот же JSON, что и `POST /admin/offer`.
#[tauri::command]
pub fn phone_offer() -> Result<Value, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    offer_json(&h).map_err(|e| format!("{e:#}"))
}

/// Список сопряжённых устройств (без хэшей токенов).
#[tauri::command]
pub fn phone_devices() -> Result<Vec<crate::pairing::DeviceView>, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    Ok(h.pairing.list())
}

/// Отзыв устройства: его токены гаснут, открытые сокеты закрываются.
#[tauri::command]
pub fn phone_revoke(device_id: String) -> Result<bool, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    h.pairing.revoke(&device_id).map_err(|e| format!("{e:#}"))
}

/// Отозвать текущий код сопряжения: GUI зовёт это при закрытии настроек.
#[tauri::command]
pub fn phone_revoke_offer() -> Result<bool, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    Ok(h.pairing.revoke_offer())
}

/// Перевыпуск сертификата: новый отпечаток, живой конфиг обновляется,
/// все устройства отзываются (телефоны сопрягают заново).
#[tauri::command]
pub fn phone_regenerate_cert() -> Result<String, String> {
    let h = hub().map_err(|e| format!("{e:#}"))?;
    let ident = tls::regenerate(&h.tls_dir).map_err(|e| format!("{e:#}"))?;
    if let Some(cfg) = &h.tls {
        cfg.reload_from_config(tls::server_config(&ident).map_err(|e| format!("{e:#}"))?);
    }
    *h.fingerprint.write().unwrap_or_else(|e| e.into_inner()) = ident.fingerprint.clone();
    // TXT `fp` анонса обновляется вместе с сертификатом (раздел 2.8)
    crate::mdns::republish(&ident.fingerprint);
    h.pairing.revoke_all().map_err(|e| format!("{e:#}"))?;
    Ok(ident.fingerprint)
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
    let state = ctx.app()?.state::<AppState>();
    Ok(ok(crate::app_root(state)))
}

async fn h_list_workspaces(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    crate::list_workspaces(state).map_err(bad).map(ok)
}

async fn h_add_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let path = req_str(&b, "path")?;
    let name = opt::<String>(&b, "name");
    let icon = opt::<String>(&b, "icon");
    crate::add_workspace(state, path, name, icon)
        .map_err(bad)
        .map(ok)
}

async fn h_remove_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::remove_workspace(state, id).map_err(bad).map(ok)
}

async fn h_archive_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::archive_workspace(state, id).map_err(bad).map(ok)
}

async fn h_list_archives(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    crate::list_archives(state).map_err(bad).map(ok)
}

async fn h_restore_workspace(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::restore_workspace(state, id).map_err(bad).map(ok)
}

// ── Сессии ─────────────────────────────────────────────────────────────────────

async fn h_list_sessions(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let workspace_id = req_str(&body_json(body), "workspace_id")?;
    crate::list_sessions(state, workspace_id)
        .map_err(bad)
        .map(ok)
}

async fn h_create_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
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
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::load_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_delete_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::delete_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_archive_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::archive_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_list_archived_sessions(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let workspace_id = req_str(&body_json(body), "workspace_id")?;
    crate::list_archived_sessions(state, workspace_id)
        .map_err(bad)
        .map(ok)
}

async fn h_restore_session(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::restore_session(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_set_session_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let profile = req_str(&b, "profile")?;
    crate::set_session_profile(state, workspace_id, session_id, profile)
        .map_err(bad)
        .map(ok)
}

async fn h_set_session_model(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let provider_id = req_str(&b, "provider_id")?;
    let model_id = req_str(&b, "model_id")?;
    crate::set_session_model(state, workspace_id, session_id, provider_id, model_id)
        .map_err(bad)
        .map(ok)
}

/// Вкл/выкл «командной работы» (суб-агентов) для сессии — галка у композера.
async fn h_set_session_subagents(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    let enabled = opt::<bool>(&b, "enabled").unwrap_or(false);
    crate::set_session_subagents(state, workspace_id, session_id, enabled)
        .map_err(bad)
        .map(ok)
}

// ── Чат / ходы ─────────────────────────────────────────────────────────────────

/// Ход агента: ждём завершения (прогресс — по WS `moh://event` с этим же `sid`).
async fn h_run_turn(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    // два клиона: `state` заимствует свой AppHandle, а в run_turn уходит другой —
    // иначе компилятор ругается на move заимствованного значения
    let holder = ctx.app()?.clone();
    let state = holder.state::<AppState>();
    let app = ctx.app()?.clone();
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
    let state = ctx.app()?.state::<AppState>();
    Ok(ok(crate::stop_turn(state)))
}

async fn h_answer_question(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    let answer = req_str(&b, "answer")?;
    Ok(ok(crate::answer_question(
        ctx.app()?.clone(),
        state,
        id,
        answer,
    )))
}

/// `POST /api/answer_approval {id, allow, scope?}` (Bearer): решение по
/// подтверждению policy-движка (этап 6). false — такого открытого запроса нет.
/// `scope` — "session" (весь инструмент) / "window" (эта цель) — запомнить
/// авто-одобрение; отсутствует — разовое решение.
async fn h_answer_approval(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    let allow = req::<bool>(&b, "allow")?;
    let scope = b.get("scope").and_then(Value::as_str).map(str::to_string);
    Ok(ok(crate::answer_approval(
        ctx.app()?.clone(),
        state,
        id,
        allow,
        scope,
    )))
}

/// `POST /api/pending_approvals {session_id}` (Bearer): открытые подтверждения
/// policy-движка сессии (этап 6) — для перерисовки карточек при входе в сессию.
async fn h_pending_approvals(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let sid = req_str(&body_json(body), "session_id")?;
    let state = ctx.app()?.state::<AppState>();
    let map = state
        .pending_approvals
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(ok(map.get(&sid).cloned().unwrap_or_default()))
}

async fn h_context_report(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::context_report(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_session_stats(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let session_id = req_str(&b, "session_id")?;
    crate::session_stats(state, workspace_id, session_id)
        .map_err(bad)
        .map(ok)
}

async fn h_compact_now(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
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

// ── Фоновые задачи и суб-агенты ────────────────────────────────────────────────

/// Все фоновые задачи процесса (id, команда, статус, pid, лог).
async fn h_bg_list(_body: Bytes) -> ApiResult {
    Ok(ok(crate::bg_list()))
}

/// Хвост лога фоновой задачи: статус + последние строки.
async fn h_bg_output(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    let tail = opt::<usize>(&b, "tail_lines");
    crate::bg_output(id, tail).map_err(bad).map(ok)
}

/// Остановить фоновую задачу (дерево процессов). true — была в работе.
async fn h_bg_stop(body: Bytes) -> ApiResult {
    let b = body_json(body);
    let id = req_str(&b, "id")?;
    crate::bg_stop(id).map_err(bad).map(ok)
}

/// Карточки суб-агентов проекта.
async fn h_subagents_list(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let holder = ctx.app()?.clone();
    let state = holder.state::<AppState>();
    let app = ctx.app()?.clone();
    let workspace_id = req_str(&body_json(body), "workspace_id")?;
    crate::subagents_list(app, state, workspace_id)
        .map_err(bad)
        .map(ok)
}

/// Чат суб-агента структурированными строками.
async fn h_subagents_chat(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let holder = ctx.app()?.clone();
    let state = holder.state::<AppState>();
    let app = ctx.app()?.clone();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let id = req_str(&b, "id")?;
    let tail = opt::<usize>(&b, "tail");
    crate::subagents_chat(app, state, workspace_id, id, tail)
        .map_err(bad)
        .map(ok)
}

/// Остановить суб-агента. true — был в работе и остановлен.
async fn h_subagents_stop(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let holder = ctx.app()?.clone();
    let state = holder.state::<AppState>();
    let app = ctx.app()?.clone();
    let b = body_json(body);
    let workspace_id = req_str(&b, "workspace_id")?;
    let id = req_str(&b, "id")?;
    crate::subagents_stop(app, state, workspace_id, id)
        .map_err(bad)
        .map(ok)
}

// ── Профили ────────────────────────────────────────────────────────────────────

async fn h_list_profiles(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    Ok(ok(crate::list_profiles(state)))
}

async fn h_save_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let profile = req(&body_json(body), "profile")?;
    crate::save_profile(state, profile).map_err(bad).map(ok)
}

async fn h_delete_profile(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let id = req_str(&body_json(body), "id")?;
    crate::delete_profile(state, id).map_err(bad).map(ok)
}

// ── Настройки ──────────────────────────────────────────────────────────────────

async fn h_get_settings(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    Ok(ok(crate::get_settings(state)))
}

async fn h_save_settings(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let settings = req(&body_json(body), "settings")?;
    crate::save_settings(state, settings).map_err(bad).map(ok)
}

async fn h_fetch_models(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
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
    let state = ctx.app()?.state::<AppState>();
    let id = req(&body_json(body), "id")?;
    crate::todo_start(id, state).await.map_err(bad).map(ok)
}

async fn h_todo_stop(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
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
    let app = ctx.app()?.clone();
    let b = body_json(body);
    let text = req_str(&b, "text")?;
    let attachments = opt::<Vec<harness::attachments::Attachment>>(&b, "attachments");
    let scope = opt::<String>(&b, "scope");
    let tts = opt::<bool>(&b, "tts");
    crate::secretary_send_inner(app, text, attachments, scope, tts)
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
    let app = ctx.app()?.clone();
    let scope = opt::<String>(&body_json(body), "scope");
    crate::secretary_clear_history(app, scope)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_tts_speak(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let app = ctx.app()?.clone();
    let b = body_json(body);
    let text = req_str(&b, "text")?;
    let scope = opt::<String>(&b, "scope");
    crate::tts_speak(app, text, scope)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_stt_status(State(ctx): State<Ctx>, _body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    crate::stt_status(state).await.map_err(bad).map(ok)
}

async fn h_stt_transcribe(State(ctx): State<Ctx>, body: Bytes) -> ApiResult {
    let state = ctx.app()?.state::<AppState>();
    let wav_b64 = req_str(&body_json(body), "wav_b64")?;
    crate::stt_transcribe(state, wav_b64)
        .await
        .map_err(bad)
        .map(ok)
}

async fn h_app_cfg_get(_body: Bytes) -> ApiResult {
    Ok(ok(crate::app_cfg_get()))
}

/// Замок «прочитать → поменять → записать»: два запроса не затирают друг друга.
static APP_CFG_WRITE: Mutex<()> = Mutex::new(());

/// Режимы `secretary_stt_mode` (как в настройках GUI и мобильного приложения).
const STT_MODES: &[&str] = &["auto", "transcript", "insert", "tool", "off"];
/// Допустимая пауза авто-стопа записи, мс (по умолчанию 700).
const STT_AUTO_STOP_MS: std::ops::RangeInclusive<u64> = 200..=5000;

/// Частичное обновление настроек из тела запроса. Меняются только известные ключи,
/// остальные игнорируются. Тип и диапазон проверяются до любого изменения: при ошибке
/// возвращается 400, и вызывающий ничего не записывает.
fn apply_app_cfg_patch(
    mut cfg: harness::appcfg::AppCfg,
    body: &Value,
) -> Result<harness::appcfg::AppCfg, ApiError> {
    let Some(obj) = body.as_object() else {
        return Err(ApiError("тело должно быть JSON-объектом".to_string()));
    };
    let flag = |key: &str| -> Result<Option<bool>, ApiError> {
        obj.get(key)
            .map(|v| {
                v.as_bool()
                    .ok_or_else(|| ApiError(format!("'{key}': нужно true или false")))
            })
            .transpose()
    };
    if let Some(v) = flag("tts_enabled")? {
        cfg.tts_enabled = v;
    }
    if let Some(v) = flag("tts_muted")? {
        cfg.tts_muted = v;
    }
    if let Some(v) = flag("secretary_auto_send_voice")? {
        cfg.secretary_auto_send_voice = v;
    }
    if let Some(v) = obj.get("secretary_stt_mode") {
        let mode = v
            .as_str()
            .filter(|m| STT_MODES.contains(m))
            .ok_or_else(|| {
                ApiError(format!(
                    "'secretary_stt_mode': одно из {}",
                    STT_MODES.join(", ")
                ))
            })?;
        cfg.secretary_stt_mode = mode.to_string();
    }
    if let Some(v) = obj.get("stt_auto_stop_ms") {
        cfg.stt_auto_stop_ms = v
            .as_u64()
            .filter(|ms| STT_AUTO_STOP_MS.contains(ms))
            .ok_or_else(|| {
                ApiError(format!(
                    "'stt_auto_stop_ms': целое число от {} до {} мс",
                    STT_AUTO_STOP_MS.start(),
                    STT_AUTO_STOP_MS.end()
                ))
            })?;
    }
    Ok(cfg)
}

/// `POST /api/app_cfg_set` (Bearer): частичное обновление `data/config.json`.
/// Тело — JSON-объект с любым подмножеством ключей `tts_enabled`, `tts_muted`,
/// `secretary_stt_mode`, `secretary_auto_send_voice`, `stt_auto_stop_ms`.
/// Ответ — полный AppCfg после записи.
async fn h_app_cfg_set(body: Bytes) -> ApiResult {
    let patch: Value = serde_json::from_slice(&body)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| ApiError("тело должно быть JSON-объектом".to_string()))?;
    let _guard = APP_CFG_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = apply_app_cfg_patch(crate::app_cfg_get(), &patch)?;
    let saved = crate::app_cfg_set(cfg).map_err(bad)?;
    Ok(ok(saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairing;
    use axum::body::Body;
    use std::io::{Read, Write};
    use std::net::SocketAddr;
    use tower::ServiceExt;

    fn tmp_dir(tag: &str) -> PathBuf {
        crate::tls::test_scratch_dir(tag)
    }

    fn test_hub(tag: &str) -> Arc<Hub> {
        let dir = tmp_dir(tag);
        Arc::new(Hub {
            pairing: Pairing::open(dir.join("devices.json")).unwrap(),
            admin_secret: "test-admin-secret".to_string(),
            lan_port: 8787,
            admin_port: 8788,
            tls_dir: dir.join("tls"),
            tls: None,
            fingerprint: RwLock::new("ab".repeat(32)),
            computer_name: "test-pc".to_string(),
        })
    }

    fn lan(hub: &Arc<Hub>) -> Router {
        lan_router(
            Ctx {
                app: None,
                hub: hub.clone(),
            },
            None,
        )
    }

    fn admin(hub: &Arc<Hub>) -> Router {
        admin_router(hub.clone())
    }

    fn build(
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> axum::http::Request<Body> {
        let mut b = axum::http::Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let body = match body {
            Some(v) => {
                b = b.header("content-type", "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        b.body(body).unwrap()
    }

    async fn send_raw(app: &Router, req: axum::http::Request<Body>) -> (StatusCode, String) {
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&bytes).to_string())
    }

    async fn send(app: &Router, req: axum::http::Request<Body>) -> (StatusCode, Value) {
        let (status, text) = send_raw(app, req).await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn next_json(rx: &mut mpsc::Receiver<Message>) -> Value {
        let msg = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("кадр не пришёл вовремя")
            .expect("очередь закрыта раньше времени");
        match msg {
            Message::Text(t) => serde_json::from_str(&t).expect("кадр — валидный JSON"),
            other => panic!("ожидался текстовый кадр, пришло {other:?}"),
        }
    }

    // ── LAN: авторизация ──

    #[tokio::test]
    async fn lan_api_requires_bearer() {
        let hub = test_hub("bearer");
        let app = lan(&hub);
        // без токена — 401 на защищённом маршруте
        let (s, v) = send(
            &app,
            build("POST", "/api/list_workspaces", &[], Some(json!({}))),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        assert_eq!(v["error"], "unauthorized");
        // неверный токен — тоже 401
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/api/list_workspaces",
                &[("authorization", "Bearer nope")],
                Some(json!({})),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);

        // настоящий токен из сопряжения проходит проверку: handler отвечает уже не 401
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let (s, paired) = send(
            &app,
            build(
                "POST",
                "/api/pair/complete",
                &[],
                Some(json!({ "code": offer.code, "device_id": "dev-1", "device_name": "Pixel" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let auth = format!("Bearer {}", paired["token"].as_str().unwrap());
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/api/list_workspaces",
                &[("authorization", auth.as_str())],
                Some(json!({})),
            ),
        )
        .await;
        assert_ne!(
            s,
            StatusCode::UNAUTHORIZED,
            "токен должен пройти middleware"
        );
        // forget отзывает свой токен: следующий запрос уже 401
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/pair/forget",
                &[("authorization", auth.as_str())],
                None,
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["ok"], true);
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/api/pair/forget",
                &[("authorization", auth.as_str())],
                None,
            ),
        )
        .await;
        assert_eq!(
            s,
            StatusCode::UNAUTHORIZED,
            "отозванный токен больше не работает"
        );
    }

    // ── app_cfg_set ──

    /// Bearer сопряжённого устройства: тот же путь, что у приложения (offer → pair/complete).
    async fn paired_auth(app: &Router, hub: &Arc<Hub>, device: &str) -> String {
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let (s, paired) = send(
            app,
            build(
                "POST",
                "/api/pair/complete",
                &[],
                Some(json!({ "code": offer.code, "device_id": device, "device_name": "Pixel" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        format!("Bearer {}", paired["token"].as_str().unwrap())
    }

    fn patched(
        cur: harness::appcfg::AppCfg,
        body: Value,
    ) -> Result<harness::appcfg::AppCfg, String> {
        apply_app_cfg_patch(cur, &body).map_err(|ApiError(m)| m)
    }

    #[test]
    fn app_cfg_patch_keeps_fields_not_in_body_and_ignores_unknown_keys() {
        let cur = harness::appcfg::AppCfg {
            tts_enabled: true,
            stt_auto_stop_ms: 700,
            secretary_stt_mode: "auto".to_string(),
            max_concurrent_tasks: 3,
            ..Default::default()
        };
        let out = patched(
            cur.clone(),
            json!({ "tts_muted": true, "bogus": 1, "max_concurrent_tasks": 9 }),
        )
        .unwrap();
        assert!(out.tts_muted);
        assert!(out.tts_enabled, "ключ не из тела — значение прежнее");
        assert_eq!(out.stt_auto_stop_ms, 700);
        assert_eq!(out.secretary_stt_mode, "auto");
        assert_eq!(out.max_concurrent_tasks, 3, "не настраивается с телефона");
        // пустое тело — без изменений
        let same = patched(cur, json!({})).unwrap();
        assert!(same.tts_enabled && !same.tts_muted);
        assert_eq!(same.stt_auto_stop_ms, 700);
    }

    #[test]
    fn app_cfg_patch_applies_all_settable_keys() {
        let out = patched(
            harness::appcfg::AppCfg::default(),
            json!({
                "tts_enabled": false,
                "tts_muted": true,
                "secretary_stt_mode": "transcript",
                "secretary_auto_send_voice": true,
                "stt_auto_stop_ms": 1200
            }),
        )
        .unwrap();
        assert!(!out.tts_enabled && out.tts_muted && out.secretary_auto_send_voice);
        assert_eq!(out.secretary_stt_mode, "transcript");
        assert_eq!(out.stt_auto_stop_ms, 1200);
    }

    #[test]
    fn app_cfg_patch_rejects_wrong_types_and_values() {
        let cur = harness::appcfg::AppCfg::default();
        for body in [
            json!({ "tts_enabled": "yes" }),
            json!({ "tts_muted": 1 }),
            json!({ "secretary_auto_send_voice": null }),
            json!({ "secretary_stt_mode": 7 }),
            json!({ "secretary_stt_mode": "loud" }),
            json!({ "stt_auto_stop_ms": "700" }),
            json!({ "stt_auto_stop_ms": 700.5 }),
            json!({ "stt_auto_stop_ms": -1 }),
            json!({ "stt_auto_stop_ms": 50 }),
            json!({ "stt_auto_stop_ms": 60000 }),
            // один неверный ключ отклоняет всё тело, частичного применения нет
            json!({ "tts_muted": true, "tts_enabled": "no" }),
            json!([true]),
        ] {
            assert!(
                patched(cur.clone(), body.clone()).is_err(),
                "должно быть отказом: {body}"
            );
        }
        let Err(msg) = patched(cur, json!({ "stt_auto_stop_ms": 50 })) else {
            panic!("ожидался отказ")
        };
        assert!(msg.contains("stt_auto_stop_ms"), "{msg}");
    }

    #[tokio::test]
    async fn app_cfg_set_requires_bearer_and_rejects_bad_bodies() {
        let hub = test_hub("app-cfg-set");
        let app = lan(&hub);
        // без токена — 401 (тело даже не разбирается)
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/app_cfg_set",
                &[],
                Some(json!({ "tts_muted": true })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        assert_eq!(v["error"], "unauthorized");
        let auth = paired_auth(&app, &hub, "dev-cfg").await;
        // неверный тип при верном токене — 400 с текстом ошибки, запись не происходит
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/app_cfg_set",
                &[("authorization", auth.as_str())],
                Some(json!({ "tts_enabled": "yes" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert!(
            v["error"]
                .as_str()
                .is_some_and(|e| e.contains("tts_enabled")),
            "{v}"
        );
        // тело — не объект
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/api/app_cfg_set",
                &[("authorization", auth.as_str())],
                Some(json!([1, 2])),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn app_cfg_set_saves_partial_update() {
        // путь настроек указываем во временную папку, а не в рабочую директорию тестов
        let dir = tmp_dir("app-cfg-set-save");
        harness::appcfg::init(&dir);
        let hub = test_hub("app-cfg-set-save");
        let app = lan(&hub);
        let auth = paired_auth(&app, &hub, "dev-cfg-save").await;
        let seed = harness::appcfg::AppCfg {
            tts_enabled: true,
            stt_auto_stop_ms: 700,
            ..Default::default()
        };
        harness::appcfg::save(&seed).unwrap();
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/app_cfg_set",
                &[("authorization", auth.as_str())],
                Some(json!({ "tts_muted": true, "stt_auto_stop_ms": 900, "bogus": 1 })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["tts_muted"], true);
        assert_eq!(v["tts_enabled"], true, "поле не из тела сохраняется");
        assert_eq!(v["stt_auto_stop_ms"], 900);
        // на диске то же, что вернули
        let disk = harness::appcfg::load();
        assert!(disk.tts_muted && disk.tts_enabled);
        assert_eq!(disk.stt_auto_stop_ms, 900);
    }

    #[tokio::test]
    async fn health_is_public_and_lan_accepts_any_host() {
        let hub = test_hub("health");
        let app = lan(&hub);
        for host in ["10.0.2.2:8787", "evil.example", "pc.lan"] {
            let (s, v) = send(&app, build("GET", "/api/health", &[("host", host)], None)).await;
            assert_eq!(s, StatusCode::OK, "Host {host}");
            assert_eq!(v["ok"], true);
            assert_eq!(v["app"], "moh");
            assert_eq!(v["name"], "test-pc");
            assert_eq!(v["pairing"], true);
            assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        }
    }

    #[tokio::test]
    async fn lan_router_has_no_admin_routes() {
        let hub = test_hub("no-admin");
        let app = lan(&hub);
        let (s, _) = send_raw(&app, build("POST", "/admin/offer", &[], Some(json!({})))).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _) = send_raw(&app, build("GET", "/admin/devices", &[], None)).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        // /pair — не admin-маршрут: страница сопряжения доступна и с LAN-порта
        let (s, _) = send_raw(&app, build("GET", "/pair", &[], None)).await;
        assert_eq!(s, StatusCode::OK);
        let (s, _) = send_raw(&app, build("POST", "/admin/regenerate_cert", &[], None)).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn pair_complete_maps_errors_to_statuses() {
        let hub = test_hub("pair-errors");
        let app = lan(&hub);
        // кода ещё нет
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/pair/complete",
                &[],
                Some(json!({ "code": "123456", "device_id": "dev-1", "device_name": "P" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::GONE);
        assert_eq!(v["error"], "expired");
        // неверный идентификатор устройства — 400, попытка не тратится
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/api/pair/complete",
                &[],
                Some(json!({ "code": "123456", "device_id": "bad id!", "device_name": "P" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        // offer есть, код неверный — 401 с остатком попыток
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let wrong = if offer.code == "000000" {
            "000001"
        } else {
            "000000"
        };
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/api/pair/complete",
                &[],
                Some(json!({ "code": wrong, "device_id": "dev-1", "device_name": "P" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        assert_eq!(v["error"], "bad_code");
        assert_eq!(v["attempts_left"], pairing::MAX_ATTEMPTS as u64 - 1);
    }

    // ── Admin: Host, секрет, маршруты ──

    #[tokio::test]
    async fn admin_rejects_wrong_secret_and_wrong_host() {
        let hub = test_hub("admin-guard");
        let app = admin(&hub);
        let good_host = ("host", "localhost:8788");

        // нет секрета
        let (s, _) = send(
            &app,
            build("POST", "/admin/offer", &[good_host], Some(json!({}))),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        // неверный секрет
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/admin/offer",
                &[good_host, ("x-moh-admin", "wrong")],
                Some(json!({})),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        // DNS rebinding: чужой Host даже с верным секретом
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/admin/offer",
                &[
                    ("host", "evil.example:8788"),
                    ("x-moh-admin", "test-admin-secret"),
                ],
                Some(json!({})),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::MISDIRECTED_REQUEST);
        assert_eq!(v["error"], "bad_host");
        // другой порт не считается своим
        let (s, _) = send(
            &app,
            build(
                "GET",
                "/admin/devices",
                &[
                    ("host", "127.0.0.1:9999"),
                    ("x-moh-admin", "test-admin-secret"),
                ],
                None,
            ),
        )
        .await;
        assert_eq!(s, StatusCode::MISDIRECTED_REQUEST);
        // страница тоже закрыта для чужого Host
        let (s, _) = send_raw(
            &app,
            build("GET", "/pair", &[("host", "evil.example:8788")], None),
        )
        .await;
        assert_eq!(s, StatusCode::MISDIRECTED_REQUEST);
        // верные Host и секрет
        let (s, v) = send(
            &app,
            build(
                "POST",
                "/admin/offer",
                &[
                    ("host", "127.0.0.1:8788"),
                    ("x-moh-admin", "test-admin-secret"),
                ],
                Some(json!({})),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let code = v["code"].as_str().unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
        // код сопряжения без таймаута (e715713): живёт до подключения/отзыва/нового кода
        assert_eq!(v["ttl_s"], 0);
        assert_eq!(v["fingerprint"], "ab".repeat(32));
        assert_eq!(v["port"], 8787);
        assert_eq!(
            v["qr"].as_array().unwrap().len(),
            v["addresses"].as_array().unwrap().len()
        );
        assert_eq!(
            v["qr_svg"].as_array().unwrap().len(),
            v["qr"].as_array().unwrap().len()
        );
    }

    #[tokio::test]
    async fn admin_page_embeds_secret_and_loads_nothing_external() {
        let hub = test_hub("page");
        let app = admin(&hub);
        let (s, html) = send_raw(
            &app,
            build("GET", "/pair", &[("host", "localhost:8788")], None),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert!(
            html.contains("\"test-admin-secret\""),
            "секрет вшит в страницу"
        );
        assert!(!html.contains("__ADMIN_SECRET__"), "плейсхолдер заменён");
        assert!(
            !html.contains("src=\"http"),
            "нет внешних скриптов и картинок"
        );
        assert!(!html.contains("href=\"http"), "нет внешних стилей и ссылок");
        assert!(!html.contains("<script src"), "скрипт встроен");
    }

    #[tokio::test]
    async fn admin_revoke_and_devices_list() {
        let hub = test_hub("admin-revoke");
        let app = admin(&hub);
        let mut rx = hub.pairing.subscribe();
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        hub.pairing
            .complete(&offer.code, "dev-1", "Pixel", now_ms())
            .unwrap();
        // список без хэшей токенов
        let auth = [
            ("host", "127.0.0.1:8788"),
            ("x-moh-admin", "test-admin-secret"),
        ];
        let (s, v) = send(&app, build("GET", "/admin/devices", &auth, None)).await;
        assert_eq!(s, StatusCode::OK);
        let text = v.to_string();
        assert!(text.contains("dev-1"));
        assert!(!text.contains("token"), "в списке нет полей токенов");
        assert!(!text.contains("token_sha256"), "в списке нет хэшей");
        // отзыв известного устройства
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/admin/revoke",
                &auth,
                Some(json!({ "device_id": "dev-1" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(rx.try_recv().unwrap(), Revoke::Device("dev-1".into()));
        // повторный отзыв — 404
        let (s, _) = send(
            &app,
            build(
                "POST",
                "/admin/revoke",
                &auth,
                Some(json!({ "device_id": "dev-1" })),
            ),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    // ── Формат событий и WS ──

    #[test]
    fn frame_carries_seq_ts_name_and_payload() {
        let f = encode_frame(7, "moh://event", json!({ "a": 1 }));
        assert_eq!(f.seq, 7);
        let v: Value = serde_json::from_str(&f.text).unwrap();
        assert_eq!(v["seq"], 7);
        assert_eq!(v["name"], "moh://event");
        assert_eq!(v["payload"]["a"], 1);
        assert!(
            v["ts"].as_u64().unwrap() > 1_600_000_000_000,
            "ts в миллисекундах"
        );
    }

    #[test]
    fn bus_send_assigns_increasing_seq() {
        let mut rx = bus().subscribe();
        bus_send("test://first", json!(1));
        bus_send("test://second", json!(2));
        let a = rx.try_recv().unwrap();
        let b = rx.try_recv().unwrap();
        assert_eq!(b.seq, a.seq + 1);
        let va: Value = serde_json::from_str(&a.text).unwrap();
        assert_eq!(va["name"], "test://first");
        assert_eq!(va["seq"], a.seq);
    }

    #[tokio::test]
    async fn slow_subscriber_gets_lagged_then_keeps_streaming() {
        // ёмкость 4: десять кадров без чтения → подписчик отстал на 6
        let (tx, rx) = broadcast::channel::<Frame>(4);
        let (_rev_tx, rev_rx) = broadcast::channel::<Revoke>(8);
        for seq in 1..=10u64 {
            tx.send(encode_frame(seq, "test://n", json!({ "n": seq })))
                .unwrap();
        }
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(64);
        let task = tokio::spawn(pump_bus(rx, rev_rx, "dev-a".to_string(), out_tx));

        let lagged = next_json(&mut out_rx).await;
        assert_eq!(lagged["name"], "moh://lagged");
        assert_eq!(lagged["payload"]["missed"], 6);
        // после отставания поток идёт дальше: актуальные кадры 7..10
        for expect in 7..=10u64 {
            let v = next_json(&mut out_rx).await;
            assert_eq!(v["seq"], expect);
        }
        // и новые кадры тоже доходят
        tx.send(encode_frame(11, "test://n", json!({}))).unwrap();
        assert_eq!(next_json(&mut out_rx).await["seq"], 11);
        // шина закрыта — цикл завершается
        drop(tx);
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("цикл должен завершиться после закрытия шины")
            .unwrap();
    }

    #[tokio::test]
    async fn revocation_closes_socket_with_4401() {
        let (tx, rx) = broadcast::channel::<Frame>(16);
        let (rev_tx, rev_rx) = broadcast::channel::<Revoke>(16);
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(64);
        let task = tokio::spawn(pump_bus(rx, rev_rx, "dev-a".to_string(), out_tx));

        tx.send(encode_frame(1, "test://n", json!({}))).unwrap();
        assert_eq!(next_json(&mut out_rx).await["seq"], 1);
        // отзыв другого устройства сокет не трогает
        rev_tx.send(Revoke::Device("dev-b".into())).unwrap();
        tx.send(encode_frame(2, "test://n", json!({}))).unwrap();
        assert_eq!(next_json(&mut out_rx).await["seq"], 2);
        // отзыв нашего устройства: close 4401, после него цикл завершается
        rev_tx.send(Revoke::Device("dev-a".into())).unwrap();
        let msg = tokio::time::timeout(Duration::from_secs(2), out_rx.recv())
            .await
            .expect("close-кадр должен прийти")
            .expect("очередь открыта");
        match msg {
            Message::Close(Some(cf)) => assert_eq!(cf.code, 4401),
            other => panic!("ожидался close 4401, пришло {other:?}"),
        }
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("цикл завершился")
            .unwrap();
    }

    #[tokio::test]
    async fn revoke_all_closes_every_socket() {
        let (_tx, rx) = broadcast::channel::<Frame>(16);
        let (rev_tx, rev_rx) = broadcast::channel::<Revoke>(16);
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(64);
        let task = tokio::spawn(pump_bus(rx, rev_rx, "dev-z".to_string(), out_tx));
        rev_tx.send(Revoke::All).unwrap();
        let msg = tokio::time::timeout(Duration::from_secs(2), out_rx.recv())
            .await
            .expect("close-кадр")
            .expect("очередь открыта");
        match msg {
            Message::Close(Some(cf)) => assert_eq!(cf.code, 4401),
            other => panic!("ожидался close 4401, пришло {other:?}"),
        }
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
    }

    // ── Прочее ──

    #[test]
    fn pair_url_has_contract_format() {
        assert_eq!(
            pair_url("192.168.1.5", 8787, "123456", "abcd"),
            "moh://pair?v=1&h=192.168.1.5&p=8787&c=123456&fp=abcd"
        );
    }

    #[test]
    fn lan_addresses_prefer_private_and_drop_non_lan() {
        let ips: Vec<IpAddr> = [
            "127.0.0.1",
            "169.254.10.1",
            "0.0.0.0",
            "8.8.8.8",
            "192.168.1.10",
            "10.0.0.5",
            "192.168.1.10",
            "::1",
        ]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
        let got: Vec<String> = select_lan_v4(&ips).iter().map(|a| a.to_string()).collect();
        assert_eq!(got, vec!["10.0.0.5", "192.168.1.10", "8.8.8.8"]);
    }

    #[test]
    fn bearer_header_parsing() {
        let mk = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::AUTHORIZATION, v.parse().unwrap());
            h
        };
        assert_eq!(bearer_of(&mk("Bearer abc")).as_deref(), Some("abc"));
        assert_eq!(bearer_of(&mk("bearer   abc ")).as_deref(), Some("abc"));
        assert_eq!(bearer_of(&mk("Basic abc")), None);
        assert_eq!(bearer_of(&mk("Bearer ")), None);
        assert_eq!(bearer_of(&HeaderMap::new()), None);
    }

    #[test]
    fn device_id_and_name_are_sanitized() {
        assert!(valid_device_id("7f3c2a10-aaaa-4bbb-8ccc-0123456789ab"));
        assert!(!valid_device_id(""));
        assert!(!valid_device_id("a b"));
        assert!(!valid_device_id(&"x".repeat(65)));
        assert_eq!(clean_device_name("  Pixel\u{7} 8 "), "Pixel 8");
        assert_eq!(clean_device_name("   "), "Телефон");
        assert_eq!(clean_device_name(&"я".repeat(150)).chars().count(), 100);
    }

    // ── Настоящий TLS-сокет: WS-апгрейд, Host и отпечаток ──

    /// Клиент с закреплением по отпечатку (как Android): имя хоста и цепочку не проверяем,
    /// отпечаток DER-сертификата — единственный якорь. Подписи TLS здесь не проверяются (тест).
    #[derive(Debug)]
    struct PinnedFingerprint(String);

    impl rustls::client::danger::ServerCertVerifier for PinnedFingerprint {
        fn verify_server_cert(
            &self,
            end_entity: &rustls::pki_types::CertificateDer<'_>,
            _intermediates: &[rustls::pki_types::CertificateDer<'_>],
            _server_name: &rustls::pki_types::ServerName<'_>,
            _ocsp: &[u8],
            _now: rustls::pki_types::UnixTime,
        ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
            if tls::fingerprint_of_der(end_entity.as_ref()) == self.0 {
                Ok(rustls::client::danger::ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::General("отпечаток не совпал".into()))
            }
        }
        fn verify_tls12_signature(
            &self,
            _message: &[u8],
            _cert: &rustls::pki_types::CertificateDer<'_>,
            _dss: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }
        fn verify_tls13_signature(
            &self,
            _message: &[u8],
            _cert: &rustls::pki_types::CertificateDer<'_>,
            _dss: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            vec![
                rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
                rustls::SignatureScheme::RSA_PSS_SHA256,
                rustls::SignatureScheme::ED25519,
            ]
        }
    }

    fn tls_connect(
        addr: SocketAddr,
        fingerprint: &str,
    ) -> rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream> {
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedFingerprint(fingerprint.to_string())))
        .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
        let sock = std::net::TcpStream::connect(addr).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        rustls::StreamOwned::new(conn, sock)
    }

    fn ws_request(host: &str, path: &str, bearer: Option<&str>, origin: Option<&str>) -> String {
        let auth = bearer
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        let origin = origin
            .map(|o| format!("Origin: {o}\r\n"))
            .unwrap_or_default();
        format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{auth}{origin}\r\n"
        )
    }

    /// Заголовки ответа до пустой строки.
    fn read_head(s: &mut impl Read) -> String {
        let mut buf = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            s.read_exact(&mut byte).expect("ответ сервера");
            buf.push(byte[0]);
            if buf.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    }

    /// Один текстовый кадр от сервера (без маски): возвращает (name, payload).
    fn read_ws_event(s: &mut impl Read) -> (String, Value) {
        let mut hdr = [0u8; 2];
        s.read_exact(&mut hdr).expect("заголовок кадра");
        assert_eq!(hdr[0] & 0x0f, 0x1, "ожидался текстовый кадр");
        assert_eq!(hdr[1] & 0x80, 0, "от сервера кадр без маски");
        let len = match hdr[1] & 0x7f {
            126 => {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).unwrap();
                u16::from_be_bytes(b) as usize
            }
            127 => {
                let mut b = [0u8; 8];
                s.read_exact(&mut b).unwrap();
                u64::from_be_bytes(b) as usize
            }
            n => n as usize,
        };
        let mut payload = vec![0u8; len];
        s.read_exact(&mut payload).unwrap();
        let v: Value = serde_json::from_slice(&payload).expect("JSON кадра");
        (
            v["name"].as_str().unwrap_or("").to_string(),
            v["payload"].clone(),
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ws_over_tls_accepts_any_host_and_needs_token() {
        let dir = tmp_dir("wss");
        let ident = tls::regenerate(&dir.join("tls")).unwrap();
        let cfg = RustlsConfig::from_config(tls::server_config(&ident).unwrap());
        let hub = Arc::new(Hub {
            pairing: Pairing::open(dir.join("devices.json")).unwrap(),
            admin_secret: "test-admin-secret".to_string(),
            lan_port: 8787,
            admin_port: 8788,
            tls_dir: dir.join("tls"),
            tls: Some(cfg.clone()),
            fingerprint: RwLock::new(ident.fingerprint.clone()),
            computer_name: "test-pc".to_string(),
        });
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let token = hub
            .pairing
            .complete(&offer.code, "dev-ws", "Pixel", now_ms())
            .unwrap()
            .token;

        let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let addr = std_listener.local_addr().unwrap();
        let app = lan_router(
            Ctx {
                app: None,
                hub: hub.clone(),
            },
            None,
        );
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(std_listener, cfg).serve(app.into_make_service()),
        );

        let fp = ident.fingerprint.clone();
        let bearer_token = token.clone();
        let query_token = token.clone();
        let result = tokio::task::spawn_blocking(move || {
            // 1) без токена: TLS проходит, апгрейд отклонён 401
            let mut s = tls_connect(addr, &fp);
            s.write_all(ws_request("evil.example:8787", "/ws", None, None).as_bytes())
                .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 401"), "без токена: {head}");
            drop(s);

            // 2) Bearer-заголовок, Host произвольный (IP эмулятора, чужое имя): 101
            let mut s = tls_connect(addr, &fp);
            s.write_all(ws_request("10.0.2.2:8787", "/ws", Some(&bearer_token), None).as_bytes())
                .unwrap();
            let head = read_head(&mut s);
            assert!(
                head.starts_with("HTTP/1.1 101"),
                "Bearer + Host 10.0.2.2: {head}"
            );
            // событие шины доходит по TLS-сокету
            bus_send("test://ws-tls", json!({ "hello": 1 }));
            loop {
                let (name, payload) = read_ws_event(&mut s);
                if name == "test://ws-tls" {
                    assert_eq!(payload["hello"], 1);
                    break;
                }
            }
            drop(s);

            // 3) браузерный вариант: токен в ?access_token=, Host без порта: 101
            let path = format!("/ws?access_token={query_token}");
            let mut s = tls_connect(addr, &fp);
            s.write_all(ws_request("pc.lan", &path, None, None).as_bytes())
                .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 101"), "?access_token: {head}");
        })
        .await;
        server.abort();
        result.expect("сценарий WS по TLS");
    }

    /// Этап 9: чужой Origin отклоняется до апгрейда; same-origin и localhost-origin — проходят.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ws_origin_guard_rejects_foreign_origin() {
        let dir = tmp_dir("wsg");
        let ident = tls::regenerate(&dir.join("tls")).unwrap();
        let cfg = RustlsConfig::from_config(tls::server_config(&ident).unwrap());
        let hub = Arc::new(Hub {
            pairing: Pairing::open(dir.join("devices.json")).unwrap(),
            admin_secret: "test-admin-secret".to_string(),
            lan_port: 8787,
            admin_port: 8788,
            tls_dir: dir.join("tls"),
            tls: Some(cfg.clone()),
            fingerprint: RwLock::new(ident.fingerprint.clone()),
            computer_name: "test-pc".to_string(),
        });
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let token = hub
            .pairing
            .complete(&offer.code, "dev-origin", "Pixel", now_ms())
            .unwrap()
            .token;

        let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let addr = std_listener.local_addr().unwrap();
        let app = lan_router(
            Ctx {
                app: None,
                hub: hub.clone(),
            },
            None,
        );
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(std_listener, cfg).serve(app.into_make_service()),
        );

        let fp = ident.fingerprint.clone();
        let tk = token.clone();
        let result = tokio::task::spawn_blocking(move || {
            // 1) чужой origin + валидный токен: 403 до апгрейда
            let mut s = tls_connect(addr, &fp);
            s.write_all(
                ws_request(
                    "pc.lan:8787",
                    "/ws",
                    Some(&tk),
                    Some("https://evil.example"),
                )
                .as_bytes(),
            )
            .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 403"), "чужой origin: {head}");
            drop(s);

            // 2) same-origin (мобильный UI раздаётся этим же слушателем): 101
            let mut s = tls_connect(addr, &fp);
            s.write_all(
                ws_request("pc.lan:8787", "/ws", Some(&tk), Some("https://pc.lan:8787")).as_bytes(),
            )
            .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 101"), "same-origin: {head}");
            drop(s);

            // 3) localhost-origin (локальный dev-сервер): 101
            let mut s = tls_connect(addr, &fp);
            s.write_all(
                ws_request(
                    "pc.lan:8787",
                    "/ws",
                    Some(&tk),
                    Some("http://localhost:5173"),
                )
                .as_bytes(),
            )
            .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 101"), "localhost origin: {head}");
        })
        .await;
        server.abort();
        result.expect("сценарий Origin-check");
    }

    /// Этап 9: per-device token bucket — 60 запросов проходят, 61-й за минуту получает 429.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rate_limit_61st_request_gets_429() {
        let dir = tmp_dir("rl");
        let ident = tls::regenerate(&dir.join("tls")).unwrap();
        let cfg = RustlsConfig::from_config(tls::server_config(&ident).unwrap());
        let hub = Arc::new(Hub {
            pairing: Pairing::open(dir.join("devices.json")).unwrap(),
            admin_secret: "test-admin-secret".to_string(),
            lan_port: 8787,
            admin_port: 8788,
            tls_dir: dir.join("tls"),
            tls: Some(cfg.clone()),
            fingerprint: RwLock::new(ident.fingerprint.clone()),
            computer_name: "test-pc".to_string(),
        });
        let offer = hub.pairing.new_offer(now_ms()).unwrap();
        let token = hub
            .pairing
            .complete(&offer.code, "dev-rate", "Pixel", now_ms())
            .unwrap()
            .token;

        let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let addr = std_listener.local_addr().unwrap();
        let app = lan_router(
            Ctx {
                app: None,
                hub: hub.clone(),
            },
            None,
        );
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(std_listener, cfg).serve(app.into_make_service()),
        );

        let fp = ident.fingerprint.clone();
        let tk = token.clone();
        let result = tokio::task::spawn_blocking(move || {
            // 61 POST на защищённый маршрут по одному keep-alive соединению
            let mut s = tls_connect(addr, &fp);
            let req = format!(
                "POST /api/notes_list HTTP/1.1\r\nHost: 127.0.0.1:8787\r\n\
                 Authorization: Bearer {tk}\r\nContent-Type: application/json\r\n\
                 Content-Length: 2\r\nConnection: keep-alive\r\n\r\n{{}}"
            );
            let mut codes = Vec::new();
            for _ in 0..61 {
                s.write_all(req.as_bytes()).unwrap();
                let head = read_head(&mut s);
                codes.push(
                    head.split_whitespace()
                        .nth(1)
                        .and_then(|c| c.parse::<u16>().ok())
                        .unwrap_or(0),
                );
                // тело по Content-Length, иначе keep-alive рассинхронизируется
                let len = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                if len > 0 {
                    let mut body = vec![0u8; len];
                    s.read_exact(&mut body).unwrap();
                }
            }
            assert!(
                codes[..60].iter().all(|c| *c != 429),
                "первые 60 запросов: {codes:?}"
            );
            assert_eq!(codes[60], 429, "61-й запрос: {codes:?}");
        })
        .await;
        server.abort();
        result.expect("сценарий rate limit");
    }

    /// Этап 9: LAN-копия `/pair` отдаёт HTML без admin-секрета; чужой Origin → 403.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn lan_pair_page_hides_admin_secret_and_origin_guard() {
        let dir = tmp_dir("pair");
        let ident = tls::regenerate(&dir.join("tls")).unwrap();
        let cfg = RustlsConfig::from_config(tls::server_config(&ident).unwrap());
        let hub = Arc::new(Hub {
            pairing: Pairing::open(dir.join("devices.json")).unwrap(),
            admin_secret: "test-admin-secret".to_string(),
            lan_port: 8787,
            admin_port: 8788,
            tls_dir: dir.join("tls"),
            tls: Some(cfg.clone()),
            fingerprint: RwLock::new(ident.fingerprint.clone()),
            computer_name: "test-pc".to_string(),
        });
        let app = lan_router(
            Ctx {
                app: None,
                hub: hub.clone(),
            },
            None,
        );
        let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let addr = std_listener.local_addr().unwrap();
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(std_listener, cfg).serve(app.into_make_service()),
        );

        let fp = ident.fingerprint.clone();
        let result = tokio::task::spawn_blocking(move || {
            // 1) LAN /pair: 200, секрета в HTML нет, подсказка про admin-порт есть
            let mut s = tls_connect(addr, &fp);
            s.write_all(b"GET /pair HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nConnection: close\r\n\r\n")
                .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 200"), "GET /pair: {head}");
            let len = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            let mut body = vec![0u8; len];
            if len > 0 {
                s.read_exact(&mut body).unwrap();
            }
            let body = String::from_utf8_lossy(&body);
            assert!(
                !body.contains("test-admin-secret"),
                "секрет не должен попадать в LAN-копию /pair"
            );
            assert!(
                body.contains("ADMIN_PORT = \"8788\""),
                "admin-порт подставлен в страницу"
            );
            assert!(
                body.contains("откройте http://127.0.0.1:"),
                "подсказка про admin-порт на ПК"
            );
            drop(s);

            // 2) чужой Origin на публичном маршруте тоже отклоняется (слой на всём роутере)
            let mut s = tls_connect(addr, &fp);
            s.write_all(
                b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:8787\r\n\
                  Origin: https://evil.example\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
            let head = read_head(&mut s);
            assert!(head.starts_with("HTTP/1.1 403"), "чужой origin: {head}");
            drop(s);
        })
        .await;
        server.abort();
        result.expect("сценарий LAN /pair");
    }

    #[test]
    fn qr_svg_is_rendered_server_side() {
        let svg = qr_svg_of("moh://pair?v=1&h=10.0.0.5&p=8787&c=000001&fp=ab").unwrap();
        assert!(svg.contains("<svg"));
    }
}
