//! Минимальный CDP-клиент для браузера (правая панель + инструмент агента).
//!
//! HTTP-часть (порт 9222):
//!   GET  /json/list          — вкладки
//!   PUT  /json/new?url=...   — открыть вкладку
//!   GET  /json/activate/{id} — показать вкладку
//!   GET  /json/close/{id}    — закрыть вкладку
//!
//! Команды страницы (`Page.navigate`, `Runtime.evaluate`, `Input.insertText`) живут в
//! WebSocket-сессии: по HTTP их вызвать нельзя, это и делало панель «огрызком».
//! Crate для WebSocket в офлайн-сборке поставить не могу (сеть cargo закрыта),
//! поэтому здесь минимальный RFC 6455 поверх tokio::net::TcpStream: handshake,
//! текстовые кадры, разбор ответа. Снимок окна — существующим механизмом xcap.

use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub const DEFAULT_CDP: &str = "http://127.0.0.1:9222";
/** handshake + ответ команды: держим коротко, чтобы панель не зависала */
pub const CDP_TIMEOUT_SECS: u64 = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    /// page | iframe | other
    pub ty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageLink {
    pub text: String,
    pub href: String,
}

/** снимок страницы: то, что панель показывает вместо «введите адрес» */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSnapshot {
    pub id: String,
    pub title: String,
    pub url: String,
    pub text: String,
    pub links: Vec<PageLink>,
    /** разметка страницы: панель рендерит её в iframe без JS */
    pub html: String,
    /** html + base href — готовое содержимое iframe */
    pub srcdoc: String,
}

/// srcdoc для iframe: добавляем base, чтобы относительные css/картинки грузились
/// с исходного адреса. Скрипты в панели не выполняются — это рендер разметки.
pub fn build_srcdoc(url: &str, html: &str) -> String {
    let base = format!("<base href=\"{}\">", url.replace('"', "&quot;"));
    if let Some(i) = html.find("<head>") {
        return format!("{}{base}{}", &html[..i + 6], &html[i + 6..]);
    }
    if let Some(i) = html.find("<html") {
        let end = html.find('>').map(|j| j + 1).unwrap_or(i);
        return format!("{}{base}{}", &html[..end], &html[end..]);
    }
    format!("<!doctype html>{base}{html}")
}

pub fn parse_tabs(v: &Value) -> Vec<TabInfo> {
    let list = match v.as_array() {
        Some(a) => a,
        None => return Vec::new(),
    };
    list.iter()
        .map(|t| TabInfo {
            id: t.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
            title: t
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("(без заголовка)")
                .to_string(),
            url: t.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
            ty: t.get("type").and_then(Value::as_str).unwrap_or("other").to_string(),
        })
        .collect()
}

pub fn parse_page(id: &str, raw: &str) -> Result<PageSnapshot> {
    let v: Value = serde_json::from_str(raw).map_err(|e| anyhow!("страница вернула не JSON: {e}"))?;
    let links = v
        .get("links")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|l| PageLink {
                    text: l.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
                    href: l.get("href").and_then(Value::as_str).unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    let html = v.get("html").and_then(Value::as_str).unwrap_or("").to_string();
    let url = v.get("url").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(PageSnapshot {
        id: id.to_string(),
        title: v.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
        url: url.clone(),
        text: v.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
        links,
        srcdoc: build_srcdoc(&url, &html),
        html,
    })
}

/* ── разбор CDP url и кадры WebSocket (чистые функции — их видно в тестах) ── */

pub fn parse_host(base: &str) -> Result<(String, u16)> {
    let s = base.trim();
    let rest = match s.strip_prefix("http://").or_else(|| s.strip_prefix("https://")) {
        Some(r) => r,
        None if s.contains("://") => return Err(anyhow!("CDP url без http://: {base}")),
        None => s,
    };
    let hostport = rest.split('/').next().unwrap_or(rest);
    if hostport.is_empty() {
        return Err(anyhow!("CDP url пустой: {base}"));
    }
    match hostport.split_once(':') {
        Some((h, p)) => Ok((
            h.to_string(),
            p.parse::<u16>().map_err(|_| anyhow!("порт в CDP url: {base}"))?,
        )),
        None => Ok((hostport.to_string(), 9222)),
    }
}

pub fn ws_path(id: &str) -> String {
    format!("/devtools/page/{id}")
}

pub fn handshake_request(host: &str, path: &str, key: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
}

pub fn is_upgrade(response: &str) -> bool {
    response
        .lines()
        .next()
        .map(|l| l.to_uppercase().contains(" 101"))
        .unwrap_or(false)
}

/// 16 байт для Sec-WebSocket-Key: рандомный crate не тянем, берём время + счётчик
pub fn ws_key() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut b = [0u8; 16];
    for i in 0..16 {
        b[i] = ((nanos >> ((i % 8) * 8)) as u8) ^ (counter as u8) ^ (i as u8 * 7 + 3);
    }
    B64.encode(b)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/** текстовый кадр клиента: всегда маскируется (RFC 6455 §5.1) */
pub fn encode_text_frame(payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = vec![0x81]; // FIN + text
    if payload.len() < 126 {
        out.push(0x80 | payload.len() as u8);
    } else if payload.len() < 65536 {
        out.push(0x80 | 126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (i, b) in payload.iter().enumerate() {
        out.push(b ^ mask[i % 4]);
    }
    out
}

/** один кадр из буфера: (кадр, сколько байт потребно); частичный буфер → None */
pub fn decode_frame(buf: &[u8]) -> Option<(Frame, usize)> {
    if buf.len() < 2 {
        return None;
    }
    let opcode = buf[0] & 0x0F;
    let masked = (buf[1] & 0x80) != 0;
    let mut len = (buf[1] & 0x7F) as usize;
    let mut pos = 2;
    if len == 126 {
        if buf.len() < pos + 2 {
            return None;
        }
        len = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
        pos += 2;
    } else if len == 127 {
        if buf.len() < pos + 8 {
            return None;
        }
        len = u64::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3], buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize;
        pos += 8;
    }
    let mut mask = [0u8; 4];
    if masked {
        if buf.len() < pos + 4 {
            return None;
        }
        mask = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        pos += 4;
    }
    if buf.len() < pos + len {
        return None;
    }
    let mut payload = Vec::with_capacity(len);
    for i in 0..len {
        let b = buf[pos + i];
        payload.push(if masked { b ^ mask[i % 4] } else { b });
    }
    Some((Frame { opcode, payload }, pos + len))
}

/* ── сеть ── */

fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| anyhow!("не собрал http-клиент: {e}"))
}

pub async fn tabs(base: &str) -> Result<Vec<TabInfo>> {
    let res = client()?
        .get(format!("{}/json/list", base.trim_end_matches('/')))
        .send()
        .await
        .map_err(|e| anyhow!("CDP {base}: {e} (браузер запущен с --remote-debugging-port=9222?)"))?;
    if !res.status().is_success() {
        return Err(anyhow!("CDP вернул {}", res.status()));
    }
    Ok(parse_tabs(&res.json::<Value>().await?))
}

pub async fn open(base: &str, url: &str) -> Result<TabInfo> {
    let encoded = urlencoding(url);
    let res = client()?
        .put(format!("{}/json/new?url={}", base.trim_end_matches('/'), encoded))
        .send()
        .await
        .map_err(|e| anyhow!("CDP {base}: {e}"))?;
    if !res.status().is_success() {
        return Err(anyhow!("CDP /json/new вернул {}", res.status()));
    }
    let v = res.json::<Value>().await?;
    Ok(TabInfo {
        id: v.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
        title: v.get("title").and_then(Value::as_str).unwrap_or(url).to_string(),
        url: v.get("url").and_then(Value::as_str).unwrap_or(url).to_string(),
        ty: "page".into(),
    })
}

pub async fn call(base: &str, path: &str) -> Result<bool> {
    let res = client()?
        .get(format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/')))
        .send()
        .await
        .map_err(|e| anyhow!("CDP {base}: {e}"))?;
    Ok(res.status().is_success())
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn read_handshake(stream: &mut TcpStream) -> Result<String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 1024];
    let deadline = Duration::from_secs(CDP_TIMEOUT_SECS);
    loop {
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        let n = timeout(deadline, stream.read(&mut chunk))
            .await
            .map_err(|_| anyhow!("CDP WebSocket: handshake не дождался ответа"))?
            .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 16_384 {
            return Err(anyhow!("CDP WebSocket: ответ handshake слишком большой"));
        }
    }
    Ok(String::from_utf8_lossy(&buf).to_string())
}

async fn read_frame(stream: &mut TcpStream) -> Result<Frame> {
    let deadline = Duration::from_secs(CDP_TIMEOUT_SECS);
    let mut head = [0u8; 2];
    timeout(deadline, stream.read_exact(&mut head))
        .await
        .map_err(|_| anyhow!("CDP WebSocket: кадр не пришёл"))?
        .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
    let opcode = head[0] & 0x0F;
    let masked = (head[1] & 0x80) != 0;
    let mut len = (head[1] & 0x7F) as usize;
    if len == 126 {
        let mut b = [0u8; 2];
        timeout(deadline, stream.read_exact(&mut b))
            .await
            .map_err(|_| anyhow!("CDP WebSocket: длина кадра"))?
            .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
        len = u16::from_be_bytes(b) as usize;
    } else if len == 127 {
        let mut b = [0u8; 8];
        timeout(deadline, stream.read_exact(&mut b))
            .await
            .map_err(|_| anyhow!("CDP WebSocket: длина кадра"))?
            .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
        len = u64::from_be_bytes(b) as usize;
    }
    if len > 1_000_000 {
        return Err(anyhow!("CDP WebSocket: кадр слишком большой ({len})"));
    }
    let mut mask = [0u8; 4];
    if masked {
        timeout(deadline, stream.read_exact(&mut mask))
            .await
            .map_err(|_| anyhow!("CDP WebSocket: маска кадра"))?
            .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
    }
    let mut payload = vec![0u8; len];
    if len > 0 {
        timeout(deadline, stream.read_exact(&mut payload))
            .await
            .map_err(|_| anyhow!("CDP WebSocket: тело кадра"))?
            .map_err(|e| anyhow!("CDP WebSocket: {e}"))?;
    }
    if masked {
        for i in 0..len {
            payload[i] ^= mask[i % 4];
        }
    }
    Ok(Frame { opcode, payload })
}

/// Один вызов CDP-команды: handshake → JSON-кадр → ждём ответ с тем же id.
pub async fn rpc(base: &str, tab: &str, method: &str, params: Value) -> Result<Value> {
    let (host, port) = parse_host(base)?;
    let deadline = Duration::from_secs(CDP_TIMEOUT_SECS);
    let key = ws_key();
    let mut stream = match timeout(deadline, TcpStream::connect((host.as_str(), port))).await {
        Err(_) => return Err(anyhow!("CDP {base}: не подключился (таймаут {CDP_TIMEOUT_SECS} с)")),
        Ok(Err(e)) => {
            return Err(anyhow!(
                "CDP {base}: не подключился ({e}; браузер с --remote-debugging-port=9222?)"
            ))
        }
        Ok(Ok(s)) => s,
    };

    let req = handshake_request(&host, &ws_path(tab), &key);
    timeout(deadline, stream.write_all(req.as_bytes()))
        .await
        .map_err(|_| anyhow!("CDP {base}: handshake не отправился"))?
        .map_err(|e| anyhow!("CDP {base}: {e}"))?;

    let resp = read_handshake(&mut stream).await?;
    if !is_upgrade(&resp) {
        return Err(anyhow!(
            "CDP WebSocket: не 101 ({})",
            resp.lines().next().unwrap_or("пустой ответ")
        ));
    }

    let id = 1u64;
    let msg = json!({ "id": id, "method": method, "params": params });
    let body = serde_json::to_string(&msg)?;
    let mask = [key.as_bytes()[0], key.as_bytes()[1], key.as_bytes()[2], key.as_bytes()[3]];
    timeout(deadline, stream.write_all(&encode_text_frame(body.as_bytes(), mask)))
        .await
        .map_err(|_| anyhow!("CDP {base}: команда не отправилась"))?
        .map_err(|e| anyhow!("CDP {base}: {e}"))?;

    loop {
        let frame = read_frame(&mut stream).await?;
        if frame.opcode != 0x1 {
            continue; // ping/pong/close
        }
        let v: Value = match serde_json::from_slice(&frame.payload) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if v.get("id").and_then(Value::as_u64) != Some(id) {
            continue; // события domains
        }
        if let Some(err) = v.get("error") {
            return Err(anyhow!(
                "CDP {method}: {}",
                err.get("message").and_then(Value::as_str).unwrap_or("ошибка")
            ));
        }
        return Ok(v.get("result").cloned().unwrap_or(Value::Null));
    }
}

/// Выражение, которое отдаёт страницу одним JSON: заголовок, текст, ссылки и разметка.
/// Разметку режет до 30k символов: панель рендерит её как есть, много не нужно.
pub const PAGE_EXPR: &str = "JSON.stringify({title: document.title, url: location.href, \
    text: (document.body ? document.body.innerText : '').slice(0, 4000), \
    links: Array.from(document.querySelectorAll('a[href]')).slice(0, 40) \
      .map(a => ({text: (a.innerText || '').slice(0, 80), href: a.href})), \
    html: (document.documentElement ? document.documentElement.outerHTML : '').slice(0, 30000)})";

pub async fn eval_string(base: &str, tab: &str, expression: &str) -> Result<String> {
    let r = rpc(base, tab, "Runtime.evaluate", json!({"expression": expression, "returnByValue": true})).await?;
    let value = r.get("result").cloned().unwrap_or(Value::Null);
    if let Some(s) = value.as_str() {
        return Ok(s.to_string());
    }
    if value.is_null() {
        return Err(anyhow!("evaluate не вернул значение"));
    }
    Ok(value.to_string())
}

pub async fn read_page(base: &str, tab: &str) -> Result<PageSnapshot> {
    let raw = eval_string(base, tab, PAGE_EXPR).await?;
    parse_page(tab, &raw)
}

pub async fn navigate(base: &str, tab: &str, url: &str) -> Result<bool> {
    rpc(base, tab, "Page.navigate", json!({"url": url})).await?;
    Ok(true)
}

/// PNG как data: URL для показа в панели (base64 без префикса `data:` умеет read_image,
/// здесь собираем строку целиком, чтобы UI не читал файл с диска)
pub fn png_data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", B64.encode(bytes))
}

/// Снимок окна браузера — существующим механизмом снимков (xcap).
pub fn screenshot(dir: &Path, prefix: &str, title: &str) -> Result<crate::screenshots::Shot> {
    crate::screenshots::capture(
        dir,
        prefix,
        &crate::screenshots::ShotRequest {
            target: "window".into(),
            title: Some(title.to_string()),
            pid: None,
            monitor: None,
            label: Some("browser".into()),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_is_the_debug_port() {
        assert_eq!(DEFAULT_CDP, "http://127.0.0.1:9222");
    }

    #[test]
    fn tab_list_is_parsed_defensively() {
        let v = serde_json::json!([
            {"id": "A1", "title": "Главная", "url": "https://example.com", "type": "page"},
            {"id": "B2", "type": "iframe"}
        ]);
        let tabs = parse_tabs(&v);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].title, "Главная");
        assert_eq!(tabs[0].ty, "page");
        assert_eq!(tabs[1].title, "(без заголовка)", "пустой заголовок не роня разбор");
        assert_eq!(tabs[1].ty, "iframe");
    }

    #[test]
    fn non_array_answer_is_empty_not_a_crash() {
        assert!(parse_tabs(&serde_json::json!({"error": "no tabs"})).is_empty());
    }

    #[test]
    fn url_is_encoded_for_the_query() {
        assert_eq!(
            urlencoding("https://example.com/a b?x=1"),
            "https%3A%2F%2Fexample.com%2Fa%20b%3Fx%3D1"
        );
    }

    #[test]
    fn cdp_url_gives_host_and_port() {
        assert_eq!(parse_host("http://127.0.0.1:9222").unwrap(), ("127.0.0.1".to_string(), 9222));
        assert_eq!(parse_host("http://localhost:9333/").unwrap(), ("localhost".to_string(), 9333));
        assert_eq!(parse_host("127.0.0.1").unwrap(), ("127.0.0.1".to_string(), 9222));
        assert!(parse_host("ftp://x").is_err());
    }

    #[test]
    fn handshake_and_path_look_like_rfc6455() {
        assert_eq!(ws_path("A1"), "/devtools/page/A1");
        let req = handshake_request("127.0.0.1:9222", "/devtools/page/A1", "KEY");
        assert!(req.starts_with("GET /devtools/page/A1 HTTP/1.1\r\n"));
        assert!(req.contains("Sec-WebSocket-Key: KEY"));
        assert!(req.contains("Sec-WebSocket-Version: 13"));
        assert!(req.ends_with("\r\n\r\n"));
        assert!(is_upgrade("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n"));
        assert!(!is_upgrade("HTTP/1.1 404 Not Found\r\n\r\n"));
    }

    #[test]
    fn key_is_sixteen_random_bytes_base64() {
        let key = ws_key();
        let decoded = B64.decode(&key).unwrap();
        assert_eq!(decoded.len(), 16);
        assert_ne!(key, ws_key(), "key не должен повторяться");
    }

    #[test]
    fn frame_round_trips_short_and_extended() {
        let body = r#"{"id":1,"method":"Runtime.evaluate","params":{"expression":"1+1"}}"#;
        let mask = [1u8, 2, 3, 4];
        let wire = encode_text_frame(body.as_bytes(), mask);
        let (frame, used) = decode_frame(&wire).unwrap();
        assert_eq!(used, wire.len());
        assert_eq!(frame.opcode, 0x1);
        assert_eq!(String::from_utf8_lossy(&frame.payload), body);

        let long = "x".repeat(300);
        let wire2 = encode_text_frame(long.as_bytes(), mask);
        let (frame2, used2) = decode_frame(&wire2).unwrap();
        assert_eq!(used2, wire2.len());
        assert_eq!(frame2.payload.len(), 300);
    }

    #[test]
    fn partial_buffer_is_not_a_crash() {
        assert!(decode_frame(&[0x81]).is_none());
        assert!(decode_frame(&[0x81, 126, 0x00]).is_none());
    }

    #[test]
    fn page_json_is_parsed_defensively() {
        let raw = r#"{"title":"Тест","url":"https://example.com","text":"привет","links":[{"text":"дальше","href":"https://example.com/a"}],"html":"<html><head><title>Тест</title></head><body><p>привет</p></body></html>"}"#;
        let page = parse_page("A1", raw).unwrap();
        assert_eq!(page.title, "Тест");
        assert_eq!(page.links.len(), 1);
        assert_eq!(page.links[0].href, "https://example.com/a");
        assert!(page.html.contains("<p>привет</p>"), "разметка должна дойти до панели");
        // панель вставляет base перед контентом, чтобы относительные ресурсы грузились
        assert!(page.srcdoc.contains("<base href=\"https://example.com\">"));
        // пустой/битый ответ: не падает, просто пусто
        let empty = parse_page("A1", "{}").unwrap();
        assert!(empty.text.is_empty());
        assert!(empty.links.is_empty());
        assert!(empty.html.is_empty());
        assert!(parse_page("A1", "не json").is_err());
    }
}
