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
- [ ] Phase 2: Tauri 2 GUI (acrylic blur, sidebar/composer/inspector по UI_Plan)
- [ ] Phase 3: фоновые процессы + tail логов, approvals-очередь в трей
