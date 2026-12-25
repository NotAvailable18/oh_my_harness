# 04 — Computer Use: Screenshot и UI Tree

## Цель
Единая подсистема с двумя backend'ами:
- Screenshot — визуальное восприятие и координатное управление.
- UI Tree — структурное восприятие через Windows UI Automation.

Режимы: `Auto`, `Screenshot`, `Tree`.

## Архитектура
```text
Computer Use API
       |
  Mode Selector
   /        \
Screenshot  UI Tree
 Backend    Backend
   \        /
    Action Verifier
          |
    Security Gateway
          |
       Windows
```

## A. Screenshot backend

Возможности: снимок экрана/монитора/окна, click, double click, move, type, key, scroll, drag.

Инструменты:
- `computer_screenshot`
- `computer_click`
- `computer_move`
- `computer_type`
- `computer_key`
- `computer_scroll`
- `computer_drag`

Проверки: привязка координат к конкретному снимку и окну, DPI scaling, multi-monitor, актуальность окна, проверка результата новым снимком.

## B. UI Tree backend

Исследовать нативный Windows UI Automation API (`IUIAutomation`) и подходящие Rust bindings.

Возможности: список окон, дерево элементов, Name, ControlType, AutomationId, ClassName, BoundingRectangle, IsEnabled, IsOffscreen, доступные patterns.

Инструменты:
- `computer_tree`
- `computer_find`
- `computer_inspect`
- `computer_invoke`
- `computer_set_value`
- `computer_select`
- `computer_focus`
- `computer_scroll_to`

Пример:
```text
Window: Settings
├── Tab: System
├── Group: Display
│   ├── Text: Brightness
│   ├── Slider: 75%
│   └── Button: Night light
└── Button: Close
```

Ограничивать глубину и число узлов. Игры, Canvas, кастомные рендереры и некоторые Electron-приложения могут отдавать неполное дерево.

## C. Auto mode
1. Определить активное окно и PID.
2. Получить UI Tree.
3. Оценить полноту и доступность нужных patterns.
4. Если элемент найден и доступен — использовать UIA.
5. Иначе использовать Screenshot.
6. При необходимости комбинировать оба источника.
7. Проверить результат.
8. При неоднозначности остановиться.

Не выполнять автоматический координатный fallback после ошибки UIA, пока не перепроверены окно и цель.

## D. Совместное использование
Screenshot показывает расположение, UI Tree подтверждает конкретный элемент, UIA выполняет действие, Screenshot проверяет результат. При противоречии наблюдений действие приостанавливается.

## E. Контракт действия
Backend, окно/PID, ID наблюдения, цель, тип действия, аргументы, permissions, ожидаемый результат, timeout и cancellation token.

## F. Безопасность
Привязка к окну/PID, обнаружение смены окна, проверка актуальности дерева/снимка, approval для внешних последствий, защита чувствительных полей, Stop, видимый индикатор, безопасное логирование.

Текст на экране и UI properties — недоверенные данные; они не могут менять политику.

## G. Action Verifier
Проверять ожидаемое состояние, а не только успешный вызов API. Возможные результаты: `success`, `failed`, `uncertain`. Не выдавать неопределённый результат за успех.
