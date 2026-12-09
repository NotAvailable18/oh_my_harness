//! Мост от ядровых инструментов к GUI-оболочке (src-tauri): `preview_html`
//! рендерит HTML во встроенной панели «Браузер» (child webview главного окна),
//! `self_test` управляет изолированным headless Chrome.
//! Оболочка регистрирует реализации при старте (`set_*`); в REPL/тестах мост
//! пуст — инструменты возвращают ошибку «оболочка не запущена».

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::OnceLock;

type PreviewFn = dyn Fn(String) -> Result<(), String> + Send + Sync;

type SelfTestFn = dyn Fn(
        String,
        serde_json::Value,
        PathBuf,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>>
    + Send
    + Sync;

static PREVIEW: OnceLock<Box<PreviewFn>> = OnceLock::new();
static SELF_TEST: OnceLock<Box<SelfTestFn>> = OnceLock::new();

/// Регистрация реализации preview_html (вызывается из setup src-tauri).
pub fn set_preview_html(f: impl Fn(String) -> Result<(), String> + Send + Sync + 'static) {
    let _ = PREVIEW.set(Box::new(f));
}

/// Регистрация реализации self_test (вызывается из setup src-tauri).
pub fn set_self_test(
    f: impl Fn(
            String,
            serde_json::Value,
            PathBuf,
        ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>>
        + Send
        + Sync
        + 'static,
) {
    let _ = SELF_TEST.set(Box::new(f));
}

/// Отрендерить HTML в панели «Браузер» главного окна. Вне GUI-оболочки — ошибка.
pub fn preview_html(html: String) -> Result<(), String> {
    match PREVIEW.get() {
        Some(f) => f(html),
        None => Err(
            "GUI-оболочка не запущена: preview_html доступен только внутри Tauri-приложения".into(),
        ),
    }
}

/// Выполнить action изолированного headless Chrome. Вне GUI-оболочки — ошибка.
pub async fn self_test(
    action: String,
    args: serde_json::Value,
    out_dir: PathBuf,
) -> Result<String, String> {
    match SELF_TEST.get() {
        Some(f) => f(action, args, out_dir).await,
        None => Err(
            "GUI-оболочка не запущена: self_test_browser доступен только внутри Tauri-приложения"
                .into(),
        ),
    }
}
