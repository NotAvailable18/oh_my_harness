//! Изолированный headless Chrome для самопроверки агентом (UI-регрессии,
//! проверка вёрстки, скриншоты, клики). Chrome ищется автоматически, запускается
//! с временным профилем и случайным debug-портом, подключается по CDP
//! (chromiumoxide). Убивается в Drop и при выходе приложения — браузер
//! пользователя не затрагивается никогда.
//!
//! Защита от утечек (раньше неудачные запуски оставляли Chrome висеть жрать CPU):
//!   • любая ошибка ПОСЛЕ старта chrome убивает процесс и сносит temp-профиль;
//!   • chrome привязан к Job Object приложения (KILL_ON_JOB_CLOSE) — при выходе
//!     и при краше ОС сама снимает всё дерево chrome-процессов;
//!   • shutdown() добивает все известные PID (даже если слот был занят).

use chromiumoxide::Browser;
use futures_util::StreamExt;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Реестр PID запущенных chrome: добиваются при shutdown даже те, что уже
/// «потеряны» (старый код, гонки), и переживают занятый слот в run().
static PIDS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

fn remember_pid(pid: u32) {
    PIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(pid);
}

fn forget_pid(pid: u32) {
    PIDS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| *p != pid);
}

/// Убить всё дерево процесса: child.kill() на Windows снимает только главный
/// процесс, рендереры/GPU-дочери могут остаться — taskkill /T /F берёт все.
fn terminate_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW: без мигания консоли
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Убить chrome и снести его temp-профиль (ошибки запуска/подключения).
fn cleanup_failed(child: &mut std::process::Child, user_data: &Path) {
    let pid = child.id();
    terminate_tree(pid);
    let _ = child.wait();
    forget_pid(pid);
    let _ = std::fs::remove_dir_all(user_data);
}

#[cfg(windows)]
mod job {
    //! Job Object с KILL_ON_JOB_CLOSE: chrome живёт ровно столько, сколько
    //! приложение. Краш/убийство процесса — ОС сама снимает всё дерево chrome,
    //! сироты не остаются жрать CPU.
    use std::mem::size_of;
    use std::sync::OnceLock;

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_TERMINATE: u32 = 0x0001;

    #[repr(C)]
    #[allow(dead_code)]
    struct BasicLimit {
        per_process_user_time: i64,
        per_job_user_time: i64,
        limit_flags: u32,
        _pad1: u32,
        min_work_set: usize,
        max_work_set: usize,
        active_processes: u32,
        _pad2: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
        _pad3: u32,
    }

    #[repr(C)]
    #[allow(dead_code)]
    struct ExtendedLimit {
        basic: BasicLimit,
        io_counters: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const (), name: *const u16) -> *mut u8;
        fn SetInformationJobObject(
            job: *mut u8,
            job_object_information_class: u32,
            job_object_information: *const (),
            job_object_information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut u8, process: *mut u8) -> i32;
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut u8;
        fn CloseHandle(object: *mut u8) -> i32;
    }

    struct Job(*mut u8);
    // сырой хендл: создаётся один раз (get_or_init), дальше только read-only
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}
    static JOB: OnceLock<Job> = OnceLock::new();

    /// Привязать процесс chrome к job-объекту приложения. Ошибки молча глотаем:
    /// без job-а остаётся taskkill-путь в shutdown().
    pub fn assign(child: &std::process::Child) {
        unsafe {
            let job = JOB
                .get_or_init(|| {
                    let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                    if j.is_null() {
                        return Job(std::ptr::null_mut());
                    }
                    let ext = ExtendedLimit {
                        basic: BasicLimit {
                            per_process_user_time: 0,
                            per_job_user_time: 0,
                            limit_flags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                            _pad1: 0,
                            min_work_set: 0,
                            max_work_set: 0,
                            active_processes: 0,
                            _pad2: 0,
                            affinity: 0,
                            priority_class: 0,
                            scheduling_class: 0,
                            _pad3: 0,
                        },
                        io_counters: [0; 6],
                        process_memory_limit: 0,
                        job_memory_limit: 0,
                        peak_process_memory: 0,
                        peak_job_memory: 0,
                    };
                    let ok = SetInformationJobObject(
                        j,
                        JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                        &ext as *const ExtendedLimit as *const (),
                        size_of::<ExtendedLimit>() as u32,
                    );
                    if ok == 0 {
                        CloseHandle(j);
                        return Job(std::ptr::null_mut());
                    }
                    Job(j)
                })
                .0;
            if job.is_null() {
                return;
            }
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, child.id());
            if h.is_null() {
                return;
            }
            AssignProcessToJobObject(job, h);
            CloseHandle(h);
        }
    }
}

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
        cleanup_failed(&mut self.child, &self.user_data);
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
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("не удалось запустить chrome «{}»: {e}", exe.display()))?;
        let pid = child.id();
        remember_pid(pid);
        #[cfg(windows)]
        job::assign(&child);
        // chrome не ответил за 15 с — убиваем, а не оставляем сироту
        let ws = match wait_debugger(port, Duration::from_secs(15)) {
            Ok(ws) => ws,
            Err(e) => {
                cleanup_failed(&mut child, &user_data);
                return Err(format!("chrome не ответил на порту {port}: {e}"));
            }
        };
        Ok((child, user_data, ws))
    }

    /// Запуск + подключение по CDP + первый tab.
    async fn spawn() -> Result<Self, String> {
        let (child, user_data, ws) =
            tokio::task::spawn_blocking(SelfTestBrowser::spawn_blocking_part)
                .await
                .map_err(|e| format!("задача запуска chrome упала: {e}"))??;
        // Ошибка после старта chrome (connect/new_page) обязана убить процесс:
        // раньше `?` просто роняла Child без kill — каждый такой ретрай агента
        // оставлял headless chrome висеть и жрать CPU
        let connected = async {
            let (browser, mut handler) = Browser::connect(&ws)
                .await
                .map_err(|e| format!("CDP connect: {e}"))?;
            // Handler обязан вычитываться, иначе команды зависают.
            let handler_task = tokio::spawn(async move { while handler.next().await.is_some() {} });
            let page = browser
                .new_page("about:blank")
                .await
                .map_err(|e| format!("не удалось создать вкладку: {e}"))?;
            Ok::<_, String>((browser, handler_task, page))
        }
        .await;
        let (browser, handler_task, page) = match connected {
            Ok(v) => v,
            Err(e) => {
                let mut child = child;
                cleanup_failed(&mut child, &user_data);
                return Err(e);
            }
        };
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
    // страховка: слот мог быть занят (тогда try_lock выше ничего не сделал),
    // а в реестре остались PID сирот — добиваем все дерево-деревом
    let pids: Vec<u32> = {
        let mut g = PIDS.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *g)
    };
    for pid in pids {
        terminate_tree(pid);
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
        // Прогрев (спавн суб-агента): браузер поднят — действия не требуется.
        "warmup" => Ok("headless-браузер поднят".to_string()),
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
            // Формат первой строки важен: agent.rs по нему прикладывает снимок
            // vision-модели к следующему раунду (selftest_shot_path).
            Ok(format!(
                "скриншот сохранён: {}\nразмер: {} КБ\n\
                 файл лежит в temp-каталоге проекта (вне workspace): read_file с относительным \
                 путём его не найдёт — открывай по абсолютному пути.",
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
