# 02 — Стек

## Языки и рантаймы

- **Rust** edition 2021 (корневой crate `harness` + отдельный workspace `src-tauri`/`moh-shell`)
- **TypeScript / React 18** (два Vite-проекта: `ui/` десктоп, `ui-mobile/` мобильный)
- **Node.js** v26.x (проверено на v26.13.0), npm

## Rust — ключевые зависимости (Cargo.toml)

| Crate | Версия | Назначение |
|---|---|---|
| tokio | 1 | async-рантайм (rt-multi-thread, process, net) |
| reqwest | 0.12 | HTTP/SSE к LLM, rustls-tls |
| serde / serde_json | 1 | сериализация |
| rusqlite | 0.31 (bundled) | глобальный Todo (todo.db) |
| rmcp | 3.12.1 | MCP-клиент (transport-child-process) |
| xcap | 0.9 | снимки экрана/окон |
| image | 0.25 (png) | PNG-ресайз снимков |
| cpal | 0.18.2 | звук (микрофон/STT) |
| windows | 0.62 | DPI-awareness, память процесса |
| anyhow / chrono / dirs / base64 / futures-util | — | утилиты |

Особенность: `[profile.dev.package."ring"]` и `"libsqlite3-sys"` с `debug = false` —
обход D8050 (длинная командная строка cl.exe в debug); override продублирован в
`src-tauri/Cargo.toml` (отдельный workspace).

## GUI — src-tauri (moh-shell)

- tauri 2 (tray-icon, unstable, webview-data-url), tauri-plugin-dialog 2
- chromiumoxide 0.9 — встроенный браузер
- axum 0.7 + tower-http 0.5 — HTTP/WS-мост для ui-mobile (:8787)

## Фронтенд — ui/ (moh-ui)

- react/react-dom ^18.3.1, three ^0.187, mermaid ^12.4.1
- vite ^5.4, typescript ^5.6, vitest ^2.1 + @testing-library/react ^16, jsdom ^25

## ui-mobile/ (moh-mobile)

- react/react-dom ^18.3, vite ^5.4, typescript ^5.6 — отдельный mobile-first проект,
  свои стили/компоненты; тестов нет.

## Корневой package.json (oh-my-harness)

- @tauri-apps/cli ^2.13.0 (dev), скрипты-прокси в ui/ и ui-mobile/

## Android (android/, дополнение)

- Kotlin 2.5.0, AGP 9.5.3, Gradle 9.9.4, Jetpack Compose (BOM 2026.12.00), Material 3, navigation-compose
- OkHttp 5.5.1 (HTTP и WebSocket, закрепление TLS), kotlinx-serialization-json 1.13.0, coroutines 1.11.0
- DataStore 1.3.0 (настройки, зашифрованный токен), CameraX 1.7.0 и ML Kit Barcode (QR)
- Media3 1.11.1 (озвучка), Coil 3.7.0 (вложения), multiplatform-markdown-renderer-m3 0.46.0 (ответы)
- minSdk 26, targetSdk 37, compileSdk 37 (minor 2)
