//! Phase 3: снимки экрана и окон как визуальные доказательства для агента.
//!
//! Инструмент `screenshot` (см. `tools.rs`) сохраняет PNG в `shots/` внутри
//! воркспейса; если модель поддерживает картинки (`Config.vision`), агент
//! подклеивает её следующим сообщением через OpenAI `image_url` (см. `agent.rs`).

use anyhow::{anyhow, Result};
use base64::Engine as _;
use std::path::{Path, PathBuf};

/// Что именно снимать. `target`: `screen` | `window` | `list`.
#[derive(Debug, Clone, Default)]
pub struct ShotRequest {
    pub target: String,
    /// подстрока заголовка окна (для `window`)
    pub title: Option<String>,
    /// PID процесса (для `window`)
    pub pid: Option<i64>,
    /// индекс монитора (для `screen`), 0 — основной
    pub monitor: Option<usize>,
    /// имя файла-подсказки
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Shot {
    /// путь относительно корня воркспейса — его видит модель
    pub rel: String,
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub subject: String,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let head: String = out.chars().take(48).collect();
    let head = head.trim_matches('_').to_string();
    if head.is_empty() {
        "shot".into()
    } else {
        head
    }
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

/// Список окон, которые можно снять: PID, заголовок, размер.
pub fn window_list() -> Result<String> {
    use xcap::Window;
    let windows = Window::all().map_err(|e| anyhow!("xcap: {e}"))?;
    let mut out = String::new();
    for w in windows {
        if w.is_minimized().unwrap_or(false) {
            continue;
        }
        out.push_str(&format!(
            "pid {} · {:?} · {}x{}\n",
            w.pid().unwrap_or(0),
            w.title().unwrap_or_default(),
            w.width().unwrap_or(0),
            w.height().unwrap_or(0)
        ));
    }
    Ok(if out.is_empty() { "(нет окон, которые можно снять)".into() } else { out })
}

/// Синхронный захват (xcap не асинхронный): из `tools::execute` зовётся в spawn_blocking.
/// `dir` — куда писать PNG (для GUI это `temp/` папки данных проекта рядом с exe),
/// `rel_prefix` — префикс относительного пути в ответе инструмента (`temp`, `shots`).
pub fn capture(dir: &Path, rel_prefix: &str, req: &ShotRequest) -> Result<Shot> {
    use xcap::{Monitor, Window};

    let (subject, image) = match req.target.as_str() {
        "" | "screen" => {
            let monitors = Monitor::all().map_err(|e| anyhow!("xcap: {e}"))?;
            let mut chosen: Option<Monitor> = None;
            for (i, m) in monitors.into_iter().enumerate() {
                if let Some(idx) = req.monitor {
                    if i == idx {
                        chosen = Some(m);
                        break;
                    }
                } else if m.is_primary().unwrap_or(false) {
                    chosen = Some(m);
                    break;
                } else if chosen.is_none() {
                    chosen = Some(m);
                }
            }
            let m = chosen.ok_or_else(|| anyhow!("монитор не найден"))?;
            let name = m.friendly_name().unwrap_or_else(|_| "monitor".into());
            let img = m.capture_image().map_err(|e| anyhow!("xcap: {e}"))?;
            (format!("monitor {name}"), img)
        }
        "window" => {
            let title = req.title.clone().unwrap_or_default();
            let windows = Window::all().map_err(|e| anyhow!("xcap: {e}"))?;
            let found = windows
                .iter()
                .filter(|w| !w.is_minimized().unwrap_or(false))
                .find(|w| match req.pid {
                    Some(pid) => w.pid().unwrap_or(0) as i64 == pid,
                    None => w.title().unwrap_or_default().contains(&title),
                });
            let w = found.ok_or_else(|| {
                anyhow!(
                    "окно не найдено (title={title:?}, pid={:?}) — сначала target=list",
                    req.pid
                )
            })?;
            let name = w.title().unwrap_or_default();
            let img = w.capture_image().map_err(|e| anyhow!("xcap: {e}"))?;
            (format!("window {name:?}"), img)
        }
        other => return Err(anyhow!("неизвестный target: {other}")),
    };

    std::fs::create_dir_all(&dir)?;
    let file = format!("{}_{}.png", stamp(), slug(req.label.as_deref().unwrap_or(&subject)));
    let path = dir.join(&file);
    image.save(&path).map_err(|e| anyhow!("сохранение PNG: {e}"))?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) as usize;

    Ok(Shot {
        rel: format!("{rel_prefix}/{file}"),
        path,
        width: image.width(),
        height: image.height(),
        bytes,
        subject,
    })
}

/// `data:` URL для `image_url` у vision-модели. `None`, если PNG крупнее лимита.
pub fn png_data_url(path: &Path, max_bytes: usize) -> Option<String> {
    let raw = std::fs::read(path).ok()?;
    if raw.is_empty() || raw.len() > max_bytes {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(raw)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_filename_safe() {
        assert_eq!(slug("Moh — harness"), "moh_harness");
        assert_eq!(slug("Window #1 (dev)"), "window_1_dev");
        assert_eq!(slug("!!!"), "shot");
        assert_eq!(slug(&"x".repeat(90)).len(), 48);
    }

    #[test]
    fn data_url_encodes_and_respects_limit() {
        // target/ writes are allowed even where the system temp dir is not
        let dir = PathBuf::from("target").join(format!("moh-shot-test-{}", stamp()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tiny.png");
        std::fs::write(&path, [1u8, 2, 3, 4]).unwrap();
        let url = png_data_url(&path, 100).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(url, "data:image/png;base64,AQIDBA==");
        assert!(png_data_url(&path, 3).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unknown_target_is_rejected() {
        let err = capture(Path::new("."), "temp", &ShotRequest { target: "browser".into(), ..Default::default() })
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("неизвестный target"));
    }
}
