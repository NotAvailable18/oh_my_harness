//! Встроенный браузер в главном окне: child webview «browser-panel».
//! Создаётся через `Window::add_child` (feature `unstable` tauri) — внешний
//! Chrome не нужен, пользователь его не запускает. Панель занимает слот,
//! который фронтенд сообщает командой `browser_slot` (правая панель).

use std::sync::OnceLock;
use tauri::{LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewBuilder, WebviewUrl};

pub const LABEL: &str = "browser-panel";

static CHILD: OnceLock<Webview<tauri::Wry>> = OnceLock::new();

/// Создать child webview. Вызывается из `setup` (главный поток).
/// Скрыт, пока фронтенд не сообщит слот (`browser_slot`).
pub fn create(app: &tauri::App) -> Result<(), String> {
    let win = app
        .get_window("main")
        .ok_or_else(|| "нет главного окна «main»".to_string())?;
    let builder = WebviewBuilder::new(
        LABEL,
        WebviewUrl::External(Url::parse("about:blank").expect("about:blank валиден")),
    )
    .auto_resize()
    // devtools только в debug-сборках
    .devtools(cfg!(debug_assertions));
    let child = win
        .add_child(
            builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(1.0, 1.0),
        )
        .map_err(|e| format!("add_child: {e}"))?;
    child.hide().ok();
    CHILD
        .set(child)
        .map_err(|_| "панель браузера уже создана".to_string())?;
    Ok(())
}

fn child() -> Result<Webview<tauri::Wry>, String> {
    CHILD
        .get()
        .cloned()
        .ok_or_else(|| "панель браузера не создана".to_string())
}

/// Вызывающий — панель браузера (внешний контент)? Полномочия IPC приложения
/// доступны только доверенному UI (main/float). см. GPT_Audit/11_security_foundation.md.
pub fn is_panel(label: &str) -> bool {
    label == LABEL
}

/// Схема, разрешённая для навигации. Из панели (внешний контент) — только
/// https (контракт этапа 1, GPT_Audit/11); доверенному UI схемы не ограничиваем
/// (file://, data: и т.п.).
pub fn nav_scheme_ok(u: &Url, from_panel: bool) -> bool {
    !from_panel || u.scheme() == "https"
}

/// Навигация child webview по адресу.
#[tauri::command]
pub fn browser_navigate(url: String, webview: tauri::Webview<tauri::Wry>) -> Result<(), String> {
    let u = Url::parse(&url).map_err(|e| format!("некорректный адрес «{url}»: {e}"))?;
    if !nav_scheme_ok(&u, is_panel(webview.label())) {
        return Err(format!(
            "панель браузера принимает только https, получено «{}»",
            u.scheme()
        )
        .into());
    }
    child()?.navigate(u).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn browser_back() -> Result<(), String> {
    child()?.eval("history.back();").map_err(|e| e.to_string())
}

#[tauri::command]
pub fn browser_forward() -> Result<(), String> {
    child()?
        .eval("history.forward();")
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn browser_reload() -> Result<(), String> {
    child()?.reload().map_err(|e| e.to_string())
}

/// Текущий URL child webview. eval_with_callback асинхронный: ждём ответ
/// через канал. Команда async — стоит на воркере, главный поток свободен.
#[tauri::command]
pub async fn browser_current_url() -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    child()?
        .eval_with_callback("location.href", move |resp: String| {
            // WebView2 отдаёт результат как JSON: строка приходит в кавычках
            let url = serde_json::from_str::<String>(&resp).unwrap_or(resp);
            let _ = tx.send(url);
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(std::time::Duration::from_secs(3))
        .map_err(|_| "webview не ответил".to_string())
}

/// Фронтенд сообщает прямоугольник слота (CSS px = логические px):
/// двигает/масштабирует child webview и показывает/прячет его.
#[tauri::command]
pub fn browser_slot(x: f64, y: f64, w: f64, h: f64, visible: bool) -> Result<(), String> {
    let c = child()?;
    c.set_position(LogicalPosition::new(x.max(0.0), y.max(0.0)))
        .map_err(|e| e.to_string())?;
    c.set_size(LogicalSize::new(w.max(1.0), h.max(1.0)))
        .map_err(|e| e.to_string())?;
    if visible {
        // пинк размером +1px: после hide()/show() webview2 может не перерисовать
        // поверхность (чёрный слот), resize форсирует repaint
        c.set_size(LogicalSize::new(w.max(1.0) + 1.0, h.max(1.0) + 1.0))
            .ok();
        c.show().ok();
        c.set_size(LogicalSize::new(w.max(1.0), h.max(1.0)))
            .map_err(|e| e.to_string())?;
    } else {
        c.hide().ok();
    }
    Ok(())
}

/// Процентное кодирование для data-URL: буквы/цифры и `-_.~` как есть,
/// остальное — %XX (верхний регистр). Пробел → %20.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Мгновенный рендер HTML/CSS в панели «Браузер» без временных файлов:
/// data:text/html;charset=utf-8 URL (feature `webview-data-url`).
#[tauri::command]
pub fn preview_html(html: String, webview: tauri::Webview<tauri::Wry>) -> Result<(), String> {
    if is_panel(webview.label()) {
        return Err("preview_html доступен только доверенному UI".into());
    }
    preview_html_inner(html)
}

/// Рендер без IPC-гейта — для внутренних вызовов (shell_bridge: инструменты
/// агента и self_test_browser), где вызывающий — не webview.
pub fn preview_html_inner(html: String) -> Result<(), String> {
    let url = format!("data:text/html;charset=utf-8,{}", percent_encode(&html));
    let u = Url::parse(&url).map_err(|e| format!("некорректный data URL: {e}"))?;
    child()?.navigate(u).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_navigation_allows_only_http_https() {
        let https = Url::parse("https://example.com").unwrap();
        let http = Url::parse("http://127.0.0.1:8080/x").unwrap();
        let file = Url::parse("file:///C:/Windows/win.ini").unwrap();
        let data = Url::parse("data:text/html,x").unwrap();
        assert!(nav_scheme_ok(&https, true));
        // контракт этапа 1: из панели только https; http — уже нет
        assert!(!nav_scheme_ok(&http, true));
        assert!(!nav_scheme_ok(&file, true));
        assert!(!nav_scheme_ok(&data, true));
        // доверенный UI — любые схемы
        assert!(nav_scheme_ok(&file, false));
        assert!(nav_scheme_ok(&data, false));
    }

    #[test]
    fn panel_label_detection() {
        assert!(is_panel("browser-panel"));
        assert!(!is_panel("main"));
        assert!(!is_panel("float"));
    }
}
