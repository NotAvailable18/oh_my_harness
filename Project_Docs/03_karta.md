# Карта проекта

```
oh_my_harness/
├── Cargo.toml / Cargo.lock        crate `harness` (ядро), зависимости только из 02_stek.md
├── package.json                   npm-скрипты-обёртки: tauri / ui:dev / ui:build / ui:test / core:test
├── harness.json                   конфиг workspace для ядра/REPL: name, base_url, model, api_key,
│                                  context_budget_tokens, max_tool_rounds, reasoning, show_reasoning, pretty
├── harness.md                     задача агента (читается в системный промпт)
├── README.md                      описание фич для пользователя
├── STATUS.md                      журнал «что сделано» + известные ограничения (534 стр.)
├── run_debug.ps1                  отладочный запуск нативного окна (вне песочницы)
├── .gitignore                     target/, node_modules/, dist/, shots/, .moh/, gui/, refs/
│
├── src/                           Rust-ядро, crate `harness` (~6.1k строк, lib + bin)
│   ├── lib.rs                     публичное лицо ядра: модули экспортируются, их делят REPL и Tauri-оболочка
│   ├── config.rs                  harness.json + env → Config; DEFAULT_MAX_ROUNDS=24;
│   │                              data_root(exe)=`.moh`, gui_dir=`.moh/gui`, migrate_gui()
│   ├── session.rs                 JSONL-сессии (append-only): window_messages() под бюджет,
│   │                              requestable() вырезает reasoning, timeline_blocks(), compact_line()
│   ├── prompt.rs                  системный промпт ~1k токенов (имя, задача, workspace, платформа);
│   │                              промпт профиля заменяет тело, шапка + «Allowed tools» остаются
│   ├── llm.rs                     OpenAI-compatible SSE: байтовый SseParser (чинит разрезанный UTF-8),
│   │                              reasoning_content/reasoning/reasoning_text, tool_calls по index, usage
│   ├── tools.rs                   схемы + исполнение: read_file / write_file / edit_file / exec /
│   │                              list_dir / screenshot / transcribe; schemas_for() фильтрует по профилю;
│   │                              пути за workspace (можно temp); execute_in_out(...) получает SttSettings
│   ├── agent.rs                   цикл модель → tools → модель; StreamEvent (RoundStart/RoundEnd,
│   │                              Reasoning, Delta, ToolStart/ToolEnd, Notice, CompactStart/End, TurnEnd)
│   ├── metrics.rs                 RoundMetrics / TurnStats: ttft, reasoning_ms, answer_ms, ток/с,
│   │                              ProviderTimings из `usage.timings`, stop_reason()
│   ├── compact.rs                 автосжатие: estimate_total, KEEP_GROUPS=5, порог compact_trigger
│   ├── profiles.rs                профили (`<exe>/.moh/gui/profiles.json`), встроенные codex/chat/review
│   ├── providers.rs               провайдеры/настройки GUI (`settings.json`), GET /v1/models,
│   │                              ModelInfo (context, images, audio, таблица уровней раздумий), context_budget
│   ├── workspaces.rs              реестр проектов + данные рядом с exe: sessions/media/temp,
│   │                              миграция старых `.moh`/`shots`, архив проектов и сессий
│   ├── attachments.rs             вложения в content-массив OpenAI (text / image_url / input_audio),
│   │                              неподдерживаемое возвращает `skipped`
│   ├── screenshots.rs             xcap: list / window(title|pid) / screen(monitor) → PNG в `temp/`
│   ├── mic.rs                     cpal → mono WAV PCM16 → base64 для `input_audio`
│   ├── stt.rs                     клиент STT-сервера voice_input (GigaAM-v4): multipart POST /v1/transcribe
│   │                              (file, language, text_mode) → {text, raw_text, mode}; /health, при его
│   │                              отсутствии — TCP-проверка; режимы off/tool/insert, замер времени запроса
│   ├── cancel.rs                  флаг отмены хода: GUI жмёт «стоп» → цикл и чтение SSE смотрят на него
│   │                              на каждом фрагменте, а не только между раундами
│   ├── files.rs                   обзор файлов проекта: список с типами, чтение текста с лимитом,
│   │                              путь не выпускается за папку проекта
│   ├── browser.rs                 CDP по HTTP (порт 9222): вкладки, открытие url, активация, закрытие,
│   │                              снимок окна; клик/ввод требуют WebSocket-сессии
│   │                              (wav base64 → текст с пунктуацией), режимы off|tool|insert
│   ├── projectinfo.rs             панель проекта с диска: README-фрагмент, стек по маркерам, карта
│   │                              (2 уровня), команды запуска, скриншоты, готовые `Project_Docs/`
│   ├── fake.rs                    скриптовый провайдер (`fake: true`) — весь пайплайн без сети/ключей
│   ├── render.rs                  REPL-рендер: секции раздумья, рамки инструментов, блок метрик, ANSI
│   └── main.rs                    REPL (`cargo run`): /status /reset /compact /reasoning /pretty /help /exit
│                                 + режим `harness shot --target list | --window | --monitor`
│
├── tests/                         integration-тесты ядра, без сети
│   ├── fake_turn.rs               полный ход на fake: раздумья → tool → ответ, метрики, reasoning в JSONL
│   ├── exec_powershell.rs         реальный запуск оболочки: pwsh/powershell по умолчанию, shell:"cmd", stderr+код
│   ├── compaction.rs              сжатие: порог, выключенное автосжатие, ручной `/compact`
│   └── round_cap.rs               лимит раундов и финальный раунд без инструментов
│
├── src-tauri/                     оболочка `moh-shell` (отдельный workspace)
│   ├── src/main.rs                ~35 Tauri-команд + трей + mirroring событий в `moh://event`
│   │                              run_turn/run_text, project_info/build_project_docs, compact_now,
│   │                              context_report, session_stats, fetch_models, профили, архивы, mic_start/stop,
│   │                              stt_status (живой ли сервер) и stt_transcribe (WAV base64 → текст)
│   ├── tauri.conf.json            окно 1280×820, decorations+transparent+windowEffects(acrylic),
│   │                              devUrl http://127.0.0.1:5173, frontendDist ../ui/dist, bundle.active=false
│   ├── capabilities/default.json  core:default + window:start-dragging + dialog:default
│   ├── .cargo/config.toml         target-dir = ../target (короткие пути для MSVC/ring)
│   ├── make-icon.mjs / make-ico.mjs  генерация icon.ico из icon.png
│   ├── icons/                     полный набор иконок (Win/macOS/iOS/Android)
│   └── gen/                       сгенерированные Tauri-схемы (в gitignore)
│
├── ui/                            React-frontend (`moh-ui`)
│   ├── index.html / vite.config.ts / tsconfig.json / package.json
│   ├── src/
│   │   ├── App.tsx (910)          состояние приложения: проекты → сессии, ходы, панели, эффекты загрузки
│   │   ├── types.ts (235)         формы, зеркало Rust-команд/событий
│   │   ├── styles.css (2577)      тёмный glass: полупрозрачные панели, acrylic-вуаль, clamp()-раскладка
│   │   ├── main.tsx               bootstrap + показ boot-ошибки в страницу
│   │   ├── lib/bridge.ts (763)    один мост, два бэкенда: реальный Tauri IPC или mock в браузере
│   │   ├── lib/attachments.ts     классификация файлов/голоса, права модели, silentWav
│   │   ├── lib/context.ts         бюджет контекста (зеркало providers::context_budget)
│   │   ├── lib/format.ts, ui.ts   форматирование токенов/времени, мелкие хелперы
│   │   ├── lib/stt.ts             решение «что делать с голосом»: off/tool/insert, точка индикатора,
│   │   │                          проверка, что вложение уже расшифровано
│   │   ├── components/Chat.tsx (951)          таймлайн хода: раздумья, карточки инструментов с полным
│   │   │                                      выводом, вложения-медиа, композер, пикеры модели/профиля/уровня;
│   │   │                                      при режиме insert транскрипт STT ложится в поле ввода
│   │   ├── components/Providers.tsx (610)     провайдер+модели: /models, флаги Изображения/Аудио, уровни раздумий
│   │   ├── components/Settings.tsx            настройки: бюджет, автосжатие и порог, раздумья, veil, fake,
│   │   │                                      и вкладка STT (url, режим, язык, головка, проверка сервера)
│   │   ├── components/Profiles.tsx            редактор профилей (id/имя/описание/промпт/чекбоксы тулов)
│   │   ├── components/Sidebar.tsx             проекты → сессии, архив, «Настройки», индикаторы
│   │   │                                      core · ipc · fake · stt
│   │   ├── components/Inspector.tsx           правая панель: Сессия · Метрики · Инструменты · Файлы · Браузер
│   │   │                                      (вкладка инструментов открывается и без метрик; файлы — список,
│   │   │                                      текст с подсветкой, картинки; браузер — вкладки CDP и снимок)
│   │   ├── components/ProjectPanel.tsx        панель проекта + кнопка «собрать Project_Docs» с пикером модели
│   │   ├── components/ProjectDialog.tsx       выбор папки проекта
│   │   ├── components/ModelPicker.tsx         поиск по моделям, группы по провайдерам
│   │   ├── components/ConfirmModal.tsx        own-модалка вместо confirm()/alert()
│   │   └── *.test.tsx / *.test.ts             81 vitest-тестов (13 файлов)
│   └── dist/                      сборка Vite (в gitignore)
│
├── UI_Plan/                       дизайн-референсы
│   ├── shots/                     21 скриншот нашего интерфейса (курируемые)
│   └── purpleflow_*.png            4 референса PurpleFlow (сайдбар, карточка, панель сессии, new chat)
│
├── refs/                          (в gitignore) NOTES.md — карта заимствования + клон `orca` (MIT, донор идей)
├── assets/                        исходники иконки и разбор снимков (png/py, часть в gitignore)
├── session.jsonl                  пример JSONL-сессии (в gitignore)
└── target/ | node_modules/ | ui/node_modules/   артефакты сборки (в gitignore)
```

## Данные runtime (не в репозитории)

- `<exe>/.moh/projects/<slug>-<wsid>/` — `sessions/*.jsonl`, `media/` (вложения), `temp/` (скриншоты, временные).
  В dev это `src-tauri/target/debug/.moh`. id проекта = FNV-1a от пути.
- `<exe>/.moh/gui/` — `settings.json`, `profiles.json`, `workspaces.json`, `archive.json`.
- `harness.json` проекта остаётся в папке проекта.
