//! Поиск в сети и загрузка страниц: адаптация плагина dsh-free-search для DSH.
//! Перенесена суть, а не копия: только keyless-движки (DuckDuckGo, Bing, Mojeek,
//! SearXNG), цепочка с fallback при отказе и лимиты из настроек GUI. Без API-ключей,
//! MCP-сервера и роутинга по intent — они плагину не нужны, ядру слишком.
//!
//! Инструменты `web_search` / `web_fetch` регистрируются в tools.rs как обычные:
//! профили получают их через `all_names()` и фильтр `allowed_tools` как все прочие.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Доступные движки поиска: порядок в цепочке — из `WebSettings.engines`.
pub const ENGINES: [&str; 4] = ["duckduckgo", "bing", "mojeek", "searxng"];

/// Настройки поиска: секция «Поиск в сети» в GUI (`.moh/gui/settings.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSettings {
    /// Главный выключатель: выключено — инструменты отвечают, что поиск выключен.
    pub enabled: bool,
    /// Приоритет движков; при отказе или пустой выдаче идём следующим.
    pub engines: Vec<String>,
    /// URL инстанса SearXNG (нужен движку «searxng»).
    pub searxng_url: String,
    pub timeout_s: u64,
    /// Потолок числа результатов web_search.
    pub max_results: usize,
    /// Потолок символов текста для web_fetch.
    pub fetch_max_chars: usize,
    /// Домены, которые web_fetch отвергает и которые вычёркиваются из выдачи.
    pub blocked_domains: Vec<String>,
    /// Разрешить локальные/приватные адреса в web_fetch (по умолчанию нет: SSRF).
    pub allow_private: bool,
}

impl Default for WebSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            engines: ENGINES.iter().map(|e| e.to_string()).collect(),
            searxng_url: String::new(),
            timeout_s: 15,
            max_results: 5,
            fetch_max_chars: 20_000,
            blocked_domains: Vec::new(),
            allow_private: false,
        }
    }
}

/// Один результат поиска.
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

fn client(s: &WebSettings) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/126.0 Safari/537.36",
        )
        .timeout(Duration::from_secs(s.timeout_s.clamp(3, 120)))
        .build()?)
}

/// Поиск по цепочке движков: конкретный (если задан) или весь приоритет из настроек.
pub async fn search(
    s: &WebSettings,
    query: &str,
    engine: Option<&str>,
    count: Option<usize>,
) -> Result<String> {
    if !s.enabled {
        return Ok("поиск в сети выключен в настройках (Настройки → Поиск в сети)".to_string());
    }
    if query.trim().is_empty() {
        return Err(anyhow!("query пуст — что искать?"));
    }
    let n = count.unwrap_or(s.max_results).clamp(1, 20);
    let chain: Vec<String> = match engine {
        Some(e) if ENGINES.contains(&e) => vec![e.to_string()],
        Some(e) => {
            return Err(anyhow!(
                "неизвестный движок: {e} (доступны: {})",
                ENGINES.join(", ")
            ))
        }
        None => s
            .engines
            .iter()
            .filter(|e| ENGINES.contains(&e.as_str()))
            .cloned()
            .collect(),
    };
    if chain.is_empty() {
        return Err(anyhow!("движки не включены: Настройки → Поиск в сети"));
    }
    let cl = client(s)?;
    let mut notes: Vec<String> = Vec::new();
    for e in &chain {
        match search_engine(&cl, s, e, query, n).await {
            Ok(hits) if !hits.is_empty() => {
                let mut out = format!("движок: {e}, результатов: {}\n", hits.len());
                for (i, h) in hits.iter().enumerate() {
                    out.push_str(&format!("{}. {}\n   {}\n", i + 1, h.title, h.url));
                    if !h.snippet.is_empty() {
                        out.push_str(&format!("   {}\n", h.snippet));
                    }
                }
                if !notes.is_empty() {
                    out.push_str(&format!("пропущено: {}\n", notes.join("; ")));
                }
                return Ok(out);
            }
            Ok(_) => notes.push(format!("{e}: пусто")),
            Err(err) => notes.push(format!("{e}: {err}")),
        }
    }
    Err(anyhow!(
        "ни один движок не выдал результаты: {}",
        notes.join("; ")
    ))
}

async fn search_engine(
    cl: &reqwest::Client,
    s: &WebSettings,
    engine: &str,
    query: &str,
    n: usize,
) -> Result<Vec<Hit>> {
    match engine {
        "duckduckgo" => {
            let url = format!("https://html.duckduckgo.com/html/?q={}", urlencode(query));
            let html = get_text(cl, &url).await?;
            Ok(parse_ddg(&html, s, n))
        }
        "bing" => {
            let url = format!("https://www.bing.com/search?q={}", urlencode(query));
            let html = get_text(cl, &url).await?;
            let hits = parse_bing(&html, s, n);
            if hits.is_empty() {
                Ok(generic_anchors(&html, s, n, "bing.com"))
            } else {
                Ok(hits)
            }
        }
        "mojeek" => {
            let url = format!("https://www.mojeek.com/search?q={}", urlencode(query));
            let html = get_text(cl, &url).await?;
            let hits = parse_anchors_with_class(&html, "ob", s, n);
            if hits.is_empty() {
                Ok(generic_anchors(&html, s, n, "mojeek.com"))
            } else {
                Ok(hits)
            }
        }
        "searxng" => {
            let base = s.searxng_url.trim().trim_end_matches('/');
            if base.is_empty() {
                return Err(anyhow!("SearXNG: не указан URL инстанса"));
            }
            let url = format!("{base}/search?q={}", urlencode(query));
            let html = get_text(cl, &url).await?;
            // разметка SearXNG у инстансов различается — берём внешние ссылки страницы
            let host = host_of(base).unwrap_or_default();
            Ok(generic_anchors(&html, s, n, &host))
        }
        other => Err(anyhow!("неизвестный движок {other}")),
    }
}

async fn get_text(cl: &reqwest::Client, url: &str) -> Result<String> {
    let resp = cl
        .get(url)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(anyhow!("HTTP {status} для {url}"));
    }
    let bytes = resp.bytes().await?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

/// DuckDuckGo html-версия: ссылки-редиректы `//duckduckgo.com/l/?uddg=<encoded>`.
fn parse_ddg(html: &str, s: &WebSettings, n: usize) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut rest = html;
    while hits.len() < n {
        let Some(pos) = rest.find("class=\"result__a\"") else {
            break;
        };
        rest = &rest[pos..];
        let Some(href_pos) = rest.find("href=\"") else {
            break;
        };
        let Some(hend) = rest[href_pos + 6..].find('"') else {
            break;
        };
        let href = &rest[href_pos + 6..href_pos + 6 + hend];
        rest = &rest[href_pos + 6 + hend..];
        let url = ddg_target(href);
        let Some(topen) = rest.find('>') else { break };
        let Some(tclose) = rest[topen..].find("</a>") else {
            break;
        };
        let title = strip_tags(&rest[topen + 1..topen + tclose]);
        rest = &rest[topen + tclose..];
        // сниппет: следующий result__snippet до закрытия своего div
        let mut snippet = String::new();
        if let Some(sp) = rest.find("class=\"result__snippet\"") {
            if sp < 800 {
                let seg = &rest[sp..];
                let cut = seg.find("</div>").unwrap_or(seg.len().min(600));
                snippet = strip_tags(&seg[seg.find('>').map(|i| i + 1).unwrap_or(0)..cut]);
            }
        }
        if is_usable(s, &url, &title) {
            hits.push(Hit {
                title,
                url,
                snippet: snippet.trim().to_string(),
            });
        }
    }
    hits
}

/// Куда ведёт редирект DDG: параметр uddg (percent-encoded) или сам href.
fn ddg_target(href: &str) -> String {
    if let Some((_, q)) = href.split_once("uddg=") {
        let enc = q.split('&').next().unwrap_or("");
        let decoded = percent_decode(enc);
        if decoded.starts_with("http") {
            return decoded;
        }
    }
    if href.starts_with("//") {
        return format!("https:{href}");
    }
    href.to_string()
}

/// Bing: выдача в `<li class="b_algo">` с заголовком в `<h2><a href=...>`.
fn parse_bing(html: &str, s: &WebSettings, n: usize) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut rest = html;
    while hits.len() < n {
        let Some(h2) = rest.find("<h2") else { break };
        rest = &rest[h2..];
        let Some(href_pos) = rest.find("href=\"") else {
            break;
        };
        let Some(hend) = rest[href_pos + 6..].find('"') else {
            break;
        };
        let url = rest[href_pos + 6..href_pos + 6 + hend].to_string();
        rest = &rest[href_pos + 6 + hend..];
        let Some(topen) = rest.find('>') else { break };
        let Some(tclose) = rest[topen..].find("</a>") else {
            break;
        };
        let title = strip_tags(&rest[topen + 1..topen + tclose]);
        rest = &rest[topen + tclose..];
        let mut snippet = String::new();
        if let Some(pp) = rest.find("<p") {
            if pp < 1200 {
                let seg = &rest[pp..];
                let gt = seg.find('>').map(|i| i + 1).unwrap_or(0);
                let cut = seg[gt..].find("</p>").map(|i| gt + i).unwrap_or(seg.len());
                snippet = strip_tags(&seg[gt..cut]);
            }
        }
        if is_usable(s, &url, &title) {
            hits.push(Hit {
                title,
                url,
                snippet: snippet.trim().to_string(),
            });
        }
    }
    hits
}

/// Якоря с конкретным классом (Mojeek: `class="ob"`).
fn parse_anchors_with_class(html: &str, class: &str, s: &WebSettings, n: usize) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut rest = html;
    while hits.len() < n {
        let marker = format!("class=\"{class}\"");
        let Some(pos) = rest.find(&marker) else { break };
        rest = &rest[pos..];
        let Some(href_pos) = rest.find("href=\"") else {
            break;
        };
        let Some(hend) = rest[href_pos + 6..].find('"') else {
            break;
        };
        let url = rest[href_pos + 6..href_pos + 6 + hend].to_string();
        rest = &rest[href_pos + 6 + hend..];
        let Some(topen) = rest.find('>') else { break };
        let Some(tclose) = rest[topen..].find("</a>") else {
            break;
        };
        let title = strip_tags(&rest[topen + 1..topen + tclose]);
        rest = &rest[topen + tclose..];
        if is_usable(s, &url, &title) {
            hits.push(Hit {
                title,
                url,
                snippet: String::new(),
            });
        }
    }
    hits
}

/// Запасной разбор: все внешние якоря страницы без внутренних ссылок движка
/// и забаненных доменов. Для SearXNG и как последний шанс у остальных.
fn generic_anchors(html: &str, s: &WebSettings, n: usize, skip_host: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut rest = html;
    while hits.len() < n {
        let Some(pos) = rest.find("<a ") else { break };
        let tag = &rest[pos..];
        let Some(topen) = tag.find('>') else { break };
        let head = &tag[..topen];
        let Some(hstart_rel) = head.find("href=\"") else {
            rest = &tag[topen..];
            continue;
        };
        let hstart = hstart_rel + 6;
        let Some(hend_rel) = head[hstart..].find('"') else {
            rest = &tag[topen..];
            continue;
        };
        let href = &head[hstart..hstart + hend_rel];
        let Some(tclose_rel) = tag[topen..].find("</a>") else {
            rest = &tag[topen..];
            continue;
        };
        rest = &tag[topen + tclose_rel..];
        let url = if href.starts_with("//") {
            format!("https:{href}")
        } else if href.starts_with("http://") || href.starts_with("https://") {
            href.to_string()
        } else {
            continue;
        };
        let title = strip_tags(&tag[topen + 1..topen + tclose_rel]);
        let Some(host) = host_of(&url) else {
            continue;
        };
        if !skip_host.is_empty() && (host == skip_host || host.ends_with(&format!(".{skip_host}")))
        {
            continue;
        }
        if is_blocked(&host, &s.blocked_domains) {
            continue;
        }
        if seen.contains(&url) {
            continue;
        }
        seen.push(url.clone());
        hits.push(Hit {
            title: if title.is_empty() { url.clone() } else { title },
            url,
            snippet: String::new(),
        });
    }
    hits
}

/// Годен ли результат: внешний http-ссылка, не забанен, осмысленный заголовок.
fn is_usable(s: &WebSettings, url: &str, title: &str) -> bool {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return false;
    }
    let Some(host) = host_of(url) else {
        return false;
    };
    if is_blocked(&host, &s.blocked_domains) {
        return false;
    }
    title.trim().len() >= 2
}

/// Загрузка страницы: текст без script/style/тегов, с потолком символов.
pub async fn fetch(s: &WebSettings, url: &str, max_chars: Option<usize>) -> Result<String> {
    if !s.enabled {
        return Ok("поиск в сети выключен в настройках (Настройки → Поиск в сети)".to_string());
    }
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(anyhow!("web_fetch принимает только http/https"));
    }
    let host = host_of(url).ok_or_else(|| anyhow!("не разобрать хост: {url}"))?;
    if is_blocked(&host, &s.blocked_domains) {
        return Err(anyhow!("домен {host} в блок-листе настроек"));
    }
    if !s.allow_private && is_private(&host) {
        return Err(anyhow!(
            "хост {host} локальный/приватный: включи allow_private в настройках, если так надо"
        ));
    }
    let cap = max_chars.unwrap_or(s.fetch_max_chars).clamp(500, 200_000);
    let cl = client(s)?;
    let resp = cl
        .get(url)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?;
    let status = resp.status();
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = resp.bytes().await?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(anyhow!("страница больше 8 MiB — не тяну"));
    }
    let text = html_to_text(&String::from_utf8_lossy(&bytes));
    let mut out = format!("status: {status}\ncontent-type: {ctype}\nurl: {url}\n\n");
    let total = text.chars().count();
    if total > cap {
        out.push_str(&text.chars().take(cap).collect::<String>());
        out.push_str(&format!("\n\n…[обрезано по {cap} симв., всего {total}]"));
    } else {
        out.push_str(&text);
    }
    Ok(out)
}

/// Текст страницы: вырезаем script/style/noscript/комментарии, теги, сжимаем пробелы.
pub fn html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript", "head", "svg"] {
        s = remove_block(&s, tag);
    }
    s = remove_comments(&s);
    let stripped = strip_tags(&s);
    stripped
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Вырезать блок `<tag …>…</tag>` (несколько вхождений).
fn remove_block(s: &str, tag: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let open = format!("<{tag}");
        let Some(start) = rest.find(&open) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let close = format!("</{tag}>");
        match rest[start..].find(&close) {
            Some(end) => rest = &rest[start + end + close.len()..],
            None => break,
        }
    }
    out
}

fn remove_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let Some(start) = rest.find("<!--") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => break,
        }
    }
    out
}

/// Снять HTML-теги, раскусить базовые сущности, схлопнуть пробелы в строке.
pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_skip = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                depth_skip = true;
            }
            '>' if depth_skip => {
                depth_skip = false;
            }
            _ if depth_skip => {}
            '&' => {
                // сущности: &amp; &lt; &gt; &quot; &#39; &nbsp; — иначе ампирсант как есть
                let rest: String = chars.clone().take(6).collect();
                let (ch, len) = if rest.starts_with("amp;") {
                    ('&', 4)
                } else if rest.starts_with("lt;") {
                    ('<', 3)
                } else if rest.starts_with("gt;") {
                    ('>', 3)
                } else if rest.starts_with("quot;") {
                    ('"', 5)
                } else if rest.starts_with("#39;") || rest.starts_with("#34;") {
                    ('\'', 4)
                } else if rest.starts_with("nbsp;") {
                    (' ', 5)
                } else {
                    ('&', 0)
                };
                out.push(ch);
                for _ in 0..len {
                    chars.next();
                }
            }
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Хост из URL: scheme://host[:port][/…].
pub fn host_of(url: &str) -> Option<String> {
    let after = url.split_once("://")?.1;
    let hostport = after.split(['/', '?', '#']).next()?;
    let host = hostport
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(hostport);
    if host.is_empty() {
        None
    } else {
        Some(host.to_lowercase())
    }
}

/// Забанен ли хост: точное совпадение или поддомен забаненного домена.
pub fn is_blocked(host: &str, blocked: &[String]) -> bool {
    blocked.iter().any(|b| {
        let b = b.trim().trim_start_matches('.').to_lowercase();
        !b.is_empty() && (host == b || host.ends_with(&format!(".{b}")))
    })
}

/// Локальные/приватные адреса: SSRF-защита web_fetch.
pub fn is_private(host: &str) -> bool {
    let h = host.to_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h == "::1" || h == "[::1]" {
        return true;
    }
    h.starts_with("127.")
        || h.starts_with("10.")
        || h.starts_with("192.168.")
        || h.starts_with("169.254.")
        || h.starts_with("0.")
        || [
            "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29",
            "30", "31",
        ]
        .iter()
        .any(|p| h.starts_with(&format!("172.{p}.")))
}

/// Percent-encode для query-параметров.
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Percent-decode (%XX → байт), lossy-UTF-8.
fn percent_decode(s: &str) -> String {
    let mut bytes: Vec<u8> = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                bytes.push(v);
                i += 3;
                continue;
            }
        }
        if b[i] == b'+' {
            bytes.push(b' ');
        } else {
            bytes.push(b[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_to_text_strips_scripts_and_tags() {
        let html = "<html><head><title>T</title><style>p{}</style></head><body>\
            <script>var x=1;</script><h1>Заголовок</h1><p>Текст &amp; вырезка</p>\
            <!-- comment --></body></html>";
        let text = html_to_text(html);
        assert!(text.contains("Заголовок"));
        assert!(text.contains("Текст & вырезка"), "сущности раскусены");
        assert!(!text.contains("var x=1"), "script вырезан");
        assert!(!text.contains("comment"), "комментарий вырезан");
    }

    #[test]
    fn ddg_fixture_parsed() {
        let html = "<div class=\"result\"><h2><a rel=\"nofollow\" class=\"result__a\" \
            href=\"//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fpost\">Example Post</a></h2>\
            <div class=\"result__snippet\">Сниппет <a href=\"#x\">ссылка</a></div></div>";
        let s = WebSettings::default();
        let hits = parse_ddg(html, &s, 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://example.org/post", "uddg декодирован");
        assert_eq!(hits[0].title, "Example Post");
        assert!(hits[0].snippet.contains("Сниппет"));
    }

    #[test]
    fn bing_fixture_parsed() {
        let html = "<li class=\"b_algo\"><h2><a href=\"https://example.org/b\">Bing Title</a></h2>\
            <p class=\"b_lineclamp2\">Bing snippet here</p></li>";
        let s = WebSettings::default();
        let hits = parse_bing(html, &s, 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://example.org/b");
        assert_eq!(hits[0].title, "Bing Title");
        assert_eq!(hits[0].snippet, "Bing snippet here");
    }

    #[test]
    fn generic_anchors_filter_internal_and_blocked() {
        let html = "<a href=\"https://ext.org/x\">Ext</a>\
            <a href=\"https://own.org/y\">Own</a>\
            <a href=\"#frag\">frag</a>\
            <a href=\"https://blocked.test/z\">Blocked</a>";
        let s = WebSettings {
            blocked_domains: vec!["blocked.test".into()],
            ..Default::default()
        };
        let hits = generic_anchors(html, &s, 10, "own.org");
        let urls: Vec<&str> = hits.iter().map(|h| h.url.as_str()).collect();
        assert_eq!(urls, vec!["https://ext.org/x"]);
    }

    #[test]
    fn blocked_and_private_checks() {
        let blocked = vec!["evil.test".to_string()];
        assert!(is_blocked("evil.test", &blocked));
        assert!(is_blocked("sub.evil.test", &blocked));
        assert!(!is_blocked("notevil.test", &blocked));
        assert!(is_private("localhost"));
        assert!(is_private("127.0.0.1"));
        assert!(is_private("192.168.0.5"));
        assert!(is_private("172.16.0.1"));
        assert!(
            !is_private("172.32.0.1"),
            "172.32 уже не приватный диапазон"
        );
        assert!(!is_private("example.org"));
        assert_eq!(
            host_of("https://Example.ORG/path?q=1").as_deref(),
            Some("example.org")
        );
    }

    #[test]
    fn urlencode_percent_roundtrip() {
        let enc = urlencode("rust запрос?");
        assert!(enc.starts_with("rust%20"), "пробел закодирован");
        assert_eq!(percent_decode(&enc), "rust запрос?");
    }
}
