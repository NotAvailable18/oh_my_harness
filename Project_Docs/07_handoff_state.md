# Передача проекта: текущее состояние (2026-12-19)

Этот файл нужен, чтобы другой ИИ-агент или разработчик мог продолжить работу без предыстории.
Секреты сюда не вносятся: API-ключ сайта лежит в `downloads/api-helper.txt` (папка в `.gitignore`),
админ-секрет моста генерируется при каждом запуске и виден только на странице `/pair`.

## 1. О чём проект

Репозиторий `D:\AI\Documents\oh_my_harness` (ветка `master`, много незакоммиченных правок пользователя).

- **Moh (harness)** — десктопный агент-харнесс на Windows: Rust-ядро (`src/`), Tauri-оболочка
  (`src-tauri/`, бинарник `moh-shell`), React-интерфейс ПК (`ui/`, его пользователь планирует переделать),
  мобильная веб-версия (`ui-mobile/`).
- **Задача последней сессии (план `Project_Docs/06_plan_android_companion.md`):**
  1. Закрыть дыру в мосте ПК (открытый `/api` с `exec`-инструментом в LAN, CORS permissive).
  2. Сделать сопряжение телефона с ПК: код или QR, TLS с закреплением отпечатка, Bearer-токен.
  3. Сделать нативное Android-приложение `android/` (Kotlin, Compose, Material 3, пакет `com.moh.companion`).
  4. Проверки и документация.

## 2. Что сделано (по факту)

### ПК-мост (`src-tauri/src/`)
- `api.rs`: два слушателя. LAN: HTTPS `0.0.0.0:8787`, все `/api/*` и `/ws` требуют Bearer
  (кроме `/api/health` и `/api/pair/complete`). Admin: только `127.0.0.1:8788` (страница `/pair`,
  заголовок `X-Moh-Admin`, проверка Host). CORS убран. WS: кадры `{seq,ts,name,payload}`,
  `moh://lagged`, ping 20 с, отзыв закрывает сокет кодом 4401.
- `tls.rs`: самоподписанный сертификат ECDSA P-256 в `target/debug/data/tls/` (для exe в
  `target/debug`). Отпечаток SHA-256 от DER.
- `pairing.rs`: код на 6 цифр, TTL 120 с, 5 попыток, одноразовый. Токены хранятся только как
  SHA-256 в `devices.json`.
- `mdns.rs`: анонс `_moh._tcp.local.` (TXT: `fp`, `name`, `v=1`).
- `pair_page.html`: страница `/pair` (QR, код, список устройств, отзыв); QR и код снимаются
  по истечении TTL (раньше QR с протухшим кодом оставался висеть). Страница вшита в exe
  через `include_str!` — правки требуют пересборки.
- Сопряжение переехало из отдельного окна в настройки десктопа: вкладка «Телефон»
  (`ui/src/components/PhoneSettings.tsx`) — статус моста, код/QR с таймером и выбором
  адреса, список устройств с отзывом, перевыпуск сертификата. Tauri-команды `phone_status`,
  `phone_offer`, `phone_devices`, `phone_revoke`, `phone_regenerate_cert`; тело offer общее
  с `/admin/offer` через `offer_json(&Hub)`. Окно `pair` удалено; пункт трея
  «Подключить телефон…» показывает главное окно и шлёт событие `moh://open_phone_settings`
  (открывает настройки на вкладке «Телефон»).
- `pending_asks` исправлен (отвеченные вопросы удаляются), добавлен `POST /api/app_cfg_set`.
- Тесты: `cargo test` в `src-tauri`: **60 passed, 0 failed, 1 ignored**.

### Веб-версия (`ui-mobile/`)
- Экран входа по коду (`PairScreen.tsx`), `auth.ts`, Bearer в `api.ts`, `access_token` для WS,
  «Забыть устройство» в настройках. `tsc` и `npm run build` проходят.

### Android (`android/`)
- Gradle 9.9.4, AGP 9.5.3 (Kotlin встроен), Kotlin 2.5.0, Compose BOM 2026.12.00.
  `compileSdk` 37 minor 2 (платформа 37.2 установлена в SDK), `targetSdk` 37, `minSdk` 26.
- Слои: `net/` (MohHttp, MohSocket, PinnedTls, Discovery), `data/` (репозитории),
  `local/` (TokenVault, PairingStore, EventLog), `notify/` (политика, каналы, ConnectionService),
  `pairing/` (разбор QR, PairingController), `ui/` (все разделы: чат, ассистент с голосом, задачи,
  заметки, проекты, профили, настройки, уведомления, лента событий, сопряжение, устройства).
- **Сопряжение проверено на устройстве (2026-12-19).** Причина «молчания» приложения:
  Android 17 (targetSdk 37) требует runtime-разрешение `ACCESS_LOCAL_NETWORK` для доступа
  к локальной сети — без него весь LAN TCP из uid приложения молча таймаутит. Добавлены:
  `<uses-permission>` в манифесте, `pairing/LocalNetwork.kt`, карточка разрешения в
  `WelcomeScreen.kt` (кнопка запроса; при permanent-denied — «Открыть настройки»), гейт
  разрешения в `PairingFlow.kt`, логи `MohPairing` в PairingFlow/QrScanScreen (сам код не
  логируется). `pm grant` на ColorOS заблокирован — разрешение выдаётся диалогом приложения.
  Пользователь разрешение выдал и успешно спарился (CPH2841 в `devices.json`).
- Сборка: `android\gradlew.bat assembleDebug` — успешно. APK: `android\app\build\outputs\apk\debug\app-debug.apk`.
- Юнит-тесты: `testDebugUnitTest` — 30 наборов, 260 тестов, 0 падений.
- **Не проверено на устройстве:** foreground-сервис на Android 14+, mDNS в реальной сети,
  запись голоса, озвучка. (Сопряжение end-to-end и камера/QR проверены 2026-12-19.)

### Документация
- `README.md` (раздел про безопасность моста и Android), `Project_Docs/02_stek.md`, `03_karta.md`,
  `04_zapusk.md`, `harness.md` (индекс), `06_plan_android_companion.md` (статус и отклонения от плана).

### Сайт разработчика на роутере (`http://192.168.1.1:8080`)
- Страница `/api-helper` скачана в `downloads/api-helper.txt` (папка в `.gitignore`).
- Создан проект `moh-companion` (название «Moh Companion»). Существующий проект `animeplayer-tv` не трогали.
- **Релиз 0.1.0 не загружен**: загрузка debug-APK (49.9 МБ) дважды обрывалась. Причина: сервер на роутере
  (`python3`) читает тело запроса в память, ядро роутера убило процесс по нехватке памяти (OOM).
  После перезапуска роутера порт 8080 снова отвечает. Перед повторной загрузкой нужно уменьшить APK
  (release с R8 и только `arm64-v8a`, ожидается 15–20 МБ).
- Список изменений и заметки релиза подготовлены: `target/release-0.1.0-changelog.txt`, `target/release-0.1.0-notes.txt`.

## 3. Решённые проблемы (2026-12-19)

**«Молчание» приложения на телефоне — решено.** Корень: Android 17 (API 37) блокирует доступ
к локальной сети приложениям с targetSdk 37+ без runtime-разрешения
`android.permission.ACCESS_LOCAL_NETWORK`. Приложение таргетит SDK 37 и никогда его не
запрашивало → весь LAN TCP из uid приложения молча таймаутит (`SocketTimeoutException ...
after 10000ms`), тогда как shell `curl`/браузер работают. Разрешение добавлено в манифест,
запрашивается через диалог приложения (`pm grant` на ColorOS заблокирован), пользователь его
выдал — сопряжение end-to-end проверено на CPH2841. Детали в разделе 2 (Android).

**QR оставался висеть после истечения кода — код готов, ждёт пересборки.**
`pair_page.html`: флаг `expired` + `markExpired()` (чистит `#qr` плейсхолдером и `#qr-url`),
`renderQr()` показывает плейсхолдер при expired, `showOffer()` сбрасывает флаг. Страница
вшита в exe через `include_str!` — запущенный moh-shell собран ДО фикса, нужен `cargo build`
и перезапуск. Тот же фикс продублирован во вкладке «Телефон» настроек десктопа (QR снимается
по таймеру `expires_at`).

**Устройство не появлялось в списке подключённых — moh-shell был выключен.** Порты
8787/8788 закрыты, процесса не было. После пересборки/запуска симптом уходит.

## 4. Окружение

- ПК: Windows, Wi‑Fi `SHIELD` (профиль Public), LAN-адрес **192.168.1.34**. Правила брандмауэра `Moh`
  разрешают `target\debug\moh-shell.exe` на Public.
- Роутер: `192.168.1.1`, сайт разработчика `:8080`.
- Телефон: `CPH2841` (OnePlus), adb по беспроводной отладке: `192.168.1.89:44457`
  (порт меняется при каждом включении отладки; сопряжение adb по коду выполнено).
- Android SDK: `%LOCALAPPDATA%\Android\Sdk` (platform 37.0 и 37.2, build-tools 36.0.0, platform-tools с `adb.exe`,
  эмулятор `Medium_Phone_API_37.0`, WHPX работает). JDK 21: `JAVA_HOME`.
- Сон ПК: на сети `standby-timeout-ac` = 240 мин (исходное значение). Сохранено в `target\power-sleep-backup.txt`.
- Запущенного `moh-shell` сейчас может не быть: при запуске использовать `target\debug\moh-shell.exe`
  либо изолированную сборку `target-verify\debug\moh-shell.exe`.

## 5. Как работать дальше (порядок)

1. Собрать десктоп: `npm --prefix ui run build` (ui вшит через tauri: сначала build ui),
   затем `cargo build` в `src-tauri` (exe больше не заблокирован — процесс moh-shell выключен).
   В песочнице агента `vite build`/`vitest` не стартуют (esbuild spawn EPERM) — собирать вне неё.
2. Запустить `target\debug\moh-shell.exe` и проверить:
   - вкладка «Телефон» настроек: статус моста, CPH2841 в списке устройств, «Новый код» → QR;
   - пункт трея «Подключить телефон…» открывает настройки на вкладке «Телефон»;
   - /pair-страница гасит QR по истечении кода;
   - телефон переподключается по WS (мост слушает 8787, отпечаток совпадает).
3. Убрать временные отладочные логи из `android/.../net/MohHttp.kt` и пересобрать APK
   (`gradlew.bat assembleDebug`), переустановить через adb при необходимости.
4. Загрузка релиза на сайт роутера: сначала уменьшить APK (release, R8, `arm64-v8a`), затем
   загрузить через `curl -F apk=@...` на `/api/projects/moh-companion/releases` с ключом из
   `downloads/api-helper.txt`. Сайт сам по себе не падает, если файл маленький.

## 6. Известные пробелы

- Голосовой ввод в композере чата не сделан (`voice/WavRecorder` готов к переиспользованию).
- Нет двухпанельной раскладки для планшетов.
- Выключатель уведомлений не останавливает сервис соединения (чату нужен живой сокет).
- На мосте нет маршрута остановки ассистента (`secretary_stop`).
- Десктопный `app_cfg_set` не берёт новый мьютекс: возможна потеря одного из параллельных обновлений.
- Раздел «Телефон» в настройках ПК сделан (вкладка + 5 Tauri-команд). Отдельное окно `/pair`
  удалено; страница `/pair` остаётся как admin-запасной путь (секрет `X-Moh-Admin` вшит в неё).
- Тема Android: `Theme.Material.Light` из framework, а не Material3 DayNight (в платформе 37.2 его нет).
- Сервер не учитывает `tts_muted` для scope `mobile`, приложение отключает озвучку локально.

## 7. Файлы, на которые стоит смотреть первыми

- `Project_Docs/06_plan_android_companion.md` — план и раздел «Статус реализации» с отклонениями.
- `src-tauri/src/api.rs`, `pairing.rs`, `tls.rs`, `mdns.rs` — мост.
- `android/app/src/main/java/com/moh/companion/pairing/PairingFlow.kt` — сопряжение.
- `android/app/src/main/java/com/moh/companion/ui/pairing/QrScanScreen.kt` — сканер QR.
- `android/app/src/main/java/com/moh/companion/net/MohHttp.kt` — сетевой клиент (с временными логами).
- `README.md` — пользовательская инструкция.
