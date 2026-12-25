# 03 — Карта документа

Структура репозитория и назначение ключевых файлов/папок.

## Корень

```
Cargo.toml        — корневой crate `harness` (агентное ядро), edition 2021
harness.json      — конфиг агента: base_url, model, api_key_env, бюджет контекста
README.md         — подробное описание архитектуры и команд запуска
STATUS.md         — статус проекта/задач
archive/          — исторические сменные отчёты (31226.md, 41226.md), старые
                    снапшоты статусов и материалы редизайна MD3
package.json      — npm-обвязка: скрипты-прокси (tauri, ui:*, mobile:*, core:test)
UI_Plan/          — дизайн-план glass-стиля GUI
assets/           — ассеты (harness.json); старая версия промпта — archive/harness_old.md
refs/, probe/, .mcp-test/ — вспомогательные материалы/проверки
```

## src/ — Rust-ядро агента

```
lib.rs / main.rs  — библиотека + REPL (/status /reset /exit)
config.rs         — harness.json + env (base_url, model, api_key_env, бюджет)
session.rs        — JSONL-сессии (append-only), окно под бюджет
prompt.rs         — системный промпт (~1k токенов), промпт профиля
llm.rs            — OpenAI-compatible SSE streaming, инкрементальный tool_calls
tools.rs          — read/write/edit/exec/list_dir/screenshot; schemas_for() по профилю
agent.rs          — цикл: модель → tools → модель, до 12 раундов за ход
profiles.rs       — профили (промпт + инструменты), .moh/gui/profiles.json
db.rs             — глобальные задачи: SQLite todo.db (<exe>/data)
notes.rs          — заметки notes.json; appcfg.rs — config.json (<exe>/data)
workspaces.rs     — реестр проектов (.moh/gui/workspaces.json), перенос данных
providers.rs      — провайдеры и каталог моделей
stt.rs / mic.rs   — голосовой ввод, VAD-авто-стоп; tts.rs — /v1/audio/speech
events.rs         — события ядра в GUI (moh://event)
compact.rs        — сжатие контекста конспектом; metrics.rs — метрики ходов
attachments.rs    — вложения; cancel.rs — отмена хода; mcp.rs — MCP-серверы
subagents.rs      — система суб-агентов: реестр (registry.json), цикл делегата,
                    чаты, входящие от главной модели, инструменты subagent_*
bgjobs.rs         — фоновые задачи: реестр в памяти + <exe>/data/bgjobs.json
                    (переживает вылет, сироты по PID), лог <temp>/bg/<id>.log,
                    инструменты bg_exec/bg_output/bg_list/bg_stop
screenshots.rs    — снимки; browser.rs — управление; ask.rs — вопросы пользователю
loopguard.rs      — защита от петель; fake.rs — мок-модель; render.rs, files.rs
projectinfo.rs    — документация проекта; fileindex.rs, skills.rs, websearch.rs,
shell_bridge.rs   — индекс файлов, навыки, веб-поиск, мост оболочки
```

## src-tauri/ — GUI-оболочка (moh-shell, отдельный workspace)

```
main.rs                  — точка входа Tauri, трей, API-мост :8787
api.rs                   — HTTP/WS-мост для ui-mobile (POST /api/<cmd>, /ws)
embedded_browser.rs      — встроенный браузер (chromiumoxide)
self_test_browser.rs     — изолированный headless-браузер для самопроверки UI
tauri.conf.json          — окно 1280x820 acrylic, devUrl :5173, bundle выключен
capabilities/, gen/      — permissions Tauri (генерация)
icons/                   — иконки + скрипты make-ico/make-icon (.mjs)
```

## ui/ — десктоп-фронтенд (React + Vite)

```
src/            — компоненты UI (чат, канбан, заметки, настройки…)
vite.config.ts  — dev-сервер :5173, ignored .tmpdir/.tmp (EBSY от редакторов)
dist/           — прод-сборка, раздаётся moh-shell
package.json    — vitest run (тесты src/**/*.test.{ts,tsx})
```

## ui-mobile/ — мобильный фронтенд

```
src/            — mobile-first React, свои стили/компоненты (темы CSS)
src/components/ — ChatTab, ChatView, BgStrip (фон), SubAgentsSheet (суб-агенты), Sheet, …
vite.config.ts  — dev :5174, прокси /api и /ws в :8787
```

## tests/ — интеграционные тесты Rust

```
ask_user.rs, compaction.rs, exec_powershell.rs, exec_ram.rs, fake_turn.rs,
loop_guard.rs, round_cap.rs, shot_resize_live.rs, stt.rs, todo_autorun.rs,
subagents.rs
```

## Мост и Android (дополнение)

```
src-tauri/src/tls.rs          — самоподписанный сертификат ECDSA P-256, отпечаток SHA-256 от DER
src-tauri/src/pairing.rs      — коды сопряжения, device-токены (только хэши), devices.json, отзыв
src-tauri/src/mdns.rs         — анонс _moh._tcp.local. (fp, name, v=1)
src-tauri/src/pair_page.html  — страница /pair (admin, 127.0.0.1:8788)
android/app/src/main/java/com/moh/companion/
  net/      MohHttp, MohSocket (WS, закрепление TLS), PinnedTls, Discovery (mDNS), dto/
  data/     репозитории по доменам (команды api.rs), local/: TokenVault, PairingStore, EventLog
  notify/   NotifyMapper, NotifyPolicy, NotifyPoster, ConnectionService, BootReceiver
  pairing/  parsePairingUri, PairingController
  ui/       chat/, assistant/, tasks/, notes/, projects/, profiles/, bg/, subagents/,
            settings/, more/, pairing/, nav/
```
