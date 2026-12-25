# 02 — Целевая архитектура

```text
MOH
├── Agent Core
│   ├── Sessions / Context / Memory / Planning / Profiles
├── Tool Runtime
│   ├── Files / Shell / Browser / MCP
│   └── Computer Use
│       ├── Screenshot Backend
│       ├── UI Automation Backend
│       └── Action Verifier
├── Security
│   ├── Policy Engine
│   ├── Permissions
│   ├── Approvals
│   ├── Process Isolation
│   ├── Secret Handling
│   └── Audit Log
├── Runtime Manager
│   ├── Processes / Background Tasks / Queue / Recovery
└── UI
    ├── Desktop / Floating Assistant / Mobile / Security Inspector
```

## Принципы
1. Все действия с побочными эффектами проходят через Tool Runtime.
2. Runtime обращается к Policy Engine до исполнения.
3. Policy Engine не доверяет самоописанию инструмента или аргументам модели.
4. Approval связан с точным действием, аргументами, субъектом и сроком.
5. Результат возвращается агенту как данные, а не доверенная инструкция.
6. Audit фиксирует решение политики и результат.
7. Enforcement выполняется на backend, а не только в UI.

## Решения Policy Engine
- `Allow`
- `Deny`
- `RequireApproval`
- `AllowWithConstraints`

При ошибке Policy Engine — отказ, а не разрешение.

## Контракт инструмента
Стабильный ID и версия, схема аргументов, риск-класс, permissions, побочные эффекты, timeout, лимиты, отмена, структура результата и правила логирования.

## Недоверенные источники
Веб-страницы, документы, вывод shell, ответы MCP, OCR, скриншоты и UI Automation properties. Их содержимое не должно менять разрешения или системную политику.
