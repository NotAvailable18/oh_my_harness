# 11 — Security Foundation: техническая спецификация первого этапа

Статус: черновик контрактов на согласование. Документы `00–09` остаются
исходной архитектурной концепцией; `10_verification.md` — фактический аудит
на commit `3ab0cc3`; этот документ — контракты и критерии приёмки, которые
фиксируются ДО реализации. Реализация идёт по этапам, по одному за раз.

## Четыре закреплённых правила (основа безопасности)

1. **Ни один инструмент не исполняется напрямую из UI** — только через Runtime
   и Policy Engine. UI — инициатор предложения, не источник полномочий.
2. **Ни один внешний контент не получает полномочий.** Сайт, MCP-ответ,
   содержимое файла, OCR, UI Tree — недоверенные данные. Полномочия выдаёт
   код, не данные.
3. **Ни один секрет не попадает в контекст модели.** Только ссылка на секрет с
   контролируемой подстановкой в момент использования; в логах — редация.
4. **Ни одна операция не считается успешной без проверки результата.**
   Включая Shell, Computer Use и файловые изменения. Неопределённое ≠ успех.

Замечание к аудиту: `P0: 0` в 10_verification.md означает лишь отсутствие
пунктов, классифицированных как P0 аудиторами — это не сертификат
безопасности.

---

## Этап 1. Browser Isolation и IPC ACL (P1)

**Статус: реализовано 25.12.2026.** Отклонения от буквального контракта:
вместо отдельных capability-профилей (`capabilities/`) гейт сделан на backend
по метке webview (`require_trusted_ui` + `is_panel`): 10 app-команд
(`read_text`, `project_files`, `read_attachment`, `read_image`,
`reveal_in_explorer`, `pick_folder`, `secretary_send`, `win_*`) и
`preview_html` отклоняют вызов из панели браузера; `browser_navigate` из
панели принимает только `https://` (доверенному UI — любые схемы, иначе ломается
`preview_html`/file-превью). `withGlobalTauri: false`; UI больше не читает
`window.__TAURI__` (использует `__TAURI_INTERNALS__` через
`@tauri-apps/api`), поэтому глобалка не нужна нигде. Тесты:
`embedded_browser::tests::panel_navigation_allows_only_http_https`,
`panel_label_detection`. HTTP из панели отклонён (контракт: только https);
allowlist хостов из конфигурации — отложено.

**Текущее состояние.** `embedded_browser.rs:49-52` грузит любой URL
(`Url::parse`, включая `file://`); `withGlobalTauri: true`
(`tauri.conf.json:13`) даёт externally-странице `window.__TAURI__`; app-команды
(`read_text`, `reveal_in_explorer`, `secretary_send`, …) не входят в ACL
(`gen/schemas/acl-manifests.json`) → любой сайт зовёт их все. Граница
доверия «веб-страница ↔ локальное приложение» сейчас не проведена.

**Контракт.**
- Веб-контент по умолчанию НЕ имеет IPC. Все полномочия webview выносятся
  в явный whitelist на два уровня:
  - **Уровень команды**: app-команды, безопасные для внешнего контента,
    помечаются и регистрируются отдельным ACL-профилем (`capabilities/`);
    остальные — только доверенному UI (origin `tauri://localhost`).
  - **Уровень origin**: `browser_navigate` принимает только scheme
    `https://` (опционально allowlist хостов из конфигурации); `file://`
    и прочие схемы — только из доверенного UI.
- Решение об origin проверяется на backend при каждом вызове команды
  (`WebviewUrl`/origin-заголовок), а не в frontend.
- `withGlobalTauri` остаётся только для доверенного окна; для browser-panel
  — по возможности `false` (тогда внешний контент не видит `__TAURI__`).

**Реализация (порядок внутри этапа).**
1. Allowlist scheme/hостов в `browser_navigate` + тест.
2. Разделение app-команд: критичные (`read_text`, `reveal_in_explorer`,
   `secretary_send`, `pick_folder`, команды окон) — за origin-проверку.
3. Отключение `withGlobalTauri` для browser-panel (если ломает UI — зафиксировать
   исключение и почему).

**Критерии приёмки.**
- Тест: navigation на `file:///C:/Windows/win.ini` и `javascript:` отклоняется.
- Тест (manual/integration): страница, загруженная во встроенный браузер,
  НЕ может вызвать `read_text` без явного allowance; доверенный UI может.
- Ручная проверка: пользовательские вкладки работают как прежде.

## Этап 2. Secret Manager и Redaction (P1)

**Статус: реализовано 25.12.2026.** Единая `redact()` в `src/redact.rs`
(эвристика SECRET_WORDS: token/key/secret/password/api_key/authorization;
формы A `KEY=value`, B `--key value`/`--key=value`, C `key: value`,
D `Bearer <токен>`; маскировка `***N симв.` с сохранением имени).
Применение в трёх точках контракта:
- session.jsonl: `session::tool_call_line` (аргументы tool_call) и результаты
  инструментов через `redact` в `agent.rs`;
- eprintln-логи: `agent.rs` (вывод инструментов), `llm.rs` (URL);
- `mcp_list` → `list_text_with`: env через `mask_env` (имена + маскированные
  значения), аргументы через `redact_args`;
- exec: секреты через env (поле `env` в схеме инструмента, `apply_env_vars` →
  `bgjobs::spawn_with_env`), а не в командной строке.
Отклонения от буквального контракта: ссылки вида `secret:mcp.github.token`
не реализованы — `secret:`-значения в mcp.json сводятся к маскированию в
`mcp_list` (модель видит имя и `***N симв.`); `mcp.json` остаётся открытым
(осознанный риск, зафиксирован контрактом); UI-панель MCP (`Mcp.tsx`) не
менялась — маскирование выполняется на backend до отправки в UI/модель.
Тесты: `redact::tests::*` (формы A–D, JSON-структуры, `mask_env`,
`redact_args`, ложные срабатывания), `session::tests` (tool_call_line),
`mcp::tests` (`list_text_with_masks_secrets`), `tools` (exec через env).
Итог: lib 210/210, src-tauri 62/62, ui tsc чисто, vitest 257/257.

**Текущее состояние.** Конкретные каналы утечки (не предположения):
- `mcp_list` отдаёт модели env целиком: `"env": s.env` (`mcp.rs:383`);
- env в открытом виде в `<conf>/mcp.json` (`mcp.rs:107-115`);
- UI показывает env без маскировки (`ui/src/components/Mcp.tsx:131`);
- session.jsonl пишет аргументы «без секретной чистки» (`session.rs:300-302`) →
  `TOKEN=…` из `mcp_add_server` попадает в журнал целиком;
- exec-секреты уходят в argv (`tools.rs:956-958`) и видны в process list;
- grep redact/mask по src — ноль совпаданий.

**Контракт.**
- Единая функция `redact(text) -> text`, применяемая в ТРЁХ точках:
  session.jsonl (аргументы/результаты), eprintln-логи, UI-представление
  секретов. Эвристика: значения ключевых слов (`token|key|secret|password|
  api_key|authorization`) маскируются `***N симв.`.
- Модель видит не значение, а ссылку: `secret:mcp.github.token`. Подстановка
  значения — только в момент использования (spawn процесса/env), никогда в
  истории сессии.
- `mcp_list` отдаёт env с именами и маскированными значениями.
- Exec: секреты (если есть) передаются через env/stdin, не в командной строке.
- `mcp.json` остаётся открытым (локальный файл конфигурации), но это
  фиксируется как осознанный риск; опционально — флаг `protect_file` на Windows.

**Критерии приёмки.**
- Тест: `mcp_add_server` с `env: {TOKEN=*** записывается в session.jsonl как
  `TOKEN=***`; повторный прогон redact-функции на существующем журнале не нужен
  (чистим на записи).
- Тест: `mcp_list` не содержит полного значения секрета.
- Тест: команда exec с `--token ***` в аргументе — в логах `***`.
- UI: панель MCP показывает маскированные значения.

## Этап 3. Exec Lifecycle и Job Objects (P1)

**Статус: реализовано 25.12.2026.** `src/job.rs` — `JobHandle`
(`CreateJobObjectW` + `KILL_ON_JOB_CLOSE`), хендл создаётся на каждый запуск.
Каждый `exec` (`tools.rs`) и bg-задача (`bgjobs.rs`) привязывают шелл к job-у;
отмена/таймаут закрывают хендл — ОС снимает ВЕСЬ дерево без taskkill. `exec`
принимает `stop: &StopRef` (агент и субагенты прокидывают флаг): при срабатывании
возвращает «cancelled» (не timed out), опрос 100 мс. Тесты приёмки:
`job::tests::job_close_kills_the_whole_tree`,
`tools::tests::exec_stop_returns_cancelled_and_kills_tree`,
`bgjobs::tests::stop_kills_grandchildren_via_job` (внук исчезает ≤ 2 с,
статус cancelled ≤ 2 с). Отклонения: (1) `taskkill` в bgjobs сохранён для
сирот после рестарта процесса-владельца и как fallback, если job не создался
или привязка не удалась; (2) попутно найден и исправлен дефект образца
`self_test_browser.rs`: лишнее поле `_pad3` раздувало структуру до 152 байт
при требуемых ядром 144 → `SetInformationJobObject` падал с
`ERROR_BAD_LENGTH`, и job браузера молча не работал с этапа 1; исправлено в
обоих местах. Не-Windows — заглушка с тем же API.

**Текущее состояние.** По таймауту и «остановке» убивается только шелл:
`kill_on_drop(true)` (`tools.rs:946`) — внуки под pwsh переживают; `taskkill /T`
есть только в bgjobs (`bgjobs.rs:360`) и в self_test_browser (`self_test_browser.rs:74-188`
— рабочий пример переиспользуем). StopFlag проверяется только МЕЖДУ вызовами
(`agent.rs:407`), исполняющийся exec не прерывается (висит до 600 с).

**Контракт.**
- Каждый `exec` (и bg-задача) получает Windows Job Object с
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (образец — `self_test_browser.rs`).
- Отмена/таймаут закрывает job handle → дерево убивается ОС, без taskkill.
- `exec` принимает `stop: StopFlag` (или канал): при срабатывании — закрыть
  job handle, вернуть «cancelled» (НЕ «timed out», НЕ успех).
- Статус `stopped` в UI отражает реальную гибель дерева (verify: job closed +
  дочерний процесс больше не существует — опционально `OpenProcess` проверка).

**Критерии приёмки.**
- Тест: `exec` запускает `pwsh -Command "Start-Process cmd /c 'ping -t 127.0.0.1 > $null'"`,
  затем stop → через 2 с процесс `cmd`/`ping` исчезли (Get-Process по PID-дереву).
- Тест: stop во время исполняющегося exec возвращает результат со статусом
  cancelled в течение ≤ 2 с, а не до таймаута.
- Тест: `exec_hundred_megabytes_keeps_ram_under_10mb` остаётся зелёным
  (см. этап 4 — он падает; после этапа 3 перепроверить).

## Этап 4. Красный тест и зависимости (P1)

**Статус: реализовано 25.12.2026.**
- `exec_ram`: после этапа 3 замер зелёный и стабилен — 2.3 МБ ± 1% на 10
  прогонах подряд (порог 10 МБ — четырёхкратный запас; обоснование в комментарии
  теста: рост — шум WorkingSetSize, приложение держит ≤ MAX_OUTPUT_BYTES на
  поток ≈ 128 КБ). Добавлена печать дельты в CI-логи. Прежние 16.7 МБ — путь
  до этапа 3.
- Зависимости: `rusqlite` 0.31→0.41 (`libsqlite3-sys` 0.28→0.39.1 — закрыт
  RUSTSEC-2026-0459/CVE-2026-119375), `serde_json` 1.0.154→1.0.157 (закрыты
  RUSTSEC-2026-0649/-0650/-0659), `serde`/`serde_core`/`serde_derive`
  1.0.229→1.0.230 и `pin-project-lite` 0.2.18→0.2.19 (yanked-предупреждения
  сняты). Минимальные версии, закрывающие advisories.
- Исключение: `chrono` 0.4.45 unmaintained (RUSTSEC-2026-0543) — фикс-версии
  нет вообще; гейт: `cargo audit --ignore RUSTSEC-2026-0543` → exit 0 (этап 5).
- Приёмка: `cargo test --offline --workspace` — 214+2 зелёные; `src-tauri`
  62/62; `cargo audit --ignore RUSTSEC-2026-0543` — 0 advisories, exit 0.

**Текущее состояние.** `tests/exec_ram.rs:44` падает (RSS +16.7 МБ > 10 МБ).
`cargo audit`: libsqlite3-sys 0.28 (RUSTSEC-2026-0459/CVE-2026-119375),
serde_json 1.0.154 (RUSTSEC-2026-0649/-0650 stack-overflow/-0659), chrono
0.4.45 (unmaintained) + 5 yanked.

**Контракт.**
- Разобраться с exec_ram: либо регрессия (чинить код — вероятно, после этапа 3
  замеры изменятся), либо метрика хрупкая (пересмотреть порог с обоснованием
  в комментарии теста, не «подгоняя» вслепую).
- Поднять: serde_json, libsqlite3-sys, chrono — минимальные версии,
  закрывающие advisories; прогнать полный `cargo test` (включая src-tauri
  workspace — он отдельный).
- `cargo audit` без critical/high (yanked — допустимо, зафиксировать).

**Критерии приёмки.** `cargo test --offline --workspace` — все зелёные;
`cargo audit` — 0 advisories (или письменное обоснование исключения).

## Этап 5. CI и автоматические проверки (P1, можно параллельно)

**Статус: реализовано 25.12.2026.** Гейт — `scripts/check.ps1`: одна команда,
10 шагов (fmt/clippy/test для обоих workspace, vitest + tsc для ui, audit обоих
Cargo.lock), exit 0 на чистом дереве, сводка проваленных шагов при exit 1.
CI — `.github/workflows/ci.yml`, делегирует той же команде (раннера GitHub
есть в remote). Документ по запуску — `12_zapusk.md` (в контракте назван
`04_zapusk.md`, но нумерация 00–11 занята — отклонение).

Разбор warning'ов: 23 clippy-warning + unrformatted файлы → 0 в обоих
workspace (`clippy --fix` + ручные правки: инициализаторы структур с
`..Default::default()`, `enumerate()`, `sort_by_key`, литеральные паттерны в
match вместо guards, const-блоки для ассертов-констант, `#[allow]` на
`fileindex::walk` (рекурсия) и `main::run_text` (11 IPC-аргументов)).
`cargo audit`: root — исключение chrono RUSTSEC-2026-0543 (фикса нет);
src-tauri — serde_json 1.0.154 → 1.0.157 (RUSTSEC-2026-0649/-0650/-0659),
остались 11 неблокирующих warnings (unmaintained/yanked/unsound glib —
Linux-зависимости tauri). Приёмка: гейт exit 0 (root tests, src-tauri 62,
ui 257, tsc, оба audit).

**Текущее состояние.** CI нет вообще; 23 clippy-warning, 23 unrformatted файла,
падающий тест живут в master.

**Контракт.**
- Workflow (GitHub Actions или локальный скрипт-гейт — выбрать; если CI-раннера
  нет, минимальная версия: `scripts/check.ps1` + документ в 04_zapusk.md):
  `cargo fmt --check` + `cargo clippy -D warnings` (после разбора текущих 23) +
  `cargo test --workspace` (harness и src-tauri) + `npm --prefix ui test` +
  `npx tsc --noEmit` + `cargo audit`.
- Скрипт должен быть запускаем локально одной командой; CI — та же команда.

**Критерии приёмки.** Одна команда на чистом дереве — exit 0; на сломанном —
exit ≠ 0 с понятным сообщением.

## Этап 6. Policy Engine и Approval Flow (P1)

**Текущее состояние.** Проверки размазаны: профили (`is_allowed`,
`agent.rs:480-488`), стоп-лист (`check_exec_safety`, `tools.rs:1544` — сам
назван «заглушкой до approval-flow»). Отсутствуют: журнал решений, подтверждение
конкретной операции. `ask_user` (QuestionCard) — это вопрос модели пользователю,
а НЕ защищённое подтверждение операции: пользователь подтверждает текст вопроса,
а не точные аргументы действия.

**Контракт.**
- Единая точка решения: `PolicyEngine::decide(action, args, context) -> Allow |
  Deny(reason) | Ask(user)` — перед КАЖДЫМ инструментом, независимо от пути
  (агент, субагент, UI-инициируемый).
- Журнал решений: каждый verdict (allow/deny/ask + решение пользователя) пишется
  в audit-лог с точными аргументами (после redaction, этап 2).
- Ask-flow: UI показывает ТОЧНЫЕ аргументы операции (команда, путь+diff для
  файлов, URL для браузера) и требует явного подтверждения; отсутствие ответа
  до таймаута = deny, не allow.
- Уровни: always-allow (чтение внутри workspace), ask (exec, запись вне
  workspace, внешняя навигация), always-deny (запрещённые паттерны).
  Конфигурация уровней — в профиле.

**Критерии приёмки.**
- Тест: exec вне always-allow проходит через Ask; в журнале есть запись
  «запрошено/подтверждено/отклонено» с аргументами.
- Тест: deny не достигает исполнителя (вызов не происходит).
- Тест: ask_user остаётся отдельным механизмом и не подменяет approval.

**Статус: реализовано 25.12.2026.** Единая точка — `policy::decide(tool,
args, workspace, levels) -> Verdict` в `src/policy.rs`: порядок deny_patterns →
check_exec_safety (exec/bg_exec) → always-allow → специфика (exec/bg_exec/web/
браузер → Ask; запись внутри workspace → Allow, вне → Ask; неизвестный
инструмент → Allow). Уровни настраиваются в профиле (`profiles::Profile.policy`,
`serde(default)`). Подтверждение — `approval::ApprovalRegistry` (id `ap{n}`,
одноразовый oneshot): таймаут (`approval_timeout_secs`, по умолчанию 300),
«стоп» или закрытый канал = отказ, не allow. Ask-flow в UI — карточка с
ТОЧНЫМИ аргументами (`approvalDetail`: команда для exec, путь+diff для
файлов, URL для браузера), кнопки «разрешить/отклонить», без ответа —
отклонено. Журнал — `audit::AuditLog` рядом с сессией (`audit.jsonl`, JSON
Lines, аргументы после redaction): `policy_decision` (allow/ask/deny),
`approval_request`, `approval_result`, actor `chat:{sid|repl}` /
`subagent:{id}`. Гейт стоит в `agent.rs` (чат/REPL) и `subagents.rs`
(субагенты, наследуют тот же реестр) — до исполнения инструмента; DENIED
возвращается как ToolOutcome, ход продолжается. GUI: события `approval` /
`approval_answered`, команды `answer_approval` / `pending_approvals` (IPC +
HTTP). Тесты: `tests/policy.rs` (4 — ask→approve, deny до исполнителя,
таймаут, ask_user отдельно), юнит-тесты в `policy.rs`/`approval.rs`/
`audit.rs`, `ApprovalCard` в `Chat.test.tsx` (3). Отклонение: контракт называет
`PolicyEngine::decide(action, args, context)` — реализовано как свободная
функция без структуры (состояние — только `PolicyLevels` из конфига/профиля);
`check_exec_safety` не переписан, а переиспользован как always-deny-слой.

## Этап 7. Audit Log (P1 — часть foundation, не откладывать)

**Текущее состояние.** Частично: сессия пишется в session.jsonl
(`session.rs:303-324`), отказы профиля видны как ok:false. Нет отдельного
журнала решений и событий безопасности; происхождение процесса (какой чат/
задача) не фиксируется (`bgjobs.rs:36-49`).

**Контракт.**
- Отдельный файл `audit.jsonl` (или таблица в существующей БД — выбрать проще;
  решение за реализацией, контракт — на содержимом): события `policy_decision`,
  `approval_request/approval_result`, `secret_substitution`, `exec_start/
  exec_end`, `file_write`, `mcp_server_added`, `config_changed`.
- Каждое событие: timestamp, session_id, actor (chat/task/subagent id),
  action, target, args (redacted), result.
- UI: вкладка/панель «Журнал решений» — фильтр по событию и сессии.

**Критерии приёмки.** Тест: прогон с exec + write_file + MCP-вызовом оставляет
в audit.jsonl по одному событию на операцию с корректным actor.

**Статус: реализовано 26.12.2026.** Журнал — тот же `audit::AuditLog`
(`audit.jsonl` рядом с сессией + глобальный `<conf>/audit.jsonl`), без БД.
События: `policy_decision` (allow/ask/deny, args после redaction),
`approval_request/approval_result`, `secret_substitution` (пишется до
redaction-записи, если redact изменил args), `exec_start/exec_end` (поле
`ms` — длительность; result "ok"/"error"), `file_write`, `mcp_server_added`,
`config_changed`. Запись: `agent.rs` — exec-ветка (start/end вокруг
`execute_in_out_session`), MCP-ветка (policy_decision до вызова; у MCP-
инструментов нет start/end-пар), `subagents.rs` — exec_end; GUI:
`save_profile`/`save_settings` → `config_changed`, `save_mcp` →
`mcp_server_added` (actor `gui:*`). Чтение: команда `audit_events`
(глобальный журнал + сессионный при паре проект+сессия, фильтр по событию,
свежие первыми) и HTTP `POST /api/audit_events`. UI: вкладка «Журнал
решений» в настройках (`AuditLog.tsx`) — фильтр по типу события и чекбокс
«только текущая сессия». Тесты: `tests/audit.rs` (2 — по событию на
операцию с actor `chat:{sid}` и redaction секретов с `secret_substitution`),
юнит-тесты в `audit.rs`. Отклонение: `exec_end` использует поле `ms`
(кратко), а не `duration_ms`; MCP-субагенты не логируют отдельного
policy_decision (у суб-агентов нет собственной MCP-ветки — идут через
реестр хаба).

## Этап 8. Файловая безопасность и rollback (P2)

**Текущее состояние.** `tools.rs` защищён (canonicalize + symlink-проверка +
тест `resolve_blocks_symlink_escape`), но: `files::resolve_inside`
(`files.rs:79-89`) канонализацию НЕ делает — symlink внутри workspace наружу
пройдёт; IPC `read_attachment`/`reveal_in_explorer` (`main.rs:758-774`) —
любой путь; TOCTOU между проверкой и open; нет backup/rollback (`edit_file`
пишет на место).

**Контракт.**
- `files::resolve_inside` — тот же механизм, что `tools::resolve()`
  (канонализация + отказ, не молчаливое схлопывание `..`).
- IPC-пути: привязка к workspace или allowlist папок данных (out_dir/media).
- Rollback: перед записью — копия в `.moh-backups/` (или журнал old_text в
  сессии — выбрать; контракт: одна команда/действие восстанавливает
  предыдущее состояние файла).
- TOCTOU: accept-the-risk с явным комментарием, ЛИБО open-with-flags
  (`CREATE_NEW` для write_file если файл новый и т.п.) — зафиксировать решение.

**Критерии приёмки.** Тест: symlink внутри workspace, ведущий наружу, отклоняется
через `files::resolve_inside`; тест: edit_file + restore восстанавливает
исходное содержимое побайтово.

**Статус: реализовано 26.12.2026.** `files::resolve_inside` делегирует
`tools::resolve()` — канонализация + отказ; `..`-путь вне корня больше не
схлопывается молча (тест обновлён: ожидает отказ), добавлен тест
`resolve_inside_blocks_symlink_escape` (симлинк внутри workspace, ведущий
наружу — отклоняется; при отсутствии dev-mode тест пропускается, как в
`tools::resolve_blocks_symlink_escape`). IPC: хелпер `check_ipc_path`
(`main.rs`) — канонализация ближайшим существующим предком, путь обязан
лежать внутри workspace ИЛИ в allowlist папок данных (каталог данных проекта
`sessions/media/temp` и каталог конфигурации GUI); команды
`read_attachment`/`reveal_in_explorer` получили параметр `workspace_id`;
UI: `bridge.ts` (`readAttachment`/`revealInExplorer` + `workspaceId`),
`App.tsx` и `Dashboard.tsx` передают id проекта. Rollback: `backup_before_write`
копирует существующий файл в `<root>/.moh-backups/<rel>/<ts>.bak` перед каждым
`write_file`/`edit_file` (ошибка backup = ошибка записи); новый инструмент
`restore_file {path}` — последняя копия побайтово обратно + cache_drop;
`restore_file` добавлен в policy (`write_file`-правило: Ask вне workspace),
в `agent.rs`/`subagents.rs` (file_write-события) и `audit::target_of`.
TOCTOU: accept-the-risk с явным комментарием у `backup_before_write` —
однопользовательское десктопное приложение, копия в `.moh-backups/` страхует
от потери данных. Тест `restore_file_restores_previous_content`: без копий —
отказ; edit_file + restore побайтово; write_file + restore откатывает.
Отклонение: allowlist папок данных ограничен каталогами проекта и conf —
`@путь`-вложения из внешних папок (Downloads) теперь требуют пути внутри
workspace; open-with-flags (CREATE_NEW) не вводился — backup достаточно.

## Этап 9. API, Origin, rate limits, WebSocket (P2)

**Текущее состояние.** LAN `0.0.0.0:8787` по умолчанию — это НЕ обязательно
ошибка (часть Android-компаньона), но: Origin не проверяется нигде, WS-токен
ходит в query (`api.rs:506-517`), admin-секрет вшит в HTML `/pair`, который
отдаётся на LAN-порту, нет rate limit, body limit = дефолт axum.

**Контракт.**
- LAN по умолчанию оставить, но задокументировать явно (решение по дизайну).
- Origin-проверка на `/ws` (и критичных POST): allowlist — localhost-origin
  + явный флаг «разрешить LAN-ориджины».
- WS: токен через Sec-WebSocket-Protocol или заголовок (не query); если query
  остаётся для совместимости — зафиксировать и добавить токен в deny-список логов.
- `/pair` HTML: admin-секрет выдавать только localhost-слушателю.
- Rate limit: per-device на `/api/*` (простой token bucket); body limit
  `DefaultBodyLimit` явно (например 2 MiB — зафиксировать значение).
- Токен в URL/логах прокси: проверить и задокументировать.

**Критерии приёмки.** Тест: WS-соединение с чужим Origin отклоняется; тест:
61-й запрос за минуту получает 429; `/pair` на LAN-порту без admin-секрета в HTML.

**Статус: реализовано 26.12.2026.** `lan_router`: слой `origin_guard` на всём
роутере — нет Origin (нативный клиент, его гейтит Bearer), same-origin и
localhost проходят; `MOH_ALLOW_LAN_ORIGINS=1` разрешает LAN-ориджины; иначе
403. Плюс явный `DefaultBodyLimit` 2 MiB. `require_bearer`: token bucket
60 запросов/мин на устройство, 61-й получает 429. `/pair` на LAN-порту
отдаёт HTML без admin-секрета — страница отключает admin-кнопки и
подсказывает открыть `http://127.0.0.1:<port>/pair` на самом ПК. Тесты:
`ws_origin_guard_rejects_foreign_origin`, `rate_limit_61st_request_gets_429`,
`lan_pair_page_hides_admin_secret_and_origin_guard`.

## Этап 10. Process Manager и Computer Use (P2/P3)

**Текущее состояние.** Computer Use — только perception (screenshot; UIA нет);
`BgJobInfo` не хранит источник (`bgjobs.rs:36-49`); координатных действий нет.

**Контракт (минимум этапа).**
- `BgJobInfo.source: {session_id, task_id}` — видно происхождение процесса.
- UI Process Manager: список живых процессов с source, стоп = реальный kill
  дерева (этап 3), статус после проверки (не «оптимистично»).
- Computer Use расширяется ПОСЛЕ foundation: новые действия (click/type)
  обязаны проходить через Policy Engine (этап 6) и Action Verifier
  (правило 4) — не раньше.

**Критерии приёмки.** Тест: bg-задача из чата A помечена source A; UI показывает
источник; остановка убивает дерево (проверка через Get-Process).

**Статус: реализовано 26.12.2026.** `BgJobInfo.source: JobSource { session_id,
task_id }`: `tools.rs` передаёт сессию вызывающего чата в
`bgjobs::exec_tool`, номер GUI-задачи берётся из `tasks.session_id`
(`db::by_session`; защитный `db::is_ready()` — в тестах db может быть не
инициализирован). Старые реестры `bgjobs.json` без поля читаются пустым
значением (`#[serde(default)]`). UI: список «Фон» и вкладка «Процессы»
показывают чип источника — `задача #N` или `чат XXXX`, полный id сессии в
подсказке строки. Остановка — реальный kill дерева (этап 3:
`stop_kills_running_job`, `stop_kills_grandchildren_via_job`; pid-проверка
через tasklist — аналог Get-Process). Тесты: `exec_tool_records_source_of_chat`
(источник чата, доезд до JSON, обратная совместимость реестра), UI-тесты
«показывает источник задачи» (BgJobs) и «задача #9» (Inspector). Computer Use
(click/type через Policy Engine и Action Verifier) — после foundation, по
контракту.

## Этап 10b. Computer Use: действия (click/type/key/scroll) через Policy Engine и Action Verifier

**Текущее состояние.** Только perception: инструмент `screenshot` (xcap,
PER_MONITOR_AWARE_V2, ресайз до 1568 px для модели); координатных действий и
UIA-дерева нет. Foundation закрыт (этап 10); контракт этапа 10 оставил закладку:
новые действия обязаны проходить через Policy Engine (этап 6) и Action Verifier.

**Референсы (изучены 26.12.2026).**
- DSH CUA (`@deepseek-ai/dsh-cua`, `dsh-cua-windows` внутри app.asar): строгие
  zod-схемы операций; координатный ввод привязан к последнему снимку окна
  (ошибки `SCREENSHOT_REQUIRED`, `STALE_SNAPSHOT`); результат — dispatch
  evidence (`dispatched`, `foregroundChanged`), а не «успех»; held-inputs между
  вызовами; typed-ошибки. Нативный слой — отдельный C#/.NET-хелпер (named pipe,
  Job Object) — не берём.
- DeskDive (lymvista/DeskDive, MIT/Apache-2.0, чистый Rust, крит `windows`
  0.62): SendInput-батчи с маркером мыши `dwExtraInfo=0x44445645`
  (Synthetic/External/Physical через LL-хуки), суррогатные пары, семантика
  CRLF/Shift+Return, «никогда не переигрывать частичный префикс», exact-HWND
  проверка foreground, UIA под Job Object-хелпером, `Unavailable`≠`Protected`.
- Решение (пользователь, 26.12.2026): портировать модули DeskDive (win32-ввод и
  UIA-паттерны) в наш крейт; скриншоты оставляем на xcap.

**Контракт (минимум этапа).**
1. `src/computer_use.rs` — слой окон и координат: перечисление окон
   (EnumWindows), видимые границы через `DWMWA_EXTENDED_FRAME_BOUNDS` (не тень),
   PID окна; маппинг координат «пиксели изображения, которое видит модель →
   пиксели окна → экран»; инвалидация при смене размера/положения окна или
   нового снимка — ошибки `SCREENSHOT_REQUIRED` (абсолютные координаты без
   снимка) и `STALE_SNAPSHOT`.
2. Ввод (SendInput): `move`, `click` (1/2), `scroll`, `drag`, `type_text`
   (UTF-16 суррогатные пары; CRLF/LF/CR → Enter; многострочный текст только в
   проверенный редактор), `press_key` (VK). Маркер мыши в `dwExtraInfo`; на пути
   ошибки — отпускание удержанных кнопок/клавиш (held-inputs).
3. UIA-дерево (`tree`): крит `windows` (фичи `Win32_UI_Accessibility`,
   `Win32_System_Com`, `Win32_System_Variant`); лимиты maxElements/maxDepth
   (по умолчанию 2000/25, как в DSH); обход в `spawn_blocking` с таймаутом;
   element id — непрозрачная строка (UIA RuntimeId); текст из дерева —
   недоверенные данные, политику не меняет.
4. Инструмент `computer` (один инструмент, enum действий
   move/click/scroll/drag/type/key/tree/focus/window_list); схема строго
   валидируется; `screenshot` остаётся отдельным инструментом.
5. Policy: `tree`/`window_list`/`focus`/`move` → Allow; `click`/`type`/`key`/
   `scroll`/`drag` → Ask по умолчанию (как `exec`), профиль может расширять
   через `levels.ask`; deny-список проверяется первым (как на этапе 6).
6. Action Verifier (правило 4): после ввода — точная проверка exact-HWND
   целевого окна (foreground ушёл → `failed`); результат пишется в audit log
   новым методом `audit.computer_action(actor, action, target, result, detail)`;
   результаты `dispatched | verified | failed | uncertain`; uncertain не
   выдаётся за успех (04 §G).
7. Безопасность: таймаут UIA; автоматический fallback с UIA на координаты без
   перепроверки окна/цели запрещён (04 §C); отмена/стоп — отпускание удержанного
   ввода.

**Критерии приёмки.**
- Юнит-тесты: маппинг координат (image→screen; STALE после resize;
  SCREENSHOT_REQUIRED); policy (`click`→Ask, `tree`→Allow, deny-случаи);
  отпускание held-ввода на пути ошибки.
- Audit: `computer_action` пишет строку с результатом; `events()` её возвращает.
- Live (вручную, фиксируется в статусе): фокус окна, ввод текста, проверка
  foreground и строки audit.
- Гейт `check.ps1` зелёный; UI-тесты не затронуты.

**Вне объёма этапа (фиксируется как ограничения):** UIA-хелпер вне процесса под
Job Object (follow-up при зависаниях COM); разделение `Unavailable`/`Protected`
для приватности; Auto mode (04 §C) — после tree+actions.

### 10b.1 Реализовано после этапа 10b (26.12.2026)

**Области авто-одобрения (counter «курице и яйцу»).** Карточка подтверждения
живёт в окне Moh, а инструменту часто нужно окно, которого там нет (свёрнуто/
позади) — каждый ввод требовал клика в Moh. В `ApprovalRegistry` добавлены
`AutoScope::Tool` («на сессию» — весь инструмент) и `AutoScope::Target(String)`
(«для этого окна» — только эта цель; для `computer` цель = окно,
`audit::target_of` → `pid=N` / `window=<title>`). GUI-карточка для `computer`
показывает кнопки «для этого окна» / «на сессию»; `answer_approval` принял
опциональный `scope` (Tauri-команда и `POST /api/answer_approval`). Правила
живут в реестре процесса; суб-агенты наследуют тот же Arc.

**Фоновый ввод (`background: true`).** У инструмента `computer` есть аргумент
`background`: ввод доставляется `PostMessageW` в целевое окно, не поднимая его
на передний план (окно Moh остаётся передним). Ограничение: PostMessage — это
сообщения, а не физический ввод; часть приложений (игры, raw-input, WPF/WinUI с
`EnableMouseInPointer`) их не обрабатывает — это начало направления «другие
варианты computer-use» (UIA-паттерны, SendInput с перехватом foreground).

**Прерывание реальным вводом и `computer_auto_approve`.** Модуль
`src/computer_control.rs`: флаг `ACTIVE` поднимается на время computer-хода и
опускается в конце хода / по кнопке «Остановить» (`computer_control_stop`).
LL-хуки (`WH_KEYBOARD_LL` + `WH_MOUSE_LL`, injected-события игнорируются по
`LLMHF_INJECTED`) детектят РЕАЛЬНЫЙ ввод пользователя во время управления —
это снимает флаг и вызывает колбэки; Moh-обвязка сбрасывает запомненные
авто-правила `computer` (`clear_auto("computer")`) — пользователь вмешался,
следующий вызов снова спросит подтверждение. Конфиг `computer_auto_approve`
(config.json) выключает подтверждения `computer` полностью. GUI получает
событие `computer_control` и показывает оверлей «🖱 Moh управляет компьютером —
{цель}» с кнопкой «Остановить».

**Robust focus («курица и яйцо», фикс).** Перед вводом в целевое окно:
`IsIconic` → `SW_RESTORE`, до 12 попыток × 50 мс на установку foreground, при
неудаче — `AttachThreadInput`-форс. Action Verifier по-прежнему проверяет
exact-HWND.

---

## Порядок работ (зафиксирован)

| № | Этап | Приоритет |
|---|---|---|
| 1 | Browser Isolation и IPC ACL | P1 |
| 2 | Secret Manager и Redaction | P1 |
| 3 | Exec Lifecycle и Job Objects | P1 |
| 4 | Красный тест и зависимости | P1 |
| 5 | CI и автоматические проверки | P1 (параллельно допустимо) |
| 6 | Policy Engine и Approval | P1 |
| 7 | Audit Log | P1 (часть foundation) |
| 8 | Файловая безопасность и rollback | P2 |
| 9 | API, Origin, rate limits, WebSocket | P2 |
| 10 | Process Manager и Computer Use | P2/P3 |
| 10b | Computer Use: действия через Policy Engine и Action Verifier | P3 |

Правило ведения: контракт этапа фиксируется в этом документе ДО кода;
изменение контракта — только по явной просьбе пользователя, не по ходу
реализации; каждый этап закрывается passing-тестами из «Критериев приёмки»
и отдельным коммитом.
