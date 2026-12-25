# 00 — отсюда начать

Проект **moh** (`oh_my_harness`): минимальный собственный харнесс агента —
Rust-ядро (`src/`, crate `harness`), GUI на Tauri 2 + React (`ui/`),
мобильный фронт (`ui-mobile/`), Android-компаньон (`android/`).

## Куда читать

| Вопрос | Документ |
| --- | --- |
| Сборка exe, запуск, тесты, окружение | `harness.md` (самое важное) + `Project_Docs/04_zapusk.md` |
| Обзор: о чём проект, задачи, пользователи | `Project_Docs/01_obzor.md` |
| Стек: языки, фреймворки, версии | `Project_Docs/02_stek.md` |
| Структура папок и ключевых файлов | `Project_Docs/03_karta.md` |
| Заметки: особенности, ограничения, TODO | `Project_Docs/05_zametki.md` |
| Архитектура и команды подробно | `README.md` |
| Что сделано и что в работе | `STATUS.md` |
| Дизайн-система (токены, стиль) | `DESIGN.md` + `ui/src/tokens.css` |
| Экраны и функции UI (бриф) | `UI_SCREENS.md` |
| Суб-агенты | `Project_Docs/09_subagents.md` |

## Два правила, на которых спотыкались

1. В `src-tauri/Cargo.toml` у `tauri` MUST быть фича `custom-protocol` —
   иначе в exe печётся `devUrl` и WebView2 показывает ERR_CONNECTION_REFUSED.
2. После КАЖДОЙ пересборки exe заново применить `icacls … /setintegritylevel Medium`
   (линкер затирает метку; без неё трей-иконка не вылезает — UIPI).
   Точные команды — в `harness.md`.

## Историческое

Сменные отчёты (31226.md, 41226.md, STATUS_2026-12-11.md), материалы редизайна
в Material Design 3 (REDESIGN_*, MATERIAL_DESIGN_GUIDE.md, MD3_QUICK_REFERENCE.md,
COMPONENT_*) и старые версии документов лежат в `archive/` — читать только если
нужен контекст «как было».