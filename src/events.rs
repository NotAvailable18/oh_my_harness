//! Глобальный мост «ядро → GUI»: ядро не знает про Tauri, оболочка регистрирует
//! эммитер один раз при старте (`set_emitter`). До регистрации emit — no-op (REPL,
//! тесты, CLI). События задачи 41226: `plan_updated`, `task_updated`,
//! `queue_updated`, `task_started`, `task_error`, `secretary_event`, `tts_audio`.

use serde_json::Value;
use std::sync::OnceLock;

type Emitter = dyn Fn(&str, Value) + Send + Sync + 'static;

static EMITTER: OnceLock<Box<Emitter>> = OnceLock::new();

/// Оболочка (Tauri) вызывает один раз в setup: closure шлёт событие в webview.
pub fn set_emitter(f: impl Fn(&str, Value) + Send + Sync + 'static) {
    // OnceLock: повторная регистрация игнорируется (первый эммитер — и есть нужный)
    EMITTER.set(Box::new(f)).ok();
}

/// Отправить событие GUI. Без эммитера — тихо.
pub fn emit(name: &str, payload: Value) {
    if let Some(f) = EMITTER.get() {
        f(name, payload);
    }
}
