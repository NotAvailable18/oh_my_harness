# 05 — Runtime Manager и процессы

## Process Manager
Для каждого процесса хранить внутренний ID, PID, parent PID, session/task ID, источник запуска, executable, аргументы (с редактированием секретов), рабочую директорию, время, статус, exit code, логи и ограничения.

## Статусы
`Queued`, `Starting`, `Running`, `WaitingForApproval`, `Stopping`, `Completed`, `Failed`, `Cancelled`, `TimedOut`.

## Управление
Запуск, остановка, остановка дерева, статус, логи, timeout, лимиты ресурсов, очистка завершённых процессов и восстановление метаданных после рестарта.

На Windows исследовать Job Objects для контроля дочерних процессов.

## Отмена
```text
User Cancel
    |
Agent Task
    |
Tool Runtime
    |
Process / Browser / MCP / Computer Use
    |
Child Processes
```

Не показывать `Cancelled`, пока дочерние процессы реально не остановлены.

## Фоновые задачи
Хранить ID, состояние, прогресс, checkpoint, зависимости, retry policy, timeout, cancellation, результат и состояние восстановления.

Автоматически повторять только идемпотентные действия или операции с idempotency key. Не повторять без проверки покупку, отправку, публикацию или удаление.

## Источник процесса
В UI отображать источник: чат/сессия, фоновая задача, MCP, Computer Use или системная операция.
