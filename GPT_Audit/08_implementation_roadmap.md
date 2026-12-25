# 08 — План реализации

## Этап 0 — Baseline и карта кода
Зафиксировать ветку/commit, карту модулей, маршруты tool calls, API/IPC, файловые и процессные операции, тесты и команды сборки.

Готово, когда каждое утверждение связано с файлом/символом или помечено UNKNOWN.

## Этап 1 — Стабилизация и CI
Сборки, Rust tests, Clippy, rustfmt, frontend lint/typecheck/tests, dependency audit и regression tests.

Готово, когда проверки запускаются автоматически.

## Этап 2 — Security foundation
Единый runtime, Policy Engine, deny-by-default, ресурсные permissions, approvals, audit и secret handling.

Готово, когда ни один инструмент с побочными эффектами не обходит backend policy check.

## Этап 3 — Process и file safety
Process Manager, Job Objects, timeout/лимиты, отмена, path traversal/symlink/TOCTOU tests, diff и rollback.

Готово, когда отмена завершает дочерние процессы, а файловые операции ограничены проверенной областью.

## Этап 4 — Screenshot
Захват экрана/окна, координатные действия, DPI, привязка к окну, Action Verifier и Stop.

## Этап 5 — UI Tree
UI Automation bindings, окна/дерево, поиск/inspect, Invoke/SetValue/Select/Focus, лимиты и stale element handling.

## Этап 6 — Auto и комбинированная работа
Оценка UIA, fallback, совместная проверка Tree + Screenshot, разрешение конфликтов и телеметрия.

## Этап 7 — UI и расширения
Security Inspector, Approval UI, Computer Use Inspector, Process Monitor, memory search, checkpoints и recovery.

## Правило выпуска
Каждый этап должен иметь ADR/дизайн, список файлов, тест-план, тесты, критерии приёмки, миграции и план отката. Не переходить дальше без проверяемого результата.
