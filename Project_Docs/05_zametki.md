# 05 — Заметки

## Особенности сборки

- **Обход D8050**: в debug-профиле cl.exe не может сохранить длинную командную строку
  в запись отладки (-Z7). Лечение — `[profile.dev.package."ring"]` и
  `"libsqlite3-sys"` с `debug = false`. Override **продублирован** в
  `src-tauri/Cargo.toml`, т.к. тот — отдельный workspace. Не удалять.
- Проверено 2026-12-02: ring 0.17.14 собирается без perl/nasm, cl.exe находится
  через vswhere.
- `src-tauri` — отдельный Cargo workspace (standalone), не часть корневого.

## Особенности фронтенда

- vite dev-сервер игнорирует `.tmpdir/` и `*.tmp` — редакторы (и наш write/edit)
  пишут через временный файл + rename; chokidar ловил бы EBUSY и ронял сервер.
- После изменения UI нужно пересобрать dist (`npm run ui:build`) и перезапустить
  приложение — moh-shell в проде отдаёт собранный dist.
- ui-mobile: разметка/стили с десктопным UI не общаяются; тот же бэкенд (:8787).
- Запись голоса в браузере телефона — только https или localhost; по http из LAN
  доступен только текстовый ввод.

## Ограничения

- bundle Tauri выключен (`"bundle": { "active": false }`) — только dev-запуск/ярлык.
- CSP отключён (`"security": { "csp": null }`).
- Пути за пределами workspace агенту запрещены (tools.rs).
- Цикл агента: до 12 раундов инструментов за ход (`max_tool_rounds` в harness.json).
- Нет CI, нет линтеров/форматтеров в скриптах.

## Данные

- Глобальные данные рядом с exe: `todo.db` (SQLite, bundled), `notes.json`,
  `config.json` в `<exe>/data`; GUI-конфиг — `.moh/gui/` (profiles.json,
  workspaces.json). Данные проекта переносится из `<root>/.moh` в
  `<exe>/.moh/projects/…` (workspaces.rs).

## TODO / хвосты

- Тесты ui-mobile отсутствуют.
- Не настроены clippy/rustfmt/eslint и CI.
- ui-mobile dev-порт :5174, десктоп :5173 — при параллельном запуске не конфликтуют.