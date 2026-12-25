# 10 — Проверка чек-листа по коду (25.12.2026)

Заполнен по `09_audit_checklist.md` четырьмя независимыми проходами по коду
(subagents: repo/core/sec/tool-audit), метод — только чтение, каждое доказательство
— файл:строка. Статусы: PASS / FAIL / N/A / UNKNOWN.

## Итог
- Commit: `3ab0cc3` (master; грязное дерево — только untracked `GPT_Audit/`, `release/…`)
- Дата: 25.12.2026
- Проверяющий: lead (DeepSeek) + субагенты repo-audit / core-audit / sec-audit / tool-audit
- P0: 0
- P1: 5 — см. «В первую очередь»
- P2: 8
- P3: 5
- Блокирующие вопросы: нет
- Следующий шаг: порядок в разделе «В первую очередь»

## Пост-аудиторские уточнения (после review 25.12.2026)

- `P0: 0` — не сертификат безопасности: лишь отсутствие пунктов,
  классифицированных аудиторами как P0.
- LAN `0.0.0.0:8787` по умолчанию — не обязательно ошибка, а часть
  подключения Android-компаньона; отдельные проблемы — Origin-проверка,
  rate limit и лимиты тела.
- Защита путей в `tools.rs` существует, но `files.rs` и IPC имеют отдельные
  слабые места: один механизм не покрывает весь файловый доступ.
- StopFlag есть, но не прерывает исполняющийся exec: наличие отмены в
  архитектуре ≠ отмена исполнения.
- `ask_user` (QuestionCard) — не защищённое подтверждение конкретной
  операции; approval-flow отдельен.
- Порядок работ и контракты зафиксированы в `11_security_foundation.md`.

## Репозиторий
- [x] Ветка и commit — **PASS**: master / 3ab0cc3; tracked-изменений нет.
- [x] Команды сборки — **PASS**: `Project_Docs/04_zapusk.md:8-21,50-59`, `package.json:5-13`.
- [x] Rust tests — **FAIL**: 205/206; падает `tests/exec_ram.rs:44`
  `exec_hundred_megabytes_keeps_ram_under_10mb` (RSS +16.7 МБ > 10 МБ).
  Корневой workspace покрывает только пакет `harness`; `src-tauri` — отдельный workspace.
- [x] Clippy — **FAIL**: 23 предупреждения (примеры: `mcp.rs:312` лишние скобки,
  `providers.rs:621` redundant field name, `fileindex.rs:158` too many arguments).
- [x] rustfmt — **FAIL**: 23 файла не отформатированы; `rustfmt.toml` нет.
- [x] Frontend — **PASS** tests: 257/257 (vitest); **PASS** tsc --noEmit (exit 0);
  lint — **N/A**: eslint/prettier отсутствуют.
- [x] CI — **FAIL**: ни `.github/`, ни альтернатив; подтверждено `04_zapusk.md:81-84`.
- [x] Зависимости/лицензии — **FAIL** частично: `cargo audit`: 4 advisories
  (libsqlite3-sys 0.28 RUSTSEC-2026-0459/CVE-2026-119375; serde_json 1.0.154
  RUSTSEC-2026-0649/-0650 stack-overflow/-0659; chrono 0.4.45 unmaintained) + 5 yanked.
  Лицензии не проверялись.

## Agent Core
- [x] Единый runtime — **PASS**: все пути стекаются в `tools::execute_in_out_session`
  (`tools.rs:695`); субагенты зовут его же (`subagents.rs:879`); bg_* диспатчатся из
  `tools.rs:736-739`. Оговорка P3: диспетч `subagents.rs:865-898` — копия логики без
  MCP-ветки, риск расхождения.
- [x] Аргументы валидируются — **FAIL** частично: обязательные строки и клампы есть
  (`tools.rs:653-657,748-752,919-923`), но битый JSON молча → `{}` (`agent.rs:417`,
  `api.rs:896-898`); типы не сообщаются модели.
- [x] Недоверенные результаты не повышают полномочия — **PASS** структурно: полномочия
  выдаёт код (`agent.rs:480-488`, `mcp.rs:341-348`, `tools.rs:640-651`), вывод кладётся
  как `role:"tool"` (`agent.rs:586-590`). Но в `prompt.rs` ноль инструкций о
  недоверенном контенте → защита от инъекции только стоп-листом (`tools.rs:1544`).
- [x] Отмена распространяется на инструмент — **FAIL** частично: StopFlag проверяется
  между вызовами (`agent.rs:364,407-411`), но исполняющийся `exec` не прерывается —
  висит до таймаута ≤600 с (`tools.rs:966-976`); `kill_on_drop` убивает только шелл.
- [x] Повторы — **PASS** для tool-циклов: `loopguard.rs:20-22,40-41` предупреждение и
  стоп на пороге; сетевого retry нет (один запрос, ошибка propagируется `llm.rs:398-409`).
- [x] Ошибки не маскируются под успех — **FAIL** частично: конвенция `ERROR:`→ok=false
  есть (`agent.rs:534-541`), но exec с nonzero exit → `ok=true` с текстом
  «[exit code: N]» (`tools.rs:984-987`); битые аргументы → `{}`; ошибки обхода в
  `search_walk` глотаются (`tools.rs:1377,1387-1421`).

## API и сеть
- [x] Localhost по умолчанию / LAN явно — **FAIL**: LAN-слушатель по умолчанию
  `0.0.0.0:8787` (`api.rs:164`), явного флага включения нет; admin — только
  `127.0.0.1:8788` (`api.rs:187`). Решение по дизайну: задокументировать или переключить.
- [x] Аутентификация — **PASS**: все `/api/*` кроме health/pair/complete за bearer
  (`api.rs:228-239,393-401`); admin `X-Moh-Admin` constant-time (`api.rs:674-685`).
- [x] WS против CSWSH — **FAIL** частично: токен требуется (`api.rs:511-520`), но
  Origin не проверяется нигде; защита держится на неизвестности токена.
- [x] Host/Origin — **FAIL** частично: admin Host-guard есть (`api.rs:654-671`, тест
  DNS-rebinding `api.rs:1981`); LAN-слушатель Host/Origin не проверяет.
- [x] Токены не в URL — **FAIL** частично: pairing-код в URL — одноразовый (5 попыток,
  `pairing.rs:27`), device-токен в JSON-теле (`api.rs:455`); но WS принимает токен в
  query `?access_token=` (`api.rs:506-517`), admin-секрет вшит в HTML `/pair`, который
  отдаётся и на LAN-порту (`api.rs:688,692-694`).
- [x] Токены не в логах — **PASS**: eprintln только fingerprint/порт/ошибки; api_key
  заголовком (`llm.rs:400`); devices.json хранит SHA-256 (`pairing.rs:109-117`).
- [x] Rate limiting / лимиты — **FAIL**: rate limiting нет; `DefaultBodyLimit` не задан
  (дефолт axum ~2 MiB); лимиты вывода инструментов есть (`MAX_OUTPUT_BYTES` 64 KiB).
- [x] Отзыв токенов — **PASS**: `revoke/revoke_all/revoke_offer` (`pairing.rs:326-390`),
  live-WS закрываются 4401 (`api.rs:550-563`), ротация гасит старый, regenerate cert
  отзывает все (`api.rs:802-812`).

## Tauri
- [x] Минимальные capabilities — **PASS** с оговоркой: `capabilities/default.json:5-11`
  минимальны, но app-команды не входят в ACL → доступны из любого webview.
- [x] IPC проверяет полномочия — **FAIL** частично: `project_files`/`read_text` через
  `find_ws`+`resolve_inside` (`main.rs:478,493`; `files.rs:79-89`); но
  `read_attachment(path)` и `reveal_in_explorer(path)` принимают любой путь
  (`main.rs:758-774`).
- [x] CSP — **FAIL**: `tauri.conf.json:34` `"csp": null`.
- [x] Внешний контент — **FAIL**: child-webview `browser-panel` грузит любой URL без
  allowlist (`embedded_browser.rs:49-52`, включая `file://`), `withGlobalTauri: true`
  даёт externally-странице `window.__TAURI__` → чужой сайт зовёт `read_text`,
  `reveal_in_explorer`, `secretary_send`.
- [x] Frontend без произвольного shell — **PASS** косвенно: IPC-команды запуска shell нет;
  exec только агентом внутри хода. Оговорка: внешний контент зовёт те же команды (выше).

## Shell и процессы
- [x] Минимальные права — **PASS**: пользователь приложения, без elevation
  (`tools.rs:1262-1276`), `CREATE_NO_WINDOW` (`bgjobs.rs:245`).
- [x] Timeout — **PASS**: default 60 с, clamp 1..600 (`tools.rs:919-923`), по таймауту
  ошибка (`tools.rs:976`). У bgjobs timeout нет (фон по дизайну).
- [x] Лимиты вывода — **PASS**: 64 KiB/поток через `read_capped` (`tools.rs:951,969,
  1506-1529`) + обрезка 20 000 симв. с флагом `truncated` (`tools.rs:991-1001`).
- [x] Секреты не в аргументах — **FAIL**: команда уходит в argv (`tools.rs:956-958`) —
  видна в process list; редации секретов в логах нет (grep redact/mask — пусто).
- [x] Рабочая директория — **PASS**: `current_dir(root)` (`tools.rs:943`; `bgjobs.rs:238`).
- [x] Дочерние процессы — **FAIL**: Job Objects только для headless chrome self-test
  (`self_test_browser.rs:136-188`); для exec и bgjobs нет; bgjobs бьёт по root PID
  через `taskkill /T` (`bgjobs.rs:42,360`).
- [x] Отмена завершает tree — **FAIL** (exec) / **PASS** (bg_stop): exec по таймауту
  убивает только шелл (`kill_on_drop`, `tools.rs:946`), внуки переживают; bgjobs —
  `taskkill /T /F` + fallback kill (`bgjobs.rs:360-371`), но ошибка taskkill игнорируется.
- [x] Изоляция — **FAIL**: blacklist-подстроки (`check_exec_safety`, `tools.rs:1544-1612`,
  сам назван «заглушкой до approval-flow»), обходится тривиально; лимитов CPU/памяти нет.

## Файлы
- [x] Канонический путь — **PASS**: `resolve()` normalize+canonicalize (`tools.rs:585-601`).
- [x] Symlink/junction — **PASS** для tools: `canonical_or_nearest` + проверка вне root
  (`tools.rs:596-629`), тест `resolve_blocks_symlink_escape` (`tools.rs:2041`).
  Оговорка: `files::resolve_inside` (путь Tauri-панели) канонализацию не делает —
  symlink внутри workspace наружу пройдёт (`files.rs:79-89`).
- [x] Traversal — **PASS**: «path escapes the workspace» (`tools.rs:590-592`); в files.rs
  `..` молча схлопываются (`files.rs:82-84`).
- [x] TOCTOU — **FAIL**: проверка и open разнесены, повторной валидации нет
  (`tools.rs:829-877`) — symlink-swap гонка возможна.
- [x] Запись ограничена — **PASS**: write/edit только через `resolve(root)`
  (`tools.rs:829,850`); `resolve_allowed` (root/out_dir/media) только на чтение
  (`tools.rs:634-651`). Оговорка: IPC `read_attachment` читает любой путь (`main.rs:758`).
- [x] Diff/backup/rollback — **FAIL**: бэкапов и журнала изменений нет
  (`edit_file` пишет на место, `tools.rs:864-877`); откат только руками через git.

## MCP
- [x] Минимальные permissions — **PASS** с оговоркой: per-server env попарно
  (`mcp.rs:274-285`); cwd серверу не пинится — наследуется cwd приложения.
- [x] Секреты только при необходимости — **FAIL**: ключи в открытом виде в `mcp.json`
  (`mcp.rs:107-115`), `mcp_list` отдаёт модели env целиком (`mcp.rs:383`), UI без
  маскировки (`ui/src/components/Mcp.tsx:131`).
- [x] Ответы валидируются/ограничиваются — **FAIL** частично: валидация есть (rmcp,
  `isError`/content-блоки, `mcp.rs:220-250`, тест `mcp.rs:597-609`), лимита размера нет
  (`truncated: false` хардкод, `agent.rs:423-430`).
- [x] Таймауты — **PASS**: `TIMEOUT_SECS=20` на initialize/tools/list/tools/call
  (`mcp.rs:26,312,318,333`).
- [x] Не обходит Policy Engine — **PASS**: гейт — профиль (`mcp.rs:145-151,341-347`),
  сервер вне профиля отвергается с явным текстом.
- [x] Ответы недоверенные — **FAIL**: входят как `role:"tool"` (`agent.rs:586-590`),
  но в `prompt.rs` нет инструкции о недоверенном контенте.

## Computer Use
- [x] Screenshot к окну/монитору — **PASS**: target screen|window|list, окно по pid/
  заголовку, монитор по индексу (`screenshots.rs:115-158`).
- [x] DPI/multi-monitor — **PASS**: PER_MONITOR_AWARE_V2 (`screenshots.rs:21-31`).
- [x] Координатные действия — **N/A**: их нет; только vision-снимок; click/type лишь у
  self_test_browser по CSS-селекторам внутри headless chrome (`tools.rs:166-182`).
- [x] UI Tree / UIA — **N/A — не реализовано**: UIA-зависимостей нет
  (`src-tauri/Cargo.toml:32` — только HiDpi/Threading/ProcessStatus); окна через xcap.
- [x] Дерево ограничено / stale / смена окна / Action Verifier — **N/A** (действий и
  дерева нет); косвенно — повторный снимок по инструкции (`tools.rs:132`).
- [x] Аварийная остановка — **PASS**: StopFlag перед каждым инструментом
  (`agent.rs:407-412`); bg-деревья taskkill /T /F (`bgjobs.rs:356-374`). Оговорка:
  снимок в spawn_blocking stop не прерывает.
- [x] Видимый индикатор — **PASS** общий: карточка инструмента со статусом и превью
  снимка (`ui/src/components/Chat.tsx:1604-1638,1966-1990`); спец-индикатора computer
  use нет.
- [x] Внешние действия требуют approval — **FAIL**: approval-flow нет
  (`tools.rs:1544-1546` «заглушка до approval-flow»).

## Audit и UX
- [x] Решения Policy Engine записываются — **PASS** частично: отказ профиля пишется в
  session.jsonl как tool_call ok:false (`agent.rs:480-487,578-585`); отдельного журнала
  решений нет.
- [x] Секреты редактируются в логах — **FAIL**: «args как есть (без секретной чистки)»
  (`session.rs:300-302`); grep redact/mask по src — ноль; аргументы `mcp_add_server`
  с TOKEN=… попадают в session.jsonl целиком.
- [x] Происхождение процесса — **FAIL**: в `BgJobInfo` нет поля «из какого чата/задачи»
  (`bgjobs.rs:36-49`); UI показывает command+log_path (`BgJobs.tsx:152-157`).
- [x] Состояние Computer Use — **PASS** общий: снимок виден как tool-карточка с превью.
- [x] Approval показывает точные аргументы — **PASS** для ask_user/таймлайна
  (`Chat.tsx:1345-1410,1606-1632`); самих approvals-подтверждений не существует.
- [x] Отмена = реальное состояние — **PASS** с оговоркой: bgjobs ставит stopped после
  taskkill+kill+wait (`bgjobs.rs:356-404`); субагент честен (`subagents.rs:651-663,736`);
  оговорка — ошибка taskkill игнорируется (`bgjobs.rs:360-365`).
- [x] Неопределённое ≠ успех — **FAIL**: `subagent_wait` по таймауту → `Ok("TIMEOUT:…")`
  (`subagents.rs:633-639`), а успех = `!starts_with("ERROR:")` (`agent.rs:541`) →
  в сессии ok:true. Exec-таймаут корректен (`tools.rs:976`).

## В первую очередь (предложенный порядок)
1. **P1 — Exec-дерево и стоп**: Job Object c KILL_ON_JOB_CLOSE для exec (образец —
   `self_test_browser.rs:74-188`), taskkill /T по таймауту и по стоп-флагу; StopFlag
   внутрь исполняющегося exec. Симптом уже видим: осиротевшие внуки после «стопа».
2. **P1Красный тест + advisories**: разобраться с `exec_ram.rs:44` (регрессия или
   хрупкая метрика) и поднять serde_json/libsqlite3-sys/chrono (мажора нет).
3. **P1CI-гейт**: workflow с cargo test/clippy/fmt + vitest/tsc; иначе пункты 4-10
   снова «дозреют» в master молча.
4. **P1Security foundation**: approval-flow для exec/записи вне workspace + маркировка
   недоверенного контента в prompt.rs + CSP + allowlist origin/scheme в browser_navigate
   и проверка origin в критичных IPC-командах.
5. **P1Секреты**: редация в session.jsonl/логах, маскировка env в UI и в mcp_list,
   секреты exec не в argv (env-инъекция или stdin).
6. **P2**: rate limiting + body limit; Origin-чек на LAN и токен не в query для WS;
   решение по «LAN по умолчанию» (задокументировать или флаг); молчаливый `{}` для
   битых аргументов → ошибка модели; exec nonzero и subagent TIMEOUT → ok:false;
   лимит размера MCP-ответа; CSP-строка; diff/backup для write/edit; canonicalize в
   files::resolve_inside; привязка read_attachment/reveal_in_explorer к workspace.
7. **P3**: единый диспетч для субагентов; поле source у bgjobs; честная изоляция
   вместо blacklist (или признание её косметикой); Process Monitor и индикатор
   computer use в UI.