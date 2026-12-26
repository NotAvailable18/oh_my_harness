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

### Полный релиз (портативная папка)

Канонический путь — `npm run tauri build` из корня: он прогоняет
`beforeBuildCommand` (сборка `ui/dist` и `ui-mobile/dist`) и собирает
`moh-shell.exe` с фичей `custom-protocol` (фича уже зафиксирована в
`src-tauri/Cargo.toml`; `bundle.active = false`, поэтому инсталлятор не
создаётся — только exe). Вручную то же самое:

```bash
npm run ui:build
npm run mobile:build
cd src-tauri && cargo build --release   # ВАЖНО: изнутри src-tauri/, см. ниже
```

**Ловушка `--manifest-path`:** `cargo build --release --manifest-path
src-tauri\Cargo.toml` из корня НЕ работает. Cargo ищет `.cargo/config.toml`
от текущей директории, а не от манифеста, поэтому `target-dir = "../target"`
из `src-tauri/.cargo/config.toml` не применяется: объектные файлы уезжают в
длинный путь `src-tauri\target\release\build\ring-*\...` и `cl.exe` падает
с `error D8050` на C-коде ring (curve25519.c). Лечится только сборкой из
внутри `src-tauri/` (или tauri CLI, который сам делает cwd в манифест).

После ЛЮБОЙ пересборки exe линкер затирает метку целостности — заново
применить `icacls` (подробности в `harness.md`):

```
icacls "target\release\moh-shell.exe" /setintegritylevel Medium
icacls "target\release" /setintegritylevel "(OI)(CI)M"
```

Портативный пакет складывается в `release\moh-v<версия>-<дата>\`:
`moh-shell.exe`, `harness.json` (конфиг модели — из корня), `harness.md`,
`ЗАПУСК.txt`, `ui-mobile\dist` (для LAN-версии с телефона). Рабочие каталоги
(`.moh\`, `data\`, `webview2-data\`) создаются рядом с exe при первом запуске
и в репозиторий не кладутся. Метку `icacls Medium` применить и к exe в пакете.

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

## Android (android/)

```bash
# JDK 21, Android SDK: platform 37.2 (compileSdk 37, minor 2), build-tools 36.0.0.
# android\local.properties (не коммитится): sdk.dir=<путь к Android SDK>
android\gradlew.bat assembleDebug        # APK: android\app\build\outputs\apk\debug\app-debug.apk
android\gradlew.bat testDebugUnitTest    # JVM-тесты (260 шт.)
```

Версии: Gradle 9.9.4, AGP 9.5.3 (Kotlin встроен в AGP), Kotlin 2.5.0, Compose BOM 2026.12.00.
Сопряжение: сначала запусти `moh-shell` (LAN-порт 8787), затем на телефоне QR или «Ввести вручную». Эмулятор обращается к ПК как `10.0.2.2`.

## Версии окружения

- rustc 1.99.1 (проверено на машине), edition 2021; файл `rust-toolchain.toml` отсутствует.
- Node.js v26.13.0 (проверено); `.nvmrc` / `.python-version` отсутствуют.
- Платформа сборки: Windows (PowerShell/pwsh для exec-инструмента агента).

## CI

CI-конфигурации отсутствуют: нет `.github/workflows/`, `.gitlab-ci.yml`,
Dockerfile, docker-compose.yml. Сборка/тесты только локальные (команды выше).
