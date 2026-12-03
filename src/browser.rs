//! Минимальный CDP-клиент для браузера (правая панель + инструмент агента).
//!
//! Что доступно по HTTP-частям CDP (DevTools protocol, порт 9222):
//!   GET  /json/list          — вкладки
//!   PUT  /json/new?url=...   — открыть вкладку
//!   GET  /json/activate/{id} — показать вкладку
//!   GET  /json/close/{id}    — закрыть вкладку
//!
//! Клик по кнопке, ввод в поле и «получить DOM» — это команды CDP, они живут в
//! WebSocket-сессии (`/json/devtoolsPage/...`). Без нового crate (vite/cargo
//! offline, сеть закрыта) полноценную сессию я не поднял: это записано в 31226.md.
//! Снимок окна браузера делаем существующим механизмом xcap (`screenshots::capture`).

use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const DEFAULT_CDP: &str = "http://127.0.0.1:9222";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    /// page | iframe | other
    pub ty: String,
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
}
