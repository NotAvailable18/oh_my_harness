

## ⚠ САМОЕ ВАЖНОЕ — сборка exe

- В `src-tauri\Cargo.toml` у `tauri` MUST быть фича `custom-protocol`: именно она
  встраивает `ui/dist` в exe. Без неё обычный `cargo build --release` печёт в окно
  `devUrl` (`http://127.0.0.1:5173`) и WebView2 показывает ERR_CONNECTION_REFUSED.
  Фичу автоматически добавляет только `npm run tauri build`.
- После КАЖДОЙ пересборки exe линкер затирает метку целостности — см. ниже.

## ⚠ Метка целостности после КАЖДОЙ пересборки exe
Линкер затирает метку целостности, поэтому после любой сборки (`cargo build`,
в т.ч. `--release`) заново примени `icacls`:

```
icacls "target\release\moh-shell.exe" /setintegritylevel Medium
icacls "target\release" /setintegritylevel "(OI)(CI)M"
```

(для debug-сборки — то же самое с `target\debug\moh-shell.exe`).
Без метки Medium приложение работает только с админом, а трей-иконка не
вылезает (UIPI). Кеш WebView2 лежит рядом с exe: `target\<профиль>\webview2-data\`
(`appDirectoriesOverride.localData` в `src-tauri\tauri.conf.json`) — не трогать.

## ⚠ Реестр окон: `get_window`, а не `get_webview_window`
Встроенный браузер добавляет в главное окно child-webview (`embedded_browser.rs`,
`Window::add_child`, feature unstable). После этого у окна «main» несколько webview,
и предикат tauri `Window::is_webview_window()` («все webview окна несут его label»)
даёт false — а `get_webview_window("main")` и `webview_windows()` фильтруют по нему
и молча возвращают None. Так в декабре отвалились трей-toggle, «Подключить телефон»
и команды сворачивания/разворачивания: окно живое, события получает, а хендлеры его
«не видят». Для управления окном использовать реестр окон: `app.get_window("main")`
и `app.windows()` (см. `main_window()` в `src-tauri/src/main.rs`).

## Документация проекта
- `Project_Docs/01_obzor.md` — обзор: о чём проект, задачи, пользователи.
- `Project_Docs/02_stek.md` — стек: языки, фреймворки, зависимости и версии.
- `Project_Docs/03_karta.md` — карта: структура папок, назначение ключевых файлов.
- `Project_Docs/04_zapusk.md` — сборка, запуск, тестирование, версии окружения, CI.
- `Project_Docs/05_zametki.md` — заметки: особенности, ограничения, TODO.
- `Project_Docs/06_plan_android_companion.md` — план Android-приложения и сопряжения (реализовано, см. раздел «Статус реализации»).
- `Project_Docs/09_subagents.md` — система суб-агентов: делегирование, инструменты `subagent_*`, реестр, чаты, общение, панель GUI.

## Быстрый справочник команд
- Сборка: см. `Project_Docs/04_zapusk.md#сборка`
- Полный релиз (портативная папка): см.
  `Project_Docs/04_zapusk.md#полный-релиз-портативная-папка`
- Запуск: см. `Project_Docs/04_zapusk.md#запуск`
- Тесты: см. `Project_Docs/04_zapusk.md#тестирование`
- Переменные окружения: `.env.example` + `Project_Docs/04_zapusk.md#запуск`

## Отпечатки источников
Метод: первые 16 hex-символов SHA-256 файла (строчными). Старые значения
(до 26.12.2026) были в формате, не воспроизводящемся стандартными
алгоритмами — заменены на проверяемый sha256-16.

- `Cargo.toml`: 9c951daaeb692058
- `package.json`: e80b21714b24d305
