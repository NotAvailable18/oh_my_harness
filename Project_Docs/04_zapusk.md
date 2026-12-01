# Запуск, сборка, тесты

Все команды — из корня репозитория (`D:\AI\Documents\oh_my_harness`). Проверено на этой машине:
rustc/cargo 199.1, node v26.13.0.

## 1. Ядро (Rust)

```powershell
cargo build                 # crate harness (lib + bin)
cargo test                  # 74 unit (src) + 6 integration (tests/) — без сети
cargo test --offline        # то же, без обращения к registry
cargo run                   # REPL: чат с моделью из harness.json
```

REPL-команды: `/status`, `/reset`, `/compact`, `/reasoning`, `/pretty`, `/help`, `/exit`.

Конфиг ядра — `harness.json` в корне проекта (`api_key_env` задаёт имя env-переменной; ключ
в файле не хранится). Задача агента — `harness.md`, читается в системный промпт.
Для живого запроса нужен OpenAI-compatible сервер на `base_url` (в `harness.json` —
`http://127.0.0.1:8080/v1`):

```powershell
set DEEPSEEK_API_KEY=...    # если провайдер облачный и api_key_env так указан
cargo run
```

GUI без живых запросов (fake-провайдер, `fake: true` в настройках или `MOH_FAKE=1` для ядра):

```powershell
MOH_FAKE=1; cargo run       # PowerShell: $env:MOH_FAKE = "1"
```

Снимки экрана без агента (smoke-тест Phase 3, PNG ложатся в `temp/` проекта):

```powershell
cargo run -- shot --target list
cargo run -- shot --window "Moh" --label settings
cargo run -- shot --monitor 0 --label full-screen
```

## 2. Frontend

```powershell
npm install                 # в корне нужен только @tauri-apps/cli
cd ui; npm install          # react/vite/vitest/testing-library
npm run build               # vite build → ui/dist (обязателен перед tauri build)
npm run dev                 # dev-сервер http://127.0.0.1:5173 (strictPort)
npm test                    # vitest run: 50 тестов в 8 файлах
```

Из корня те же действия через обёртки:

```powershell
npm run ui:dev
npm run ui:build
npm run ui:test
npm run core:test           # cargo test --workspace
```

UI в браузере на mock-мосте (тот же React-код, без Tauri и без модели):

```powershell
cd ui; npx vite preview --port 4173 --host 127.0.0.1
# затем открыть http://127.0.0.1:4173/?demo=1
```

## 3. Нативное окно (Tauri 2)

```powershell
npm run tauri dev           # хук beforeDevCommand сам поднимает vite на 5173
npm run tauri build         # требует собранного ui/dist; bundle.active = false → без установщика
```

Запасной путь (ручная сборка + dev-сервер + exe):

```powershell
powershell -ExecutionPolicy Bypass -File .\run_debug.ps1
```

Он делает: `cargo build -p moh-shell` в `src-tauri/`, затем `node ui/node_modules/vite/bin/vite.js
--port 5173 --strictPort --host 127.0.0.1`, затем `target\debug\moh-shell.exe`.

Важно: нативное окно **не стартует из песочницы** (`Failed to setup app: os error 5` при создании
WebView2) — только в обычном терминале.

## 4. Порядок типичной проверки

```powershell
cargo build && cargo test            # ядро
cd ui; npm install; npm run build    # frontend
npm test                             # vitest
cd ..; npm run tauri dev             # окно (вне песочницы)
```

## 5. Где искать артефакты и данные

- Бинарники: `target/debug/harness.exe`, `target/debug/moh-shell.exe`
  (`src-tauri/.cargo/config.toml` задаёт `target-dir = ../target`).
- Данные runtime: `<exe>/.moh/projects/<slug>-<wsid>/{sessions,media,temp}` и `<exe>/.moh/gui/`;
  в dev — `src-tauri/target/debug/.moh`.
- Скриншоты инструмента: `temp/` проекта; курируемые скриншоты UI — `UI_Plan/shots/`.
- `shots/`, `.moh/`, `gui/`, `target/`, `node_modules/`, `dist/`, `refs/` — в gitignore.
