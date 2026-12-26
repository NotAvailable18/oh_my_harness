//! Состояние «Moh управляет компьютером» (computer use, этап 10b).
//!
//! Глобальный флаг `ACTIVE` + цель (`TARGET`): инструмент `computer` поднимает
//! флаг при каждом вызове, ход агента / команда «стоп» / реальное вводное
//! действие пользователя — опускают. GUI показывает оверлей по событию
//! `computer_control` (events.rs → Tauri) и кнопку «Остановить» (команда
//! `computer_control_stop`).
//!
//! Прерывание: низкоуровневый хук (WH_KEYBOARD_LL + WH_MOUSE_LL) ловит РЕАЛЬНЫЙ
//! ввод (клавиша вниз / кнопка мыши вниз) без флага INJECTED — собственный ввод
//! агента через SendInput несёт LLKHF_INJECTED и игнорируется. Прерывание
//! вызывает колбэки `on_interrupt` (главное: сброс авто-одобрений `computer`,
//! чтобы следующий вызов снова спросил подтверждение) и опускает флаг.
//!
//! Поток хука живёт до конца процесса: LL-хук требует собственного message
//! loop, поэтому GetMessageW крутится в выделенном потоке, установленный один
//! раз (`HOOK_STARTED`).

use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL,
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TARGET: Mutex<Option<String>> = Mutex::new(None);
/// Поток хука запускается один раз на процесс (LL-хук живёт в своём message loop).
static HOOK_STARTED: AtomicBool = AtomicBool::new(false);
/// Поколение цикла захвата окон (app-cast превью): begin++ → старый поток
/// sees изменение и завершается; конец управления тоже ++ → поток гаснет.
static CAST_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Колбэки прерывания: реальное вводное действие пользователя → сбросить
/// авто-одобрения (и другие последствия). Регистрируются один раз при старте.
static INTERRUPT_CBS: OnceLock<Mutex<Vec<Box<dyn Fn() + Send + Sync>>>> = OnceLock::new();

/// Управление включено (инструмент `computer` выполнялся в этом ходу).
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Цель управления (описание окна) — для оверлея GUI.
pub fn target() -> Option<String> {
    TARGET.lock().map(|t| t.clone()).unwrap_or(None)
}

/// Включить управление: флаг + цель + событие GUI. Вызывается инструментом
/// `computer` при каждом вызове (идемпотентно: повтор только обновляет цель).
pub fn begin(target_desc: Option<String>) {
    if let Ok(mut t) = TARGET.lock() {
        *t = target_desc;
    }
    let was = ACTIVE.swap(true, Ordering::AcqRel);
    ensure_hook();
    spawn_cast_loop();
    if !was {
        emit_event(true, target(), None);
    }
}

/// Выключить управление. `reason`: "turn_end" | "user_input" | "stop" | ...
/// Событие GUI — только если флаг действительно был поднят (один раз на вход).
/// Колбэки прерывания вызываются ТОЛЬКО при `"user_input"` (ручное вмешательство
/// пользователя — авто-одобрения должны быть сброшены).
pub fn end(reason: Option<&str>) {
    if !ACTIVE.swap(false, Ordering::AcqRel) {
        return;
    }
    CAST_GEN.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut t) = TARGET.lock() {
        *t = None;
    }
    emit_event(false, None, reason.map(str::to_string));
    if reason == Some("user_input") {
        if let Some(cbs) = INTERRUPT_CBS.get() {
            if let Ok(list) = cbs.lock() {
                for cb in list.iter() {
                    cb();
                }
            }
        }
    }
}

/// Зарегистрировать колбэк прерывания (вызывается при реальном вводе).
pub fn on_interrupt(f: impl Fn() + Send + Sync + 'static) {
    INTERRUPT_CBS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap()
        .push(Box::new(f));
}

fn emit_event(active: bool, target: Option<String>, reason: Option<String>) {
    crate::events::emit(
        "computer_control",
        json!({ "active": active, "target": target, "reason": reason }),
    );
}

/// Цикл app-cast превью (по мотивам DSH app-cast): пока управление активно,
/// раз в ~1.2с снимаем целевое окно (заголовок из цели после «—») и шлём
/// кадр в GUI событием `appcast_frame`. Ошибка захвата (окно закрылось) —
/// тихо пропускаем кадр; смена цели/конец управления завершают поток.
fn spawn_cast_loop() {
    use base64::Engine;
    let gen = CAST_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    std::thread::Builder::new()
        .name("appcast-cast".into())
        .spawn(move || {
            let mut last_target: Option<String> = None;
            loop {
                if !is_active() || CAST_GEN.load(Ordering::Acquire) != gen {
                    break;
                }
                let cur = target();
                // Цель сменилась — снимаем заново под новый заголовок.
                if cur != last_target {
                    last_target = cur.clone();
                }
                let dir = std::env::temp_dir().join("moh-appcast");
                let req = match cur.as_deref().and_then(|t| t.split_once('—').map(|(_, w)| w.trim().to_string())).filter(|w| !w.is_empty()) {
                    Some(title) => crate::screenshots::ShotRequest {
                        target: "window".into(),
                        title: Some(title),
                        pid: None,
                        monitor: None,
                        label: Some("cast".into()),
                    },
                    None => crate::screenshots::ShotRequest::default(),
                };
                match crate::screenshots::capture(&dir, "cast", &req) {
                    Ok(shot) => {
                        if let Ok(bytes) = std::fs::read(&shot.path) {
                            crate::events::emit(
                                "appcast_frame",
                                json!({
                                    "target": cur,
                                    "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
                                    "width": shot.width,
                                    "height": shot.height,
                                }),
                            );
                        }
                        let _ = std::fs::remove_file(&shot.path);
                    }
                    Err(_) => {}
                }
                std::thread::sleep(std::time::Duration::from_millis(1200));
            }
        })
        .ok();
}

/// Запустить поток хука один раз. Ошибка установки — не фатальна: управление
/// продолжает работать, просто прерывание реальным вводом не детектируется.
fn ensure_hook() {
    if HOOK_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::Builder::new()
        .name("computer-control-hook".into())
        .spawn(|| unsafe { hook_thread() })
        .ok();
}

unsafe fn hook_thread() {
    use windows::Win32::UI::WindowsAndMessaging::HOOKPROC;
    let proc: HOOKPROC = Some(ll_hook_proc);
    let kb = SetWindowsHookExW(WH_KEYBOARD_LL, proc, None, 0);
    let ms = SetWindowsHookExW(WH_MOUSE_LL, proc, None, 0);
    let mut msg = MSG::default();
    loop {
        // FALSE — WM_QUIT или ошибка: поток хука больше не нужен.
        let r = GetMessageW(&mut msg, None, 0, 0);
        if !r.as_bool() {
            break;
        }
    }
    if let Ok(h) = kb {
        let _ = UnhookWindowsHookEx(h);
    }
    if let Ok(h) = ms {
        let _ = UnhookWindowsHookEx(h);
    }
}

unsafe extern "system" fn ll_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        // Собственный ввод агента (SendInput) помечен LLMHF_INJECTED — игнор.
        let injected = (ms.flags & 1 /* LLMHF_INJECTED */) != 0;
        if !injected && is_active() {
            let msg = wparam.0 as u32;
            let real = matches!(
                msg,
                0x0100 // WM_KEYDOWN
                    | 0x0104 // WM_SYSKEYDOWN
                    | 0x0201 // WM_LBUTTONDOWN
                    | 0x0204 // WM_RBUTTONDOWN
                    | 0x0207 // WM_MBUTTONDOWN
                    | 0x020B // WM_XBUTTONDOWN
            );
            if real {
                end(Some("user_input"));
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn begin_end_state_and_callbacks() {
        // Колбэки считаются; end("user_input") должен их вызвать, end(other) — нет.
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        on_interrupt({
            let hits = hits.clone();
            move || {
                hits.fetch_add(1, Ordering::SeqCst);
            }
        });
        begin(Some("Тестовое окно".into()));
        assert!(is_active());
        assert_eq!(target().as_deref(), Some("Тестовое окно"));
        end(Some("turn_end"));
        assert!(!is_active());
        assert_eq!(target(), None);
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        begin(None);
        assert!(is_active());
        end(Some("user_input"));
        assert!(!is_active());
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Повторный end при уже снятом флаге — no-op (колбэки не повторяются).
        end(Some("user_input"));
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
}
