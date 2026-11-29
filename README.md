# harness — минимальный собственный харнесс

Rust-ядро агента: чат с persistent-контекстом, 5 инструментов, стриминг.
GUI (Tauri 2, glass-стиль из `UI_Plan/`) — Phase 2. Дизайн-решение: трей,
агентный стейт живёт в Rust, frontend только рендерер.

## Архитектура

```
src/
  config.rs   — harness.json + env (base_url, model, api_key_env, бюджет)
  session.rs  — JSONL-сессии (append-only, переживают рестарты)
                window_messages(): окно под бюджет, tool-группы не рвутся
  prompt.rs   — системный промпт ~1k токенов: кто я (name), задача (harness.md),
                workspace, платформа, правила
  llm.rs      — OpenAI-compatible SSE streaming, инкрементальный tool_calls
  tools.rs    — read_file / write_file / edit_file / exec / list_dir
                (пути за workspace запрещены; вывод exec усечён до 12k)
  agent.rs    — цикл: модель → tools → модель, до 12 раундов за ход
  main.rs     — REPL поверх того же ядра (/status /reset /exit)
```

Токен-бюджет против 44k из DSH:
- системный промпт ~400 токенов (а не 3.7k)
- 5 схем инструментов ~700 (а не 14k)
- вывод exec/read усечён (ring-limit вместо дампов на 12.8k)
- окно истории = последние группы сообщений до `context_budget_tokens`

## Запуск

```
cargo build
set DEEPSEEK_API_KEY=...        # или другой провайдер через harness.json
cargo run
```

Конфиг: `harness.json` в корне workspace (`api_key_env` задаёт имя env-переменной;
ключ не хранится в файле). Задача агента — `harness.md`, читается в промпт.

## Roadmap
- [x] Phase 1: Rust core + REPL
- [x] Phase 2a: раздумья/тулы/ответы в визуальном виде (REPL-рендер + `StreamEvent`)
- [x] Phase 2b: метрики — токены, время по фазам, ток/с (локально и от провайдера)
- [x] Phase 2c: frontend React/Vite по `UI_Plan/` (сайдбар воркспейсов → сессии,
      чат-таймлайн, инспектор метрик, композер, модалка настроек с секцией «Провайдеры»:
      загрузка моделей из `/v1/models`, vision-флаги, бюджет токенов, fake-режим)
- [~] Phase 2d: нативное окно `moh-shell` (собирается; запуск вне песочницы — см. `BUGS.md`)
- [ ] Phase 2e: история сессии из JSONL в GUI, отмена хода, диалог выбора папки
- [x] Phase 3: система скриншотов процесса — `xcap`, инструмент `screenshot`, PNG в `shots/`,
      подклейка картинки через OpenAI `image_url` на vision-моделях
- [ ] Phase 4: фоновые процессы + tail логов, approvals-очередь в трей

Состояние и известные баги: [STATUS.md](STATUS.md), [BUGS.md](BUGS.md).
Скриншоты интерфейса: `UI_Plan/shots/`.

## Тесты
```
cargo test                     # ядро: 32 unit + 1 integration (fake-ход без сети)
cd ui && npx vitest run        # frontend: format-хелперы, mock-бэкенд, монтирование App
```

GUI без живых запросов: `MOH_FAKE=1` (ядро) или mock-мост в браузере —
`npx vite preview --port 4173 --host 127.0.0.1`, затем `http://127.0.0.1:4173/?demo=1`.

## Скриншоты процесса (инструмент `screenshot`)

Агент снимает экран/окна через `xcap` и сохраняет PNG в `shots/` внутри воркспейса
(не в `UI_Plan/shots/` — там курируемые скриншоты интерфейса). Схема инструмента лежит
в `src/tools.rs`, правила «когда снимать» — в системном промпте (`src/prompt.rs`),
вся логика захвата — в `src/screenshots.rs`.

- `target="list"` — список снимаемых окон: `pid · заголовок · размер`. С него начинают,
  чтобы не гадать заголовок.
- `target="window"` + `title` (подстрока) или `pid` — снимок одного окна.
- `target="screen"` + `monitor` (0 = основной) — снимок монитора.

Если модель помечена как принимающая картинки (`images: true` в каталоге модели →
`Config.vision`), PNG сразу уходит следующим сообщением как OpenAI
`image_url` (`data:image/png;base64,…`, лимит 2 МБ) — модель реально «видит» результат.
Для обычной модели в ответ инструмента попадает путь, и агент ссылается на файл.

Снимок без агента (для smoke-тестов и документации):
```
cargo run -- shot --target list
cargo run -- shot --window "Moh" --label settings
cargo run -- shot --monitor 0 --label full-screen
```
Файлы в `shots/` в git не попадают (`.gitignore`).

