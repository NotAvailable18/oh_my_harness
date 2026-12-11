//! Изолированный headless Chrome для самопроверки агентом (UI-регрессии,
//! проверка вёрстки, скриншоты, клики). Chrome ищется автоматически, запускается
//! с временным профилем и случайным debug-портом, подключается по CDP
//! (chromiumoxide). Убивается в Drop и при выходе приложения — браузер
//! пользователя не затрагивается никогда.

use chromiumoxide::Browser;
use futures_util::StreamExt;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub struct SelfTestBrowser {
    child: std::process::Child,
    user_data: PathBuf,
    handler: tokio::task::JoinHandle<()>,
    #[allow(dead_code)]
    browser: Browser,
    page: chromiumoxide::Page,
}

impl Drop for SelfTestBrowser {
    fn drop(&mut self) {
        // Задача-обработчик CDP умирает вместе с нами, а не висит до выхода.
        self.handler.abort();
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.user_data);
    }
}

impl SelfTestBrowser {
    /// Блокирующая часть запуска: найти chrome, занять порт, стартовать процесс,
    /// дождаться CDP endpoint. Вызывается внутри spawn_blocking.
    fn spawn_blocking_part() -> Result<(std::process::Child, PathBuf, String), String> {
        let exe = find_chrome().ok_or_else(|| {
            "chrome.exe не найден: установи Google Chrome или укажи путь в CHROME_PATH".to_string()
        })?;
        let port = free_port().map_err(|e| format!("не удалось занять свободный порт: {e}"))?;
        let user_data =
            std::env::temp_dir().join(format!("moh-selftest-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&user_data).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&exe);
        cmd.arg(format!("--remote-debugging-port={port}"))
            .arg(format!("--user-data-dir={}", user_data.display()))
            .arg("--headless=new")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-gpu")
            .arg("--window-size=1280,800");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("не удалось запустить chrome «{}»: {e}", exe.display()))?;
        let ws = wait_debugger(port, Duration::from_secs(5))
            .map_err(|e| format!("chrome не ответил на порту {port}: {e}"))?;
        Ok((child, user_data, ws))
    }

    /// Запуск + подключение по CDP + первый tab.
    async fn spawn() -> Result<Self, String> {
        let (child, user_data, ws) =
            tokio::task::spawn_blocking(SelfTestBrowser::spawn_blocking_part)
                .await
                .map_err(|e| format!("задача запуска chrome упала: {e}"))??;
        let (browser, mut handler) = Browser::connect(&ws)
            .await
            .map_err(|e| format!("CDP connect: {e}"))?;
        // Handler обязан вычитываться, иначе команды зависают.
        let handler_task = tokio::spawn(async move { while handler.next().await.is_some() {} });
        let page = browser
            .new_page("about:blank")
            .await
            .map_err(|e| format!("не удалось создать вкладку: {e}"))?;
        Ok(Self {
            child,
            user_data,
            handler: handler_task,
            browser,
            page,
        })
    }
}

static INSTANCE: OnceLock<tokio::sync::Mutex<Option<SelfTestBrowser>>> = OnceLock::new();

fn slot() -> &'static tokio::sync::Mutex<Option<SelfTestBrowser>> {
    INSTANCE.get_or_init(|| tokio::sync::Mutex::new(None))
}

/// Убить браузер синхронно (выход приложения): достаём из статика —
/// Drop убьёт chrome и удалит временный профиль.
pub fn shutdown() {
    if let Some(m) = INSTANCE.get() {
        if let Ok(mut g) = m.try_lock() {
            *g = None;
        }
    }
}

fn arg_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("self_test_browser: нет аргумента «{key}»"))
}

/// Относительный путь разрешаем в temp-каталог проекта (out_dir).
fn resolve_out(out_dir: &Path, rel: &str) -> PathBuf {
    let p = PathBuf::from(rel);
    if p.is_absolute() {
        p
    } else {
        out_dir.join(p)
    }
}

/// Выполнить action. Браузер поднимается при первом вызове и живёт до action
/// «close» или выхода приложения.
pub async fn run(action: String, args: Value, out_dir: PathBuf) -> Result<String, String> {
    let mut g = slot().lock().await;
    if action == "close" {
        drop(g);
        shutdown();
        return Ok("headless-браузер закрыт".to_string());
    }
    if g.is_none() {
        let b = SelfTestBrowser::spawn().await?;
        *g = Some(b);
    }
    let st = g
        .as_mut()
        .ok_or_else(|| "браузер не поднялся".to_string())?;
    match action.as_str() {
        "open_url" => {
            let url = arg_str(&args, "url")?;
            st.page
                .goto(&url)
                .await
                .map_err(|e| format!("goto failed: {e}"))?;
            Ok(format!("открыто: {url}"))
        }
        "click" => {
            let sel = arg_str(&args, "selector")?;
            st.page
                .find_element(&sel)
                .await
                .map_err(|e| format!("элемент не найден «{sel}»: {e}"))?
                .click()
                .await
                .map_err(|e| format!("click failed «{sel}»: {e}"))?;
            Ok(format!("кликнут: {sel}"))
        }
        "type_text" => {
            let sel = arg_str(&args, "selector")?;
            let text = arg_str(&args, "text")?;
            st.page
                .find_element(&sel)
                .await
                .map_err(|e| format!("элемент не найден «{sel}»: {e}"))?
                .type_str(&text)
                .await
                .map_err(|e| format!("type failed «{sel}»: {e}"))?;
            Ok(format!(
                "введено {} символов в «{sel}»",
                text.chars().count()
            ))
        }
        "screenshot" => {
            let rel = arg_str(&args, "path")?;
            let path = resolve_out(&out_dir, &rel);
            let shot = st
                .page
                .screenshot(chromiumoxide::page::ScreenshotParams::default())
                .await
                .map_err(|e| format!("screenshot failed: {e}"))?;
            std::fs::write(&path, &shot)
                .map_err(|e| format!("не удалось записать {}: {e}", path.display()))?;
            Ok(format!(
                "скриншот: {} ({} КБ)",
                path.display(),
                shot.len() / 1024
            ))
        }
        "get_dom" => st
            .page
            .content()
            .await
            .map_err(|e| format!("не удалось прочитать DOM: {e}")),
        other => Err(format!("self_test_browser: неизвестный action «{other}»")),
    }
}

fn find_chrome() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CHROME_PATH") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for var in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(var) {
            dirs.push(PathBuf::from(base));
        }
    }
    dirs.into_iter()
        .map(|d| {
            d.join("Google")
                .join("Chrome")
                .join("Application")
                .join("chrome.exe")
        })
        .find(|p| p.is_file())
}

fn free_port() -> std::io::Result<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

/// Ждём до `timeout`, пока chrome поднимет CDP endpoint, возвращаем
/// websocket-адрес из /json/version (его ждёт Browser::connect).
fn wait_debugger(port: u16, timeout: Duration) -> Result<String, String> {
    let start = Instant::now();
    loop {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let req = format!(
                "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUser-Agent: moh\r\nConnection: close\r\n\r\n"
            );
            if s.write_all(req.as_bytes()).is_ok() {
                let mut buf = Vec::new();
                if s.read_to_end(&mut buf).is_ok() {
                    let body = String::from_utf8_lossy(&buf);
                    if let Some((_, json)) = body.split_once("\r\n\r\n") {
                        if let Ok(v) = serde_json::from_str::<Value>(json) {
                            if let Some(ws) = v.get("webSocketDebuggerUrl").and_then(Value::as_str)
                            {
                                return Ok(ws.to_string());
                            }
                        }
                    }
                }
            }
        }
        if start.elapsed() >= timeout {
            return Err(format!(
                "CDP endpoint на порту {port} не ответил за {} с",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
