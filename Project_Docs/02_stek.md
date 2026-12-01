# Стек

Решение по файлам: `Cargo.toml`, `src-tauri/Cargo.toml`, `package.json`, `ui/package.json`,
`ui/vite.config.ts`, `ui/tsconfig.json`, `src-tauri/tauri.conf.json`.

## Rust — ядро (crate `harness`, edition 2021)

| crate | зачем |
|---|---|
| `tokio` 1 (`rt-multi-thread`, `macros`, `time`, `process`, `io-util`, `io-std`) | агентный цикл, стриминг, запуск shell |
| `reqwest` 0.12 (no default features; `stream`, `json`, `rustls-tls`) | OpenAI-compatible SSE-запросы |
| `serde` + `serde_json` | JSONL-сессии, схемы инструментов, конфиги |
| `anyhow` | ошибки по всему ядру |
| `chrono` (feature `serde`) | метки времени сессий/архива |
| `dirs` | домашние/прикладные пути |
| `futures-util` | потоки SSE |
| `xcap` 0.9 | снимки экранов/окон (Windows 8.1+, X11, macOS) — Phase 3 |
| `base64` 0.22 | PNG/аудио в `image_url` / `input_audio` |
| `cpal` 0.18.2 | нативный захват микрофона → WAV PCM16 (вместо WebM из MediaRecorder) |

Конвенция проекта: никаких лишних зависимостей — только tokio/reqwest/serde/anyhow/chrono
(+ xcap, base64, cpal, dirs).

## Rust — GUI-оболочка (`src-tauri`, пакет `moh-shell`, отдельный `[workspace]`)

- `tauri` 2 с feature `tray-icon` (трей: «Показать/скрыть», «Выход»); `build.rs` → `tauri-build`.
- `tauri-plugin-dialog` 2 — выбор папки проекта (браузерные `confirm/alert` в WebView2 не используются).
- `harness = { path = "../" }` — оболочка переиспользует то же ядро.
- `src-tauri/.cargo/config.toml`: `target-dir = "../target"` — MSVC падает (D8050) на длинных
  путях `src-tauri/target/...` при компиляции C из `ring`.

## Frontend (`ui`, `moh-ui`)

- **React 18** + **TypeScript 5.6** (`strict`, `noEmit`, `jsx: react-jsx`, target ES2022).
- **Vite 5.4** (dev-сервер на `127.0.0.1:5173`, `strictPort`, build target `es2021`, outDir `dist`);
  watch игнорирует `.tmpdir`/`*.tmp`, иначе chokidar ловит EBUSY от write/edit и роняет сервер.
- `@tauri-apps/api` ^2.1 — invoke/события; `@tauri-apps/cli` ^2.13 в корневом package.json.
- Тесты: **vitest 2** (environment `jsdom`, `include: src/**/*.test.{ts,tsx}`) + `@testing-library/react` 16.

## Прочее

- Иконки: Node-скрипты `src-tauri/make-icon.mjs` / `make-ico.mjs` (PNG-in-ICO), `assets/make_icon.py`;
  полный набор `src-tauri/icons/` (Win/macOS/iOS/Android). `bundle.active = false` — установщика нет.
- Отладка окна: `run_debug.ps1` (сборка + vite + `target/debug/moh-shell.exe`).
- LLM-транспорт: OpenAI-compatible chat completions с SSE; разбираются `reasoning_content` /
  `reasoning` / `reasoning_text`, `tool_calls` накапливаются по `index`, `usage.timings` (llama.cpp).

## Версии на этой машине

rustc 1.99.1, cargo 1.99.1, node v26.13.0. pwsh не установлен → `exec` использует Windows PowerShell.
