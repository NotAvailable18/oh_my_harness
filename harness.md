# harness.md — задача проекта

Цель: минимальный собственный харнесс агента. Rust-ядро + GUI на Tauri 2 в стиле
`UI_Plan/` (тёмный, полупрозрачный, blur-фон, без перегруза).

## Что должно быть
1. Чат с persistente-контекстом: сессии в JSONL, переживают рестарты, окно
   сообщений вписывается в бюджет (~8k токенов вместо 44k).
2. Агент знает: кто он (`config.name`), свои инструменты (схемы в параметре `tools`,
    ограниченные профилем), текущую задачу (этот файл), workspace root, платформу.
3. Инструменты: read_file, write_file, edit_file, exec (PowerShell по умолчанию),
    list_dir, screenshot. Вывод возвращается целиком в GUI (сворачиваемый блок).
   3b. Профили: разный системный промпт + разный набор инструментов; редактирование
    имени/описания/промпта/тулов в настройках, выбор профиля — только до начала чата.
4. GUI (фаза 2): Tauri 2, Acrylic/Blur фон по макетам UI_Plan, сворачивание в
   трей — бэк продолжает работу при закрытом окне; replay событий при
  reopen; approval-очередь в трее.

## Архитектурное решение
Один процесс = оркестратор + агент (как PurpleFlow: чаты, задачи, таймлайн), но вместо
внешних CLI-агентов — наш собственный Rust-агент на OpenAI-совместимых провайдерах.
Локальные модели — первые (llama.cpp / vLLM / Ollama / LM Studio), облако — опционально.
Карта заимствования: refs/NOTES.md (purpleflow — каркас оркестра и таймлайн; orca —
mail/gates-модель и computer-use протокол).

## Текущее состояние
- [x] Phase 1: Rust core (agent loop, JSONL session, SSE streaming, 5 tools, REPL)
- [ ] Phase 2: Tauri 2 GUI (glass style, tray, event bus) — layout по purpleflow:
      sidebar/сессии + чат + таймлайн + composer
- [ ] Phase 2.5: Оркестратор в Rust core: engine/gates/route/run.json (концепции
      purpleflow), стадии plan→implement→checks→review→finish; runners-инъекция
      для тестов оркестра без LLM
- [x] Phase 3: Система скриншотов процесса — xcap (окна/PID/экраны),
      инструмент screenshot → PNG → vision-модель через OpenAI image_url; снимок окна
      по PID процесса как визуальные доказательства
- [x] Phase 2f: Профили агента — `gui/profiles.json`, свой промпт + набор тулов,
      пикер в шапке чата, профиль заморожен в сессии после первого сообщения
- [ ] Phase 4: Полноценный Computer Use (UIA + ввод); протокол — с опорой на orca runtime.ps1

## Конвенции
- Reply in Russian to the user; code and identifiers in English.
- Никаких лишних зависимостей: только tokio/reqwest/serde/anyhow/chrono (+xcap и base64 в Phase 3).
- Системный промпт держим ~1k токенов; схемы инструментов — только в `tools`.
- Провайдер = OpenAI-compatible base_url; никаких привязок к cloud-SDK.
