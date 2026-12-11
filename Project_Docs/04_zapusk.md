# 04 — Запуск

Источники команд: `package.json` (корень), `ui/package.json`, `ui-mobile/package.json`,
`src-tauri/Cargo.toml`, `tauri.conf.json`, `README.md`.

## Сборка

```bash
# Ядро (CLI/библиотека harness):
cargo build

# GUI (moh-shell, Tauri 2) — сборка вместе с фронтендами:
npm install                      # корень (tauri-cli)
npm install --prefix ui          # десктоп-фронтенд
npm install --prefix ui-mobile   # мобильный фронтенд
npm run tauri build              # или: cargo build внутри src-tauri/

# Только фронтенды:
npm run ui:build                 # ui/dist
npm run mobile:build             # ui-mobile/dist (для moh-shell)
```

## Запуск

```bash
# CLI/ядро локально:
set DEEPSEEK_API_KEY=...         # имя переменной задаёт api_key_env в harness.json
cargo run

# GUI в dev-режиме (vite-сервер :5173 + окно Tauri):
npm run tauri dev

# Прод: собрать ui (npm run ui:build) и запустить moh-shell из src-tauri/
# — он раздаёт уже собранный ui/dist.

# Мобильная версия (из LAN):
npm run tauri dev                # бэкенд + API-мост уже слушает 0.0.0.0:8787
npm run mobile:dev               # vite-dev мобильного UI: http://<ip-ПК>:5174
# прод: http://<ip-ПК>:8787 (moh-shell раздаёт ui-mobile/dist)
```

Переменные окружения:

- `<PROVIDER>_API_KEY` — ключ LLM; имя переменной указано в `api_key_env` файла
  `harness.json` (сам ключ в файле не хранится). Пример из README: `DEEPSEEK_API_KEY`.
- `MOH_API_HOST` / `MOH_API_PORT` — переопределение адреса HTTP/WS-моста :8787.

Файл `.env.example` в репозитории нет; конфиг — `harness.json` в корне workspace.

## Тестирование

```bash
npm run core:test    # cargo test --workspace (Rust-ядро)
npm run ui:test      # vitest run в ui/ (jsdom, src/**/*.test.{ts,tsx})

# Вручную:
cargo test                                  # ядро
cd src-tauri && cargo test                 # moh-shell
```

Линтеры/форматтеры (clippy, rustfmt, eslint) в скриптах и CI не настроены.

## Версии окружения

- rustc 1.99.1 (проверено на машине), edition 2021; файл `rust-toolchain.toml` отсутствует.
- Node.js v26.13.0 (проверено); `.nvmrc` / `.python-version` отсутствуют.
- Платформа сборки: Windows (PowerShell/pwsh для exec-инструмента агента).

## CI

CI-конфигурации отсутствуют: нет `.github/workflows/`, `.gitlab-ci.yml`,
Dockerfile, docker-compose.yml. Сборка/тесты только локальные (команды выше).