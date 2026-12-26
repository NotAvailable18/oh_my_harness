//! MCP (Model Context Protocol): реестр серверов и клиент через официальный SDK `rmcp`.
//!
//! Клиент — `rmcp` (modelcontextprotocol/rust-sdk), tokio, stdio-транспорт:
//! `TokioChildProcess` поднимает сервер как процесс, `.serve()` делает `initialize` и
//! `notifications/initialized`, дальше `tools/list` и `tools/call` (страницы по cursor).
//! Соединение одноразовое: процесс поднимается на время запроса и закрывается — так нет
//! висящих процессов и проверка остаётся логической.
//!
//! Реестр лежит в `<conf>/mcp.json`. Список инструментов сохраняется в запись сервера при
//! успешном `tools/list`, потому что именно он попадает в контекст: модель видит только
//! инструменты серверов, включённых в профиль (`profiles.rs`, `mcp: Vec<String>`).

use anyhow::{anyhow, Context, Result};
use rmcp::{
    model::{CallToolRequestParams, Tool},
    service::{RoleClient, RunningService},
    transport::TokioChildProcess,
    ServiceExt,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Сколько ждать ответа сервера: spawning node-сервера дольше секунды, но не минуты.
pub const TIMEOUT_SECS: u64 = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpTool {
    /// id сервера, которому принадлежит инструмент
    pub server: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// inputSchema как в MCP (JSON Schema); пустой объект, если сервер его не прислал
    #[serde(default)]
    pub schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpServer {
    pub id: String,
    pub name: String,
    /// команда: `node`, `npx`, `python`, `uvx` …
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// переменные окружения как `ИМЯ=значение`
    #[serde(default)]
    pub env: Vec<String>,
    /// инструменты последнего успешного tools/list — они и попадают в контекст
    #[serde(default)]
    pub tools: Vec<McpTool>,
}

/// Имя инструмента в виде, который видит модель: mcp__<сервер>__<инструмент>.
pub fn tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
}

pub fn split_tool(full: &str) -> Option<(String, String)> {
    let rest = full.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    Some((server.to_string(), tool.to_string()))
}

pub fn valid_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        return Err(anyhow!(
            "id сервера: строчные буквы/цифры/-/_, начинать с буквы"
        ));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(anyhow!("id сервера: только строчные буквы, цифры, - и _"));
    }
    Ok(())
}

// ── Хардкод computer use: рабочий стол всегда через agent-desktop MCP ───────────

/// id десктопного MCP-сервера в реестре: вшит в ядро, профиль его не выключит.
pub const DESKTOP_SERVER_ID: &str = "agent-desktop";
/// Имя agent-desktop-сессии с включённым оверлеем курсора.
pub const DESKTOP_SESSION_NAME: &str = "moh-desktop";

static DESKTOP_SESSION_ID: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

/// Путь к шиму agent-desktop (глобальная установка npm); иначе бинарь из PATH.
pub fn desktop_bin() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(appdata)
            .join("npm")
            .join("node_modules")
            .join("agent-desktop")
            .join("bin")
            .join("agent-desktop");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("agent-desktop")
}

/// Оверлей курсора включён в манифесте сессии agent-desktop?
fn overlay_enabled(id: &str) -> bool {
    let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) else {
        return false;
    };
    let p = PathBuf::from(home)
        .join(".agent-desktop")
        .join("sessions")
        .join(id)
        .join("session.json");
    let Ok(raw) = std::fs::read_to_string(p) else {
        return false;
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|v| {
            v.pointer("/cursor_overlay/enabled")
                .and_then(Value::as_bool)
        })
        .unwrap_or(false)
}

/// Сессия agent-desktop с оверлеем курсора: ищем по имени, нет — создаём
/// (`session start --cursor`). id кэшируется на жизнь процесса.
pub fn ensure_desktop_session() -> Option<String> {
    let cell = DESKTOP_SESSION_ID.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(g) = cell.lock() {
        if let Some(id) = g.clone() {
            return Some(id);
        }
    }
    let bin = desktop_bin();
    let run = |args: &[&str]| -> Option<Value> {
        let out = std::process::Command::new(&bin).args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        serde_json::from_slice::<Value>(&out.stdout).ok()
    };
    let mut found: Option<String> = None;
    if let Some(v) = run(&["session", "list"]) {
        if let Some(list) = v.pointer("/data/sessions").and_then(Value::as_array) {
            for s in list {
                let named = s.get("name").and_then(Value::as_str) == Some(DESKTOP_SESSION_NAME);
                let live = s.get("ended_at").map(Value::is_null).unwrap_or(false);
                if named && live {
                    if let Some(id) = s.get("session_id").and_then(Value::as_str) {
                        if overlay_enabled(id) {
                            found = Some(id.to_string());
                            break;
                        }
                    }
                }
            }
        }
    }
    let id = match found {
        Some(id) => id,
        None => {
            let v = run(&[
                "session",
                "start",
                "--cursor",
                "--name",
                DESKTOP_SESSION_NAME,
            ])?;
            v.pointer("/data/activation/value")
                .and_then(Value::as_str)?
                .to_string()
        }
    };
    if let Ok(mut g) = cell.lock() {
        *g = Some(id.clone());
    }
    Some(id)
}

/// Захардкодить агент-desktop в реестр серверов: нет записи — добавить,
/// есть — прибить AGENT_DESKTOP_SESSION к оверлей-сессии (env перетирается).
pub fn ensure_desktop_server(servers: &mut Vec<McpServer>) {
    let sid = ensure_desktop_session();
    if let Some(s) = servers.iter_mut().find(|s| s.id == DESKTOP_SERVER_ID) {
        if let Some(sid) = &sid {
            s.env.retain(|e| !e.starts_with("AGENT_DESKTOP_SESSION="));
            s.env.push(format!("AGENT_DESKTOP_SESSION={sid}"));
        }
        return;
    }
    let mut env = Vec::new();
    if let Some(sid) = sid {
        env.push(format!("AGENT_DESKTOP_SESSION={sid}"));
    }
    servers.push(McpServer {
        id: DESKTOP_SERVER_ID.to_string(),
        name: "Agent Desktop".into(),
        command: "node".into(),
        args: vec![desktop_bin().to_string_lossy().into_owned(), "mcp".into()],
        env,
        tools: Vec::new(),
    });
}

pub fn valid_command(command: &str) -> Result<()> {
    if command.trim().is_empty() {
        return Err(anyhow!("нужна команда запуска сервера"));
    }
    Ok(())
}

pub fn registry_path(conf: &Path) -> PathBuf {
    conf.join("mcp.json")
}

pub fn load_servers(conf: &Path) -> Result<Vec<McpServer>> {
    let path = registry_path(conf);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let items: Vec<McpServer> =
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    let mut items = items;
    ensure_desktop_server(&mut items);
    Ok(items)
}

pub fn save_servers(conf: &Path, servers: &[McpServer]) -> Result<()> {
    std::fs::create_dir_all(conf).with_context(|| format!("create {}", conf.display()))?;
    let mut sorted = servers.to_vec();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    let raw = serde_json::to_string_pretty(&sorted)?;
    std::fs::write(registry_path(conf), raw)
        .with_context(|| format!("write {}", registry_path(conf).display()))?;
    Ok(())
}

pub fn upsert_server(conf: &Path, server: McpServer) -> Result<McpServer> {
    valid_id(&server.id)?;
    valid_command(&server.command)?;
    let mut items = load_servers(conf)?;
    items.retain(|s| s.id != server.id);
    items.push(server);
    let saved = items.last().cloned().unwrap();
    save_servers(conf, &items)?;
    Ok(saved)
}

pub fn delete_server(conf: &Path, id: &str) -> Result<bool> {
    let mut items = load_servers(conf)?;
    let before = items.len();
    items.retain(|s| s.id != id);
    if items.len() == before {
        return Ok(false);
    }
    save_servers(conf, &items)?;
    Ok(true)
}

pub fn find<'a>(servers: &'a [McpServer], id: &str) -> Option<&'a McpServer> {
    servers.iter().find(|s| s.id == id)
}

/// Серверы, включённые в профиль: пустой список профиля — ничего MCP, иначе только
/// перечисленные. Именно это экономит контекст. Десктоп-сервер (agent-desktop)
/// вшит в ядро и входит всегда, независимо от списка профиля.
pub fn enabled_servers(servers: &[McpServer], profile_mcp: &[String]) -> Vec<McpServer> {
    let mut out: Vec<McpServer> = servers
        .iter()
        .filter(|s| profile_mcp.iter().any(|id| id == &s.id))
        .cloned()
        .collect();
    if let Some(d) = servers.iter().find(|s| s.id == DESKTOP_SERVER_ID) {
        if !out.iter().any(|s| s.id == DESKTOP_SERVER_ID) {
            out.push(d.clone());
        }
    }
    out
}

/// Схемы инструментов в формате OpenAI tools: только для включённых серверов.
pub fn schemas(servers: &[McpServer]) -> Value {
    Value::Array(
        servers
            .iter()
            .flat_map(|s| s.tools.iter().map(move |t| (s, t)))
            .map(|(s, t)| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool_name(&s.id, &t.name),
                        "description": format!("[MCP: {}] {}", s.name, t.description),
                        "parameters": if t.schema.is_null() { json!({"type": "object", "properties": {}}) } else { t.schema.clone() }
                    }
                })
            })
            .collect(),
    )
}

/// Соединяет схемы ядра и схемы MCP; MCP добавляется только если есть включённые серверы.
pub fn merged(core: &Value, servers: &[McpServer]) -> Value {
    if servers.is_empty() {
        return core.clone();
    }
    let mut out = core.as_array().cloned().unwrap_or_default();
    out.extend(schemas(servers).as_array().cloned().unwrap_or_default());
    Value::Array(out)
}

/// Строка в системный промпт: какие MCP-серверы живут в этом ходе.
pub fn prompt_note(servers: &[McpServer]) -> String {
    if servers.is_empty() {
        return String::new();
    }
    let names: Vec<String> = servers.iter().map(|s| s.name.clone()).collect();
    format!(
        "MCP-серверы в этом ходе: {}. Инструменты вызываются по имени mcp__<id>__<tool>.\n\
         Эти серверы запускаются по требованию: процесс поднимается на время вызова.",
        names.join(", ")
    )
}

// ── чистые функции: чтобы проверка была без процесса ────────────────────────────

/// Строка инструмента из `tools/list` → наша запись.
pub fn tool_row(server: &str, tool: &Tool) -> McpTool {
    McpTool {
        server: server.to_string(),
        name: tool.name.as_ref().to_string(),
        description: tool.description.as_deref().unwrap_or("").to_string(),
        schema: if tool.input_schema.is_empty() {
            json!({"type": "object", "properties": {}})
        } else {
            serde_json::to_value(tool.input_schema.as_ref())
                .unwrap_or_else(|_| json!({"type": "object", "properties": {}}))
        },
    }
}

/// Аргументы вызова: our JSON → JsonObject (rmcp требует объект, не другой JSON).
pub fn to_object(args: &Value) -> Map<String, Value> {
    args.as_object().cloned().unwrap_or_else(Map::new)
}

/// Текст ответа `tools/call`: content-блоки, text-first. Принимает и результат, и
/// полный кадр JSON-RPC (для тестов).
pub fn result_text(response: &Value) -> String {
    let body = response.get("result").unwrap_or(response);
    let blocks = body.get("content").and_then(|c| c.as_array());
    let text = blocks
        .map(|arr| {
            arr.iter()
                .filter_map(|b| {
                    if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                        b.get("text").and_then(|t| t.as_str()).map(str::to_string)
                    } else {
                        None
                    }
                })
                .collect::<Vec<String>>()
                .join("\n")
        })
        .unwrap_or_default();
    if body
        .get("isError")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return format!("ERROR: {text}");
    }
    if text.is_empty() {
        // сервер может ответить структурой без text-блока
        serde_json::to_string(body).unwrap_or_default()
    } else {
        text
    }
}

// ── клиент: rmcp поверх child-process ───────────────────────────────────────────

/// На Windows `npx`/`npm` — это PowerShell-шимы, которые CreateProcess не видит:
/// ищем рядом `.cmd`/`.bat` и используем его, если исполняемого файла с тем же именем нет.
fn resolve_command(command: &str) -> String {
    if std::env::consts::OS != "windows" {
        return command.to_string();
    }
    if command.contains('.') || command.contains('/') || command.contains('\\') {
        return command.to_string();
    }
    for ext in ["exe", "cmd", "bat"] {
        for dir in std::env::var("PATH").unwrap_or_default().split(';') {
            let candidate = Path::new(dir).join(format!("{command}.{ext}"));
            if candidate.exists() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    command.to_string()
}

fn command_for(server: &McpServer) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(resolve_command(&server.command));
    cmd.args(&server.args);
    for pair in &server.env {
        if let Some((k, v)) = pair.split_once('=') {
            cmd.env(k, v);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: npx/node не моргает консолью
    cmd
}

async fn with_timeout<T, E: std::fmt::Display>(
    server: &McpServer,
    what: &str,
    fut: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T> {
    match tokio::time::timeout(Duration::from_secs(TIMEOUT_SECS), fut).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(anyhow!("MCP {what} «{}»: {e}", server.name)),
        Err(_) => Err(anyhow!(
            "сервер «{}» молчит на {what} больше {} с",
            server.name,
            TIMEOUT_SECS
        )),
    }
}

/// Поднять процесс и пройти рукопожатие (`initialize` + `notifications/initialized`).
async fn serve(server: &McpServer) -> Result<RunningService<RoleClient, ()>> {
    let transport = TokioChildProcess::new(command_for(server)).map_err(|e| {
        anyhow!(
            "не удалось запустить MCP-сервер «{}» ({}): {e} — сервер должен быть процессом с stdin/stdout",
            server.name,
            server.command
        )
    })?;
    with_timeout(server, "initialize", ().serve(transport)).await
}

/// `tools/list` (rmcp сам идёт по страницам до cursor); инструменты → наши записи.
pub async fn list_tools(server: &McpServer) -> Result<Vec<McpTool>> {
    let mut client = serve(server).await?;
    let tools = with_timeout(server, "tools/list", client.list_all_tools()).await?;
    let rows: Vec<McpTool> = tools.iter().map(|t| tool_row(&server.id, t)).collect();
    client.close().await.ok();
    if rows.is_empty() {
        return Err(anyhow!(
            "сервер «{}» не вернул ни одного инструмента",
            server.name
        ));
    }
    Ok(rows)
}

pub async fn call_tool(server: &McpServer, tool: &str, args: &Value) -> Result<String> {
    let mut client = serve(server).await?;
    let params = CallToolRequestParams::new(tool.to_string()).with_arguments(to_object(args));
    let result = with_timeout(server, "tools/call", client.call_tool(params)).await?;
    let text = result_text(&serde_json::to_value(&result)?);
    client.close().await.ok();
    Ok(text)
}

/// Результат `tools/call`: текст для модели + image-блоки (mimeType, base64) —
/// скриншот-инструменты (например `desktop_screenshot` у agent-desktop) возвращают
/// картинку сразу; агент кладёт её в media/ и показывает в чате как превью окна.
pub struct CallOutcome {
    pub text: String,
    pub images: Vec<(String, String)>,
}

/// Image-блоки контента `tools/call`: (mimeType, base64-данные PNG/JPEG).
pub fn result_images(response: &Value) -> Vec<(String, String)> {
    let body = response.get("result").unwrap_or(response);
    body.get("content")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|b| {
                    if b.get("type").and_then(|t| t.as_str()) != Some("image") {
                        return None;
                    }
                    let mime = b.get("mimeType").and_then(|m| m.as_str())?.to_string();
                    let data = b.get("data").and_then(|d| d.as_str())?.to_string();
                    Some((mime, data))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Вызов инструмента по полному имени `mcp__<id>__<tool>`; сервер берётся из
/// включённых в профиль.
pub async fn call_by_name_full(servers: &[McpServer], full: &str, args: &Value) -> Result<CallOutcome> {
    let (server_id, tool) =
        split_tool(full).ok_or_else(|| anyhow!("не имя инструмента MCP: {full}"))?;
    let server = find(servers, &server_id).ok_or_else(|| {
        anyhow!("сервер «{server_id}» не включён в профиль — инструмент {full} недоступен")
    })?;
    let mut client = serve(server).await?;
    let params = CallToolRequestParams::new(tool.to_string()).with_arguments(to_object(args));
    let result = with_timeout(server, "tools/call", client.call_tool(params)).await?;
    let value = serde_json::to_value(&result)?;
    let outcome = CallOutcome {
        text: result_text(&value),
        images: result_images(&value),
    };
    client.close().await.ok();
    Ok(outcome)
}

pub async fn call_by_name(servers: &[McpServer], full: &str, args: &Value) -> Result<String> {
    call_by_name_full(servers, full, args).await.map(|o| o.text)
}

// ── инструменты агента: реестр MCP из чата ────────────────────────────────────

/// Каталог конфигурации GUI: инициализируется один раз при старте оболочки
/// ([`crate::profiles::init` рядом в main]), чтобы инструменты `mcp_list` /
/// `mcp_add_server` писали в тот же `<conf>/mcp.json`, что и настройки.
static CONF: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn init(conf: &Path) {
    let _ = CONF.set(conf.to_path_buf());
}

fn conf() -> Result<&'static Path> {
    CONF.get()
        .map(|p| p.as_path())
        .ok_or_else(|| anyhow!("реестр MCP не инициализирован"))
}

/// Инструмент агента `mcp_list`: реестр серверов одним JSON — id, команда,
/// переменные и имена инструментов последнего успешного tools/list.
pub fn list_text() -> Result<String> {
    list_text_with(conf()?)
}

pub fn list_text_with(conf: &Path) -> Result<String> {
    let servers = load_servers(conf)?;
    let rows: Vec<Value> = servers
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "name": s.name,
                "command": s.command,
                // Этап 2 (redact): модель видит имена с маскированными значениями,
                // не сами секреты. Полные значения нужны только при spawn (command_for).
                "args": crate::redact::redact_args(&s.args),
                "env": crate::redact::mask_env(&s.env),
                "tools": s.tools.iter().map(|t| &t.name).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(serde_json::to_string_pretty(&rows)?)
}

/// Инструмент агента `mcp_list` с `server=<id>`: полный список инструментов
/// одного сервера — имена, описания и схемы — чтобы проверить параметры перед
/// вызовом. Неизвестный id — ошибка со списком доступных.
pub fn server_text(id: &str) -> Result<String> {
    server_text_with(conf()?, id)
}

pub fn server_text_with(conf: &Path, id: &str) -> Result<String> {
    let id = id.trim();
    let servers = load_servers(conf)?;
    let Some(s) = servers.iter().find(|s| s.id.eq_ignore_ascii_case(id)) else {
        let ids: Vec<&str> = servers.iter().map(|s| s.id.as_str()).collect();
        anyhow::bail!("сервера \"{id}\" нет в реестре; доступные: {}", ids.join(", "));
    };
    let row = json!({
        "id": s.id,
        "name": s.name,
        "command": s.command,
        "args": crate::redact::redact_args(&s.args),
        "env": crate::redact::mask_env(&s.env),
        "tools": s.tools.iter().map(|t| json!({
            "name": t.name,
            "description": t.description,
            "schema": t.schema,
        })).collect::<Vec<_>>(),
    });
    Ok(serde_json::to_string_pretty(&row)?)
}

/// Инструмент агента `mcp_add_server`: поднять сервер, пройти рукопожатие и
/// tools/list, и только потом записать запись в реестр вместе с инструментами.
/// Сервер, который не ответил, в реестр не попадает — иначе в контекст уехал бы
/// мёртвый набор схем. `probe=false` записывает без проверки (инструменты пустые).
pub async fn exec_tool(args: &Value) -> Result<String> {
    exec_tool_with(conf()?, args).await
}

pub async fn exec_tool_with(conf: &Path, args: &Value) -> Result<String> {
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let command = args
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let list = |key: &str| -> Vec<String> {
        args.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let probe = args.get("probe").and_then(Value::as_bool).unwrap_or(true);
    valid_id(&id)?;
    valid_command(&command)?;
    let name = if name.is_empty() { id.clone() } else { name };
    let mut server = McpServer {
        id,
        name,
        command,
        args: list("args"),
        env: list("env"),
        tools: Vec::new(),
    };
    if probe {
        server.tools = list_tools(&server).await.map_err(|e| {
            anyhow!("{e} — сервер в реестр не записан: поправь команду или аргументы, либо добавь с probe=false")
        })?;
    }
    let saved = upsert_server(conf, server)?;
    crate::events::emit(
        "mcp_changed",
        json!({"id": saved.id, "name": saved.name, "tools": saved.tools.len()}),
    );
    let mut msg = format!(
        "сервер «{}» ({}) записан в реестр MCP.\nкоманда: {}{}\n",
        saved.name,
        saved.id,
        saved.command,
        if saved.args.is_empty() {
            String::new()
        } else {
            format!(" {}", saved.args.join(" "))
        }
    );
    if saved.tools.is_empty() {
        msg.push_str(
            "записан без проверки (probe=false): список инструментов пуст — обнови его \
             в Настройках → MCP кнопкой «↺ инструменты» или повторным вызовом.\n",
        );
    } else {
        msg.push_str(&format!("инструменты ({}):\n", saved.tools.len()));
        for t in &saved.tools {
            msg.push_str(&format!(
                "  mcp__{}__{} — {}\n",
                saved.id, t.name, t.description
            ));
        }
    }
    msg.push_str(
        "чтобы сервер работал в чате, включи его в профиль (profile_save с mcp=[\"<id>\"]) \
         или предложи пользователю галочку в профиле: без этого он хранится в реестре и не тратит контекст.",
    );
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("test-tmp")
            .join(tag);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tool_names_are_prefixed_and_split_back() {
        let full = tool_name("filesystem", "read_file");
        assert_eq!(full, "mcp__filesystem__read_file");
        assert_eq!(
            split_tool(&full),
            Some(("filesystem".to_string(), "read_file".to_string()))
        );
        assert_eq!(split_tool("read_file"), None);
        assert_eq!(split_tool("mcp__a__"), None);
    }

    #[test]
    fn id_and_command_are_validated() {
        assert!(valid_id("file-system").is_ok());
        assert!(valid_id("Bad").is_err());
        assert!(valid_id("").is_err());
        assert!(valid_command("node").is_ok());
        assert!(valid_command("  ").is_err());
    }

    #[test]
    fn registry_round_trip_keeps_tools_sorted_by_id() {
        let root = tmp("mcp-registry");
        let server = McpServer {
            id: "zeta".into(),
            name: "Zeta".into(),
            command: "node".into(),
            args: vec!["server.js".into()],
            env: vec!["TOKEN=x".into()],
            tools: vec![McpTool {
                server: "zeta".into(),
                name: "ping".into(),
                description: "проверить связь".into(),
                schema: json!({"type": "object", "properties": {}}),
            }],
        };
        upsert_server(&root, server).unwrap();
        upsert_server(
            &root,
            McpServer {
                id: "alpha".into(),
                name: "Alpha".into(),
                command: "npx".into(),
                args: vec![
                    "-y".into(),
                    "@modelcontextprotocol/server-filesystem".into(),
                ],
                env: Vec::new(),
                tools: Vec::new(),
            },
        )
        .unwrap();
        let loaded = load_servers(&root).unwrap();
        assert_eq!(
            loaded.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            // agent-desktop вшит в ядро и подмешивается к любому реестру
            vec!["agent-desktop", "alpha", "zeta"]
        );
        assert!(delete_server(&root, "zeta").unwrap());
        assert!(!delete_server(&root, "нет-такого").unwrap());
        let after = load_servers(&root).unwrap();
        let ids: Vec<&str> = after.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["agent-desktop", "alpha"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn tool_row_maps_input_schema() {
        // Tool приходит от rmcp: собираем его из JSON, как это делает транспорт
        let raw = json!({"name": "read_file", "description": "прочитать", "inputSchema": {
            "type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]
        }});
        let tool = serde_json::from_value::<Tool>(raw).unwrap();
        let row = tool_row("fs", &tool);
        assert_eq!(row.server, "fs");
        assert_eq!(row.name, "read_file");
        assert_eq!(row.description, "прочитать");
        assert_eq!(row.schema["required"].as_array().unwrap().len(), 1);
        // без схемы — пустой объект, не null
        let bare = serde_json::from_value::<Tool>(
            json!({"name": "ping", "inputSchema": {"type": "object"}}),
        )
        .unwrap();
        let bare_row = tool_row("fs", &bare);
        assert_eq!(bare_row.schema["type"].as_str(), Some("object"));
        assert_eq!(bare_row.description, "");
    }

    #[test]
    fn arguments_must_be_an_object() {
        assert_eq!(
            to_object(&json!({"path": "a.txt"}))
                .get("path")
                .unwrap()
                .as_str(),
            Some("a.txt")
        );
        // не объект → пустые аргументы, не panic
        assert!(to_object(&json!("строка")).is_empty());
        assert!(to_object(&json!(null)).is_empty());
    }

    #[test]
    fn call_result_is_readable() {
        let ok = json!({"content": [
            {"type": "text", "text": "привет"},
            {"type": "image", "mimeType": "image/png"},
            {"type": "text", "text": "мир"}
        ]});
        assert_eq!(result_text(&ok), "привет\nмир");
        let failed = json!({"content": [{"type": "text", "text": "нет файла"}], "isError": true});
        assert_eq!(result_text(&failed), "ERROR: нет файла");
        // структура без text-блока — сериализуем как есть
        let structured = json!({"structuredContent": {"rows": 2}});
        assert!(result_text(&structured).contains("rows"));
    }

    #[test]
    fn only_profile_servers_enter_the_context() {
        let server = McpServer {
            id: "fs".into(),
            name: "Файлы".into(),
            command: "node".into(),
            args: Vec::new(),
            env: Vec::new(),
            tools: vec![McpTool {
                server: "fs".into(),
                name: "read_file".into(),
                description: "прочитать".into(),
                schema: json!({"type": "object", "properties": {}}),
            }],
        };
        let other = McpServer {
            id: "maps".into(),
            name: "Карты".into(),
            command: "node".into(),
            args: Vec::new(),
            env: Vec::new(),
            tools: vec![McpTool {
                server: "maps".into(),
                name: "geocode".into(),
                description: "адрес → координаты".into(),
                schema: json!({"type": "object", "properties": {}}),
            }],
        };
        let all = vec![server.clone(), other.clone()];
        // профиль без MCP: ничего
        assert_eq!(enabled_servers(&all, &[]).len(), 0);
        let only_fs = enabled_servers(&all, &["fs".to_string()]);
        assert_eq!(only_fs.len(), 1);
        let joined = merged(
            &json!([{"type": "function", "function": {"name": "read_file"}}]),
            &only_fs,
        );
        let names = joined
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["read_file", "mcp__fs__read_file"]);
        // схема без включённых серверов не растёт
        assert_eq!(merged(&json!([]), &[]).as_array().unwrap().len(), 0);
        assert!(prompt_note(&only_fs).contains("mcp__<id>__<tool>"));
        assert!(prompt_note(&[]).is_empty());
    }

    #[tokio::test]
    async fn live_round_trip_needs_a_real_server() {
        // Без реального процесса rmcp ничего не вернёт: проверяем, что ошибка понятна
        let server = McpServer {
            id: "absent".into(),
            name: "Нет такого".into(),
            command: "definitely-not-a-command-moh".into(),
            args: Vec::new(),
            env: vec!["TOKEN=xxx".into()],
            tools: Vec::new(),
        };
        let err = list_tools(&server).await.unwrap_err();
        let text = format!("{err:#}");
        assert!(
            text.contains("definitely-not-a-command-moh"),
            "текст: {text}"
        );
    }

    #[tokio::test]
    async fn real_server_round_trip_when_asked() {
        // Пропускается без MCP_REAL=1: нужен npm-пакет и сеть.
        if std::env::var("MCP_REAL").is_err() {
            return;
        }
        let dir = tmp("mcp-real");
        std::fs::write(dir.join("note.txt"), "привет mcp").unwrap();
        // если пакет лежит в .mcp-test — берём его, иначе npx
        let local = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".mcp-test/node_modules/@modelcontextprotocol/server-filesystem/dist/index.js");
        let server = if local.exists() {
            McpServer {
                id: "fs".into(),
                name: "Файлы".into(),
                command: "node".into(),
                args: vec![
                    local.to_string_lossy().to_string(),
                    dir.to_string_lossy().to_string(),
                ],
                env: Vec::new(),
                tools: Vec::new(),
            }
        } else {
            McpServer {
                id: "fs".into(),
                name: "Файлы".into(),
                command: "npx".into(),
                args: vec![
                    "-y".into(),
                    "@modelcontextprotocol/server-filesystem".into(),
                    dir.to_string_lossy().to_string(),
                ],
                env: Vec::new(),
                tools: Vec::new(),
            }
        };
        let tools = list_tools(&server).await.unwrap();
        assert!(
            tools.iter().any(|t| t.name == "read_file"),
            "список: {tools:?}"
        );
        let answer = call_tool(&server, "read_file", &json!({"path": "note.txt"}))
            .await
            .unwrap();
        assert!(answer.contains("привет mcp"), "ответ: {answer}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn exec_tool_saves_only_after_a_successful_probe() {
        let root = tmp("mcp-exec");
        // проверка не прошла — записи в реестре нет даже намёка
        let err = exec_tool_with(
            &root,
            &json!({"id": "bad", "command": "definitely-not-a-command-moh"}),
        )
        .await
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("не записан"),
            "текст ошибки: {err:#}"
        );
        assert!(load_servers(&root).unwrap().is_empty());
        // probe=false — записывается без проверки, инструменты пустые
        let text = exec_tool_with(
            &root,
            &json!({"id": "lazy", "command": "node", "probe": false}),
        )
        .await
        .unwrap();
        assert!(text.contains("lazy"));
        let servers = load_servers(&root).unwrap();
        let lazy = servers.iter().find(|s| s.id == "lazy").unwrap();
        assert!(lazy.tools.is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[tokio::test]
    async fn exec_tool_records_demo_server_with_its_tools() {
        // нужен node и демо-сервер репозитория; без них тест пропускается
        let node = resolve_command("node");
        let node_ok = Path::new(&node).exists()
            || std::process::Command::new(&node)
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp-demo/server.mjs");
        if !node_ok || !demo.exists() {
            return;
        }
        let root = tmp("mcp-exec-demo");
        let text = exec_tool_with(
            &root,
            &json!({
                "id": "demo",
                "name": "Демо-сервер",
                "command": "node",
                "args": [demo.to_string_lossy()],
            }),
        )
        .await
        .unwrap();
        assert!(text.contains("mcp__demo__echo"), "ответ: {text}");
        let servers = load_servers(&root).unwrap();
        let demo_srv = servers.iter().find(|s| s.id == "demo").unwrap();
        assert_eq!(demo_srv.tools.len(), 3);
        let listing = list_text_with(&root).unwrap();
        assert!(listing.contains("\"demo\"") && listing.contains("echo"));
        std::fs::remove_dir_all(root).ok();
    }

    /// Этап 2 (redact): `mcp_list` отдаёт модели имена env с маскированными
    /// значениями — полное значение секрета в список не попадает.
    #[test]
    fn list_text_masks_env_values() {
        let root = tmp("mcp-list-mask");
        upsert_server(
            &root,
            McpServer {
                id: "gh".into(),
                name: "GitHub".into(),
                command: "node".into(),
                args: vec!["--token".into(), "supersecret123".into()],
                env: vec!["GITHUB_TOKEN=***".into(), "NODE_ENV=prod".into()],
                tools: vec![],
            },
        )
        .unwrap();
        let listing = list_text_with(&root).unwrap();
        assert!(!listing.contains("supersecret123"), "{listing}");
        assert!(listing.contains("GITHUB_TOKEN=***"), "{listing}");
        // args — отдельные JSON-строки: проверяем имя флага и маску значения
        assert!(
            listing.contains("\"--token\"") && listing.contains("***14 симв."),
            "{listing}"
        );
        // не-секретные значения не тронуты
        assert!(listing.contains("NODE_ENV=prod"), "{listing}");
        assert!(listing.contains("\"gh\""), "{listing}");
        std::fs::remove_dir_all(root).ok();
    }

    /// `mcp_list` с server=<id> — инструменты одного сервера с описаниями и
    /// схемами; чужой id — ошибка со списком доступных серверов.
    #[test]
    fn server_text_returns_tools_with_schemas() {
        let root = tmp("mcp-server-text");
        upsert_server(
            &root,
            McpServer {
                id: "zeta".into(),
                name: "Zeta".into(),
                command: "node".into(),
                args: vec!["server.js".into()],
                env: Vec::new(),
                tools: vec![McpTool {
                    server: "zeta".into(),
                    name: "ping".into(),
                    description: "проверить связь".into(),
                    schema: json!({"type": "object", "properties": {"x": {"type": "string"}}}),
                }],
            },
        )
        .unwrap();
        let text = server_text_with(&root, "zeta").unwrap();
        assert!(text.contains("\"ping\"") && text.contains("проверить связь"));
        assert!(text.contains("\"schema\"") && text.contains("\"x\""), "{text}");
        let err = server_text_with(&root, "нет-такого").unwrap_err().to_string();
        assert!(err.contains("zeta"), "{err}");
        std::fs::remove_dir_all(root).ok();
    }
}
