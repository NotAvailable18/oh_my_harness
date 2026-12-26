# PORTING_PLAN — перенос agent-desktop + deepseek-harness в проект

Дата: 2026-12-26. Клоны: `refs/agent-desktop` (433a9ca, Apache-2.0), `refs/deepseek-harness` (22f5e5ba, MIT).
Карта извлечения: [refs/NOTES.md](refs/NOTES.md).

## Уже сделано (2026-12-26)

### 1. Computer Use — Фаза A проверена вживую ✅
- `npm install -g agent-desktop` v1.4.1, нативные бинарники на месте, `status`: Windows, accessibility granted.
- `agent-desktop snapshot --surface focused --compact` реально снимает окно (проверено на DSH GUI):
  дерево UIA с рефами `@<snapshot_id>:eN`, роли по-русски, available_actions.
- Канонический цикл для агента: `snapshot --skeleton --compact` → бурение `--root @ref` →
  `click '@sX:eN'` → `wait --element @ref --predicate actionable --timeout 5000`.
- Ошибки детерминированные (`STALE_REF`, `AMBIGUOUS_TARGET`, `TOOL_TIMEOUT`) с recovery-стратегиями
  и `disposition.retry ∈ {safe, unsafe}` — ретраить только при safe.
- Реф-мапа персистентна между процессами (`~/.agent-desktop`) — снимок один раз, клики потом.
- `batch` через stdin — один процесс на много действий (~100–300 мс на запуск снят).

**Следующий шаг (не сделан):** подключить `agent-desktop mcp` (stdio-MCP сервер:
`desktop_snapshot`/`desktop_click`/`desktop_type`/…) как MCP-коннектор проекта — тогда агента
наши инструменты появятся без exec-парсинга.

### 2. Ядро Rust — три портирования из DSH ✅ (все тесты зелёные, 255+)
| Что | Откуда в DSH | Где у нас |
|---|---|---|
| Ретраи LLM: 429/5xx/сеть/обрыв потока, экспоненциальный бэкофф 1с→2с + джиттер, только пока ничего не отдано модели | `packages/llm/llm-retry` | `src/llm.rs`: `LlmFail{retryable,msg}` + цикл в `chat_stream_opts`, MAX_RETRIES=2 |
| Таймаут MCP-вызовов: 120с → структурированная `ERROR: TOOL_TIMEOUT` видимая модели | `packages/guard/timeout-policy` | `src/agent.rs`: обёртка `tokio::time::timeout` на `mcp::call_by_name` |
| Ремонт сессии: битая/усечённая строка JSONL пропускается с предупреждением вместо падения всей загрузки | `packages/session/session-persistence-jsonl/format.ts` | `src/session.rs`: `load()` не падает, печатает счётчик восстановленных строк |

Loopguard: напоминание модели на первом повторе у нас **уже есть** (`agent.rs` Repeat-ветка) —
аналог DSH `repeat-tool-reminder`, детект сильнее (циклы из 2–3 вызовов).

## Очередь (приоритет)

1. **MCP-коннектор agent-desktop** — самый дешёвый путь к полноценному Computer Use:
   `mcp_connector_configure` со stdio `agent-desktop mcp`, проверить `desktop_snapshot` на живом окне.
2. **Прунинг старых tool-результатов перед суммаризацией** (`compact.rs`): обрезать гигантские
   результаты до N байт перед LLM-суммаризацией — резко дешевле. Дешёвая правка.
3. **Idle-дедлайн SSE**: между чанками потока (DSH `IdleWatchdog`) — защита от зависшего стрима,
   который не обрывается сам.
4. **Порт `crates/core` + `crates/windows`** (~870 KB Rust, path-зависимости воркспейса) —
   если MCP-путь упрётся (свои формы дерева, свои таймауты).LICENSE скопировать, атрибуцию
   «agent-desktop © Vercel Labs, Apache-2.0» — в THIRD_PARTY_NOTICES.
5. **Идеи из DSH-фронта** (`apps/web`, `packages/client/ui-*`): таймлайн хода, карточки тулзов —
   для нашего Tauri GUI.
6. **Версионирование формата сессии** (заголовок-строка) — отложить, ремонт уже есть.

## Лицензии
- agent-desktop: Apache-2.0, NOTICE нет — атрибуция в THIRD_PARTY_NOTICES + LICENSE при вендоринге.
- deepseek-harness: MIT — код резать с атрибуцией (как и остальные refs).