//! Этап 10b — Computer Use: слой окон и координат, ввод SendInput, UIA-дерево.
//!
//! Контракт: `GPT_Audit/11_security_foundation.md`, секция «Этап 10b — Computer Use».
//! Референсы (выжимки паттернов, не копия): DeskDive (`src/desktop/win32/input.rs`,
//! `src/desktop/semantic/uia.rs`) — SendInput с маркером, exact-HWND foreground,
//! CRLF-семантика, очистка удержанного; DSH CUA — координаты, привязанные к
//! последнему снимку окна (SCREENSHOT_REQUIRED / STALE_SNAPSHOT), dispatch
//! evidence вместо «успеха». Скриншоты остаются на xcap (`screenshots.rs`).
//!
//! Модуль win32-only (как весь стек ввода Windows-сборки): весь нативный код
//! живёт здесь; `tools.rs` диспетчеризует инструмент `computer` и пишет
//! результаты в журнал через `audit`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, RECT, TRUE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Children, UIA_CONTROLTYPE_ID,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
    GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible, PostMessageW,
    SetForegroundWindow, ShowWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_RESTORE, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

/// Маркер синтетического ввода (паттерн DeskDive): LL-хуки и сторонние утилиты
/// могут отличить наши события от физических. Полный учёт Synthetic/External
/// через LL-хуки — вне объёма этапа (контракт), маркер ставим на всё.
pub const MARKER: usize = 0x4444_5645;

/// Ошибки слоя Computer Use. Коды стабильны — их ждут промпт и контракт:
/// `SCREENSHOT_REQUIRED`, `STALE_SNAPSHOT` — контракт 10b.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CuError {
    /// Координаты даются по снимку окна, а снимка ещё не было: сначала `screenshot`.
    ScreenshotRequired,
    /// Окно переехало/изменилось с момента снимка (или пропало): снять заново.
    StaleSnapshot,
    /// Окно с заданными title/pid не найдено.
    NoWindow(String),
    /// Ввод ушёл, но целевое окно не в переднем плане (exact-HWND проверка).
    NotForeground,
    /// Неверный аргумент модели (координаты вне снимка, неизвестная клавиша и т.п.).
    InvalidArgument(String),
    /// Отказ нативного API (SendInput не принял все события, COM не создался…).
    Native(String),
}

impl CuError {
    /// Машинный код для ответа инструмента и журнала.
    pub fn code(&self) -> &'static str {
        match self {
            CuError::ScreenshotRequired => "SCREENSHOT_REQUIRED",
            CuError::StaleSnapshot => "STALE_SNAPSHOT",
            CuError::NoWindow(_) => "NO_WINDOW",
            CuError::NotForeground => "NOT_FOREGROUND",
            CuError::InvalidArgument(_) => "INVALID_ARGUMENT",
            CuError::Native(_) => "NATIVE",
        }
    }
}

impl std::fmt::Display for CuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CuError::ScreenshotRequired => f.write_str(
                "SCREENSHOT_REQUIRED: координаты привязаны к снимку окна — \
                 сначала сделай screenshot этого окна",
            ),
            CuError::StaleSnapshot => f.write_str(
                "STALE_SNAPSHOT: окно переместилось/изменилось с момента снимка — \
                 сделай screenshot заново",
            ),
            CuError::NoWindow(s) => f.write_str(&format!("NO_WINDOW: окно не найдено ({s})")),
            CuError::NotForeground => f.write_str(
                "NOT_FOREGROUND: событие отправлено, но целевое окно не в переднем плане",
            ),
            CuError::InvalidArgument(s) => f.write_str(&format!("INVALID_ARGUMENT: {s}")),
            CuError::Native(s) => f.write_str(&format!("NATIVE: {s}")),
        }
    }
}

impl std::error::Error for CuError {}

// ---------------------------------------------------------------------------
// Окна
// ---------------------------------------------------------------------------

/// Прямоугольник в экранных координатах (физические пиксели, процесс DPI-aware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Короткая запись окна для перечисления и выбора цели.
#[derive(Debug, Clone)]
pub struct WinInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub bounds: Option<Rect>,
}

fn rect_from(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}

/// Видимые границы окна: `DWMWA_EXTENDED_FRAME_BOUNDS` (без теней), fallback —
/// `GetWindowRect`. Паттерн DeskDive.
pub fn frame_bounds(hwnd: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut r as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
    };
    if dwm_ok && r.right > r.left && r.bottom > r.top {
        return Some(rect_from(r));
    }
    let mut gr = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut gr) }
        .ok()
        .map(|_| rect_from(gr))
        .filter(|r| r.w > 0 && r.h > 0)
}

/// Cloak-флаг окна (виртуальные десктопы, UWP): ненулевой — окно невидимо для ввода.
fn is_cloaked(hwnd: HWND) -> bool {
    let mut v: i32 = 0;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut v as *mut i32).cast(), std::mem::size_of::<i32>() as u32)
            .is_ok()
            && v != 0
    }
}

unsafe extern "system" fn enum_push(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let vec = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    vec.push(hwnd);
    TRUE
}

/// Перечислить видимые окна с заголовком (без cloaked-окон). Тот же фильтр,
/// что у xcap `window_list`, плюс HWND для Computer Use.
pub fn list_windows() -> Vec<WinInfo> {
    let mut collected: Vec<HWND> = Vec::new();
    let ptr = (&mut collected as *mut Vec<HWND>) as isize;
    unsafe {
        let _ = EnumWindows(Some(enum_push), LPARAM(ptr));
    }
    let mut out: Vec<WinInfo> = Vec::new();
    for hwnd in collected {
        if !unsafe { IsWindowVisible(hwnd).as_bool() } || is_cloaked(hwnd) {
            continue;
        }
        let title = window_text(hwnd);
        if title.is_empty() {
            continue; // служебные окна без заголовка в модель не показываем
        }
        let pid = unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid
        };
        let bounds = frame_bounds(hwnd);
        out.push(WinInfo {
            hwnd: hwnd.0 as isize,
            pid,
            title,
            bounds,
        });
    }
    out
}

fn window_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let got = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..got.max(0) as usize])
}

/// HWND окна в переднем плане (exact-HWND, паттерн DeskDive) или None.
pub fn foreground_hwnd() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd.0 as isize)
    }
}

pub fn is_foreground(hwnd: isize) -> bool {
    foreground_hwnd() == Some(hwnd)
}

/// Поставить окно в передний план и проверить exact-HWND. Проверка — основа
/// Action Verifier: «событие отправлено» не равно «окно получило фокус».
///
/// Защита от «курицы и яйца» (карточка подтверждения живёт в окне Moh, а
/// инструменту нужно окно, которого там нет): один `SetForegroundWindow`
/// бессилентен — (а) свёрнутое окно лишь мигнёт в таскбаре, нужен предварительный
/// `ShowWindow(SW_RESTORE)`; (б) активация асинхронна, окно становится в передний
/// план с задержкой, одиночная проверка гонится; (в) foreground-lock блокирует
/// вызывающего, не владеющего передним планом, — обход через `AttachThreadInput`.
pub fn focus_window(hwnd: isize) -> Result<(), CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    if unsafe { IsIconic(h) }.as_bool() {
        let _ = unsafe { ShowWindow(h, SW_RESTORE) };
    }
    // SetForegroundWindow асинхронен: даём ему несколько попыток (макс ~0.6 с),
    // с обходом foreground-lock на третьей итерации.
    for attempt in 0..12 {
        let _ = unsafe { SetForegroundWindow(h) };
        if is_foreground(hwnd) {
            return Ok(());
        }
        if attempt == 2 {
            force_foreground(h);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if is_foreground(hwnd) {
        Ok(())
    } else {
        Err(CuError::NotForeground)
    }
}

/// Обход foreground-lock: присоединиться к очереди ввода потока переднего окна и
/// вызвать `SetForegroundWindow` из его контекста. Классический приём — работает,
/// когда процесс-вызыватель не владеет передним планом (окно Moh не в фокусе).
fn force_foreground(h: HWND) {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() || fg == h {
        return;
    }
    let mut fg_pid = 0u32;
    let fg_thread = unsafe { GetWindowThreadProcessId(fg, Some(&mut fg_pid)) };
    let cur = unsafe { GetCurrentThreadId() };
    if fg_thread == 0 || fg_thread == cur {
        return;
    }
    let attached = unsafe { AttachThreadInput(cur, fg_thread, true) }.as_bool();
    let _ = unsafe { SetForegroundWindow(h) };
    if attached {
        let _ = unsafe { AttachThreadInput(cur, fg_thread, false) };
    }
}

/// Выбрать окно по pid (точное) или подстроке заголовка (первое совпадение).
/// Пустые оба — None (вызов сам решит: foreground или ошибка).
pub fn resolve_window(pid: Option<i64>, title: Option<&str>) -> Option<WinInfo> {
    let wins = list_windows();
    if let Some(pid) = pid {
        if let Some(w) = wins.iter().find(|w| w.pid as i64 == pid) {
            return Some(w.clone());
        }
    }
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        if let Some(w) = wins.iter().find(|w| w.title.contains(t)) {
            return Some(w.clone());
        }
    }
    None
}

/// Идентификация окна в переднем плане для цели авто-одобрения (audit::target_of):
/// pid (точнее) или заголовок. Тот же resolve, что и у вызова `computer` без аргументов,
/// — чтобы правилу «для этого окна» хватало конкретной цели, даже когда у вызова нет
/// аргументов window/pid.
pub fn foreground_target() -> Option<String> {
    let hwnd = foreground_hwnd()?;
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid != 0 {
        return Some(format!("pid={pid}"));
    }
    let title = window_text(h);
    if title.is_empty() {
        None
    } else {
        Some(format!("window={title}"))
    }
}

/// UIPI: проходит ли наш ввод в целевое окно? Windows блокирует SendInput/PostMessage
/// из процесса с более низким уровнем целостности в процесс с более высоким — событие
/// «принимается» SendInput, но молча отбрасывается. Паттерн vercel-labs/agent-desktop:
/// сравниваем токены до отправки, а не верим возврату SendInput.
/// None — неизвестно (нет доступа к токену): вызывающий fail-open, не блокирует действие.
pub fn input_permitted(hwnd: isize) -> Option<bool> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut core::ffi::c_void), Some(&mut pid));
    };
    if pid == 0 || pid == std::process::id() {
        return Some(true);
    }
    let target = process_integrity(pid)?;
    let self_il = process_integrity(std::process::id())?;
    Some(target <= self_il)
}

/// Уровень целостности процесса — RID обязательной метки SID S-1-16-*
/// (4096 Low, 8192 Medium, 12288 High). None — токен прочитать не удалось.
fn process_integrity(pid: u32) -> Option<u32> {
    unsafe {
        let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut htoken = HANDLE(std::ptr::null_mut());
        OpenProcessToken(hproc, TOKEN_QUERY, &mut htoken).ok()?;
        // Замер размера: первый вызов с нулевым буфером падает с
        // ERROR_INSUFFICIENT_BUFFER, но заполняет len — ошибку здесь терпим.
        let mut len = 0u32;
        let _ = GetTokenInformation(htoken, TokenIntegrityLevel, None, 0, &mut len);
        if len == 0 || len > 64 * 1024 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        GetTokenInformation(htoken, TokenIntegrityLevel, Some(buf.as_mut_ptr().cast()), len, &mut len)
            .ok()?;
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        if sid.0.is_null() {
            return None;
        }
        let count = GetSidSubAuthorityCount(sid);
        if count.is_null() || *count == 0 {
            return None;
        }
        let rid = GetSidSubAuthority(sid, (*count - 1) as u32);
        if rid.is_null() {
            return None;
        }
        Some(*rid)
    }
}

/// Текстовый список окон для инструмента `computer` (action=window_list).
pub fn window_list_text() -> String {
    let wins = list_windows();
    if wins.is_empty() {
        return "(нет видимых окон)".into();
    }
    let mut out = String::new();
    for w in wins {
        let b = w
            .bounds
            .map(|r| format!("{}x{}", r.w, r.h))
            .unwrap_or_else(|| "?x?".into());
        out.push_str(&format!("hwnd {} · pid {} · {} · {}\n", w.hwnd, w.pid, b, w.title));
    }
    out
}

// ---------------------------------------------------------------------------
// Координаты: привязка к снимку (контракт 10b)
// ---------------------------------------------------------------------------

/// Снимок, зарегистрированный после `screenshot` для этого окна.
#[derive(Debug, Clone, Copy)]
pub struct Capture {
    /// размеры изображения, которое видела модель (после ресайза ≤1568)
    image_w: u32,
    image_h: u32,
    /// границы окна в момент снимка — для STALE_SNAPSHOT
    win: Rect,
}

static CAPTURES: OnceLock<Mutex<HashMap<isize, Capture>>> = OnceLock::new();

fn captures() -> &'static Mutex<HashMap<isize, Capture>> {
    CAPTURES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Зарегистрировать снимок окна (вызывается из agent.rs после подклейки image_url).
pub fn register_capture(hwnd: isize, image_w: u32, image_h: u32) {
    let Some(rect) = frame_bounds(HWND(hwnd as *mut core::ffi::c_void)) else {
        return;
    };
    captures()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            hwnd,
            Capture {
                image_w,
                image_h,
                win: rect,
            },
        );
}

/// Забыть снимок (окно закрыто/сменилось) — для тестов и очистки.
pub fn clear_capture(hwnd: Option<isize>) {
    let mut m = captures().lock().unwrap_or_else(|e| e.into_inner());
    match hwnd {
        Some(h) => {
            m.remove(&h);
        }
        None => m.clear(),
    }
}

/// Размеры PNG из data URL (width, height) — читаются из IHDR-заголовка.
/// Нужно, чтобы зарегистрировать снимок для маппинга координат (этап 10b):
/// модель видит изображение после ресайза ≤1568px, маппинг должен идти
/// по тем размерам, что реально ушли в сообщение.
pub fn png_dims_from_data_url(url: &str) -> Option<(u32, u32)> {
    let b64 = url.strip_prefix("data:image/png;base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    // PNG: сигнатура 8 байт, затем чанк IHDR (длина 4 + "IHDR" 4 + width + height).
    if bytes.len() < 24 || bytes[0..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

/// Чистое ядро маппинга (тестируется без win32): «пиксели изображения модели →
/// пиксели экрана». `capture` — что видно модели; `live` — текущие границы окна.
///
/// - нет снимка → `SCREENSHOT_REQUIRED`;
/// - окно пропало или границы изменились → `STALE_SNAPSHOT`;
/// - точка вне изображения → `INVALID_ARGUMENT`;
/// - `relative` — координаты в промилле 0..999 от размеров окна (паттерн DSH CUA);
///   снимок для них не обязателен, но если есть — freshness проверяется.
pub fn map_point_inner(
    capture: Option<Capture>,
    live: Option<Rect>,
    x: f64,
    y: f64,
    relative: bool,
) -> Result<(i32, i32), CuError> {
    let live = live.ok_or(CuError::StaleSnapshot)?;
    if let Some(c) = capture {
        if c.win != live {
            return Err(CuError::StaleSnapshot);
        }
        if !relative {
            if x < 0.0 || y < 0.0 || x >= c.image_w as f64 || y >= c.image_h as f64 {
                return Err(CuError::InvalidArgument(format!(
                    "точка ({x},{y}) вне снимка {}x{}",
                    c.image_w, c.image_h
                )));
            }
            let sx = c.win.x + (x * c.win.w as f64 / c.image_w as f64).round() as i32;
            let sy = c.win.y + (y * c.win.h as f64 / c.image_h as f64).round() as i32;
            return Ok((sx, sy));
        }
    }
    if relative {
        if !(0.0..=999.0).contains(&x) || !(0.0..=999.0).contains(&y) {
            return Err(CuError::InvalidArgument(
                "relative-координаты вне 0..999".into(),
            ));
        }
        let sx = live.x + (x * live.w as f64 / 1000.0).round() as i32;
        let sy = live.y + (y * live.h as f64 / 1000.0).round() as i32;
        return Ok((sx, sy));
    }
    Err(CuError::ScreenshotRequired)
}

/// Маппинг для реального окна: снимок из реестра + живые границы.
pub fn map_point(hwnd: isize, x: f64, y: f64, relative: bool) -> Result<(i32, i32), CuError> {
    let capture = captures()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&hwnd)
        .copied();
    let live = frame_bounds(HWND(hwnd as *mut core::ffi::c_void));
    map_point_inner(capture, live, x, y, relative)
}

/// Точка по центру снимка (в координатах изображения) → экран. Для действий
/// без x/y (клик/прокрутка по центру окна).
pub fn map_point_center(hwnd: isize, relative: bool) -> Result<(i32, i32), CuError> {
    let capture = captures()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&hwnd)
        .copied();
    let live = frame_bounds(HWND(hwnd as *mut core::ffi::c_void));
    if relative {
        return map_point_inner(None, live, 500.0, 500.0, true);
    }
    let c = capture.ok_or(CuError::ScreenshotRequired)?;
    map_point_inner(
        Some(c),
        live,
        c.image_w as f64 / 2.0,
        c.image_h as f64 / 2.0,
        false,
    )
}

/// Живые границы окна (экранные координаты) — для точек по умолчанию.
pub fn live_bounds(hwnd: isize) -> Option<Rect> {
    frame_bounds(HWND(hwnd as *mut core::ffi::c_void))
}

/// Экранные пиксели → координаты SendInput (абсолютный режим виртуального
/// десктопа: 0..65535 по каждому измерению). Чистая функция — тестируется.
pub fn abs_coord(x: i32, origin: i32, span: i32) -> u32 {
    if span <= 1 {
        return 0;
    }
    let v = ((x - origin) as i64 * 65535) / (span - 1) as i64;
    v.clamp(0, 65535) as u32
}

// ---------------------------------------------------------------------------
// Ввод SendInput
// ---------------------------------------------------------------------------

fn send_inputs(inputs: &[INPUT]) -> Result<(), CuError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if n as usize != inputs.len() {
        return Err(CuError::Native(format!(
            "SendInput принял {n} из {} событий",
            inputs.len()
        )));
    }
    Ok(())
}

fn mouse(dx: u32, dy: u32, data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: dx as i32,
                dy: dy as i32,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARKER,
            },
        },
    }
}

/// Клавиатурное событие. `unicode_unit` — юнит UTF-16 в wScan (KEYEVENTF_UNICODE);
/// `extended` — KEYEVENTF_EXTENDEDKEY (навигация, Win-клавиши).
fn key(vk: VIRTUAL_KEY, up: bool, unicode_unit: Option<u16>, extended: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if let Some(u) = unicode_unit {
        flags |= KEYEVENTF_UNICODE;
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: u,
                    dwFlags: if up { flags | KEYEVENTF_KEYUP } else { flags },
                    time: 0,
                    dwExtraInfo: MARKER,
                },
            },
        }
    } else {
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: MARKER,
                },
            },
        }
    }
}

/// Кнопка мыши для аргументов инструмента.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn down(self) -> MOUSE_EVENT_FLAGS {
        match self {
            Button::Left => MOUSEEVENTF_LEFTDOWN,
            Button::Right => MOUSEEVENTF_RIGHTDOWN,
            Button::Middle => MOUSEEVENTF_MIDDLEDOWN,
        }
    }
    fn up(self) -> MOUSE_EVENT_FLAGS {
        match self {
            Button::Left => MOUSEEVENTF_LEFTUP,
            Button::Right => MOUSEEVENTF_RIGHTUP,
            Button::Middle => MOUSEEVENTF_MIDDLEUP,
        }
    }
    pub fn parse(s: &str) -> Option<Button> {
        match s.to_ascii_lowercase().as_str() {
            "left" => Some(Button::Left),
            "right" => Some(Button::Right),
            "middle" => Some(Button::Middle),
            _ => None,
        }
    }
}

fn virtual_desktop() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Перемещение в абсолютные координаты (событие move).
fn mouse_move_input(x: i32, y: i32) -> INPUT {
    let (ox, oy, sx, sy) = virtual_desktop();
    mouse(
        abs_coord(x, ox, sx),
        abs_coord(y, oy, sy),
        0,
        MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
    )
}

/// Перевод мыши в абсолютные экранные координаты.
pub fn mouse_move_to(x: i32, y: i32) -> Result<(), CuError> {
    send_inputs(&[mouse_move_input(x, y)])
}

/// Клик: `count` пар down/up (двойной — две пары подряд, паттерн DeskDive).
pub fn mouse_click(x: i32, y: i32, button: Button, count: u32) -> Result<(), CuError> {
    let count = count.clamp(1, 2);
    let mut batch = vec![mouse_move_input(x, y)];
    for _ in 0..count {
        batch.push(mouse(0, 0, 0, button.down()));
        batch.push(mouse(0, 0, 0, button.up()));
    }
    send_inputs(&batch)
}

/// Прокрутка колесом на точке (delta — «строки», знак как у Wheel).
pub fn mouse_scroll(x: i32, y: i32, delta: i32) -> Result<(), CuError> {
    let wheel = mouse(0, 0, delta as u32, MOUSEEVENTF_WHEEL);
    send_inputs(&[mouse_move_input(x, y), wheel])
}

/// Удержание кнопки на время ошибки: если отпустили не все — Drop отпустит.
/// Паттерн DeskDive: на пути ошибки удержанное НЕ остаётся нажатым.
struct HeldMouse {
    button: Option<Button>,
}

impl HeldMouse {
    fn new(button: Button) -> Self {
        HeldMouse {
            button: Some(button),
        }
    }
    /// Отменить guard (кнопка уже отпущена явно).
    fn disarm(&mut self) {
        self.button = None;
    }
}

impl Drop for HeldMouse {
    fn drop(&mut self) {
        if let Some(b) = self.button.take() {
            let _ = send_inputs(&[mouse(0, 0, 0, b.up())]);
        }
    }
}

/// Drag: навести, зажать кнопку, переместить, отпустить. На любой ошибке между
/// down и up кнопка отпускается guard-ом.
pub fn mouse_drag(from: (i32, i32), to: (i32, i32), button: Button) -> Result<(), CuError> {
    let mut batch = vec![mouse_move_input(from.0, from.1), mouse(0, 0, 0, button.down())];
    let mut held = HeldMouse::new(button);
    let r = {
        batch.push(mouse_move_input((from.0 + to.0) / 2, (from.1 + to.1) / 2));
        batch.push(mouse_move_input(to.0, to.1));
        send_inputs(&batch)
    };
    if let Err(e) = r {
        drop(held); // guard отпустит кнопку
        return Err(e);
    }
    batch.push(mouse(0, 0, 0, button.up()));
    send_inputs(&batch)?;
    held.disarm();
    Ok(())
}

// ---------------------------------------------------------------------------
// Фоновый ввод (PostMessage): окно НЕ поднимается в передний план
// ---------------------------------------------------------------------------
//
// SendInput всегда бьёт в переднее окно — поэтому обычный путь требует
// focus_window. Фоновый путь постит WM_*-сообщения напрямую в HWND цели:
// окно остаётся в фоне, фокус не меняется. Ограничение: приложения, которые
// читают сырой ввод или собственный цикл сообщений (игры, часть Chromium/
// Electron), пост-ввод могут проигнорировать — статус честно `dispatched`,
// проверку принимает агент (tree/screenshot).

/// Клиентские координаты из экранных: пост-сообщения несут клиентские.
fn to_client(h: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut pt = POINT { x, y };
    let ok = unsafe { ScreenToClient(h, &mut pt) };
    if ok.as_bool() {
        (pt.x, pt.y)
    } else {
        (x, y)
    }
}

/// lParam для пост-сообщений мыши: клиентские (x, y) в знаковых 16-битных половинах.
fn mouse_lparam(cx: i32, cy: i32) -> LPARAM {
    LPARAM((((cy as u32) << 16) | (cx as u32 & 0xFFFF)) as isize)
}

/// (down, up)-сообщения для кнопки.
fn button_msgs(b: Button) -> (u32, u32) {
    match b {
        Button::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP),
        Button::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP),
        Button::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP),
    }
}

/// Клик в фоновое окно: пары down/up через PostMessage. Двойной — две пары
/// подряд (приложение распознаёт dblclick по времени сообщений).
pub fn post_click(
    hwnd: isize,
    x: i32,
    y: i32,
    button: Button,
    double: bool,
) -> Result<usize, CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let (cx, cy) = to_client(h, x, y);
    let lp = mouse_lparam(cx, cy);
    let (down, up) = button_msgs(button);
    let pairs = if double { 2 } else { 1 };
    let mut n = 0;
    unsafe {
        for _ in 0..pairs {
            let _ = PostMessageW(Some(h),down, WPARAM(1), lp);
            let _ = PostMessageW(Some(h),up, WPARAM(0), lp);
            n += 2;
        }
    }
    Ok(n)
}

/// Наведение в фоновое окно (WM_MOUSEMOVE): сообщение получает только целевое
/// окно (hover-состояния), физический курсор не двигается.
pub fn post_mouse_move(hwnd: isize, x: i32, y: i32) -> Result<(), CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let (cx, cy) = to_client(h, x, y);
    unsafe {
        let _ = PostMessageW(Some(h),WM_MOUSEMOVE, WPARAM(0), mouse_lparam(cx, cy));
    }
    Ok(())
}

/// Прокрутка в фоновое окно (WM_MOUSEWHEEL): delta — «строки» (×WHEEL_DELTA,
/// знак как у Wheel).
pub fn post_scroll(hwnd: isize, x: i32, y: i32, delta: i32) -> Result<(), CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let (cx, cy) = to_client(h, x, y);
    // знак сохраняется через u16-обёртку старшего слова
    let wp = ((((delta.wrapping_mul(120)) as u16) as u32) as usize) << 16;
    unsafe {
        let _ = PostMessageW(Some(h),WM_MOUSEWHEEL, WPARAM(wp), mouse_lparam(cx, cy));
    }
    Ok(())
}

/// Drag в фоновое окно: down на (from), move с зажатой кнопкой через середину
/// и в (to), up на (to).
pub fn post_drag(
    hwnd: isize,
    from: (i32, i32),
    to: (i32, i32),
    button: Button,
) -> Result<usize, CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let (fx, fy) = to_client(h, from.0, from.1);
    let (tx, ty) = to_client(h, to.0, to.1);
    let (down, up) = button_msgs(button);
    let held: usize = match button {
        Button::Left => 1,   // MK_LBUTTON
        Button::Right => 2,  // MK_RBUTTON
        Button::Middle => 4, // MK_MBUTTON
    };
    let mut n = 0;
    unsafe {
        let _ = PostMessageW(Some(h),down, WPARAM(1), mouse_lparam(fx, fy));
        n += 1;
        let _ = PostMessageW(
            Some(h),
            WM_MOUSEMOVE,
            WPARAM(held),
            mouse_lparam((fx + tx) / 2, (fy + ty) / 2),
        );
        n += 1;
        let _ = PostMessageW(Some(h),WM_MOUSEMOVE, WPARAM(held), mouse_lparam(tx, ty));
        n += 1;
        let _ = PostMessageW(Some(h),up, WPARAM(0), mouse_lparam(tx, ty));
        n += 1;
    }
    Ok(n)
}

/// Набор текста в фоновое окно: WM_CHAR на каждую UTF-16 единицу (суррогатные
/// пары идут корректно). Перевод строки — WM_CHAR 0x0D, как в текстовых полях.
pub fn post_text(hwnd: isize, text: &str) -> Result<usize, CuError> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let mut n = 0;
    unsafe {
        for u in text.encode_utf16() {
            let _ = PostMessageW(Some(h),WM_CHAR, WPARAM(u as usize), LPARAM(0));
            n += 1;
        }
    }
    Ok(n)
}

/// Одна клавиша в фоновое окно: WM_KEYDOWN + WM_KEYUP. Для комбинаций (ctrl+s)
/// клавиши идут последовательно: удержания модификатора между сообщениями нет —
/// приложения, читающие GetKeyState, комбинацию могут не увидеть.
pub fn post_key(hwnd: isize, name: &str) -> Result<(), CuError> {
    let vk = key_to_vk(name)
        .ok_or_else(|| CuError::InvalidArgument(format!("неизвестная клавиша «{name}»")))?;
    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let _ = PostMessageW(Some(h),WM_KEYDOWN, WPARAM(vk.0 as usize), LPARAM(1));
        let _ = PostMessageW(Some(h),WM_KEYUP, WPARAM(vk.0 as usize), LPARAM(0xC000_0001u32 as isize));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Клавиши
// ---------------------------------------------------------------------------

/// Имя клавиши → VK. Имена — как в контракте (a..z, 0..9, F1..F24, special).
pub fn key_to_vk(name: &str) -> Option<VIRTUAL_KEY> {
    let n = name.to_ascii_lowercase();
    // F1..F24 — до односимвольной ветки
    if let Some(rest) = n.strip_prefix('f') {
        if let Ok(idx) = rest.parse::<u32>() {
            return match rest.len() {
                1 | 2 if (1..=24).contains(&idx) => Some(VIRTUAL_KEY((0x70 + idx - 1) as u16)),
                _ => None,
            };
        }
        // "f"alone или "fxx" — дальше по односимвольной ветке не пройдёт
        return None;
    }
    let vk = match n.as_str() {
        "ctrl" | "control" => VK_CONTROL,
        "alt" => VK_MENU,
        "shift" => VK_SHIFT,
        "win" | "meta" | "super" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" => VK_PRIOR,
        "pagedown" | "pgdn" => VK_NEXT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        _ => {
            let mut chars = n.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            if c.is_ascii_lowercase() {
                VIRTUAL_KEY(0x41 + (c as u32 - 'a' as u32) as u16)
            } else if c.is_ascii_digit() {
                VIRTUAL_KEY(0x30 + (c as u32 - '0' as u32) as u16)
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

/// Событие ввода текста. Отдельный тип — чтобы тесты проверяли семантику
/// переносов и UTF-16 без реального SendInput.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextEvent {
    Enter,
    Unicode(u16),
}

/// Текст → последовательность событий. CRLF/LF/CR → один Enter (семантика
/// DeskDive: в нативных контролах перевод строки = CR; многострочный текст в
/// проверенные веб-редакторы — вне объёма, см. контракт). Остальное — юниты
/// UTF-16 (суррогатные пары для вне-BMP).
pub fn text_events(text: &str) -> Vec<TextEvent> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    normalized
        .encode_utf16()
        .map(|u| {
            if u == 0x000A {
                TextEvent::Enter
            } else {
                TextEvent::Unicode(u)
            }
        })
        .collect()
}

/// Ввести текст. Возвращает число событий. Частичный префикс НЕ переигрывается
/// (контракт): при обрезанном батче последний ключ отпускается, удержанного не
/// остаётся.
pub fn type_text(text: &str) -> Result<usize, CuError> {
    let events = text_events(text);
    if events.is_empty() {
        return Ok(0);
    }
    let mut batch: Vec<INPUT> = Vec::with_capacity(events.len() * 2);
    for ev in &events {
        match ev {
            TextEvent::Enter => {
                batch.push(key(VK_RETURN, false, None, false));
                batch.push(key(VK_RETURN, true, None, false));
            }
            TextEvent::Unicode(u) => {
                batch.push(key(VIRTUAL_KEY(0), false, Some(*u), false));
                batch.push(key(VIRTUAL_KEY(0), true, Some(*u), false));
            }
        }
    }
    let n = unsafe { SendInput(&batch, std::mem::size_of::<INPUT>() as i32) };
    if n as usize != batch.len() {
        // частичная доставка: отпускаем последний ключ (пара могла оборваться)
        let last_is_key = batch
            .last()
            .map(|i| i.r#type == INPUT_KEYBOARD)
            .unwrap_or(false);
        if last_is_key {
            let _ = send_inputs(&[key(VK_RETURN, true, None, false)]);
        }
        return Err(CuError::Native(format!(
            "SendInput принял {n} из {} событий текста",
            batch.len()
        )));
    }
    Ok(events.len())
}

/// Нажатие одной клавиши (полный цикл down/up). Неизвестное имя —
/// InvalidArgument.
pub fn press_key(name: &str) -> Result<(), CuError> {
    let vk =
        key_to_vk(name).ok_or_else(|| CuError::InvalidArgument(format!("неизвестная клавиша «{name}»")))?;
    let extended = matches!(
        name.to_ascii_lowercase().as_str(),
        "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "delete"
            | "insert" | "win" | "meta" | "super"
    );
    send_inputs(&[
        key(vk, false, None, extended),
        key(vk, true, None, extended),
    ])
}

/// Зажать клавиши (без отпускания): ["ctrl"] для последующих нажатий.
/// Возвращает список VK для release_keys.
pub fn hold_keys(names: &[String]) -> Result<Vec<VIRTUAL_KEY>, CuError> {
    let mut vks = Vec::new();
    let mut batch = Vec::new();
    for n in names {
        let vk = key_to_vk(n)
            .ok_or_else(|| CuError::InvalidArgument(format!("неизвестная клавиша «{n}»")))?;
        vks.push(vk);
        batch.push(key(vk, false, None, false));
    }
    send_inputs(&batch)?;
    Ok(vks)
}

pub fn release_keys(vks: &[VIRTUAL_KEY]) -> Result<(), CuError> {
    let batch: Vec<INPUT> = vks.iter().map(|vk| key(*vk, true, None, false)).collect();
    send_inputs(&batch)
}

// ---------------------------------------------------------------------------
// UIA-дерево (action=tree)
// ---------------------------------------------------------------------------

const UIA_CONTROL_TYPES: &[(i32, &str)] = &[
    (50000, "Button"),
    (50001, "Calendar"),
    (50002, "CheckBox"),
    (50003, "ComboBox"),
    (50004, "Edit"),
    (50005, "Hyperlink"),
    (50006, "Image"),
    (50007, "ListItem"),
    (50008, "List"),
    (50009, "Menu"),
    (50010, "MenuBar"),
    (50011, "MenuItem"),
    (50012, "ProgressBar"),
    (50013, "RadioButton"),
    (50014, "ScrollBar"),
    (50015, "Slider"),
    (50016, "Spinner"),
    (50017, "StatusBar"),
    (50018, "Tab"),
    (50019, "TabItem"),
    (50020, "Text"),
    (50021, "ToolBar"),
    (50022, "ToolTip"),
    (50023, "Tree"),
    (50024, "TreeItem"),
    (50025, "Custom"),
    (50026, "Group"),
    (50027, "Thumb"),
    (50028, "DataGrid"),
    (50029, "DataItem"),
    (50030, "Document"),
    (50031, "SplitButton"),
    (50032, "Window"),
    (50033, "Pane"),
    (50034, "Header"),
    (50035, "HeaderItem"),
    (50036, "Table"),
    (50037, "TitleBar"),
    (50038, "Separator"),
    (50039, "SemanticZoom"),
    (50040, "App"),
];

/// Имя control type по UIA id (чистая функция — тестируется).
pub fn control_type_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
    UIA_CONTROL_TYPES
        .iter()
        .find(|(v, _)| *v == id.0)
        .map(|(_, n)| *n)
        .unwrap_or("Control")
}

/// RuntimeId элемента как hex-строка ("2-1234567"). Пустой — "n?".
fn runtime_id_str(el: &IUIAutomationElement) -> String {
    let Ok(sa_ptr) = (unsafe { el.GetRuntimeId() }) else {
        return "n?".into();
    };
    let sa = unsafe { &*sa_ptr };
    // SAFEARRAY: cDims — число измерений, cbElements — размер элемента
    // (для runtime-id = 4, i32), количество элементов — в rgsabound[0].cElements.
    if sa.cDims == 0 || sa.cbElements != 4 || sa.pvData.is_null() {
        return "n?".into();
    }
    let count = sa.rgsabound.first().map(|b| b.cElements).unwrap_or(0) as usize;
    if count == 0 {
        return "n?".into();
    }
    let slice = unsafe { std::slice::from_raw_parts(sa.pvData.cast::<i32>(), count) };
    slice
        .iter()
        .map(|v| format!("{v:x}"))
        .collect::<Vec<_>>()
        .join("-")
}

/// UIA-дерево окна: BFS от корня, лимиты maxElements/maxDepth (контракт:
/// по умолчанию 2000/25). COM-блокирующий: вызывается в spawn_blocking с
/// таймаутом на стороне tools. Текст из дерева — НЕДОВЕРЕННЫЕ данные.
pub fn ui_tree(hwnd: isize, max_elements: usize, max_depth: usize) -> Result<String, CuError> {
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let result = ui_tree_inner(hwnd, max_elements, max_depth);
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}

fn ui_tree_inner(hwnd: isize, max_elements: usize, max_depth: usize) -> Result<String, CuError> {
    let auto: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| CuError::Native(format!("CoCreateInstance(CUIAutomation): {e}")))?
    };
    let root = unsafe { auto.ElementFromHandle(HWND(hwnd as *mut core::ffi::c_void)) }
        .map_err(|e| CuError::Native(format!("ElementFromHandle: {e}")))?;
    let true_cond = unsafe { auto.CreateTrueCondition() }
        .map_err(|e| CuError::Native(format!("CreateTrueCondition: {e}")))?;

    let mut lines: Vec<String> = Vec::new();
    let mut count = 0usize;
    let mut truncated = false;
    let mut queue: std::collections::VecDeque<(IUIAutomationElement, usize)> =
        std::collections::VecDeque::new();
    queue.push_back((root, 0));
    while let Some((el, depth)) = queue.pop_front() {
        if count >= max_elements {
            truncated = true;
            break;
        }
        count += 1;
        let name = unsafe { el.CurrentName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        let name = name.replace(['\n', '\r', '\t'], " ");
        let ct = unsafe { el.CurrentControlType() }
            .map(control_type_name)
            .unwrap_or("Control");
        let rid = runtime_id_str(&el);
        let rect_s = unsafe { el.CurrentBoundingRectangle() }
            .ok()
            .filter(|r| r.right > r.left && r.bottom > r.top)
            .map(|r| {
                format!(
                    " {}x{} @{},{}",
                    r.right - r.left,
                    r.bottom - r.top,
                    r.left,
                    r.top
                )
            })
            .unwrap_or_default();
        lines.push(format!("{}{ct} · {name} · [{rid}]{rect_s}", "  ".repeat(depth)));
        if depth >= max_depth {
            continue;
        }
        if let Ok(children) = unsafe { el.FindAll(TreeScope_Children, &true_cond) } {
            let n = unsafe { children.Length() }.unwrap_or(0);
            for i in 0..n {
                if let Ok(child) = unsafe { children.GetElement(i) } {
                    queue.push_back((child, depth + 1));
                }
            }
        }
    }
    if truncated {
        lines.push(format!("[обрезано: лимит {max_elements} элементов]"));
    }
    if lines.is_empty() {
        lines.push("(пустое дерево UIA)".into());
    }
    Ok(lines.join("\n"))
}

// ---------------------------------------------------------------------------
// Тесты (чистые функции; win32-часть проверяется live-тестом, контракт 10b)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_mapping_common() {
        assert_eq!(key_to_vk("ctrl").map(|v| v.0), Some(VK_CONTROL.0));
        assert_eq!(key_to_vk("Enter").map(|v| v.0), Some(VK_RETURN.0));
        assert_eq!(key_to_vk("a").map(|v| v.0), Some(0x41));
        assert_eq!(key_to_vk("A").map(|v| v.0), Some(0x41));
        assert_eq!(key_to_vk("5").map(|v| v.0), Some(0x35));
        assert_eq!(key_to_vk("f5").map(|v| v.0), Some(0x74));
        assert_eq!(key_to_vk("f24").map(|v| v.0), Some(0x87));
        assert_eq!(key_to_vk("f25"), None);
        assert_eq!(key_to_vk("f100"), None);
        assert_eq!(key_to_vk("unknown-key"), None);
        assert_eq!(key_to_vk("ab"), None);
        assert_eq!(key_to_vk("backspace").map(|v| v.0), Some(VK_BACK.0));
    }

    #[test]
    fn text_events_line_breaks_and_unicode() {
        use TextEvent::*;
        // CRLF и одиночный CR и LF — каждый один Enter
        assert_eq!(text_events("a\r\nb"), vec![Unicode(0x61), Enter, Unicode(0x62)]);
        assert_eq!(text_events("a\rb"), vec![Unicode(0x61), Enter, Unicode(0x62)]);
        assert_eq!(text_events("a\nb"), vec![Unicode(0x61), Enter, Unicode(0x62)]);
        // кириллица
        assert_eq!(text_events("ж"), vec![Unicode(0x0436)]);
        // вне-BMP — суррогатная пара
        let ev = text_events("😀");
        assert_eq!(ev.len(), 2);
        assert!(matches!(ev[0], Unicode(0xD83D)) && matches!(ev[1], Unicode(0xDE00)));
        assert!(text_events("").is_empty());
    }

    #[test]
    fn mapping_absolute_requires_capture() {
        let live = Rect { x: 100, y: 50, w: 800, h: 600 };
        // нет снимка — SCREENSHOT_REQUIRED
        assert_eq!(
            map_point_inner(None, Some(live), 10.0, 10.0, false),
            Err(CuError::ScreenshotRequired)
        );
        // окно пропало — STALE_SNAPSHOT
        assert_eq!(
            map_point_inner(None, None, 10.0, 10.0, true),
            Err(CuError::StaleSnapshot)
        );
        // снимок есть, окно переехало — STALE_SNAPSHOT
        let cap = Capture { image_w: 800, image_h: 600, win: live };
        let moved = Rect { x: 120, y: 50, w: 800, h: 600 };
        assert_eq!(
            map_point_inner(Some(cap), Some(moved), 10.0, 10.0, false),
            Err(CuError::StaleSnapshot)
        );
        // нормальный маппинг: центр снимка → центр окна
        assert_eq!(map_point_inner(Some(cap), Some(live), 400.0, 300.0, false), Ok((500, 350)));
        // точка вне снимка
        assert!(matches!(
            map_point_inner(Some(cap), Some(live), 900.0, 10.0, false),
            Err(CuError::InvalidArgument(_))
        ));
    }

    #[test]
    fn mapping_relative_and_scale() {
        let live = Rect { x: 0, y: 0, w: 1000, h: 500 };
        // relative без снимка работает (0..999 → окно)
        assert_eq!(map_point_inner(None, Some(live), 500.0, 500.0, true), Ok((500, 250)));
        assert_eq!(map_point_inner(None, Some(live), 0.0, 0.0, true), Ok((0, 0)));
        assert_eq!(map_point_inner(None, Some(live), 999.0, 999.0, true), Ok((999, 500)));
        assert!(matches!(
            map_point_inner(None, Some(live), 1000.0, 0.0, true),
            Err(CuError::InvalidArgument(_))
        ));
        // снимок меньше окна (ресайз на модели): масштабируем
        let cap = Capture { image_w: 500, image_h: 250, win: live };
        assert_eq!(map_point_inner(Some(cap), Some(live), 250.0, 125.0, false), Ok((500, 250)));
    }

    #[test]
    fn abs_coord_virtual_desktop() {
        // основной монитор: 0..span → 0..65535
        assert_eq!(abs_coord(0, 0, 1920), 0);
        assert_eq!(abs_coord(1919, 0, 1920), 65535);
        // (960*65535)/1919 = 32784 (не ровно половина — деление на span-1)
        assert_eq!(abs_coord(960, 0, 1920), 32784);
        // два монитора: левее основного — отрицательные координаты
        assert_eq!(abs_coord(-1920, -1920, 3840), 0);
        assert_eq!(abs_coord(1919, -1920, 3840), 65535);
        assert_eq!(abs_coord(0, -1920, 3840), 32776);
        // span<=1 — деление на ноль не происходит
        assert_eq!(abs_coord(5, 0, 1), 0);
    }

    #[test]
    fn control_type_names() {
        assert_eq!(control_type_name(UIA_CONTROLTYPE_ID(50000)), "Button");
        assert_eq!(control_type_name(UIA_CONTROLTYPE_ID(50032)), "Window");
        assert_eq!(control_type_name(UIA_CONTROLTYPE_ID(50004)), "Edit");
        assert_eq!(control_type_name(UIA_CONTROLTYPE_ID(99999)), "Control");
    }

    #[test]
    fn held_mouse_guard_state() {
        // логика guard-а: disarm снимает кнопку, drop с Some — отпустит
        let mut held = HeldMouse::new(Button::Left);
        assert_eq!(held.button, Some(Button::Left));
        held.disarm();
        assert_eq!(held.button, None);
    }

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(CuError::ScreenshotRequired.code(), "SCREENSHOT_REQUIRED");
        assert_eq!(CuError::StaleSnapshot.code(), "STALE_SNAPSHOT");
        assert_eq!(CuError::NotForeground.code(), "NOT_FOREGROUND");
        assert!(CuError::ScreenshotRequired.to_string().contains("SCREENSHOT_REQUIRED"));
        assert!(CuError::StaleSnapshot.to_string().contains("STALE_SNAPSHOT"));
    }

    #[test]
    fn png_dims_from_data_url_parses_ihdr() {
        // минимальный «PNG»: сигнатура + IHDR с размерами 1568x882
        let mut png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes()); // длина чанка IHDR
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1568u32.to_be_bytes());
        png.extend_from_slice(&882u32.to_be_bytes());
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let url = format!("data:image/png;base64,{b64}");
        assert_eq!(png_dims_from_data_url(&url), Some((1568, 882)));
        // не-PNG и обрезанные данные — None
        assert_eq!(png_dims_from_data_url("data:image/png;base64,AAAA"), None);
        assert_eq!(png_dims_from_data_url("text/plain,abc"), None);
    }

    #[test]
    fn foreground_target_is_wellformed() {
        // В тестовом окружении есть окно в переднем плане (консоль тестов);
        // важно, что формат корректный и вызов не паникует. None тоже законно.
        if let Some(t) = foreground_target() {
            assert!(t.starts_with("pid=") || t.starts_with("window="), "{t}");
        }
    }

    #[test]
    fn input_permitted_fails_open() {
        // hwnd=0 → pid=0 → неизвестно → fail-open: не блокируем вызов
        assert_eq!(input_permitted(0), Some(true));
    }

    #[test]
    fn own_integrity_is_readable() {
        // Чтение собственного токена всегда доступно: RID — известный уровень
        // (Low 4096, Medium 8192, High 12288). Проверяет весь путь разбора SID.
        let il = process_integrity(std::process::id()).expect("собственный токен читается");
        assert!((4096..=16384).contains(&il), "неожиданный RID: {il}");
    }
}
