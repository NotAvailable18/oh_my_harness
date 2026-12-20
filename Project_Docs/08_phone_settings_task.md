# Задача: управление телефоном — обратно в настройки Moh (план continuation)

> **Статус (2026-12-19, continuation-чат):** пункты A и C выполнены. Rust: `HUB` static +
> `offer_json`, команды `phone_status/phone_offer/phone_devices/phone_revoke/
> phone_regenerate_cert`, `open_pair_window` удалён, трей-пункт «Подключить телефон…»
> показывает главное окно и шлёт `moh://open_phone_settings`. UI: вкладка «Телефон»
> (`PhoneSettings.tsx`), типы, 5 методов моста + моки, CSS. Проверки: `cargo test` —
> 60 passed / 0 failed / 1 ignored; `tsc --noEmit` — без ошибок. В песочнице агента
> `vite build`/`vitest` падают на esbuild spawn (EPERM) — это ограничение песочницы, не кода.
> Остался пункт B на пользователе (запуск требует прав): `npm --prefix ui run build` →
> `cargo build` в `src-tauri` → запуск moh-shell и проверка по чек-листу B.3.
> Тестовые артефакты `target\moh_ui.xml`, `moh_offer.json`, `moh_perms.txt` удалены.

Дата: 2026-12-19. Чат сломался (битые вызовы инструментов), задача зафиксирована здесь.
Рабочая директория: `D:\AI\Documents\oh_my_harness`, ветка master, **не коммитить** — только править файлы.

## Исходная просьба пользователя (на русском)

1. Android-приложение не может подключиться к мосту на ПК («молчит» — нет логов/запросов).
2. На экране сопряжения код истекает, а QR-код остаётся висеть («код удаляется, а кюар-код висит»).
3. Новое: «Только в списке подключённых устройств устройство не появилось. И вообще, там это
   додумались почему-то перенести в отдельное окно. Утащи обратно в настройки самого моха эти
   подключения к устройству и прочее.» → перенести сопряжение/устройства из отдельного окна `/pair`
   в настройки десктопного приложения Moh (вкладка «Телефон»).

## Что уже сделано и проверено

### Android (issue #1 — решён, проверено на устройстве)
- **Корень проблемы:** Android 17 (API 37) блокирует доступ к локальной сети для приложений с
  targetSdk 37+ без runtime-разрешения `android.permission.ACCESS_LOCAL_NETWORK`. Приложение
  таргетит SDK 37 и никогда его не запрашивало → весь LAN TCP из uid приложения молча таймаутит
  (`SocketTimeoutException ... after 10000ms`), тогда как shell `curl`/браузер работают.
- Телефон: CPH2841, Android 17, ColorOS V17.0.0; adb: `192.168.1.89:44457`
  (adb: `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe`). `pm grant` заблокирован ColorOS —
  разрешение только через диалог приложения.
- Правки (все собраны и установлены, пользователь выдал разрешение и **успешно спарился**):
  - `android/app/src/main/AndroidManifest.xml`: добавлен `<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />`.
  - Новый `android/app/src/main/java/com/moh/companion/pairing/LocalNetwork.kt`: константа,
    `localNetworkPermissionRequired()` (SDK_INT >= 37), `hasLocalNetworkPermission(context)`.
  - `WelcomeScreen.kt`: карточка разрешения (кнопка запроса; при permanent-denied —
    «Открыть настройки» через ACTION_APPLICATION_DETAILS_SETTINGS; ре-чек на ON_RESUME).
  - `PairingFlow.kt`: гейт разрешения перед pair + логи `MohPairing` на каждом шаге.
  - `QrScanScreen.kt`: логи `MohPairing` (сам код не логируется).
  - APK: `android\app\build\outputs\apk\debug\app-debug.apk` (сборка: `.\gradlew.bat assembleDebug` в `android\`).

### QR остаётся после истечения (issue #2 — код готов, нужен rebuild)
- `src-tauri/src/pair_page.html`: флаг `expired` + `markExpired()` (чистит `#qr` плейсхолдером и
  `#qr-url`), `renderQr()` показывает плейсхолдер при expired, `showOffer()` сбрасывает флаг.
- **Важно:** страница вшита в exe через `include_str!` — запущенный moh-shell собран ДО фикса,
  нужен `cargo build` и перезапуск.

### Прочее
- `cargo test` в `src-tauri`: **60 passed, 0 failed, 1 ignored** ✅.
- Устройство в списке: `target\debug\data\devices.json` содержит CPH2841
  (id `dba8641c-a665-43fa-9564-cf0f5b39c40b`, создан 2026-12-19 18:41:53 +04).
- **moh-shell сейчас ВЫКЛЮЧЕН** (порты 8787/8788 закрыты, процесса нет) — поэтому устройство не
  появляется в списке подключённых и телефон молчит. После пересборки/запуска оба симптома уйдут.

## Оставшаяся работа

### A. Фича: вкладка «Телефон» в настройках десктопа (главное)

Актуальная структура кода (проверена по файлам 2026-12-19):

**Rust — `src-tauri/src/api.rs` (2290 строк):**
- `Hub` (строка 80): поля `pairing: Pairing`, `admin_secret`, `lan_port`, `admin_port`,
  `tls_dir`, `tls: Option<RustlsConfig>`, `fingerprint: RwLock<String>`, `computer_name`.
- `serve(app)` (строка 153) строит `hub` и отдаёт его в роутеры; **Hub НЕ лежит в Tauri state**.
  Добавить `static HUB: OnceLock<Arc<Hub>>` (+ `fn hub() -> anyhow::Result<Arc<Hub>>`) и
  `let _ = HUB.set(hub.clone());` в `serve()` сразу после конструирования hub.
- `admin_offer` (строка 713): `hub.pairing.new_offer(now_ms())` → `{code, expires_at}`;
  JSON ответа: `code, expires_at, ttl_s (= pairing::CODE_TTL_MS/1000 = 120), fingerprint, port,
  addresses[], qr[] (moh:// URL на каждый адрес), qr_svg[]`. Вынести тело в общий
  `fn offer_json(h: &Hub) -> anyhow::Result<Value>` и переиспользовать в Tauri-команде `phone_offer`.
- Хелперы уже есть: `pair_url(host, port, code, fingerprint)` (669), `qr_svg_of(data) -> Result<String>` (674),
  `lan_ipv4_addresses()` (683).
- `admin_devices` → `hub.pairing.list()` → `Vec<DeviceView{id, name, created_at, last_seen_at}>`
  (pairing.rs 118–125, Serialize). `admin_revoke` → `pairing.revoke(&id) -> Result<bool>`.
  `admin_regenerate` (763): `tls::regenerate(&hub.tls_dir)`, `cfg.reload_from_config(tls::server_config(&ident))`
  (без `?` — как в оригинале), запись fingerprint, `crate::mdns::republish(&ident.fingerprint)`,
  `pairing.revoke_all()`.
- Удалить `open_pair_window` (строка 777) — то самое отдельное окно. После удаления проверить
  неиспользуемые импорты (`tauri::Manager` всё ещё нужен для `app.state::<AppState>()` в serve()).
- Добавить Tauri-команды (все `Result<_, String>`):
  - `phone_status()` → `{running: true, lan_port, fingerprint, addresses[], devices: count}`
  - `phone_offer()` → тот же JSON, что admin_offer
  - `phone_devices()` → `Vec<DeviceView>`
  - `phone_revoke(device_id: String)` → bool (в JS аргумент `deviceId`)
  - `phone_regenerate_cert()` → новый fingerprint
- В `src-tauri/src/main.rs`:
  - Трей (строка 2461): `"pair" => api::open_pair_window(app)` заменить на показ/фокус главного
    окна (`app.get_webview_window("main")` → show + set_focus) и `let _ = app.emit("moh://open_phone_settings", ());`
    (`Emitter` и `Manager` уже импортированы, строка 16). Пункт меню «Подключить телефон…» (2430) оставить.
  - `generate_handler!` (2651–2751, список кончается на `files_search`): добавить
    `api::phone_status, api::phone_offer, api::phone_devices, api::phone_revoke, api::phone_regenerate_cert`.

**UI — `ui/src`:**
- `types.ts`: добавить `PhoneStatus {running, lan_port, fingerprint, addresses, devices}`,
  `PhoneOffer {code, expires_at, ttl_s, fingerprint, port, addresses, qr[], qr_svg[]}`,
  `PhoneDevice {id, name, created_at, last_seen_at}`.
- `lib/bridge.ts`: в `Backend` (23–173) добавить 5 методов; в `tauriBridge()` (181–327) —
  `invoke<...>("phone_...")`; в `mockBackend()` (623+, конец объекта ~1720–1729) — мок-реализации
  (статус с фейковым fingerprint, offer с `expires_at: Date.now()+120000`, 1–2 мок-устройства,
  revoke фильтрует список). Импорты типов в строке 3 расширить.
- Новый `ui/src/components/PhoneSettings.tsx`: статус моста; кнопка «Новый код» → QR (SVG через
  `dangerouslySetInnerHTML`, как на /pair-странице) + код + счётчик от `expires_at` + выбор адреса
  (`addresses[i]` ↔ `qr_svg[i]`); **при истечении таймера QR убирается** (тот же фикс, что в
  pair_page.html); таблица устройств (имя, сопряжено, был в сети) с кнопкой «Отозвать»;
  кнопка «Перевыпустить сертификат» (с подтверждением — отзывает все устройства). Стиль — как в
  Settings.tsx: классы `field`, `hint-inline`, `btn`, `set-sub`.
- `components/Settings.tsx`: `SettingsTab` (строка 21) += `"phone"`; `TITLES` (24) +=
  `phone: "Телефон"`; кнопка в nav (список 255–286, после «Карточки»): `<span className="nico">📱</span> Телефон`;
  рендер секции рядом с другими: `{tab === "phone" && <PhoneSettings backend={p.backend} />}`.
- `App.tsx`: среди подписок (303–322) добавить
  `b.onNamed("moh://open_phone_settings", () => openSettingsAt("phone"));`
  (`openSettingsAt` существует, строка 1318; Settings рендерится с `initialTab={settingsTab}`).

### B. Пересборка и проверка
1. `cargo test` в `src-tauri` (ожидаю 60+ passed; новые команды покрыть не обязательно, но не сломать).
2. `cargo build` в `src-tauri` (exe больше не заблокирован — процесс мёртв), затем `pnpm`-сборка UI
   если она отдельная (проверить, как собирается moh-shell: ui вшит через tauri — сначала build ui, потом cargo).
3. Запустить moh-shell, проверить: устройство CPH2841 видно во вкладке «Телефон»; телефон
   переподключается по WS; пункт трея «Подключить телефон…» открывает настройки на вкладке «Телефон»;
  /pair-страница гасит QR по истечении.

### C. Документация
- Обновить `Project_Docs/07_handoff_state.md`: раздел 3 (проблемы) → решены (корень:
  ACCESS_LOCAL_NETWORK); отметить новое разрешение в Android-разделе; новая вкладка «Телефон»
  вместо окна `/pair`; актуальные следующие шаги.
- Опциональная уборка: тестовые артефакты `target\moh_ui.xml`, `target\moh_offer.json`, `target\moh_perms.txt`.

## Окружение и ограничения
- Approval-промпты отключены, политика «никогда не спрашивать» — **не выставлять
  `sandbox_permissions`** у инструментов (авто-отклоняются). Файловая политика danger-full-access.
- PC LAN IP 192.168.1.34; мост 8787 (LAN HTTPS) / 8788 (admin HTTP, секрет `X-Moh-Admin` вшит в
  `/pair`-страницу как `SECRET`, Host должен быть `127.0.0.1:8788`); TTL кода 120 с.
- `web_search` падает (HTTP 402) — использовать `advanced_search` с `engine=firecrawl`.
- Пользователь тестирует на телефоне одновременно — не убивать/не перезапускать ничего без нужды;
  перезапуск moh-shell ожидается (он и так выключен).
