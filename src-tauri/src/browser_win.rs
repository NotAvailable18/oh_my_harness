//! Настоящий webview для вкладки «Браузер»: окно `tao` + `wry`, отдельный профиль
//! (`<exe>/browser-profile`), перехват `console.*` и пристёгивание к слоту панели.
//!
//! Почему окно, а не webview внутри панели: Tauri 2 на одно окно даёт один webview
//! (публичного API «второй webview в окне» нет), а `wry::WebViewBuilder::build_as_child`
//! живёт только через raw-window-handle и не вписывается в менеджер окон Tauri.
//! Поэтому окно без рамок приставляется к слоту панели — выглядит как вкладка, но JS
//! на странице выполняется по-настоящему.
//!
//! Перехват console: `window.ipc.postMessage` в webview, созданном Tauri, ожидает
//! протокол invoke, поэтому хук говорит через глобальный мост (`withGlobalTauri`)
//! и отдаёт строку JSON в `moh://console`.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "browser";
pub const MAIN: &str = "main";

/// Слот панели в CSS-пикселях + dpr: по нему окно приставляется к панели и
/// следует за ней, когда главное окно двигают или растягивают.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub dpr: f64,
}

static LAST_SLOT: Mutex<Option<Slot>> = Mutex::new(None);

fn err(e: impl std::fmt::Display) -> String {
    format!("{e}")
}

/// Профиль браузера — под папкой exe, чтобы dev-куки не смешивались с личным Edge.
pub fn profile_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("browser-profile")
}

/// WebView2 свой user-data-dir; путь в кавычках — он может быть с пробелами.
pub fn browser_args(profile: &Path) -> String {
    format!("--user-data-dir=\"{}\"", profile.display())
}

/// Только http(s): в webview нельзя data:, javascript: и прочее.
pub fn web_url(raw: &str) -> Result<Url, String> {
    let u = Url::parse(raw.trim()).map_err(err)?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return Err(format!("нужен http:// или https://, а не {}", u.scheme()));
    }
    Ok(u)
}

/// DOM-rect слота (CSS px, dpr) → экран в физических пикселях от внутренней
/// границы главного окна.
pub fn dock_place(origin: PhysicalPosition<i32>, slot: Slot) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let px = |v: f64| v.round().max(0.0);
    (
        PhysicalPosition::new(
            origin.x + px(slot.x * slot.dpr) as i32,
            origin.y + px(slot.y * slot.dpr) as i32,
        ),
        PhysicalSize::new(px(slot.w * slot.dpr) as u32, px(slot.h * slot.dpr) as u32),
    )
}

/// Перехват console.*: каждое сообщение — объект `{level, text, at}` в `moh://console`.
pub const CONSOLE_HOOK: &str = r#"
(function () {
  var send = function (level, text) {
    try {
      var t = window.__TAURI__;
      if (!t || !t.event) return;
      t.event.emit("moh://console", { level: level, text: text, at: Date.now() });
    } catch (e) { /* webview без Tauri-моста: молчим */ }
  };
  var text = function (args) {
    var out = [];
    for (var i = 0; i < args.length; i++) {
      var a = args[i];
      if (typeof a === "string") { out.push(a); continue; }
      try { out.push(JSON.stringify(a)); } catch (e) { out.push(String(a)); }
    }
    return out.join(" ");
  };
  ["log", "info", "warn", "error"].forEach(function (name) {
    var orig = console[name];
    console[name] = function () {
      send(name, text(arguments));
      if (orig) orig.apply(console, arguments);
    };
  });
  window.addEventListener("error", function (e) { send("error", e.message); });
})();
"#;

fn browser_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window(LABEL)
        .ok_or_else(|| "окно браузера не открыто (нажми «в окне»)".to_string())
}

pub fn remember(slot: Slot) {
    *LAST_SLOT.lock().unwrap() = Some(slot);
}

pub fn last_slot() -> Option<Slot> {
    *LAST_SLOT.lock().unwrap()
}

/// Приставить окно к слоту: из команды dock и из событий движения/размера главного окна.
pub fn redock(app: &AppHandle) -> bool {
    let slot = match last_slot() {
        Some(s) => s,
        None => return false,
    };
    let (main, browser) = match (app.get_webview_window(MAIN), app.get_webview_window(LABEL)) {
        (Some(m), Some(b)) => (m, b),
        _ => return false,
    };
    let origin = match main.inner_position() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let (pos, size) = dock_place(origin, slot);
    if size.width < 1 || size.height < 1 {
        return false;
    }
    browser.set_size(size).ok();
    browser.set_position(pos).ok();
    true
}

#[tauri::command]
pub async fn browser_win_open(app: AppHandle, url: String) -> Result<Value, String> {
    let u = web_url(&url)?;
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .ok_or_else(|| "не удалось найти папку exe".to_string())?;
    let profile = profile_dir(&exe);
    std::fs::create_dir_all(&profile).map_err(err)?;
    let args = browser_args(&profile);

    if let Some(w) = app.get_webview_window(LABEL) {
        w.navigate(u).map_err(err)?;
        return Ok(json!({
            "label": LABEL,
            "profile": profile.display().to_string(),
            "existed": true,
            "docked": redock(&app),
        }));
    }

    let w = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(u))
        .title("Moh — браузер")
        .inner_size(1000.0, 700.0)
        // рамка ломает пристёгивание: без неё границы окна = client area
        .decorations(false)
        .devtools(true)
        .additional_browser_args(&args)
        .initialization_script(CONSOLE_HOOK)
        .build()
        .map_err(err)?;

    Ok(json!({
        "label": LABEL,
        "profile": profile.display().to_string(),
        "existed": false,
        "docked": redock(&app),
        "window": w.label(),
    }))
}

#[tauri::command]
pub async fn browser_win_navigate(app: AppHandle, url: String) -> Result<bool, String> {
    let u = web_url(&url)?;
    browser_window(&app)?.navigate(u).map_err(err)?;
    Ok(true)
}

#[tauri::command]
pub async fn browser_win_history(app: AppHandle, dir: String) -> Result<bool, String> {
    let expr = match dir.as_str() {
        "back" => "history.back()",
        "forward" => "history.forward()",
        other => return Err(format!("не знаю направление: {other}")),
    };
    browser_window(&app)?.eval(expr).map_err(err)?;
    Ok(true)
}

#[tauri::command]
pub async fn browser_win_reload(app: AppHandle) -> Result<bool, String> {
    browser_window(&app)?.reload().map_err(err)?;
    Ok(true)
}

#[tauri::command]
pub async fn browser_win_devtools(app: AppHandle) -> Result<bool, String> {
    browser_window(&app)?.open_devtools();
    Ok(true)
}

/// Панель сообщает rect слота (CSS px + dpr); dock=false — окно живёт своей жизнью.
#[tauri::command]
pub async fn browser_win_slot(
    app: AppHandle,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    dpr: f64,
    dock: bool,
) -> Result<bool, String> {
    remember(Slot { x, y, w, h, dpr });
    if !dock {
        return Ok(false);
    }
    Ok(redock(&app))
}

#[tauri::command]
pub async fn browser_win_info(app: AppHandle) -> Result<Value, String> {
    let w = browser_window(&app)?;
    Ok(json!({
        "label": LABEL,
        "url": w.url().map(|u| u.to_string()).unwrap_or_default(),
        "title": w.title().unwrap_or_default(),
        "docked": last_slot().is_some(),
    }))
}

#[tauri::command]
pub async fn browser_win_close(app: AppHandle) -> Result<bool, String> {
    let w = browser_window(&app)?;
    *LAST_SLOT.lock().unwrap() = None;
    w.close().map_err(err)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dir_stays_under_exe_dir() {
        assert_eq!(profile_dir(Path::new("C:/app")), PathBuf::from("C:/app/browser-profile"));
    }

    #[test]
    fn browser_args_quotes_paths_with_spaces() {
        let args = browser_args(Path::new("My App/browser-profile"));
        assert!(args.starts_with("--user-data-dir=\""), "нет кавычек: {args}");
        assert!(args.ends_with('"'), "кавычка не закрыта: {args}");
        assert!(args.contains("My App/browser-profile"), "путь потерялся: {args}");
    }

    #[test]
    fn web_url_refuses_non_http() {
        assert!(web_url("https://example.com").is_ok());
        assert!(web_url("http://127.0.0.1:5173").is_ok());
        assert!(web_url("ftp://example.com").is_err());
        assert!(web_url("data:text/html,hi").is_err());
    }

    #[test]
    fn dock_place_scales_css_rect_by_dpr_from_inner_origin() {
        let origin = PhysicalPosition::new(100, 200);
        let slot = Slot { x: 40.0, y: 60.0, w: 300.5, h: 200.0, dpr: 2.0 };
        let (pos, size) = dock_place(origin, slot);
        assert_eq!(pos, PhysicalPosition::new(180, 320));
        assert_eq!(size, PhysicalSize::new(601, 400));
    }

    #[test]
    fn dock_place_never_goes_negative() {
        let origin = PhysicalPosition::new(10, 10);
        let slot = Slot { x: -20.0, y: -5.0, w: -3.0, h: 50.0, dpr: 1.0 };
        let (_, size) = dock_place(origin, slot);
        assert_eq!(size.width, 0);
        assert_eq!(size.height, 50);
    }

    #[test]
    fn console_hook_covers_four_levels_and_the_bridge() {
        for level in ["log", "info", "warn", "error"] {
            assert!(CONSOLE_HOOK.contains(level), "в хуке нет {level}");
        }
        assert!(CONSOLE_HOOK.contains("moh://console"), "хук не знает, куда слать");
        assert!(CONSOLE_HOOK.contains("window.__TAURI__"), "хук не проверяет мост");
        // оригинальный console должен остаться живым: панели DevTools это важно
        assert!(CONSOLE_HOOK.contains("orig.apply"), "хук подменяет console без вызова оригинала");
    }
}
