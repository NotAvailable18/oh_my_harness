# STATUS — что сделано (2026-11-29, 05:40–07:10 Samara)

## Ядро (Rust, crate `harness`)

### Раздумья (reasoning) — было сломано, теперь работает
- `src/llm.rs`: байтовый буфер SSE (`SseParser`) — чинит разрезанные многобайтные UTF-8;
  разбирает `reasoning_content` (DeepSeek/llama.cpp), `reasoning`, `reasoning_text`;
  `tool_calls` накапливаются по `index`, а не склеиваются вперемешку.
- `ChatResult { text, reasoning, tool_calls, finish, usage, metrics }`.
- llama.cpp отдаёт раздумья **только** если в теле запроса есть `"reasoning": "on"` —
  добавлено в `harness.json`; режим прокидывается из конфига (`reasoning_mode`).
- Раздумья **не уходят обратно в модель**: `session::requestable()` вырезает ключ
  `reasoning` (`DISPLAY_ONLY_KEYS`), но JSONL на диске его хранит для реплея.

### Метрики
- `src/metrics.rs`: `RoundMetrics` (ttft, reasoning_ms, answer_ms, stream_ms, токены,
  `ProviderTimings` из `usage.timings` llama.cpp), `TurnStats` по ходу.
- Скорость: локальные ток/с по фазам + серверные `predicted_per_second` /
  `prompt_per_second` (взвешенные по раундам); `shares()` — доли времени для баров.
- `src/render.rs` (REPL): секции `◆ раздумье` с гуттером `│`, итог `◇ раздумье · N симв. · ≈X с`,
  ответ `▸ `, рамки инструментов `┌─ 🔧 name · args` / `└─ ✓ name · ms · size` с превью,
  блок метрик `╭ ход · …`; ANSI-цвет с фолбэком на `NO_COLOR`/не-TTY (Windows VT включается).
- `/reasoning` и `/pretty` — переключатели в REPL.

### Событийный слой для GUI
- `agent::StreamEvent`: `RoundStart / Reasoning / ReasoningEnd / Delta / ToolStart / ToolEnd /
  Notice / TurnEnd(&TurnStats)`; колбэки помечены `+ Send`, чтобы их можно было держать
  через `await` в Tauri-командах.
- Crate разделён на lib (`src/lib.rs`) + bin (`src/main.rs`) → GUI переиспользует то же ядро.

### Workspaces / sessions / providers / settings
- `src/workspaces.rs`: реестр `<root>/gui/workspaces.json`, сессии `<ws>/.moh/sessions/*.jsonl`,
  id воркспейса = FNV-1a от пути; `session_meta` (title, msg count, est tokens, mtime).
- `src/providers.rs`: `GET {base_url}/models` → `ModelInfo {id, context, images}`;
  vision определяется по `architecture.input_modalities` (и прочим подсказкам),
  если данных нет — `images: null` («неизвестно»), polity доводится вручную
  (`send_images: auto/true/false`); ключ берётся из env (`api_key_env`), в файле не хранится.
- `GuiSettings` → `effective_config(workspace, session)` собирает `Config` для хода.
- `MOH_FAKE=1` — env-override для fake-провайдера (без сети).

### Fake-провайдер
- `src/fake.rs`: скриптовый ход из 2 раундов (раздумья → `read_file` → раздумья → ответ),
  pacing 35 мс, синтетические `usage.timings` — тесты и скриншоты без живых запросов.

### Скриншоты процесса (Phase 3)
- Зависимости `xcap = "0.9"` (захват экрана/окон: Windows 8.1+, X11, macOS) и `base64`.
- `src/screenshots.rs`: `ShotRequest {target, title, pid, monitor, label}` → `capture()` кладёт
  PNG в `<воркспейс>/shots/<stamp>_<slug>.png` и возвращает `Shot {rel, width, height, bytes, subject}`;
  `window_list()` — снимаемые окна (`pid · заголовок · размер`), уменьшенные пропускаются;
  `png_data_url(path, 2MB)` — data-URL для vision-запроса.
- Инструмент `screenshot` в `src/tools.rs` (schema + execute): `target=list|window|screen`,
  захват блокирующий → `tokio::task::spawn_blocking`. Результат — строка
  `saved shots/….png (WxH, N КБ) — monitor/window …`, путь видит модель.
- «Как им пользоваться» объясняем самой системе: описание в схеме инструмента + правило в
  системном промпте (`src/prompt.rs`): после правок GUI сначала `target=list`, затем снимок окна.
- `Config.vision` (по умолчанию выкл; включается, если модель помечена `images: true` —
  см. `GuiSettings::effective_config`, либо `"vision": true` в harness.json). В `agent.rs`
  после успешного `screenshot` в сессию добавляется сообщение `user` с частью
  `image_url` (`data:image/png;base64,…`), то есть модель реально видит кадр.
- CLI без агента: `cargo run -- shot [--target screen|window|list] [--window TITLE] [--pid N]
  [--monitor N] [--label NAME]`. Проверено: `shot --target list` даёт окна, `shot --label smoke`
  пишет `shots/20261129-221112_smoke.png` 2560x1440. `shots/` в `.gitignore`.

## GUI (Tauri 2 + React + Vite)
- `src-tauri/` (`moh-shell`): команды `app_root, list_workspaces, add_workspace, remove_workspace,
  list_sessions, create_session, get_settings, save_settings, fetch_models, run_turn`;
  события потока → webview `moh://event` (round/reasoning/reasoning_end/delta/tool_start/
  tool_end/notice/turn_end/done). Окно: transparent + `windowEffects: { effects: ["acrylic"] }`.
  Ключ в JSON — **`windowEffects`** (camelCase): `WindowConfig` стоит с `deny_unknown_fields`,
  поэтому `window-effects` ронял приложение на парсинге конфига.
  `radius`/`state`/`color` действуют только на macOS, на Windows их можно не указывать.
  В Tauri `documentElement` получает класс `tauri`, а фон окна становится
  `rgba(42,42,46,.72)` — сплошной `#2a2a2e` полностью прятал бы acrylic-блюр.
- Окно без системной шапки (`decorations: false`): тянется за `data-tauri-drag-region`
  (шапка чата и строка бренда), кнопки-светофоры в сайдбаре работают — команды
  `win_minimize / win_toggle_maximize / win_hide`. Закрытие окна прячет его в трей
  (`CloseRequested → prevent_close + hide`), трей-меню: «Показать / скрыть окно», «Выход»
  (`TrayIconBuilder`, иконка приложения). Capability `default.json`: `core:default` +
  `core:window:allow-start-dragging` + `dialog:default`.
- «Развернуть на весь экран» без нативного maximize: decorated:false окно на maximize
  получает недоступные кнопки заголовка Windows и ломает таскбар, поэтому `win_toggle_maximize`
  ставит окно в `work_area()` монитора и хранит прежние координаты в `AppState.restored`.
- Пикер папок Windows: `tauri-plugin-dialog` (`blocking_pick_folder` → команда `pick_folder`).
  В mock-бэкенде `pickFolder()` возвращает `null`.
- Окно «Новый проект» (`ProjectDialog`): название, рабочая директория + «Обзор…», выбор иконки
  из глифов; `Workspace.icon` (Rust, `serde(default = "⧉")`) показывается в карточках сайдбара.
- Слайдеры прозрачности показывают именно прозрачность: `veil = 1 − значение`, дефолт
  `veil 0.24 / panel 0.28` (то есть 76% / 72% прозрачности).
- Пилла проекта в шапке чата открывает попменю проектов, а не настройки; пилла «раздумья»
  переключает показ блока раздумий. Из сайдбара убраны ромб-логотип и кнопка сворачивания
  панели (дублировала «⧈ панель» в шапке).
- Единый tint: центральная колонка без собственного фона, сайдбар и инспектор — один и тот же
  полупрозрачный чёрный (`.34/.42/.52`), вуаль окна `rgba(42,42,46,.55)`; скроллбары тонкие
  тёмные (системный белый на Windows выглядит багом).
- `color-scheme: dark` в `:root` + базовые стили полей: без него WebView2 рисует чекбоксы,
  `select`, поле пароля и autofill белыми. Чекбокс — свой квадратик с фиолетовым заполнением,
  у `select` тёмный фон, фиолетовая стрелка и тёмное `option`; иконки-кнопки `.x`
  (крестик/стрелка/корзина) получили hover-фон, иначе это нативная белая кнопка браузера.
- Панель инспектора сворачивается плавно: третья колонка сетки `auto`, ширина `.insp`
  анимируется в 0 (`cubic-bezier(.22,.61,.36,1)`), содержимое держит ширину, чтобы текст не
  перетекал; на узких экранах панель уезжает за правый край (`translateX(100%)`).
- Настройки — двухпанельная модалка (навигация слева: Провайдеры / Токены / Интерфейс).
  Фиксированный размер `min(62rem,94vw) × min(46rem,92vh)`: секции не меняют высоту,
  содержимое скроллится внутри `.set-body`; открытие — fade подложки + подъём/scale модалки
  (`modal-in`, отключается при `prefers-reduced-motion`).
  В `UiPrefs` (`src/providers.rs`, `#[serde(default)]`) лежат `veil`, `panel`, `bg`;
  `ui/src/lib/ui.ts` превращает их в CSS-переменные `--window-veil`, `--panel*`, `--bg` —
  живой предпросмотр прямо во время движения слайдеров, при «Отмена» значения откатываются.
- Провайдеры (`ui/src/components/Providers.tsx`) — три вида внутри правой панели:
  список карточек (точка статуса, чип `Custom`, отметка «активный», кнопки Модели/Изменить/Удалить),
  форма добавления (вкладки «Готовый провайдер» с пресетами llama.cpp/Ollama/DeepSeek/OpenAI/
  OpenRouter/Anthropic/Gemini и «Своя модель API»: ID по маске `^[a-z][a-z0-9_-]*$`, имя,
  Base URL, протокол, ключ или переменная) и каталог моделей (окно контекста, максимум
  токенов генерации, типы входа, таблица «уровень → значение API»). Каждое действие сразу
  сохраняется через `save_settings`.
  «Загрузить доступные» в форме провайдера сначала автосохраняет черновик (иначе Rust не
  найдёт провайдера в `settings.json`), а при «Отмена» черновик убирается (`ghost`-состояние),
  чтобы не плодить пустых провайдеров. Модель выбирается радио: в форме — `form.selected_model`,
  в каталоге — `provider.selected_model` (и `selected_model` глобально, если провайдер активный);
  `send_images` — маленький селект в шапке каталога.
  Вкладки формы называются `.ptabs`, а не `.seg`: `.seg` уже занят группой режима раздумий
  в композере чата, совпадение классов «расплывало» нижнюю строку чата.
  Вкладка «Токены» переименована в «Агент»: там только бюджет, раунды, режим раздумий,
  pretty/fake — модель, лимит генерации и картинки живут у провайдера.
- `ModelInfo` в Rust теперь хранит `display`, `max_output`, `reasoning_enabled`,
  `reasoning_levels[{level,api_value}]`; `merge_models` сохраняет пользовательские настройки
  модели при повторной загрузке из API. `max_output` уходит в `Config.max_tokens` → `max_tokens`
  запроса, а режим раздумий маппится на `reasoning_effort` по таблице уровней (`on` → `high`,
  `off` → `off`, `auto` → не слать). У провайдера появились `protocol` и `kind`.
- Нативное окно нельзя запустить из песочницы DSH: `moh-shell.exe` падает в
  `setup()` с «Отказано в доступе (os error 5)» (создание окна/WebView2 заблокировано).
  Отладка с блюром — **`npm run tauri dev`** в корне репозитория (корневой `package.json`
  + `@tauri-apps/cli`, хуки `beforeDevCommand`/`beforeBuildCommand` в конфиге поднимают и
  собирают UI сами), либо запасной `run_debug.ps1`. Оба варианта — вне песочницы.
  Иконки сгенерированы без зависимостей (`make-icon.mjs`, `make-ico.mjs`).
- `ui/`: три колонки — сайдбар (воркспейсы → светящийся активный → сессии), чат-таймлайн
  (раздумья сворачиваемые, карточки инструментов, ответы), инспектор метрик (live ток/с
  во время стрима + бары долей фазы + счётчики), композер; модалка настроек с вкладками
  **Провайдеры / Токены / Интерфейс**.
- Мост `ui/src/lib/bridge.ts`: реальный Tauri IPC или скриптовый mock (`?mock=1`), один и тот же
  контракт `Backend`. `?demo=1` прогоняет скриптовый ход при загрузке — для скриншотов.
- Токены палитры взяты из `UI_Plan/README.md` (bg #0b0b0f, поверхности rgba(255,255,255,.04–.07),
  акцент фиолетовый, моно для путей).

## Тесты
- Rust: 29 unit + 1 integration (`tests/fake_turn.rs`) — зелёные.
  Integration проверяет: раздумья стримятся, тул отработал, ответ собран, 2 раунда,
  скорость посчитана, `reasoning` вырезан из окна запроса и остался в JSONL.
- UI: 13 тестов vitest (format-хелперы, mock-бэкенд, монтирование App) — зелёные.
- `npm run build` собирает без ошибок.

## Скриншоты (`UI_Plan/shots/`)
| файл | что показывает |
|---|---|
| `01_projects_list.png` | список проектов (стартовый вид), подсказки-чипы, панель справа |
| `02_turn_timeline.png` | ход: бабл пользователя по центру, «Думал…», карточка тула, ответ |
| `03_reasoning_expanded.png` | развёрнутый блок раздумья |
| `04_metrics_panel.png` | вкладка Метрики: скорость, бары фаз, токены |
| `05_settings_providers.png` | настройки: два окна (навигация слева, секция справа), Провайдеры, модели, vision |
| `06_ui_transparency.png` | секция Интерфейс: слайдеры прозрачности окна/панелей, выбор цвета фона |
| `07_new_project.png` | окно создания проекта: имя, директория (пикер Windows), выбор иконки |
| `08_project_picker.png` | пикер проекта в шапке чата (открывается по пилле, а не настройками) |
| `09_providers_list.png` | список провайдеров: карточки, точка статуса, Custom, активный, Модели/Изменить/Удалить |
| `10_provider_form.png` | форма провайдера: вкладки (готовый/своя API), ID, имя, Base URL, протокол, ключ |
| `11_model_catalog.png` | каталог моделей: окно контекста, максимум генерации, типы входа, уровни раздумий |
| `12_chat_composer.png` | композер чата после починки (`.seg` больше не конфликтует с вкладками формы) |

### Редизайн под референсы PurpleFlow (вторая итерация)
Первая версия гуляла от скринов; вторая повторяет их структуру и палитру:
- узкий сайдбар: traffic-lights + логотип, «Создать», «Проекты» (карточки проекта с
  иконкой/путём/⋯), группа «Сегодня», карточки сессий с зелёной точкой и метками,
  внизу «Настройки» и точки-индикаторы суб-систем;
- три колонки: сайдбар / чат / правая панель с вкладками **Сессия · Метрики · Инструменты**
  и секциями Контекст / Агент / Окружение (key-value), как в `purpleflow_session_panel.png`;
- композер в две строки: сверху текст, снизу сегменты режима раздумий, модель и круглая send;
- раскладка целиком на вьюпорте: `html { font-size: clamp(13px, .7rem + .3vw, 17px) }`,
  колонки `clamp()` (сайдбар 13–20rem, панель 19–30rem через 24vw), текст ограничен `ch`,
  композер `min(100%, 78ch)`; брейкпоинты 72rem/48rem (панель и сайдбар становятся
  наложенными колонками) и 110rem (ultrawide: полоса контента не расползается);
- сайдбар по схеме пользователя: сначала список **проектов**, выбранный проект закрепляется
  карточкой над списком (плюс «← проекты»), сам список становится списком **сессий** проекта;
- пути переносятся по разделителям (`<wbr>`), а не посреди имени; сайдбар 244 px;
- типографика: Segoe UI Variable Text 14px/1.65, ответы 14.5px/1.75, заголовки 16px;
- пустое состояние по центру с подсказками (клик подставляет текст в поле);
- палитра: серое окно + **полупрозрачные чёрные** панели `rgba(0,0,0,.42–.68)` с
  волосковой границей `rgba(255,255,255,.08)`, радиусы 8–16, никаких свечений и
  цветных градиентов; фиолетовый только на кнопке send и логотипе;
- окно в Tauri transparent + acrylic → блюр даёт нативный эффект, CSS `backdrop-filter`
  остаётся фолбэком для браузера.

## Пример вывода REPL (fake-режим)
```
> Покажи структуру проекта
── раунд 1 ──
◆ раздумье
│ Файл прочитан. Соберу короткий ответ по структуре проекта.
◇ раздумье · 57 симв.
▸ Fake-ответ: это Rust-ядро харнесса — `src/` с агентным циклом, SSE-парсером, …
╭ ход · 1 раунд. · 290 мс
│ раздумье  144 мс ·    18 ток. · 125.0 ток/с
│ ответ     144 мс ·    43 ток. · 298.6 ток/с · сервер 41.5 ток/с (промпт 24.0 ток/с)
│ тулы        0 мс · 0 вызов.
│ токены   2 882 в / 61 из · первый симв. 0 мс
╰──────────
```

## Как запустить
```
cargo build && cargo test                      # ядро
cd ui && npm install && npm run build          # frontend
npx vite preview --port 4173 --host 127.0.0.1  # UI в браузере (mock)
   → http://127.0.0.1:4173/?demo=1
cargo run -p moh-shell                         # нативное окно (нужен frontend на devUrl)
```
`src-tauri/.cargo/config.toml` задаёт короткий target-dir (`../target`) — иначе MSVC
падает на длинных путях при компиляции `ring`.
