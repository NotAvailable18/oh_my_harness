//! Tauri 2 shell: the Rust core stays the source of truth, the frontend renders.
//! Every agent event is mirrored to the webview as `moh://event`.

// GUI-приложение: не аллоцировать консольное окно при запуске (иначе висит
// пустая консоль рядом с окном). Если логи нужны — запускать с перенаправлением
// stdout/stderr в файл.
#![windows_subsystem = "windows"]

use harness::agent::{self, StreamEvent};
use harness::config::{data_root, discover_root, gui_dir, migrate_gui, Config};
use harness::profiles::{self, Profile};
use harness::providers::{self, GuiSettings, ModelInfo};
use harness::session::{session_model, session_profile, session_provider, Session};
use harness::skills::{SkillRegistry, SkillScope};
use harness::tools;
use harness::workspaces::{self, ArchivedWorkspace, ProjectDirs, SessionMeta, Workspace};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
// Windows-тосты шлём сами через notify-rust (свой AUMID); плагин нужен только не на Windows
#[cfg(not(windows))]
use tauri_plugin_notification::NotificationExt;

mod api;
mod embedded_browser;
mod mdns;
mod pairing;
mod self_test_browser;
mod tls;

struct AppState {
    root: PathBuf,
    /// папка данных рядом с exe: `<exe>/.moh/projects/<проект>/{sessions,media,temp}`
    data: PathBuf,
    /// корень данных задачи 41226: `<exe>/data` — todo.db, notes.json, config.json
    app_data: PathBuf,
    /// конфигурация GUI рядом с exe: `<exe>/.moh/gui` (настройки, профили, список проектов, архив)
    conf: PathBuf,
    /// активная нативная запись микрофона (cpal)
    mic: std::sync::Mutex<Option<harness::mic::MicRecorder>>,
    /// отмена хода: «стоп» в GUI поднимает этот флаг, цикл смотрит на него
    /// на каждом фрагменте потока, а не только между раундами
    stop: harness::cancel::StopRef,
    /// отмена хода секретаря: свой флаг, чтобы «стоп» у секретаря не гасил
    /// чат и наоборот (секретарь может работать, пока чат молчит, и наоборот)
    sec_stop: harness::cancel::StopRef,
    /// отмена хода отдельной задачи: task_id → её флаг. «Остановить» на карточке
    /// задачи гасит именно её ход, не трогая чат и другие задачи
    task_stops: std::sync::Mutex<std::collections::HashMap<i64, harness::cancel::StopRef>>,
    /// открытые вопросы `ask_user`: GUI отвечает командой answer_question
    ask: harness::ask::AskRegistry,
    /// открытые вопросы по сессиям (session_id → [{id, items}]): карточка вопроса
    /// жива только пока идёт поток событий; после перезахода в сессию история с
    /// диска карточку не содержит — GUI перерисовывает её из этого реестра
    pending_asks: std::sync::Mutex<std::collections::HashMap<String, Vec<Value>>>,
    /// открытые подтверждения policy-движка (этап 6): GUI отвечает командой
    /// answer_approval. Реестр общий с агентами и суб-агентами (Arc внутри)
    approval: harness::approval::ApprovalRegistry,
    /// открытые подтверждения по сессиям (session_id → [{id, tool, args, reason,
    /// subagent?}]): карточка подтверждения перерисовывается из этого реестра
    /// при входе в сессию — живой поток событий при перезаходе теряется
    pending_approvals: std::sync::Mutex<std::collections::HashMap<String, Vec<Value>>>,
    /// реестр скилов: `<exe>/.moh/skills` (глобальные, trusted) +
    /// `<exe>/.moh/projects/<проект>/skills` (проектные, untrusted);
    /// обновляется watcher'ом и при смене проекта, читается агентом через `cfg.skills`
    skills: std::sync::Arc<std::sync::RwLock<SkillRegistry>>,
    /// активный проект (имя папки в `<data>/projects`) — для перечитывания скилов watcher'ом
    active_project: std::sync::RwLock<Option<String>>,
    /// индекс файлов активного workspace для `@`-автодополнения: пересобирается
    /// при смене workspace (внутри `files_search`) и по изменению файловой системы (watcher)
    file_index: std::sync::RwLock<FileIndexState>,
    /// реестры суб-агентов по проектам (workspace_id → хаб): чаты и registry.json
    /// живут в `<data>/projects/<проект>/subagents`, хаб переживает рестарт
    subagents: std::sync::Mutex<
        std::collections::HashMap<String, std::sync::Arc<harness::subagents::SubagentHub>>,
    >,
}

/// Текущий файловый индекс: id workspace + сам индекс (None — ещё не строился).
struct FileIndexState {
    workspace_id: Option<String>,
    index: Option<harness::fileindex::FileIndex>,
}

/// Инструкция про план сессии — добавляется в системный промпт сессий,
/// запущенных из глобального Todo (`todo_start`).
const PLAN_INSTRUCTION: &str =
    "Если задача сложная (больше одного шага) — вызови `plan_set` в начале \
работы (название плана + список шагов), затем по ходу продвижения отмечай шаги через \
`plan_update_step` (`doing` при начале шага, `done` по завершении; можно `skipped`, \
если шаг выполнить нельзя — укажи причину в `note`; пропущенные шаги тоже идут в \
прогресс). Когда все шаги закрыты — задача выполнена: вызови `todo_complete`. \
Это нужно для отображения прогресса пользователю.";

/// Секретарь: единый чат без сессий. Набор инструментов — из config.json
/// (`secretary_tools`, редактор в Настройках → Секретарь); промпт перечисляет
/// именно доступные инструменты, подсказки по usage — только если соответствующий
/// инструмент выдан.
fn secretary_prompt(tools: &[String]) -> String {
    let mut p = String::from(
        "Ты — ассистент харнесса «Moh». Ты ведёшь один непрерывный чат \
с пользователем и помогаешь с его задачами и заметками. Базово ты НЕ пишешь код \
и НЕ трогаешь файлы — но набор инструментов может быть расширен настройками. \
Отвечай коротко по-русски. Твои инструменты: ",
    );
    p.push_str(&tools.join(", "));
    p.push('.');
    if tools.iter().any(|t| t == "project_list") {
        p.push_str(" Список проектов (имя и путь) — tool project_list.");
    }
    if tools.iter().any(|t| t == "todo_start") {
        p.push_str(
            " Запуская задачу (todo_start), сначала убедись, что у неё есть \
workspace_path (проект): возьми путь из project_list; если непонятно, в какой проект \
ставить — спроси. Задаче, которую ты создаёшь для запуска, обязательно заполни prompt \
— «что надо сделать».",
        );
    }
    p
}

/// Дефолтные инструменты секретаря для редактора настроек: в config.json
/// `secretary_tools: null` означает именно этот набор.
#[tauri::command]
fn secretary_tools_default() -> Vec<String> {
    harness::appcfg::default_secretary_tools()
}

/// Каталог инструментов ядра (имя + описание из схемы): редактор настроек
/// показывает список с поиском, описания не дублируются руками.
#[tauri::command]
fn tool_catalog() -> Vec<harness::tools::ToolEntry> {
    harness::tools::catalog()
}

/// Пути данных проекта (созданы; старые данные из папки проекта переезжают сюда).
fn project(state: &AppState, ws: &Workspace) -> ProjectDirs {
    workspaces::ensure_project(&state.data, ws)
}

/// Файл сессии: новый (рядом с exe) или старый (внутри папки проекта).
fn session_file(dirs: &ProjectDirs, ws: &Workspace, session_id: &str) -> PathBuf {
    let name = format!("{session_id}.jsonl");
    let fresh = dirs.sessions.join(&name);
    if fresh.exists() {
        return fresh;
    }
    workspaces::legacy_sessions_dir(ws).join(&name)
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn find_ws(state: &AppState, id: &str) -> Result<Workspace, String> {
    workspaces::load_workspaces(&state.conf)
        .map_err(err)?
        .into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| format!("workspace not found: {id}"))
}

/// Вызов из панели браузера (внешний контент) отклоняется: полномочия IPC
/// приложения доступны только доверенному UI (main/float).
/// см. GPT_Audit/11_security_foundation.md, этап 1.
fn require_trusted_ui(webview: &tauri::Webview<tauri::Wry>) -> Result<(), String> {
    if embedded_browser::is_panel(webview.label()) {
        Err("вызов из панели браузера: внешнему контенту IPC недоступен".into())
    } else {
        Ok(())
    }
}

/// Перескан реестра скилов под активный проект (смена проекта, правки файлов).
/// `None` — только глобальные скилы.
fn refresh_skills(state: &AppState, active_project: Option<&str>) {
    if let Ok(mut reg) = state.skills.write() {
        reg.refresh(&state.data, active_project);
    }
    if let Ok(mut cur) = state.active_project.write() {
        *cur = active_project.map(String::from);
    }
}

/// Имя папки проекта (`<data>/projects/<slug>`) по workspace'у.
fn project_slug(state: &AppState, workspace_id: Option<&str>) -> Result<Option<String>, String> {
    match workspace_id {
        None => Ok(None),
        Some(id) => {
            let ws = find_ws(state, id)?;
            let dirs = project(state, &ws);
            Ok(dirs
                .root
                .file_name()
                .and_then(|s| s.to_str())
                .map(String::from))
        }
    }
}

/// Хаб суб-агентов проекта (создаётся при первом обращении). События реестра
/// уходят в GUI как `moh://event` типа `subagent` — панель «Саб-агенты»
/// обновляется без опроса.
fn subagent_hub(
    app: &tauri::AppHandle,
    state: &AppState,
    ws: &Workspace,
) -> Result<std::sync::Arc<harness::subagents::SubagentHub>, String> {
    let mut map = state.subagents.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hub) = map.get(&ws.id) {
        return Ok(hub.clone());
    }
    let dirs = project(state, ws);
    let hub = std::sync::Arc::new(harness::subagents::SubagentHub::new(
        dirs.root.join("subagents"),
    ));
    let app2 = app.clone();
    let ws_name = ws.name.clone();
    hub.set_emitter(std::sync::Arc::new(move |payload: Value| {
        let mut p = payload;
        // события типа "approval" (этап 6) уже несут свой type — не перетираем
        if p.get("type").is_none() {
            p["type"] = json!("subagent");
        }
        p["ws"] = json!(ws_name);
        api::bus_send("moh://event", p.clone());
        use tauri::Emitter;
        app2.emit("moh://event", p).ok();
    }));
    map.insert(ws.id.clone(), hub.clone());
    Ok(hub)
}

/// Разрешить свою модель суб-агентов из настроек провайдеров: ссылка
/// (provider_id, model_id) → всё для запроса (base_url/ключ владельца, флаги
/// модели, бюджет контекста). None — модель не нашлась: суб-агенты пойдут
/// на той же модели, что и чат.
fn subagent_model(
    settings: &GuiSettings,
    m: &harness::appcfg::SubagentModelRef,
) -> Option<harness::subagents::SubagentModel> {
    let provider = settings.providers.iter().find(|p| p.id == m.provider_id)?;
    let model = provider.models.iter().find(|x| x.id == m.model_id)?;
    Some(harness::subagents::SubagentModel {
        provider_name: provider.name.clone(),
        base_url: provider.base_url.clone(),
        api_key: provider.key(),
        model_id: model.id.clone(),
        vision: model.images.unwrap_or(false),
        audio: model.audio.unwrap_or(false),
        max_output: model.max_output,
        context_budget: Some(providers::context_budget(
            Some(model),
            settings.context_budget_tokens,
        )),
    })
}

/// Главное окно через реестр ОКОН, не webview-ов: после `add_child`
/// (встроенный браузер, feature unstable) у окна «main» два webview, и
/// `is_webview_window()` даёт false — `get_webview_window("main")` молча
/// возвращает None, и все команды/трей остаются без ответа (баг 25.12).
fn main_window(app: &tauri::AppHandle) -> Result<tauri::Window, String> {
    app.get_window("main")
        .ok_or_else(|| "no window named `main`".to_string())
}

/// свернуть / развернуть (нативные кнопки в заголовке); команды оставлены для UI и тестов
#[tauri::command]
fn win_minimize(app: tauri::AppHandle, webview: tauri::Webview<tauri::Wry>) -> Result<(), String> {
    require_trusted_ui(&webview)?;
    main_window(&app)?.minimize().map_err(err)
}

#[tauri::command]
fn win_toggle_maximize(
    app: tauri::AppHandle,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<(), String> {
    require_trusted_ui(&webview)?;
    let w = main_window(&app)?;
    if w.is_maximized().unwrap_or(false) {
        w.unmaximize()
    } else {
        w.maximize()
    }
    .map_err(err)
}

/// Нативный пикер папок Windows через tauri-plugin-dialog.
/// Blocking-вызов уводим на отдельный блок-поток, чтобы не вешать async-рантайм.
#[tauri::command]
async fn pick_folder(
    app: tauri::AppHandle,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<Option<String>, String> {
    require_trusted_ui(&webview)?;
    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || handle.dialog().file().blocking_pick_folder())
        .await
        .map_err(err)?;
    Ok(match picked {
        Some(tauri_plugin_dialog::FilePath::Path(p)) => Some(p.display().to_string()),
        _ => None,
    })
}

/// Начать нативную запись микрофона (cpal → WAV PCM16), без разрешений WebView.
/// `silence_ms` — авто-остановка по тишине (VAD из local_ai_assist); 0/None — ручной stop.
#[tauri::command]
fn mic_start(state: State<AppState>, silence_ms: Option<u64>) -> Result<(), String> {
    let mut slot = state.mic.lock().map_err(err)?;
    // Устаревший слот: прошлая запись не была забрана mic_stop (например, VAD
    // авто-останов по тишине, а GUI не обработал событие) — выбрасываем её,
    // иначе новая запись молча не стартовала бы и авто-останов не пришёл бы.
    if let Some(mut old) = slot.take() {
        harness::mic::stop(&mut old);
    }
    *slot = Some(harness::mic::start_with_vad(silence_ms.unwrap_or(0)).map_err(err)?);
    Ok(())
}

/// Остановить запись и вернуть WAV в base64 + длительность.
#[tauri::command]
fn mic_stop(state: State<AppState>) -> Result<harness::mic::Recording, String> {
    let mut slot = state.mic.lock().map_err(err)?;
    let mut rec = slot.take().ok_or_else(|| "запись не идёт".to_string())?;
    Ok(harness::mic::stop(&mut rec))
}

#[tauri::command]
fn win_hide(app: tauri::AppHandle, webview: tauri::Webview<tauri::Wry>) -> Result<(), String> {
    require_trusted_ui(&webview)?;
    main_window(&app)?.hide().map_err(err)
}

/// Флоат-ассистент: отдельное окно (label `float`), которое всегда поверх других —
/// главное окно можно спрятать, останется только флоат. Живёт у правого края
/// экрана в трёх состояниях (как мокап): панель (open), свёрнутая в тонкую
/// полоску (collapsed) и иконка-уведомление (notify). × не закрывает окно —
/// сворачивает его в полоску; скрыть флоат совсем можно настройкой `float_enabled`.
const FLOAT_LABEL: &str = "float";
/// открытая панель: прижата к правому краю, верх по центру монитора
const FLOAT_W: f64 = 340.0;
const FLOAT_H: f64 = 440.0;
/// свёрнутая полоска-ручка: 5px цвета + 1px зазор — окно ровно под полоску,
/// ничего лишнего у края не видно и не ловится кликами
const FLOAT_TAB_W: f64 = 6.0;
const FLOAT_TAB_H: f64 = 56.0;
/// иконка-уведомление: выдвигается из той же точки, что и полоска
const FLOAT_BUBBLE: f64 = 56.0;
/// ширина окна свёрнутого чипа computer use: полоска + читаемый чип сверху
const FLOAT_CC_W: f64 = 150.0;

fn float_window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window(FLOAT_LABEL)
}

/// Геометрия состояния у правого края: верх всех состояний один (верх панели,
/// отцентрован по монитору) — состояния не прыгают по вертикали. Возвращает
/// (logical size, верх Y в физических пикселях).
fn float_geometry(w: &tauri::WebviewWindow, mode: &str) -> Option<(tauri::Size, f64)> {
    let mon = w.primary_monitor().ok().flatten()?;
    let scale = mon.scale_factor();
    let (cw, ch) = match mode {
        "collapsed" => (FLOAT_TAB_W, FLOAT_TAB_H),
        "notify" => (FLOAT_BUBBLE, FLOAT_BUBBLE),
        // чип computer use над дергалкой: полоска + место под чип
        "cc" => (FLOAT_CC_W, FLOAT_BUBBLE + 26.0),
        _ => (FLOAT_W, FLOAT_H),
    };
    let top = mon.position().y as f64 + (mon.size().height as f64 - FLOAT_H * scale) / 2.0;
    Some((tauri::Size::Logical(tauri::LogicalSize::new(cw, ch)), top))
}

/// Применить состояние окна: размер + позиция. Вызывается из UI (× / полоска /
/// уведомление) и при создании окна.
fn apply_float_mode(app: &tauri::AppHandle, mode: &str) {
    let Some(w) = float_window(app) else { return };
    let Some(mon) = w.primary_monitor().ok().flatten() else {
        return;
    };
    let Some((size, top)) = float_geometry(&w, mode) else {
        return;
    };
    let _ = w.set_size(size);
    // Windows 11 рисует вокруг окна невидимые служебные рамки (snap/resize):
    // клиентская область — где рисуются панель и полоска — уже.rect-окна на
    // эти рамки. Прижимаем к краю экрана именно КЛИЕНТ, иначе у ручки и у
    // панели появляется отступ от края.
    let req = match size {
        tauri::Size::Logical(s) => (s.width, s.height),
        tauri::Size::Physical(s) => (
            s.width as f64 / mon.scale_factor(),
            s.height as f64 / mon.scale_factor(),
        ),
    };
    let (iw, ih) = w
        .inner_size()
        .map(|s| (s.width as f64, s.height as f64))
        .unwrap_or(req);
    let (ow, oh) = w
        .outer_size()
        .map(|s| (s.width as f64, s.height as f64))
        .unwrap_or((iw, ih));
    let bx = (ow - iw) / 2.0;
    let by = (oh - ih) / 2.0;
    let right = mon.position().x as f64 + mon.size().width as f64;
    let x = (right - iw - bx).max(mon.position().x as f64);
    let y = (top - by).max(mon.position().y as f64 - by);
    eprintln!(
        "[float] mode={mode} pos=({x:.0},{y:.0}) inner={iw:.0}x{ih:.0} outer={ow:.0}x{oh:.0}"
    );
    let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
}

/// Создать/показать окно флоата в заданном состоянии. При старте зовём с
/// «collapsed»: флоат всегда на экране, но спрятан в полоску — раскрывается
/// кликом. ВАЖНО: async — на Windows создание окна из синхронной команды
/// вызывает deadlock WebView2 (wry#583): HWND появляется, а контроллер webview
/// не инициализируется — получается белое окно. Асинхронный вызов выполняется
/// вне main thread, deadlock уходит.
async fn create_float_window(app: &tauri::AppHandle, mode: &str) -> Result<(), String> {
    if let Some(w) = float_window(app) {
        w.show().map_err(err)?;
        apply_float_mode(app, mode);
        w.set_focus().ok();
        return Ok(());
    }
    let _w = tauri::WebviewWindowBuilder::new(
        app,
        FLOAT_LABEL,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Moh — флоат-ассистент")
    .inner_size(FLOAT_W, FLOAT_H)
    .decorations(false)
    .always_on_top(true)
    // ручка у края — не полноценное окно: в alt-tab и таскбаре не светится.
    // (пересборка-тач: форсируем перезапуск — HMR в webview не долетает,
    // все правки UI подтверждаются только после рестарта)
    .skip_taskbar(true)
    // прозрачное безрамочное окно с тенью у края экрана даёт артефакты рамки
    // (лишний/«зеркальный» край) — тень выключена
    .shadow(false)
    .resizable(false)
    // Прозрачное окно: панель и полоска — карточки со скруглением поверх
    // рабочего стола, как в мокапе. UI сам рисует html/body прозрачными.
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .build()
    .map_err(err)?;
    apply_float_mode(app, mode);
    Ok(())
}

/// Команда для UI: показать флоат панелью.
/// Если флоат уже висит и уже в состоянии «open» — только фокус, без переезда:
/// иначе каждый клик по кнопке дёргает окно в дефолтную позицию.
#[tauri::command]
async fn float_open(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = float_window(&app) {
        if w.is_visible().unwrap_or(false) {
            let mon = w.primary_monitor().ok().flatten();
            let geo = float_geometry(&w, "open");
            if let (Some(mon), Some((size, _))) = (mon, geo) {
                let scale = mon.scale_factor();
                let (ow, oh) = match size {
                    tauri::Size::Logical(s) => (s.width * scale, s.height * scale),
                    tauri::Size::Physical(s) => (s.width as f64, s.height as f64),
                };
                let cur = w
                    .inner_size()
                    .ok()
                    .map(|c| (c.width as f64, c.height as f64));
                if let Some((cw, ch)) = cur {
                    if (cw - ow).abs() < 1.0 && (ch - oh).abs() < 1.0 {
                        w.set_focus().ok();
                        return Ok(());
                    }
                }
            }
        }
    }
    create_float_window(&app, "open").await
}

/// Состояние флоата из UI: «open» | «collapsed» | «notify» — окно меняет
/// размер и позицию (верх всех состояний один, без вертикальных прыжков).
/// Радиусы свёрнутого состояния: скруглены только со стороны, дальше от края
/// экрана; сторона, прижатая к краю, — прямая.
#[tauri::command]
fn float_set_mode(app: tauri::AppHandle, mode: String) -> Result<(), String> {
    apply_float_mode(&app, &mode);
    Ok(())
}

#[tauri::command]
fn float_close(app: tauri::AppHandle) -> Result<(), String> {
    match float_window(&app) {
        Some(w) => w.hide().map_err(err),
        None => Ok(()),
    }
}

#[tauri::command]
fn float_state(app: tauri::AppHandle) -> Result<bool, String> {
    Ok(float_window(&app)
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false))
}

/// Файлы проекта для правой панели: список с типами (text/image/other).
#[tauri::command]
fn project_files(
    state: State<AppState>,
    workspace_id: String,
    limit: Option<usize>,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<Vec<harness::files::FileEntry>, String> {
    require_trusted_ui(&webview)?;
    let ws = find_ws(&state, &workspace_id)?;
    Ok(harness::files::list(
        &ws.path,
        limit.unwrap_or(harness::files::MAX_FILES),
    ))
}

/// Текстовый файл проекта для просмотра (с подсветкой в панели).
#[tauri::command]
fn read_text(
    state: State<AppState>,
    workspace_id: String,
    rel: String,
    max_chars: Option<usize>,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<Value, String> {
    require_trusted_ui(&webview)?;
    let ws = find_ws(&state, &workspace_id)?;
    let kind = harness::files::kind_of(&rel);
    let (text, truncated) = harness::files::read_text(
        &ws.path,
        &rel,
        max_chars.unwrap_or(harness::files::MAX_CHARS),
    )
    .map_err(err)?;
    Ok(json!({ "rel": rel, "text": text, "truncated": truncated, "kind": kind }))
}

/// «Стоп» в GUI: поднимаем флаг — цикл и чтение SSE смотрят на него на каждом
/// фрагменте, поэтому ход прекращается сразу, а не когда дочитается ответ.
#[tauri::command]
fn stop_turn(state: State<AppState>) -> bool {
    state.stop.stop();
    true
}

/// «Стоп» у секретаря: у него свой флаг (`sec_stop`) — остановка хода
/// секретаря не гасит чат и задачи, и наоборот.
#[tauri::command]
fn secretary_stop(state: State<AppState>) -> bool {
    state.sec_stop.stop();
    true
}

/// Ответ на вопрос `ask_user`: GUI присылает выбранный вариант (или несколько) либо
/// свой текст. false — такого открытого вопроса нет: ход уже закрыт или остановлен.
#[tauri::command]
fn answer_question(
    app: tauri::AppHandle,
    state: State<AppState>,
    id: String,
    answer: String,
) -> bool {
    let ok = state.ask.answer(&id, &answer);
    if !ok {
        return false;
    }
    // закрытый пункт убираем из «открытых» реестра сессии и рассылаем событие:
    // карточки в чате, флоате и на телефоне переключаются в «отвечено» (ответ
    // мог прийти из любого клиента — флоат, чат, мобильный сайт)
    let sid = {
        let mut map = state.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
        prune_answered(&mut map, &id)
    };
    let payload = json!({"type": "question_answered", "qid": id, "answer": answer, "sid": sid});
    api::bus_send("moh://event", payload.clone());
    app.emit("moh://event", payload).ok();
    true
}

/// Снимает отвеченный пункт из открытых вопросов сессий. `item_id` — id пункта
/// (`qN` из реестра: его принимает answer_question и шлют все клиенты). Вызов `ask_user`
/// может нести несколько пунктов: он остаётся в реестре, пока в нём есть неотвеченные;
/// когда пунктов не осталось, вызов уходит целиком, а пустая сессия — из карты.
/// Возвращает сессию, где пункт найден (уходит в question_answered.sid).
fn prune_answered(
    map: &mut std::collections::HashMap<String, Vec<Value>>,
    item_id: &str,
) -> Option<String> {
    let mut found: Option<String> = None;
    for (sid, calls) in map.iter_mut() {
        let mut hit = false;
        for call in calls.iter_mut() {
            if let Some(items) = call.get_mut("items").and_then(Value::as_array_mut) {
                let before = items.len();
                items.retain(|it| it["id"] != item_id);
                hit |= items.len() < before;
            }
        }
        calls.retain(|call| {
            call.get("items")
                .and_then(Value::as_array)
                .is_some_and(|items| !items.is_empty())
        });
        if hit {
            found = Some(sid.clone());
        }
    }
    map.retain(|_, calls| !calls.is_empty());
    found
}

/// Открытые вопросы сессии: GUI перерисовывает карточки при входе в сессию
/// (живой поток событий теряется, если пользователь вышел из чата).
#[tauri::command]
fn pending_questions(state: State<AppState>, session_id: String) -> Value {
    let map = state.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
    json!(map.get(&session_id).cloned().unwrap_or_default())
}

/// Ответ на подтверждение policy-движка (этап 6): `allow` — разрешить или
/// отклонить вызов инструмента. false — такого открытого запроса нет: ход уже
/// закрыт, остановлен или истёк таймаут.
///
/// `scope` — запоминаемое авто-одобрение: "session" — весь инструмент на сессию,
/// "window"/"target" — только эта цель (для `computer` — это окно). None — разовое
/// решение. Правила живут в ApprovalRegistry (см. approval::AutoScope).
#[tauri::command]
fn answer_approval(
    app: tauri::AppHandle,
    state: State<AppState>,
    id: String,
    allow: bool,
    scope: Option<String>,
) -> bool {
    let ok = state.approval.answer_scoped(&id, allow, scope.as_deref());
    if !ok {
        return false;
    }
    // закрытый запрос убираем из «открытых» реестра сессии и рассылаем событие:
    // карточки в чате, флоате и на телефоне переключаются в «решено» (ответ мог
    // прийти из любого клиента — флоат, чат, мобильный сайт)
    let sid = {
        let mut map = state
            .pending_approvals
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        prune_answered_approval(&mut map, &id)
    };
    let payload = json!({"type": "approval_answered", "aid": id, "approved": allow, "sid": sid});
    api::bus_send("moh://event", payload.clone());
    app.emit("moh://event", payload).ok();
    true
}

/// Кнопка «Остановить» в оверлее «Moh управляет компьютером»: снять флаг
/// управления. GUI показывает оверлей по событию `computer_control`; флаг
/// также снимается в конце хода агента и при реальном вводе пользователя.
#[tauri::command]
fn computer_control_stop() -> bool {
    let was = harness::computer_control::is_active();
    harness::computer_control::end(Some("stop"));
    was
}

/// Снимает решённый запрос из открытых подтверждений сессий. Возвращает
/// сессию, где запрос найден (уходит в approval_answered.sid).
fn prune_answered_approval(
    map: &mut std::collections::HashMap<String, Vec<Value>>,
    aid: &str,
) -> Option<String> {
    let mut found: Option<String> = None;
    for (sid, calls) in map.iter_mut() {
        let before = calls.len();
        calls.retain(|c| c["id"] != aid);
        if calls.len() < before {
            found = Some(sid.clone());
        }
    }
    map.retain(|_, calls| !calls.is_empty());
    found
}

/// Открытые подтверждения сессии: GUI перерисовывает карточки при входе
/// в сессию (живой поток событий при перезаходе теряется).
#[tauri::command]
fn pending_approvals(state: State<AppState>, session_id: String) -> Value {
    let map = state
        .pending_approvals
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    json!(map.get(&session_id).cloned().unwrap_or_default())
}

#[tauri::command]
fn app_root(state: State<AppState>) -> String {
    state.root.display().to_string()
}

/// Статус STT-сервера. Provider показываем фактический (что реально поднял
/// onnxruntime), а не тот, который выбран в настройках: CPU-библиотека
/// молча работает на CPU, даже когда в поле написано cuda.
#[tauri::command]
async fn stt_status(state: State<'_, AppState>) -> Result<Value, String> {
    let settings = providers::load_settings(&state.conf);
    match harness::stt::health(&settings.stt).await {
        Ok(h) => Ok(json!({
            "ok": h.ok, "engine": h.engine, "provider": h.provider,
            "model": h.model, "loaded": h.loaded, "error": ""
        })),
        Err(e) => Ok(json!({
            "ok": false, "engine": "", "provider": "", "model": "",
            "loaded": false, "error": err(e)
        })),
    }
}

/// Один WAV (base64) → текст. Режим insert в композере зовит именно это.
#[tauri::command]
async fn stt_transcribe(state: State<'_, AppState>, wav_b64: String) -> Result<Value, String> {
    let settings = providers::load_settings(&state.conf);
    if !settings.stt.enabled {
        return Err("STT выключен: включи его в Settings → STT".to_string());
    }
    let t = harness::stt::transcribe_b64(&settings.stt, &wav_b64)
        .await
        .map_err(err)?;
    Ok(json!({
        "text": t.text,
        "ms": t.ms,
        "device": t.device,
        "engine": t.engine,
        "segments": t.segments
            .iter()
            .map(|s| json!({ "start": s.start, "end": s.end, "text": s.text }))
            .collect::<Vec<_>>()
    }))
}

#[tauri::command]
fn list_workspaces(state: State<AppState>) -> Result<Vec<Workspace>, String> {
    workspaces::load_workspaces(&state.conf).map_err(err)
}

#[tauri::command]
fn add_workspace(
    state: State<AppState>,
    path: String,
    name: Option<String>,
    icon: Option<String>,
) -> Result<Workspace, String> {
    workspaces::add_workspace(&state.conf, PathBuf::from(path), name, icon).map_err(err)
}

#[tauri::command]
fn remove_workspace(state: State<AppState>, id: String) -> Result<bool, String> {
    workspaces::remove_workspace(&state.conf, &id).map_err(err)
}

/// Проект в архив: папка данных проекта переезжает в `<root>/archive/…`, папка
/// пользователя не трогается.
#[tauri::command]
fn archive_workspace(state: State<AppState>, id: String) -> Result<ArchivedWorkspace, String> {
    workspaces::archive_workspace(&state.conf, &state.data, &id).map_err(err)
}

#[tauri::command]
fn list_archives(state: State<AppState>) -> Result<Vec<ArchivedWorkspace>, String> {
    workspaces::load_archives(&state.conf).map_err(err)
}

/// Вернуть проект из архива (сессии сливаются обратно, свежие не перезаписываются).
#[tauri::command]
fn restore_workspace(state: State<AppState>, id: String) -> Result<Workspace, String> {
    workspaces::restore_workspace(&state.conf, &state.data, &id).map_err(err)
}

#[tauri::command]
fn list_sessions(state: State<AppState>, workspace_id: String) -> Result<Vec<SessionMeta>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::list_sessions(&state.data, &ws).map_err(err)
}

/// Удалить сессию: файл jsonl стирается. Медиа остаётся — на него могут
/// ссылаться другие чаты этого проекта.
#[tauri::command]
fn delete_session(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::delete_session(&state.data, &ws, &session_id).map_err(err)
}

/// Сессию в архив проекта: файл переезжает в `archive_sessions/`, из списка пропадает.
#[tauri::command]
fn archive_session(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::archive_session(&state.data, &ws, &session_id).map_err(err)
}

/// Архивированные сессии проекта (для раздела «Архив сессий» в сайдбаре).
#[tauri::command]
fn list_archived_sessions(
    state: State<AppState>,
    workspace_id: String,
) -> Result<Vec<SessionMeta>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::list_archived_sessions(&state.data, &ws).map_err(err)
}

/// Вернуть сессию из архива.
#[tauri::command]
fn restore_session(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::restore_session(&state.data, &ws, &session_id).map_err(err)
}

/// Таймлайн сессии для GUI: сообщения, раздумья, вызовы инструментов с выводами
/// и сохранённое медиа (для предпросмотра картинок и голоса).
#[tauri::command]
fn load_session(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<Vec<Value>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let path = session_file(&dirs, &ws, &session_id);
    let session = Session::load(path).map_err(err)?;
    // media лежит в корне папки данных: `<exe>/.moh/projects/<проект>/media/…`
    Ok(harness::session::timeline_blocks(
        &session.messages,
        &dirs.root,
    ))
}

/// Превью PNG из папки данных проекта (`temp/…png` после screenshot-инструмента)
/// или из старой папки `<проект>/shots`. `None`, если файла нет или он крупнее лимита.
#[tauri::command]
fn read_image(
    state: State<AppState>,
    workspace_id: String,
    rel: String,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<Option<String>, String> {
    require_trusted_ui(&webview)?;
    let ws = find_ws(&state, &workspace_id)?;
    let clean = rel.replace('\\', "/").trim_start_matches('/').to_string();
    if clean.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err("путь должен указывать внутрь проекта".into());
    }
    let dirs = project(&state, &ws);
    for base in [dirs.root.as_path(), ws.path.as_path()] {
        if let Some(url) = harness::screenshots::png_data_url(&base.join(&clean), 4 * 1024 * 1024) {
            return Ok(Some(url));
        }
    }
    Ok(None)
}

/// Этап 8 (`GPT_Audit/11`): IPC-пути привязаны к workspace. Цель (или её
/// ближайший существующий предок — файл может ещё не существовать) должна
/// лежать внутри папки проекта либо в allowlist папок данных: каталог данных
/// проекта (sessions/media/temp) и каталог конфигурации GUI. `..`-побеги и
/// симлинки наружу отклоняются канонализацией.
fn check_ipc_path(state: &AppState, workspace_id: &str, path: &str) -> Result<PathBuf, String> {
    let ws = find_ws(state, workspace_id)?;
    let p = std::path::Path::new(path);
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        ws.path.join(p)
    };
    let target = harness::tools::canonical_or_nearest(&joined);
    let dirs = project(state, &ws);
    let canon = |q: &std::path::Path| std::fs::canonicalize(q).unwrap_or_else(|_| q.to_path_buf());
    let allowed = [
        canon(&ws.path),
        canon(&dirs.root),
        canon(&dirs.media),
        canon(&state.conf),
    ];
    if allowed.iter().any(|root| target.starts_with(root)) {
        Ok(target)
    } else {
        Err(format!("путь вне папки проекта: {path}"))
    }
}

/// Файл по пути → вложение чата (картинка/аудио base64 ≤4 МБ, текст ≤200 КБ).
/// `None` — тип не поддерживается или файл крупнее лимита (`@путь` в композере).
#[tauri::command]
fn read_attachment(
    state: State<AppState>,
    workspace_id: String,
    path: String,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<Option<harness::attachments::Attachment>, String> {
    require_trusted_ui(&webview)?;
    let target = check_ipc_path(&state, &workspace_id, &path)?;
    harness::attachments::read_file(&target).map_err(err)
}

/// Показать файл выделенным в проводнике ОС. false — файла нет.
#[tauri::command]
fn reveal_in_explorer(
    state: State<AppState>,
    workspace_id: String,
    path: String,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<bool, String> {
    require_trusted_ui(&webview)?;
    let target = check_ipc_path(&state, &workspace_id, &path)?;
    if !target.exists() {
        return Ok(false);
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .args(["/select,", &target.to_string_lossy()])
            .spawn()
            .map_err(err)?;
    }
    #[cfg(not(windows))]
    {
        let dir = target.parent().unwrap_or(&target);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(err)?;
    }
    Ok(true)
}

#[tauri::command]
fn create_session(
    state: State<AppState>,
    workspace_id: String,
    title: Option<String>,
    profile: Option<String>,
    provider: Option<String>,
    model: Option<String>,
) -> Result<SessionMeta, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let profiles = profiles::load_profiles(&state.conf);
    let chosen = profile
        .or_else(|| Some(providers::load_settings(&state.conf).profile_id))
        .filter(|p| profiles::find(&profiles, Some(p)).is_some());
    workspaces::create_session(
        &state.data,
        &ws,
        title.as_deref(),
        chosen.as_deref(),
        provider.as_deref(),
        model.as_deref(),
    )
    .map_err(err)
}

/// Список профилей (встроенные + пользовательские).
#[tauri::command]
fn list_profiles(state: State<AppState>) -> Vec<Profile> {
    profiles::load_profiles(&state.conf)
}

/// Профиль ещё не начатого чата: меняется, пока в сессии нет сообщений.
#[tauri::command]
fn set_session_profile(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    profile: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_profile(&state.data, &ws, &session_id, &profile).map_err(err)
}

/// Привязать модель к сессии. В отличие от профиля — можно в любой момент:
/// следующий ход этого чата пойдёт уже новой моделью, другие сессии не затрагиваются.
#[tauri::command]
fn set_session_model(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    provider_id: String,
    model_id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_model(&state.data, &ws, &session_id, &provider_id, &model_id)
        .map_err(err)
}

/// Включить/выключить командную работу (суб-агентов) для сессии: чекбокс у
/// композера. Включено — следующий ход получит хаб проекта (инструменты
/// `subagent_*`) и инструкцию командной работы; выключено — делегирование
/// в этом чате недоступно. Менять можно в любой момент.
#[tauri::command]
fn set_session_subagents(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    enabled: bool,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_subagents(&state.data, &ws, &session_id, enabled).map_err(err)
}

/// Уровень подтверждений сессии: "read" (только чтение) | "project" (запись
/// в папку проекта) | "full" (фулл доступ). Селектор в чате: флаг пишется в
/// мета-строку сессии, следующий ход пойдёт уже с новым режимом.
#[tauri::command]
fn set_session_approval_mode(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
    mode: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    workspaces::set_session_approval_mode(&state.data, &ws, &session_id, &mode).map_err(err)
}

#[tauri::command]
fn save_profile(state: State<AppState>, profile: Profile) -> Result<Profile, String> {
    // Этап 7: изменение конфигурации — в глобальный журнал решений.
    let target = format!("profile:{}", profile.id);
    let saved = profiles::upsert_profile(&state.conf, profile).map_err(err)?;
    harness::audit::AuditLog::near(&state.conf.join("global.jsonl"))
        .config_changed("gui:profile", &target);
    Ok(saved)
}

#[tauri::command]
fn delete_profile(state: State<AppState>, id: String) -> Result<bool, String> {
    profiles::delete_profile(&state.conf, &id).map_err(err)
}

/// Реестр MCP-серверов (`<conf>/mcp.json`): список, добавление, удаление.
/// Этап 2 (redact): UI получает env/args с маскированными значениями; mcp.json
/// остаётся открытым (локальный конфиг — осознанный риск контракта этапа 2),
/// а настоящие значения подставляются только при spawn сервера (command_for).
#[tauri::command]
fn list_mcp(state: State<AppState>) -> Vec<harness::mcp::McpServer> {
    harness::mcp::load_servers(&state.conf)
        .unwrap_or_default()
        .into_iter()
        .map(|mut s| {
            s.env = harness::redact::mask_env(&s.env);
            s.args = harness::redact::redact_args(&s.args);
            s
        })
        .collect()
}

#[tauri::command]
fn save_mcp(
    state: State<AppState>,
    server: harness::mcp::McpServer,
) -> Result<harness::mcp::McpServer, String> {
    // Этап 7: добавление/обновление MCP-сервера — в глобальный журнал решений.
    let target = server.name.clone();
    let saved = harness::mcp::upsert_server(&state.conf, server).map_err(err)?;
    harness::audit::AuditLog::near(&state.conf.join("global.jsonl"))
        .mcp_server_added("gui:mcp", &target);
    Ok(saved)
}

#[tauri::command]
fn delete_mcp(state: State<AppState>, id: String) -> Result<bool, String> {
    harness::mcp::delete_server(&state.conf, &id).map_err(err)
}

/// tools/list по-настоящему: поднимает сервер, спрашивает его и сохраняет список —
/// именно этот список потом попадает в контекст включённого профиля.
#[tauri::command]
async fn mcp_tools(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<harness::mcp::McpTool>, String> {
    let servers = harness::mcp::load_servers(&state.conf).map_err(err)?;
    let server = match harness::mcp::find(&servers, &id) {
        Some(s) => s.clone(),
        None => return Err("сервер не найден".to_string()),
    };
    let tools = harness::mcp::list_tools(&server).await.map_err(err)?;
    let mut updated = servers;
    for s in &mut updated {
        if s.id == id {
            s.tools = tools.clone();
        }
    }
    harness::mcp::save_servers(&state.conf, &updated).map_err(err)?;
    Ok(tools)
}

/// Серверы, включённые в профиль хода: пусто — MCP не занимает контекст.
fn mcp_for(
    conf: &std::path::Path,
    profiles: &[Profile],
    profile_id: &str,
) -> Vec<harness::mcp::McpServer> {
    let servers = harness::mcp::load_servers(conf).unwrap_or_default();
    let mcp = profiles::find(profiles, Some(profile_id))
        .map(|p| p.mcp.clone())
        .unwrap_or_default();
    harness::mcp::enabled_servers(&servers, &mcp)
}

/// Имена всех инструментов ядра — для чекбоксов в редакторе профиля.
#[tauri::command]
fn list_tools() -> Vec<String> {
    tools::all_names()
}

/// Конфиг хода + загруженная сессия для одной и той же пары (проект, сессия).
/// Привязка сессии (провайдер/модель/профиль из мета-строки) важнее глобальных
/// настроек: выбранная в чате модель принадлежит чату, а не всем сессиям.
fn apply_session_binding(settings: &mut GuiSettings, messages: &[Value]) {
    if let Some(p) = session_provider(messages) {
        settings.active_provider = p;
    }
    if let Some(m) = session_model(messages) {
        settings.selected_model = Some(m);
    }
    if let Some(p) = session_profile(messages) {
        settings.profile_id = p;
    }
}

fn session_ctx(
    state: &State<'_, AppState>,
    workspace_id: &str,
    session_id: &str,
) -> Result<(Config, Session), String> {
    let ws = find_ws(state, workspace_id)?;
    let dirs = project(state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    let session_path = session_file(&dirs, &ws, session_id);
    let session = Session::load(session_path.clone()).map_err(err)?;
    apply_session_binding(&mut settings, &session.messages);
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg =
        settings.effective_config(ws.path.clone(), session_path, &profiles, state.stop.clone());
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    cfg.approval = state.approval.clone();
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    // скилы: активный проект — папка данных этой сессии; реестр пересканируется
    // и инжектится в конфиг (агент регистрирует list_skills/load_skill динамически)
    let slug = dirs
        .root
        .file_name()
        .and_then(|s| s.to_str())
        .map(String::from);
    refresh_skills(state, slug.as_deref());
    cfg.skills = Some(state.skills.clone());
    Ok((cfg, session))
}

/// Сводка по сессии для нижней панели: метрики записанных ходов (ходы, шаги, токены,
/// время модели/инструментов) плюс бюджет и модель.
#[tauri::command]
fn session_stats(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<Value, String> {
    let (cfg, session) = session_ctx(&state, &workspace_id, &session_id)?;
    let mut settings = providers::load_settings(&state.conf);
    apply_session_binding(&mut settings, &session.messages);
    let source = providers::context_source(settings.active_model());
    Ok(harness::session::session_summary(
        &session.messages,
        cfg.context_budget_tokens,
        &cfg.model,
        source,
    ))
}

/// Ручное сжатие контекста (`/compact` в композере): независимо от порога.
#[tauri::command]
async fn compact_now(
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<Value, String> {
    let (cfg, mut session) = session_ctx(&state, &workspace_id, &session_id)?;
    let existing = harness::session::read_summary(&session.messages);
    let sum = harness::compact::force_compact(&cfg, &session.messages, existing.as_ref())
        .await
        .ok_or_else(|| "сжимать нечего: история короткая или конспект не получился".to_string())?;
    session
        .push(harness::session::compact_line(
            &sum.text,
            sum.covered,
            sum.count,
        ))
        .map_err(err)?;
    Ok(json!({
        "covered": sum.covered,
        "count": sum.count,
        "summaryTokens": harness::session::estimate_tokens(&sum.text),
    }))
}

/// Что занимает контекст: системный промпт, схемы инструментов, история (+конспект
/// сжатия), бюджет и модель. Для нижней панели метрик.
#[tauri::command]
fn context_report(
    state: State<AppState>,
    workspace_id: String,
    session_id: String,
) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    let session_path = session_file(&dirs, &ws, &session_id);
    let session = Session::load(session_path.clone()).map_err(err)?;
    apply_session_binding(&mut settings, &session.messages);
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg =
        settings.effective_config(ws.path.clone(), session_path, &profiles, state.stop.clone());
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    cfg.approval = state.approval.clone();
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    let system = harness::prompt::build_system_prompt(&cfg);
    let schemas = tools::schemas_for(&cfg.allowed_tools);
    let summary = harness::session::read_summary(&session.messages);
    let mut rep =
        harness::session::breakdown(&system, &schemas, &session.messages, summary.as_ref());
    rep["budget"] = json!(cfg.context_budget_tokens);
    // откуда бюджет: окно активной модели или настройка
    rep["budgetSource"] = json!(providers::context_source(settings.active_model()));
    rep["model"] = json!(cfg.model);
    rep["messages_total"] = json!(session
        .messages
        .iter()
        .filter(|m| !harness::session::is_meta(m))
        .count());
    Ok(rep)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> GuiSettings {
    providers::load_settings(&state.conf)
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: GuiSettings) -> Result<(), String> {
    providers::save_settings(&state.conf, &settings).map_err(err)?;
    // Этап 7: изменение конфигурации — в глобальный журнал решений.
    harness::audit::AuditLog::near(&state.conf.join("global.jsonl"))
        .config_changed("gui:settings", "settings.json");
    Ok(())
}

/// Этап 7: «Журнал решений» — события глобального журнала (`<conf>/audit.jsonl`,
/// session_id "global") и, при указании пары (проект, сессия), журнала сессии.
/// Фильтр `event` — по типу события; пустой — все. Сортировка: свежие первыми.
/// Общая логика для Tauri-команды и HTTP-роута `/api/audit_events`.
pub(crate) fn audit_events_for(
    state: &AppState,
    workspace_id: Option<String>,
    session_id: Option<String>,
    event: Option<String>,
) -> Result<Vec<Value>, String> {
    let mut out: Vec<Value> = Vec::new();
    out.extend(harness::audit::AuditLog::near(&state.conf.join("global.jsonl")).events());
    if let (Some(ws_id), Some(sid)) = (workspace_id, session_id) {
        let ws = find_ws(state, &ws_id)?;
        let dirs = project(state, &ws);
        let sp = session_file(&dirs, &ws, &sid);
        out.extend(harness::audit::AuditLog::near(&sp).events());
    }
    if let Some(ev) = event.filter(|e| !e.is_empty()) {
        out.retain(|v| v["event"].as_str() == Some(ev.as_str()));
    }
    out.sort_by(|a, b| {
        b["ts"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["ts"].as_i64().unwrap_or(0))
    });
    Ok(out)
}

#[tauri::command]
fn audit_events(
    state: State<AppState>,
    workspace_id: Option<String>,
    session_id: Option<String>,
    event: Option<String>,
) -> Result<Vec<Value>, String> {
    audit_events_for(&state, workspace_id, session_id, event)
}

/// Live model discovery: GET {base_url}/models, results stored back into settings.
#[tauri::command]
async fn fetch_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<ModelInfo>, String> {
    let mut settings = providers::load_settings(&state.conf);
    let provider = settings
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .cloned()
        .ok_or_else(|| format!("provider not found: {provider_id}"))?;
    let fetched = providers::fetch_models(&provider).await.map_err(err)?;
    let merged = providers::merge_models(&provider.models, fetched);
    if let Some(p) = settings.providers.iter_mut().find(|p| p.id == provider_id) {
        p.models = merged.clone();
        if p.selected_model
            .as_deref()
            .is_none_or(|m| !merged.iter().any(|x| x.id == m))
        {
            // активная — первая живая; «остановленные» (missing) в конец
            p.selected_model = merged
                .iter()
                .find(|m| !m.missing)
                .or(merged.first())
                .map(|m| m.id.clone());
        }
    }
    providers::save_settings(&state.conf, &settings).map_err(err)?;
    Ok(merged)
}

/// Уведомление всем клиентам: событие `moh://notify` (в окне и во флоате — тост,
/// по WS — мобильный сайт) + системный тост Windows, только когда главное окно
/// не видно (свёрнуто/скрыто) — на экране пользователь и так видит карточку/ответ.
fn send_notify(app: &tauri::AppHandle, kind: &str, title: &str, body: &str, extra: Option<Value>) {
    let mut payload = json!({ "kind": kind, "title": title, "body": body });
    // контекст для клиентов: у вопроса — проект/сессия/сами вопросы (флоат отвечает прямо у себя)
    if let Some(Value::Object(m)) = extra {
        for (k, v) in m {
            payload[k] = v;
        }
    }
    api::bus_send("moh://notify", payload.clone());
    app.emit("moh://notify", payload).ok();
    // системный тост — только когда пользователь не видит ни одно наше окно:
    // главное свёрнуто, но флоат виден — юзер читает баннер/карточки во флоате,
    // тост Windows рядом будет лишь шумом
    let main_hidden = main_window(app)
        .map(|w| !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false))
        .unwrap_or(true);
    let float_visible = float_window(app)
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false);
    if main_hidden && !float_visible {
        #[cfg(windows)]
        {
            // notify-rust без app_id подписывает тост «Windows PowerShell», а
            // плагин notification отдаёт app_id только собранному приложению —
            // шлём сами со своим AUMID (DisplayName «Moh» пишет windows_toast_identity)
            let mut n = notify_rust::Notification::new();
            n.summary(title);
            n.body(body);
            n.app_id("app.moh.harness");
            let _ = n.show();
        }
        #[cfg(not(windows))]
        {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
    // вопрос агент/секретаря: флоат — always-on-top окно; если он уже открыт,
    // поднимаем его на вид, чтобы карточка вопроса с ответом была перед глазами
    if kind == "question" {
        if let Some(w) = float_window(app) {
            if !w.is_visible().unwrap_or(false) {
                let _ = w.show();
            }
        }
    }
}

/// Тело уведомления — «живой» превью ответа, а не сырой текст: вырезаем
/// fenced-код, маркеры markdown и ссылки, берём первый осмысленный фрагмент
/// до ~max символов по границе слова. Пустой вход → пустая строка (вызов
/// решит, слать ли); ответ целиком из кода → человеческая заглушка.
fn notify_excerpt(s: &str, max: usize) -> String {
    if s.trim().is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in s.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let cleaned = clean_markdown_line(t);
        if !cleaned.is_empty() {
            parts.push(cleaned);
        }
    }
    let flat = parts
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.is_empty() {
        return "готово — в ответе был код, подробности в чате".to_string();
    }
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max).collect();
    if let Some(sp) = cut.rfind(' ') {
        cut.truncate(sp);
    }
    format!("{}…", cut.trim())
}

/// Имя проекта из заголовка задачи: запрещённые для путей символы прочь,
/// пробелы схлопнуты, потолок ~48 символов по границе слова; пусто — `проект-<id>`.
fn project_name_from(title: &str, id: i64) -> String {
    let cleaned: String = title
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let mut name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > 48 {
        let mut cut: String = name.chars().take(48).collect();
        if let Some(sp) = cut.rfind(' ') {
            cut.truncate(sp);
        }
        name = cut;
    }
    let name = name.trim_matches(|c: char| c == '.' || c == ',' || c == '-' || c == ' ');
    if name.is_empty() {
        format!("проект-{id}")
    } else {
        name.to_string()
    }
}

/// Создать проект в папке по умолчанию (Settings → «Папка проектов по
/// умолчанию», иначе `<data>/projects`) под заданным именем и записать путь
/// в задачу. Коллизии — суффиксами `-2`, `-3`, …
fn create_project_named(
    state: &State<'_, AppState>,
    task: &harness::db::Task,
    name: &str,
) -> anyhow::Result<()> {
    let settings = providers::load_settings(&state.conf);
    let base = settings
        .projects_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.data.join("projects"));
    std::fs::create_dir_all(&base)?;
    let mut path = base.join(name);
    let mut n = 2;
    while path.exists() {
        path = base.join(format!("{name}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&path)?;
    let ws = workspaces::add_workspace(&state.conf, path, None, None)?;
    harness::db::update(
        task.id,
        &harness::db::TaskPatch {
            workspace_path: Some(Some(ws.path.to_string_lossy().to_string())),
            ..Default::default()
        },
    )?;
    // список проектов в GUI читается один раз при старте: сообщаем, что он
    // изменился, иначе авто-созданный проект не появится, пока не перезапустишь
    harness::events::emit(
        "workspaces_changed",
        json!({"path": ws.path.display().to_string()}),
    );
    Ok(())
}

/// Задача без проекта: создать проект в папке по умолчанию, имя — из заголовка
/// (эвристика). Вызывается хуком db::start под снятым замком соединения —
/// дедлока с SQLite нет.
fn auto_project_for_task(app: &tauri::AppHandle, task: &harness::db::Task) -> anyhow::Result<()> {
    create_project_named(
        &app.state::<AppState>(),
        task,
        &project_name_from(&task.title, task.id),
    )
}

/// Имя проекта, придуманное моделью: короткий промпт «имя папки по формулировке
/// задачи», одна строка ответа без кавычек и мусора. Ошибка/таймаут/пустой
/// ответ — None, вызывающий берёт эвристику `project_name_from`.
async fn llm_project_name(state: &State<'_, AppState>, title: &str) -> Option<String> {
    let settings = providers::load_settings(&state.conf);
    let profiles = profiles::load_profiles(&state.conf);
    let cfg = settings.effective_config(
        PathBuf::from("."),
        PathBuf::from("naming.jsonl"),
        &profiles,
        harness::cancel::stop_ref(),
    );
    let system = "Ты придумываешь имя папки-проекта по формулировке задачи. \
                  Ответь ТОЛЬКО именем: до 40 символов, без слешей, кавычек и точек в конце, \
                  на языке формулировки.";
    let history = vec![json!({ "role": "user", "content": title })];
    let mut noop = |_: &harness::llm::LlmDelta| {};
    let res = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        harness::llm::chat_stream_opts(&cfg, system, &history, &mut noop, false),
    )
    .await;
    let text = match res {
        Ok(Ok(r)) => r.text,
        _ => return None,
    };
    let line = text.lines().next().unwrap_or("").trim();
    let cleaned: String = line
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '`' | '\n'
            )
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('"').trim().to_string();
    if cleaned.is_empty() || cleaned.chars().count() > 60 {
        return None;
    }
    Some(cleaned)
}

/// Строка без markdown: заголовки, цитаты, маркеры списков, код, жирный, ссылки.
fn clean_markdown_line(t: &str) -> String {
    let mut l = t.to_string();
    while let Some(rest) = l.strip_prefix('#') {
        l = rest.trim_start().to_string();
    }
    if let Some(rest) = l.strip_prefix('>') {
        l = rest.trim_start().to_string();
    }
    // маркеры списков: "- item", "* item", "+ item", "1. item"; звёздочка
    // без пробела — это не маркер, а часть жирного/курсива
    if matches!(l.as_bytes().first(), Some(b'-') | Some(b'*') | Some(b'+'))
        && l.as_bytes().get(1) == Some(&b' ')
    {
        l = l[1..].trim_start().to_string();
    } else if let Some(pos) = l.find('.') {
        let head = &l[..pos];
        if !head.is_empty()
            && head.len() <= 3
            && head.chars().all(|c| c.is_ascii_digit())
            && l[pos + 1..].starts_with(' ')
        {
            l = l[pos + 1..].trim_start().to_string();
        }
    }
    let l = l.replace('`', "").replace("**", "");
    strip_md_links(&l)
}

/// `[text](url)` → `text`; одиночные скобки остаются как есть.
fn strip_md_links(l: &str) -> String {
    let chars: Vec<char> = l.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            let mut j = i + 1;
            let mut text = String::new();
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == ']' && j + 1 < chars.len() && chars[j + 1] == '(' {
                    closed = true;
                    break;
                }
                text.push(chars[j]);
                j += 1;
            }
            if closed {
                let mut k = j + 2;
                let mut depth = 1;
                while k < chars.len() && depth > 0 {
                    if chars[k] == '(' {
                        depth += 1;
                    } else if chars[k] == ')' {
                        depth -= 1;
                    }
                    k += 1;
                }
                out.push_str(&text);
                i = k;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.trim().to_string()
}

/// Один ход: текст + вложения, прогресс приходит как `moh://event`.
/// `provider_id`/`model_id` — собрать конфиг с другой моделью, не с активной.
/// `max_rounds` — потолок раундов для этой задачи (сборка документации просит свой).
/// `extra_system` — дополнительные строки системного промпта (план-инструкция для
/// сессий, запущенных из Todo). `ws` — воркспейс задачи: ad-hoc из workspace_path,
/// без переключения активного проекта.
// Tauri-команда: аргументы приходят из IPC-вызова, не сжать в структуру без потерь
#[allow(clippy::too_many_arguments)]
async fn run_text(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    ws: Workspace,
    session_id: String,
    text: String,
    attachments: Vec<harness::attachments::Attachment>,
    provider_id: Option<String>,
    model_id: Option<String>,
    max_rounds: Option<usize>,
    extra_system: Option<String>,
    // флаг отмены именно этого хода: задачи несут свой (task_stops), чат — общий state.stop
    stop: Option<harness::cancel::StopRef>,
) -> Result<(), String> {
    // новый ход: прошлый «стоп» не должен переноситься на этот
    state.stop.reset();
    eprintln!("[cmd] stop reset");
    let dirs = project(&state, &ws);
    let mut settings = providers::load_settings(&state.conf);
    eprintln!("[cmd] settings loaded");
    let session_path = session_file(&dirs, &ws, &session_id);
    let mut session = Session::load(session_path.clone()).map_err(err)?;
    eprintln!("[cmd] session loaded msgs={}", session.messages.len());
    // привязка сессии: модель/провайдер/профиль из мета-строки важнее глобальных настроек
    apply_session_binding(&mut settings, &session.messages);
    // явный выбор (сборка Project_Docs) перекрывает привязку этого хода
    if let Some(p) = provider_id {
        settings.active_provider = p;
    }
    if let Some(m) = model_id {
        settings.selected_model = Some(m);
    }
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg = settings.effective_config(
        ws.path.clone(),
        session_path,
        &profiles,
        stop.unwrap_or_else(|| state.stop.clone()),
    );
    eprintln!("[cmd] cfg built");
    cfg.mcp_servers = mcp_for(&state.conf, &profiles, &cfg.profile_id);
    cfg.ask = state.ask.clone();
    cfg.approval = state.approval.clone();
    // режим подтверждений сессии (селектор в чате): мета-строка `approval_mode`
    // («read» | «project» | «full»); по умолчанию — запись в папку проекта.
    cfg.approval_mode = match harness::session::meta_str(&session.messages, "approval_mode")
        .as_deref()
    {
        Some("read") => harness::policy::ApprovalMode::Read,
        Some("full") => harness::policy::ApprovalMode::Full,
        _ => harness::policy::ApprovalMode::Project,
    };
    // все файлы хода — в папке данных проекта рядом с exe
    cfg.media_dir = dirs.root.clone();
    cfg.temp_dir = dirs.temp.clone();
    cfg.extra_system = extra_system;
    if let Some(r) = max_rounds {
        cfg.max_tool_rounds = r.max(cfg.max_tool_rounds);
    }
    // скилы: активный проект — папка данных проекта этого хода
    let slug = dirs
        .root
        .file_name()
        .and_then(|s| s.to_str())
        .map(String::from);
    refresh_skills(&state, slug.as_deref());
    eprintln!("[cmd] skills refreshed");
    cfg.skills = Some(state.skills.clone());
    // суб-агенты: «командная работа» — флаг в мета-строке сессии (чекбокс у
    // композера). Включено — хаб проекта (spawn_subagent/subagent_* + инструкция
    // координатора в промпте) и настройки из вкладки «Суб-агенты»; выключено —
    // делегирование в этом чате недоступно.
    if harness::session::meta_bool(&session.messages, "subagents") == Some(true) {
        let hub = subagent_hub(&app, &state, &ws)?;
        let scfg = harness::appcfg::load();
        hub.set_opts(harness::subagents::SubagentOpts {
            max_concurrent: scfg.subagents.max_concurrent,
            reasoning_effort: scfg.subagents.reasoning_effort.clone(),
            model: scfg
                .subagents
                .model
                .as_ref()
                .and_then(|m| subagent_model(&settings, m)),
        });
        cfg.subagents = Some(hub);
        cfg.extra_system = Some(match cfg.extra_system {
            Some(prev) => format!("{prev}\n\n{}", harness::subagents::TEAM_WORK_NOTE),
            None => harness::subagents::TEAM_WORK_NOTE.to_string(),
        });
    }
    // модель должна знать режим подтверждений — чтобы не обещать пользователю,
    // что всё пройдёт само, когда его спросят
    let mode_note = harness::policy::mode_prompt_note(cfg.approval_mode);
    cfg.extra_system = Some(match cfg.extra_system {
        Some(prev) => format!("{prev}\n\n{mode_note}"),
        None => mode_note.to_string(),
    });

    // sid в каждом событии: GUI различает ходы разных сессий (задачи в фоне и чат)
    // acc — накопленный ответ: тело уведомления «ответ готов»
    let acc = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let acc2 = acc.clone();
    let emit = |ev: &StreamEvent<'_>| {
        let mut payload = event_payload(ev);
        payload["sid"] = json!(session_id);
        if payload["type"] == "delta" {
            if let Some(t) = payload["text"].as_str() {
                acc2.lock().unwrap_or_else(|e| e.into_inner()).push_str(t);
            }
        }
        // вопрос пользователю: ход стоит и ждёт ответа — уведомляем, даже если окно свёрнуто
        if payload["type"] == "question" {
            // реестр открытых вопросов: при перезаходе в сессию карточка с
            // вариантами ответа перерисовывается из него (история их не хранит)
            let mut map = state.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(session_id.clone()).or_default().push(json!({
                "id": payload["id"],
                "items": payload["items"],
            }));
            let q = payload["items"][0]["question"]
                .as_str()
                .unwrap_or("нужен твой ответ");
            // контекст: откуда вопрос и сами вопросы — флоат/тост могут ответить прямо у себя
            send_notify(
                &app,
                "question",
                "Агент ждёт ответа",
                q,
                Some(
                    json!({ "event": "question", "ws": ws.name, "sid": session_id, "ask": payload["items"] }),
                ),
            );
        }
        // подтверждение policy-движка (этап 6): ход стоит и ждёт решения —
        // уведомляем, даже если окно свёрнуто; реестр открытых подтверждений
        // нужен для перерисовки карточки при входе в сессию
        if payload["type"] == "approval" {
            let mut map = state
                .pending_approvals
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.entry(session_id.clone()).or_default().push(json!({
                "id": payload["id"],
                "tool": payload["tool"],
                "args": payload["args"],
                "reason": payload["reason"],
            }));
            let tool = payload["tool"].as_str().unwrap_or("инструмент");
            send_notify(
                &app,
                "approval",
                "Агент ждёт подтверждения",
                tool,
                Some(
                    json!({ "event": "approval", "ws": ws.name, "sid": session_id, "id": payload["id"], "tool": tool }),
                ),
            );
        }
        api::bus_send("moh://event", payload.clone());
        app.emit("moh://event", payload).ok();
    };

    let mut sink = |ev: StreamEvent<'_>| emit(&ev);
    eprintln!("[cmd] before run_turn");
    let result = agent::run_turn(&cfg, &mut session, &text, &attachments, &mut sink).await;
    // ход закончился (ответили или остановили): открытые вопросы и подтверждения
    // этой сессии закрыты
    state
        .pending_asks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&session_id);
    state
        .pending_approvals
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&session_id);
    let done = json!({"type": "done", "sid": session_id, "error": result.as_ref().err().map(|e| format!("{e:#}"))});
    api::bus_send("moh://event", done.clone());
    app.emit("moh://event", done).ok();
    match &result {
        Ok(_) => {
            let body = notify_excerpt(&acc.lock().unwrap_or_else(|e| e.into_inner()), 140);
            if !body.is_empty() {
                send_notify(
                    &app,
                    "answer",
                    "Ответ готов",
                    &body,
                    Some(json!({ "event": "turn_done" })),
                );
            }
        }
        Err(e) => send_notify(
            &app,
            "error",
            "Ошибка хода",
            &format!("{e:#}"),
            Some(json!({ "event": "turn_error" })),
        ),
    }
    result.map_err(err)
}

/// StreamEvent → JSON для webview (общий для чата сессий и секретаря).
fn event_payload(ev: &StreamEvent<'_>) -> Value {
    match ev {
        StreamEvent::RoundStart {
            round,
            max_rounds,
            last,
        } => json!({
            "type": "round",
            "round": round,
            "max": max_rounds,
            "last": last
        }),
        StreamEvent::Reasoning(s) => json!({"type": "reasoning", "text": s}),
        StreamEvent::ReasoningEnd { chars, ms } => {
            json!({"type": "reasoning_end", "chars": chars, "ms": ms})
        }
        StreamEvent::Delta(s) => json!({"type": "delta", "text": s}),
        StreamEvent::ToolStart { name, arguments } => {
            json!({"type": "tool_start", "name": name, "arguments": arguments})
        }
        StreamEvent::ToolEnd {
            name,
            ok,
            ms,
            output,
        } => {
            json!({"type": "tool_end", "name": name, "ok": ok, "ms": ms, "output": output})
        }
        StreamEvent::RoundEnd { round, stats } => json!({
            "type": "round_end",
            "round": round,
            "stats": stats
        }),
        StreamEvent::Notice(s) => json!({"type": "notice", "text": s}),
        StreamEvent::Question { id, items } => json!({
            "type": "question",
            "id": id,
            "items": items
        }),
        StreamEvent::Approval {
            id,
            tool,
            args,
            reason,
        } => json!({
            "type": "approval",
            "id": id,
            "tool": tool,
            "args": args,
            "reason": reason
        }),
        StreamEvent::CompactStart { messages } => {
            json!({"type": "compact_start", "messages": messages})
        }
        StreamEvent::CompactEnd {
            messages,
            freed_tokens,
            summary_tokens,
            ms,
        } => json!({
            "type": "compact_end",
            "messages": messages,
            "freed_tokens": freed_tokens,
            "summary_tokens": summary_tokens,
            "ms": ms
        }),
        StreamEvent::TurnEnd { stats } => json!({"type": "turn_end", "stats": stats}),
        StreamEvent::AgentMedia { items } => json!({"type": "agent_media", "media": items}),
    }
}

/// Обычный ход из композера: `attachments` — файлы/голос, собранные GUI (base64).
#[tauri::command]
async fn run_turn(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    text: String,
    attachments: Vec<harness::attachments::Attachment>,
    max_rounds: Option<usize>,
) -> Result<(), String> {
    eprintln!(
        "[cmd] dispatch run_turn ws={workspace_id} sid={session_id} text={:?}",
        harness::redact::redact(&text)
            .chars()
            .take(20)
            .collect::<String>()
    );
    let ws = find_ws(&state, &workspace_id)?;
    run_text(
        app,
        state,
        ws,
        session_id,
        text,
        attachments,
        None,
        None,
        max_rounds,
        None,
        None,
    )
    .await
}

// ── суб-агенты: реестр проекта, чаты, остановка ──

/// Карточки суб-агентов проекта: статус, раунды, токены, итог/ошибка.
#[tauri::command]
fn subagents_list(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<harness::subagents::SubagentInfo>, String> {
    let ws = find_ws(&state, &workspace_id)?;
    Ok(subagent_hub(&app, &state, &ws)?.list())
}

/// Чат суб-агента структурированными строками (для отрисовки в панели).
#[tauri::command]
fn subagents_chat(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    id: String,
    tail: Option<usize>,
) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    subagent_hub(&app, &state, &ws)?
        .chat_json(&id, tail)
        .map_err(err)
}

/// Остановить суб-агента: true — был в работе и остановлен.
#[tauri::command]
fn subagents_stop(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    id: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    subagent_hub(&app, &state, &ws)?.stop(&id).map_err(err)
}

/// Чат суб-агента как обычный: карточка + блоки таймлайна (GUI открывает его чатом).
#[tauri::command]
fn subagents_open(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    id: String,
) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let hub = subagent_hub(&app, &state, &ws)?;
    let dirs = project(&state, &ws);
    hub.open(&id, &dirs.root).map_err(err)
}

/// Сообщение суб-агенту из GUI: исполняющемуся — в очередь, завершившемуся —
/// возобновить работу с этим сообщением. true — цикл возобновлён.
#[tauri::command]
async fn subagents_send(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    id: String,
    text: String,
) -> Result<bool, String> {
    let ws = find_ws(&state, &workspace_id)?;
    subagent_hub(&app, &state, &ws)?
        .send_or_resume(&id, &text)
        .await
        .map_err(err)
}

// ── фоновые задачи: список, вывод, остановка (запускает агент через bg_exec) ──

/// Все фоновые задачи процесса: id, команда, статус, pid, путь к логу.
/// GUI-полоска в шапке сессии поллит этот список и даёт ручную остановку.
#[tauri::command]
fn bg_list() -> Vec<harness::bgjobs::BgJobInfo> {
    harness::bgjobs::list()
}

/// Вывод фоновой задачи: статус + лог (tail_lines — последние N строк).
#[tauri::command]
fn bg_output(id: String, tail_lines: Option<usize>) -> Result<String, String> {
    harness::bgjobs::output(&id, tail_lines).map_err(err)
}

/// Остановить фоновую задачу (убивает дерево процессов). true — была в работе.
#[tauri::command]
fn bg_stop(id: String) -> Result<bool, String> {
    harness::bgjobs::stop(&id).map_err(err)
}

/// Что известно о проекте для панели «проект открыт, чат не выбран»: README-фрагмент,
/// стек, карта файлов, команды запуска, скриншоты и `Project_Docs/`.
#[tauri::command]
fn project_info(state: State<AppState>, workspace_id: String) -> Result<Value, String> {
    let ws = find_ws(&state, &workspace_id)?;
    let dirs = project(&state, &ws);
    serde_json::to_value(harness::projectinfo::collect(&ws.path, &dirs.temp)).map_err(err)
}

/// «Собрать информацию о проекте»: обычный ход агента, который изучает проект и
/// пишет `Project_Docs/`. Прогресс — те же `moh://event`, GUI показывает его в чате.
/// Модель для сборки выбирается в панели проекта (по умолчанию — активная);
/// раундов на сборку всегда хватает (`DOCS_ROUNDS`).
#[tauri::command]
async fn build_project_docs(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    session_id: String,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> Result<(), String> {
    let ws = find_ws(&state, &workspace_id)?;
    let harness_path = ws.path.join("harness.md");
    let mut prompt = harness::projectinfo::BUILD_PROMPT.to_string();
    // повторная сборка: отпечатки источников совпали — не перечитываем их
    if harness::projectinfo::sources_fingerprint_status(&ws.path, &harness_path) == Some(true) {
        prompt.push_str(
            "\n\nОтметка: отпечатки источников (Cargo.toml / package.json / Makefile) в harness.md \
             совпадают с текущими на диске — с прошлой сборки документации они не менялись: \
             не перечитывай их, проверь только полноту 04_zapusk.md по карте документов.",
        );
    }
    let res = run_text(
        app,
        state,
        ws,
        session_id,
        prompt,
        Vec::new(),
        provider_id,
        model_id,
        Some(harness::projectinfo::DOCS_ROUNDS),
        None,
        None,
    )
    .await;
    // карта документов и отпечатки — после успешной сборки, не затирая остальной текст
    if res.is_ok() {
        let _ = harness::projectinfo::update_harness_docs_map(&harness_path);
        let _ = harness::projectinfo::update_source_fingerprints(&harness_path);
    }
    res
}

// ── Задача 41226: глобальный Todo, Заметки, секретарь, TTS ─────────

/// Все DB/notes-операции — через spawn_blocking: SQLite/файл не блокируют async-рантайм.
async fn blocking_db<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let join = tokio::task::spawn_blocking(f).await.map_err(err)?;
    join.map_err(err)
}

#[derive(serde::Deserialize)]
struct TaskNew {
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    workspace_path: Option<String>,
    #[serde(default)]
    task_type: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
    #[serde(default)]
    priority: Option<String>,
}

#[tauri::command]
async fn todo_list(workspace_path: Option<String>) -> Result<Vec<harness::db::Task>, String> {
    blocking_db(move || harness::db::list(workspace_path.as_deref())).await
}

#[tauri::command]
async fn todo_get(id: i64) -> Result<Option<harness::db::Task>, String> {
    blocking_db(move || harness::db::get(id)).await
}

#[tauri::command]
async fn todo_add(input: TaskNew) -> Result<harness::db::Task, String> {
    blocking_db(move || {
        harness::db::add(
            &input.title,
            input.description.as_deref(),
            input.prompt.as_deref(),
            input.workspace_path.as_deref(),
            input.task_type.as_deref(),
            input.model_id.as_deref(),
            input.priority.as_deref(),
        )
    })
    .await
}

#[tauri::command]
async fn todo_update(
    id: i64,
    patch: harness::db::TaskPatch,
) -> Result<Option<harness::db::Task>, String> {
    blocking_db(move || harness::db::update(id, &patch)).await
}

#[tauri::command]
async fn todo_delete(id: i64) -> Result<bool, String> {
    blocking_db(move || harness::db::delete(id)).await
}

#[tauri::command]
async fn todo_start(id: i64, state: State<'_, AppState>) -> Result<Value, String> {
    // задача без проекта: сначала создаём проект (имя придумывает модель,
    // фолбэк — эвристика из заголовка), потом запускаем: db::start увидит
    // готовый путь, и хук автосоздания останется no-op
    if let Some(task) = harness::db::get(id).map_err(err)? {
        if task
            .workspace_path
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty()
        {
            let name = llm_project_name(&state, &task.title)
                .await
                .unwrap_or_else(|| project_name_from(&task.title, task.id));
            create_project_named(&state, &task, &name).map_err(err)?;
        }
    }
    blocking_db(move || harness::db::start(id)).await
}

#[tauri::command]
async fn todo_stop(id: i64, state: State<'_, AppState>) -> Result<Value, String> {
    let out = blocking_db(move || harness::db::stop(id)).await?;
    // гасим и сам ход задачи: db-стоп только помечает статус, генерация жила бы дальше
    if let Some(flag) = state
        .task_stops
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
    {
        flag.stop();
    }
    Ok(out)
}

#[tauri::command]
async fn todo_complete(id: i64) -> Result<Value, String> {
    blocking_db(move || harness::db::complete(id)).await
}

#[tauri::command]
async fn todo_queue_list() -> Result<Vec<harness::db::Task>, String> {
    blocking_db(harness::db::queue_list).await
}

#[tauri::command]
async fn todo_reorder_queue(ids: Vec<i64>) -> Result<(), String> {
    blocking_db(move || harness::db::reorder_queue(&ids)).await
}

#[tauri::command]
async fn todo_start_next() -> Result<Value, String> {
    blocking_db(harness::db::start_next).await
}

#[tauri::command]
async fn todo_remove_from_queue(id: i64) -> Result<bool, String> {
    blocking_db(move || harness::db::remove_from_queue(id)).await
}

/// «Вне очереди»: перетащить задачу в верх списка — она запускается первой
#[tauri::command]
async fn todo_pin(id: i64, pinned: bool) -> Result<Option<harness::db::Task>, String> {
    blocking_db(move || harness::db::set_pinned(id, pinned)).await
}

#[tauri::command]
async fn task_types_list() -> Result<Vec<harness::db::TaskType>, String> {
    blocking_db(harness::db::task_types_list).await
}

#[tauri::command]
async fn task_types_upsert(name: String) -> Result<harness::db::TaskType, String> {
    blocking_db(move || harness::db::task_types_upsert(&name)).await
}

#[tauri::command]
async fn task_types_delete(id: i64) -> Result<bool, String> {
    blocking_db(move || harness::db::task_types_delete(id)).await
}

#[tauri::command]
async fn notes_list(query: Option<String>) -> Result<Vec<harness::notes::Note>, String> {
    blocking_db(move || Ok(harness::notes::list(query.as_deref()))).await
}

#[tauri::command]
async fn notes_get(id: String) -> Result<Option<harness::notes::Note>, String> {
    blocking_db(move || Ok(harness::notes::get(&id))).await
}

#[tauri::command]
async fn notes_create(
    title: String,
    content: String,
    tags: Option<Vec<String>>,
) -> Result<harness::notes::Note, String> {
    blocking_db(move || harness::notes::create(&title, &content, tags.unwrap_or_default())).await
}

#[tauri::command]
async fn notes_update(
    id: String,
    title: Option<String>,
    content: Option<String>,
    tags: Option<Vec<String>>,
) -> Result<Option<harness::notes::Note>, String> {
    blocking_db(move || harness::notes::update(&id, title.as_deref(), content.as_deref(), tags))
        .await
}

#[tauri::command]
async fn notes_delete(id: String) -> Result<bool, String> {
    blocking_db(move || harness::notes::delete(&id)).await
}

#[tauri::command]
async fn plan_get_cmd(session_id: String) -> Result<Value, String> {
    blocking_db(move || harness::db::plan_get(&session_id)).await
}

/// Журнал секретаря по области: «desktop» (десктоп) или «mobile» (мобильный сайт) —
/// у каждого клиента свой отдельный секретарь, чаты не смешиваются.
fn sec_scope(scope: Option<&str>) -> &'static str {
    if scope == Some("mobile") {
        "mobile"
    } else {
        "desktop"
    }
}

fn secretary_file(app_data: &std::path::Path, scope: &str) -> std::path::PathBuf {
    app_data.join(if scope == "mobile" {
        "secretary-mobile.jsonl"
    } else {
        "secretary.jsonl"
    })
}

#[tauri::command]
async fn secretary_messages_list(
    limit: Option<usize>,
    scope: Option<String>,
) -> Result<Vec<harness::db::SecretaryMessage>, String> {
    let s = sec_scope(scope.as_deref());
    blocking_db(move || harness::db::secretary_list(limit, s)).await
}

#[tauri::command]
async fn secretary_clear_history(
    app: tauri::AppHandle,
    scope: Option<String>,
) -> Result<usize, String> {
    let s = sec_scope(scope.as_deref());
    let n = blocking_db(move || harness::db::secretary_clear(s)).await?;
    // чат без сессий: jsonl секретаря тоже обнуляется
    let state = app.state::<AppState>();
    std::fs::write(secretary_file(&state.app_data, s), "").ok();
    Ok(n)
}

/// Один ход секретаря: журнал в SQLite (по области), контекст — в jsonl секретаря рядом с exe.
/// Ответы стримятся как `secretary://event` (с меткой scope); в конце — TTS.
/// `tts`: если клиент явно просит звук (мобильный сайт) — озвучка следует только мастер-
/// переключателю `tts_enabled`; без явного запроса (десктоп) — прежний мировой гейт
/// `tts_enabled && !tts_muted`.
#[tauri::command]
async fn secretary_send(
    app: tauri::AppHandle,
    text: String,
    attachments: Option<Vec<harness::attachments::Attachment>>,
    scope: Option<String>,
    tts: Option<bool>,
    webview: tauri::Webview<tauri::Wry>,
) -> Result<(), String> {
    require_trusted_ui(&webview)?;
    secretary_send_inner(app, text, attachments, scope, tts).await
}

/// Ход секретаря без IPC-гейта — для HTTP API (api.rs): там вызывающий
/// аутентифицирован LAN-парингом, а не меткой webview.
pub(crate) async fn secretary_send_inner(
    app: tauri::AppHandle,
    text: String,
    attachments: Option<Vec<harness::attachments::Attachment>>,
    scope: Option<String>,
    tts: Option<bool>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut atts = attachments.unwrap_or_default();
    state.sec_stop.reset();
    let sc = sec_scope(scope.as_deref());
    let path = secretary_file(&state.app_data, sc);
    let mut session = Session::load(path.clone()).map_err(err)?;
    let mut settings = providers::load_settings(&state.conf);
    apply_session_binding(&mut settings, &session.messages);
    let profiles = profiles::load_profiles(&state.conf);
    let mut cfg = settings.effective_config(
        state.app_data.clone(),
        path,
        &profiles,
        state.sec_stop.clone(),
    );
    cfg.profile_id = "secretary".to_string();
    // инструменты секретаря — из настроек; None — дефолтный набор.
    // Пустой список = «ни одного инструмента»: allowed_tools пустой трактует
    // как «все», поэтому передаём имя, которое не совпадает ни с чем.
    let sec_tools: Vec<String> = harness::appcfg::load()
        .secretary_tools
        .unwrap_or_else(harness::appcfg::default_secretary_tools);
    cfg.profile_prompt = Some(secretary_prompt(&sec_tools));
    cfg.allowed_tools = if sec_tools.is_empty() {
        vec!["__none__".to_string()]
    } else {
        sec_tools
    };
    cfg.mcp_servers = Vec::new();
    cfg.ask = state.ask.clone();
    cfg.approval = state.approval.clone();
    cfg.media_dir = state.app_data.clone();
    cfg.temp_dir = state.app_data.clone();

    // Выбор модели секретаря (data/config.json → secretary_model): ищем по всем
    // провайдерам; не задана или не найдена — остаётся модель из основных настроек.
    let sec_model = harness::appcfg::load()
        .secretary_model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(model_id) = sec_model {
        if let Some((pr, mi)) = settings.providers.iter().find_map(|pr| {
            pr.models
                .iter()
                .find(|m| m.id == model_id)
                .map(|mi| (pr, mi))
        }) {
            cfg.model = mi.id.clone();
            cfg.base_url = pr.base_url.clone();
            cfg.api_key = pr.key();
            cfg.vision = mi.images.unwrap_or(false);
            cfg.audio = mi.audio.unwrap_or(false);
            cfg.max_tokens = mi.max_output;
            cfg.context_budget_tokens =
                providers::context_budget(Some(mi), settings.context_budget_tokens);
        } else {
            eprintln!("[secretary] модель '{model_id}' не найдена у провайдеров — используется модель по умолчанию");
        }
    }

    // авто + модель не слышит аудио: СНАЧАЛА расшифровка (STT-сервер), потом в чат
    // уходит транскрипт + закреплённый аудиофайл; агенту — транскрипт с вложением
    let sec_stt_mode = harness::appcfg::load().secretary_stt_mode;
    // режим «transcript»: модели аудио не отдаём вовсе (даже если галка стоит) — бэкенд
    // расшифровывает запись, в чат уходят транскрипт и голосовой файл
    let transcript_mode = sec_stt_mode == "transcript";
    if transcript_mode {
        cfg.audio = false;
    }
    // Эхо в журнал: только непустые части через перевод строки. Раньше echo
    // начинался с «\n» при голосовой отправке без текста — в bubble выходила
    // пустая первая строка.
    let mut echo_parts: Vec<String> = Vec::new();
    let typed = text.trim().to_string();
    if !typed.is_empty() {
        echo_parts.push(typed);
    }
    for a in atts.iter_mut() {
        if a.is_audio()
            && (transcript_mode || (sec_stt_mode == "auto" && !cfg.audio))
            && cfg.stt.enabled
            && a.data.is_some()
        {
            match harness::stt::transcribe_b64(&cfg.stt, a.data.as_deref().unwrap_or("")).await {
                Ok(tr) => {
                    let tr = tr.text.trim().to_string();
                    if !tr.is_empty() {
                        a.text = Some(tr.clone());
                        echo_parts.push(tr);
                    } else {
                        echo_parts
                            .push("[расшифровка пуста — запись уходит вложением]".to_string());
                    }
                }
                Err(e) => {
                    eprintln!("[secretary] расшифровка не удалась: {e:#}");
                    echo_parts
                        .push("[расшифровка не удалась — запись уходит вложением]".to_string());
                }
            }
        }
        if a.is_audio() || a.is_image() {
            echo_parts.push(format!("[вложение: {}]", a.name));
        }
    }
    let echo = echo_parts.join("\n");
    harness::db::secretary_append("user", &echo, sc).map_err(err)?;
    // live-обновление: другие клиенты (флоат, мобильный сайт) видят сообщение
    // в журнале сразу, не дожидаясь конца ответа — иначе их список обновляется
    // только на событии done
    let sent = json!({ "type": "message", "scope": sc, "role": "user", "text": echo });
    api::bus_send("secretary://event", sent.clone());
    app.emit("secretary://event", sent).ok();

    let answer: std::sync::Arc<std::sync::Mutex<String>> = Default::default();
    let acc = answer.clone();
    let mut sink = |ev: StreamEvent<'_>| {
        if let StreamEvent::Delta(d) = ev {
            acc.lock().unwrap_or_else(|e| e.into_inner()).push_str(d);
        }
        let mut payload = event_payload(&ev);
        payload["scope"] = json!(sc);
        // вопрос пользователю: ход секретаря стоит и ждёт ответа
        if payload["type"] == "question" {
            let q = payload["items"][0]["question"]
                .as_str()
                .unwrap_or("нужен твой ответ");
            send_notify(
                &app,
                "question",
                "Ассистент ждёт ответа",
                q,
                Some(json!({ "event": "secretary_question" })),
            );
        }
        api::bus_send("secretary://event", payload.clone());
        app.emit("secretary://event", payload).ok();
    };
    let result = agent::run_turn(&cfg, &mut session, &text, &atts, &mut sink).await;
    // ответ пишем в журнал ДО события done: клиенты перечитывают журнал на done,
    // и если сохранить позже, открытое окно показывает пустой ответ, пока
    // пользователь не перезайдёт в чат
    let full = std::mem::take(&mut *answer.lock().unwrap_or_else(|e| e.into_inner()));
    if !full.trim().is_empty() {
        harness::db::secretary_append("assistant", &full, sc).ok();
    }
    let done = json!({"type": "done", "scope": sc, "error": result.as_ref().err().map(|e| format!("{e:#}"))});
    api::bus_send("secretary://event", done.clone());
    app.emit("secretary://event", done).ok();
    match &result {
        Ok(_) if !full.trim().is_empty() => {
            send_notify(
                &app,
                "answer",
                "Ассистент ответил",
                &notify_excerpt(&full, 140),
                Some(json!({ "event": "secretary_done" })),
            );
        }
        Err(e) => send_notify(
            &app,
            "error",
            "Ошибка ассистента",
            &format!("{e:#}"),
            Some(json!({ "event": "secretary_error" })),
        ),
        _ => {}
    }
    // TTS: озвучить ответ; звук помечен scope — каждый клиент играет только свой.
    // Явный запрос клиента (мобилка) следует только мастер-переключателю; иначе — прежний мировой гейт.
    let appcfg = harness::appcfg::load();
    let tts_wanted = match tts {
        Some(want) => want && appcfg.tts_enabled,
        None => appcfg.tts_enabled && !appcfg.tts_muted,
    };
    let appc = app.clone();
    if tts_wanted && !full.trim().is_empty() {
        tokio::spawn(async move {
            match harness::tts::speak_b64(&harness::appcfg::load(), &full).await {
                Ok(b64) => {
                    let payload = json!({ "data": b64, "scope": sc });
                    api::bus_send("tts_audio", payload.clone());
                    appc.emit("tts_audio", payload).ok();
                }
                Err(e) => {
                    let payload = json!({ "error": err(e), "scope": sc });
                    api::bus_send("tts_audio", payload.clone());
                    appc.emit("tts_audio", payload).ok();
                }
            }
        });
    }
    result.map_err(err)
}

/// Озвучить текст через локальный TTS (базы — из data/config.json).
/// Возвращает base64 аудио (клиент играет `<audio>`), звук помечен scope.
/// Мобильная озвучка следует только мастер-переключателю `tts_enabled`;
/// десктопная — прежнему гейту с учётом mute.
#[tauri::command]
async fn tts_speak(
    app: tauri::AppHandle,
    text: String,
    scope: Option<String>,
) -> Result<Option<String>, String> {
    let cfg = harness::appcfg::load();
    let sc = sec_scope(scope.as_deref());
    let gated = if sc == "mobile" {
        cfg.tts_enabled
    } else {
        cfg.tts_enabled && !cfg.tts_muted
    };
    if !gated {
        return Ok(None);
    }
    let b64 = harness::tts::speak_b64(&cfg, &text).await.map_err(err)?;
    let payload = json!({ "data": b64, "scope": sc });
    api::bus_send("tts_audio", payload.clone());
    app.emit("tts_audio", payload).ok();
    Ok(Some(b64))
}

#[tauri::command]
fn tts_set_muted(muted: bool) -> bool {
    let mut cfg = harness::appcfg::load();
    cfg.tts_muted = muted;
    harness::appcfg::save(&cfg).ok();
    cfg.tts_muted
}

/// Модели TTS с сервера: GET {base}/v1/models. `base` — из поля UI (может
/// быть ещё не сохранён); пустой → берётся tts_base_url из data/config.json.
#[tauri::command]
async fn tts_fetch_models(base: Option<String>) -> Result<Vec<String>, String> {
    let b = base
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| harness::appcfg::load().tts_base_url);
    harness::tts::models(&b).await.map_err(err)
}

/// Движки и голоса TTS с сервера: GET {base}/engines/tts + GET {base}/v1/audio/voices.
#[tauri::command]
async fn tts_fetch_voices(base: Option<String>) -> Result<serde_json::Value, String> {
    let b = base
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| harness::appcfg::load().tts_base_url);
    harness::tts::voices(&b).await.map_err(err)
}

/// Настройки data/config.json (глобальный лимит задач, TTS, STT auto-stop).
#[tauri::command]
fn app_cfg_get() -> harness::appcfg::AppCfg {
    harness::appcfg::load()
}

#[tauri::command]
fn app_cfg_set(cfg: harness::appcfg::AppCfg) -> Result<harness::appcfg::AppCfg, String> {
    harness::appcfg::save(&cfg).map_err(err)?;
    Ok(cfg)
}

// ---------- Менеджер скилов ----------

/// Базовая папка скилов области: `global` → `<data>/skills`,
/// `project` → `<data>/projects/<slug>/skills` (нужен workspace_id).
fn skill_base(
    state: &AppState,
    scope: &str,
    workspace_id: Option<&str>,
) -> Result<PathBuf, String> {
    match scope {
        "global" => Ok(state.data.join("skills")),
        "project" => {
            let slug = project_slug(state, workspace_id)?
                .ok_or_else(|| "для проектного скила нужен workspace_id".to_string())?;
            Ok(state.data.join("projects").join(slug).join("skills"))
        }
        other => Err(format!("неизвестная область скила: {other}")),
    }
}

/// Список скилов для менеджера: все записи, включая битые и перекрытые проектом.
#[tauri::command]
fn skills_list(state: State<AppState>, workspace_id: Option<String>) -> Result<Value, String> {
    let slug = project_slug(&state, workspace_id.as_deref())?;
    refresh_skills(&state, slug.as_deref());
    let reg = state
        .skills
        .read()
        .map_err(|_| "реестр скилов отравлен".to_string())?;
    let items: Vec<Value> = reg
        .all()
        .iter()
        .map(|m| {
            let mut v = json!({
                "name": m.name,
                "description": m.description,
                "requiresTools": m.requires_tools,
                "requiresMcp": m.requires_mcp,
                "scope": match &m.scope {
                    SkillScope::Global => "global",
                    SkillScope::Project(p) => p.as_str(),
                },
                "scopeLabel": m.scope.label(),
                "trusted": m.trusted,
                "superseded": reg.is_superseded(m),
                "path": m.path.display().to_string(),
            });
            if let Some(e) = &m.error {
                v["error"] = json!(e);
            }
            v
        })
        .collect();
    Ok(json!({ "items": items }))
}

/// Прочитать SKILL.md скила.
#[tauri::command]
fn skill_read(
    state: State<AppState>,
    name: String,
    scope: String,
    workspace_id: Option<String>,
) -> Result<Value, String> {
    if !harness::skills::valid_name(&name) {
        return Err(format!("недопустимое имя скила: {name}"));
    }
    let base = skill_base(&state, &scope, workspace_id.as_deref())?;
    let path = base.join(&name).join("SKILL.md");
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("не удалось прочитать SKILL.md: {e}"))?;
    Ok(json!({ "content": content }))
}

/// Сохранить SKILL.md (папка создаётся, если скил новый).
#[tauri::command]
fn skill_save(
    state: State<AppState>,
    name: String,
    scope: String,
    workspace_id: Option<String>,
    content: String,
) -> Result<Value, String> {
    if !harness::skills::valid_name(&name) {
        return Err(format!("недопустимое имя скила: {name}"));
    }
    let base = skill_base(&state, &scope, workspace_id.as_deref())?;
    let dir = base.join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("не удалось создать папку: {e}"))?;
    std::fs::write(dir.join("SKILL.md"), content)
        .map_err(|e| format!("не удалось записать SKILL.md: {e}"))?;
    let slug = project_slug(&state, workspace_id.as_deref())?;
    refresh_skills(&state, slug.as_deref());
    Ok(json!({ "saved": true }))
}

/// Создать скил с пустым шаблоном SKILL.md.
#[tauri::command]
fn skill_create(
    state: State<AppState>,
    name: String,
    scope: String,
    workspace_id: Option<String>,
) -> Result<Value, String> {
    if !harness::skills::valid_name(&name) {
        return Err(format!("недопустимое имя скила: {name}"));
    }
    let base = skill_base(&state, &scope, workspace_id.as_deref())?;
    let dir = base.join(&name);
    if dir.join("SKILL.md").exists() {
        return Err(format!("скил «{name}» уже существует"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("не удалось создать папку: {e}"))?;
    let template = format!(
        "---\nname: {name}\ndescription: \nrequires_tools: []\n---\n\n# {name}\n\nОпишите, что делает скил и как его применять.\n"
    );
    std::fs::write(dir.join("SKILL.md"), template)
        .map_err(|e| format!("не удалось записать SKILL.md: {e}"))?;
    let slug = project_slug(&state, workspace_id.as_deref())?;
    refresh_skills(&state, slug.as_deref());
    Ok(json!({ "created": true }))
}

/// Удалить скил вместе с папкой (ресурсы SKILL.md удаляются безвозвратно).
#[tauri::command]
fn skill_delete(
    state: State<AppState>,
    name: String,
    scope: String,
    workspace_id: Option<String>,
) -> Result<Value, String> {
    if !harness::skills::valid_name(&name) {
        return Err(format!("недопустимое имя скила: {name}"));
    }
    let base = skill_base(&state, &scope, workspace_id.as_deref())?;
    let dir = base.join(&name);
    if !dir.exists() {
        return Err(format!("скил «{name}» не найден"));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("не удалось удалить: {e}"))?;
    let slug = project_slug(&state, workspace_id.as_deref())?;
    refresh_skills(&state, slug.as_deref());
    Ok(json!({ "deleted": true }))
}

/// Валидация текста SKILL.md: замечания парсера/валидатора для кнопки «Валидировать».
#[tauri::command]
fn skill_validate(content: String) -> Vec<Value> {
    harness::skills::validate(&content)
        .into_iter()
        .map(|i| json!({ "field": i.field, "message": i.message }))
        .collect()
}

/// `@`-автодополнение: fuzzy-поиск (подпоследовательность) по относительным
/// путям файлов активного workspace. Индекс строится в Rust — фронтенд к ФС
/// не прикасается. При смене workspace индекс пересобирается автоматически.
/// Ошибки — `Err(String)`, паники нет: пустой индекс/нет workspace — понятный текст.
#[tauri::command]
async fn files_search(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<usize>,
    workspace_id: Option<String>,
) -> Result<Vec<harness::fileindex::FileHit>, String> {
    let limit = limit.unwrap_or(30).clamp(1, 200);
    let ws_id = workspace_id.ok_or_else(|| "workspace не выбран".to_string())?;
    let ws = find_ws(&state, &ws_id)?;
    let mut cur = state
        .file_index
        .write()
        .map_err(|_| "файловый индекс занят, попробуйте ещё раз".to_string())?;
    if cur.index.is_none() || cur.workspace_id.as_deref() != Some(ws_id.as_str()) {
        // смена workspace (или первый запрос) — пересборка под новый корень
        let idx = harness::fileindex::FileIndex::rebuild(&ws.path)?;
        cur.workspace_id = Some(ws_id);
        cur.index = Some(idx);
    }
    let idx = cur
        .index
        .as_ref()
        .ok_or_else(|| "файловый индекс недоступен".to_string())?;
    Ok(idx.search(&query, limit))
}

/// Отпечаток состояния папок скилов: имена папок + mtime/размер каждого файла под
/// `<data>/skills` и `<data>/projects/*/skills`. Изменился — реестр устарел.
fn skills_fingerprint(data: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fn walk(dir: &Path, h: &mut impl Hasher) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<(String, std::time::SystemTime)> = rd
            .flatten()
            .map(|e| {
                let mtime = e
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .unwrap_or(std::time::UNIX_EPOCH);
                (e.file_name().to_string_lossy().into_owned(), mtime)
            })
            .collect();
        entries.sort();
        for (name, mtime) in entries {
            name.hash(h);
            mtime.hash(h);
            let p = dir.join(&name);
            if p.is_dir() {
                walk(&p, h);
            } else if let Ok(m) = std::fs::metadata(&p) {
                m.len().hash(h);
            }
        }
    }
    walk(&data.join("skills"), &mut h);
    if let Ok(rd) = std::fs::read_dir(data.join("projects")) {
        for e in rd.flatten() {
            let sub = e.path().join("skills");
            if sub.is_dir() {
                walk(&sub, &mut h);
            }
        }
    }
    h.finish()
}

/// Отпечаток файловой системы workspace: имена + mtime/размер каждого файла,
/// ignore-каталоги пропускаются. Изменился — файловый индекс устарел.
fn files_fingerprint(root: &Path) -> u64 {
    use harness::fileindex::IGNORE_DIRS;
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fn walk(dir: &Path, h: &mut impl Hasher) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<(String, std::time::SystemTime, u64)> = Vec::new();
        let mut dirs: Vec<String> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                dirs.push(name);
            } else {
                entries.push((name, m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len()));
            }
        }
        entries.sort();
        dirs.sort();
        for (name, mtime, size) in entries {
            name.hash(h);
            mtime.hash(h);
            size.hash(h);
        }
        for d in dirs {
            if IGNORE_DIRS.contains(&d.as_str()) {
                continue;
            }
            walk(&dir.join(&d), h);
        }
    }
    walk(root, &mut h);
    h.finish()
}

/// Watcher скилов и файлового индекса: опрос отпечатка раз в ~700 мс
/// (notify-крейт недоступен офлайн), при изменении — перескан реестра,
/// событие `skills_changed` в GUI и пересборка индекса файлов workspace.
fn skills_watcher(app: tauri::AppHandle) {
    let data = app.state::<AppState>().data.clone();
    std::fs::create_dir_all(data.join("skills")).ok();
    std::fs::create_dir_all(data.join("projects")).ok();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut last = skills_fingerprint(&data);
        let mut last_files: u64 = 0;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(700));
            let now = skills_fingerprint(&data);
            if now == last {
                continue;
            }
            last = now;
            let active = state.active_project.read().ok().and_then(|v| v.clone());
            if let Ok(mut reg) = state.skills.write() {
                reg.refresh(&state.data, active.as_deref());
            }
            let _ = app
                .emit("moh://event", json!({ "type": "skills_changed" }))
                .ok();
            api::bus_send("moh://event", json!({ "type": "skills_changed" }));
            // файловый индекс: если он уже построен — сверяем отпечаток корня
            // workspace и пересобираем при изменениях (опрос ~700 мс ≈ дебаунс).
            let root = {
                let cur = state.file_index.read().ok();
                cur.as_ref()
                    .and_then(|c| c.index.as_ref())
                    .map(|idx| idx.root().to_path_buf())
            };
            if let Some(root) = root {
                let fp = files_fingerprint(&root);
                if fp != last_files {
                    last_files = fp;
                    if let Ok(mut cur) = state.file_index.write() {
                        if let Ok(new_idx) = harness::fileindex::FileIndex::rebuild(&root) {
                            cur.index = Some(new_idx);
                        }
                    }
                }
            }
        }
    });
}

// Атрибуция тостов Windows. Без явного AppUserModelID система подписывает
// уведомления тем приложением, которое запустило процесс (терминал →
// «Windows PowerShell»), а не Moh. shell32, без лишних крейтов.
#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
}

/// Branding тостов: HKCU\Software\Classes\AppUserModelId\<AUMID> с DisplayName
/// и IconUri (схема из CommunityToolkit ToastNotificationManagerCompat) —
/// админ-права не нужны, пишется в HKCU при старте.
#[cfg(windows)]
fn windows_toast_identity() {
    const AUMID: &str = "app.moh.harness";
    let wid: Vec<u16> = AUMID.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(wid.as_ptr());
    }
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let Ok((key, _)) = hkcu.create_subkey(format!("Software\\Classes\\AppUserModelId\\{AUMID}"))
    else {
        return;
    };
    let _ = key.set_value("DisplayName", &"Moh");
    // иконка: dev — src-tauri/icons рядом с target; packaged — icons рядом с exe
    let mut icon: Option<std::path::PathBuf> = None;
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [
                dir.join(r"..\..\src-tauri\icons\128x128@2x.png"),
                dir.join(r"icons\128x128@2x.png"),
            ] {
                if cand.exists() {
                    icon = Some(cand);
                    break;
                }
            }
        }
    }
    if let Some(p) = icon {
        let _ = key.set_value("IconUri", &p.to_string_lossy().to_string());
    }
}

fn main() {
    #[cfg(windows)]
    windows_toast_identity();
    let exe = std::env::current_exe().ok();
    let root = discover_root(
        &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        exe.as_deref(),
    );
    let data = data_root(exe.as_deref());
    std::fs::create_dir_all(&data).ok();
    // старый GUI-конфиг лежал в папке проекта (`<root>/gui`): переезжает рядом с exe
    migrate_gui(&root, &data);
    let conf = gui_dir(&root, &data);
    std::fs::create_dir_all(&conf).ok();
    // реестр проектов для инструмента агента project_list (todo_add → workspace_path)
    harness::workspaces::init(&conf);
    // реестр профилей для инструмента агента profile_save (тот же profiles.json, что и у настроек)
    harness::profiles::init(&conf);
    // реестр MCP для инструментов агента mcp_list/mcp_add_server (тот же <conf>/mcp.json)
    harness::mcp::init(&conf);
    // задача 41226: `<exe>/data` — todo.db, notes.json, config.json (всё переносимо)
    let app_data = harness::config::app_data_dir(exe.as_deref());
    harness::appcfg::init(&app_data);
    // реестр фоновых задач `<exe>/data/bgjobs.json`: переживает перезапуск и вылет
    harness::bgjobs::init(&app_data);
    harness::notes::init(&app_data);
    if let Err(e) = harness::db::init(&app_data.join("todo.db")) {
        eprintln!("todo.db не открылся: {e:#}");
    }
    // реестр скилов: стартовый скан (глобальные; активный проект подставится при первом ходе)
    let skills = std::sync::Arc::new(std::sync::RwLock::new(SkillRegistry::scan(&data, None)));
    // главный поток Tauri/WebView2 живёт в отдельном потоке с запасом стека:
    // рекурсия на пути отправки сообщения (прокси → SSE → события) в релизе
    // переполняла дефолтный 1 МБ стек главного потока
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            tauri::Builder::default()
                .any_thread()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            root,
            data,
            app_data,
            conf,
            mic: std::sync::Mutex::new(None),
            stop: harness::cancel::stop_ref(),
            sec_stop: harness::cancel::stop_ref(),
            task_stops: std::sync::Mutex::new(std::collections::HashMap::new()),
            ask: harness::ask::AskRegistry::new(),
            pending_asks: Default::default(),
            approval: harness::approval::ApprovalRegistry::new(),
            pending_approvals: Default::default(),
            skills,
            active_project: std::sync::RwLock::new(None),
            file_index: std::sync::RwLock::new(FileIndexState {
                workspace_id: None,
                index: None,
            }),
            subagents: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
        // закрытие окна = спрятать в трей, приложение остаётся живым
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                // флоат — постоянная ручка у края: запросы на закрытие (в т.ч.
                // служебные, если webview умрёт при ресайзе) не прячем окно,
                // иначе ассистент «умирает» после одного раскрытия
                if window.label() == FLOAT_LABEL {
                    api.prevent_close();
                    window.show().ok();
                    return;
                }
                api.prevent_close();
                window.hide().ok();
            }
            WindowEvent::Destroyed
                if window.label() == FLOAT_LABEL => {
                    eprintln!("[float] окно уничтожено");
                }
            _ => {}
        })
        .setup(|app| {
            // мобильный API (ui-mobile): те же команды + события по WS, слушает 0.0.0.0
            api::start(app.handle().clone());
            // watcher скилов: правки SKILL.md обновляют реестр без перезапуска
            skills_watcher(app.handle().clone());
            let toggle =
                MenuItem::with_id(app, "toggle", "Показать / скрыть окно", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let pair =
                MenuItem::with_id(app, "pair", "Подключить телефон…", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle, &pair, &sep, &quit])?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("нет иконки приложения"))?;
            TrayIconBuilder::with_id("moh-tray")
                .icon(icon)
                .menu(&menu)
                .tooltip("Moh — harness")
                .on_menu_event(|app, ev| {
                    eprintln!("[tray] menu event: {}", ev.id.as_ref());
                    match ev.id.as_ref() {
                    "quit" => {
                        // WebView2 печатает «Failed to unregister class Chrome_WidgetWin_0
                        // (error 1412)», если процесс выходит при живых webview:
                        // сначала гасим окна, потом выходим.
                        let wins: Vec<tauri::Window> =
                            app.windows().values().cloned().collect();
                        for w in &wins {
                            w.hide().ok();
                        }
                        for w in wins {
                            w.close().ok();
                        }
                        // headless-браузер самопроверки убиваем до выхода,
                        // иначе он осядет сиротой в системе
                        self_test_browser::shutdown();
                        // снимаем mDNS-анонс (goodbye), иначе браузеры помнят ПК до истечения TTL
                        mdns::shutdown();
                        app.exit(0);
                    }
                    "pair" => {
                        // отдельного окна сопряжения больше нет: показываем главное
                        // окно и просим веб-морду открыть настройки на вкладке «Телефон»
                        if let Some(w) = app.get_window("main") {
                            w.show().ok();
                            w.set_focus().ok();
                        }
                        let _ = app.emit("moh://open_phone_settings", ());
                    }
                    "toggle" => {
                        if let Some(w) = app.get_window("main") {
                            let vis = w.is_visible().unwrap_or(false);
                            let min = w.is_minimized().unwrap_or(false);
                            eprintln!("[tray] toggle: visible={vis} minimized={min}");
                            if vis && !min {
                                w.hide().ok();
                            } else {
                                // unminimize первым: если окно свёрнуто, show()
                                // само не снимает minimize
                                w.unminimize().ok();
                                w.show().ok();
                                w.set_focus().ok();
                            }
                        } else {
                            eprintln!("[tray] toggle: no main window");
                        }
                    }
                    _ => {}
                    }
                })
                .build(app)?;


            // Задача 41226: ядро шлёт события GUI (plan_updated/task_updated/
            // queue_updated/task_started/mic_auto_stopped) через общий мост.
            let ev_app = app.handle().clone();
            harness::events::set_emitter(move |name, payload| {
                api::bus_send(name, payload.clone());
                ev_app.emit(name, payload.clone()).ok();
                // завершение/провал задачи: уведомление — пользователь может быть
                // не за компьютером; статус/ошибка уже в payload
                if name == "task_updated" {
                    let id = payload["task_id"].as_i64().unwrap_or(0);
                    let status = payload["status"].as_str().unwrap_or("");
                    if status == "done" {
                        let title = harness::db::get(id)
                            .ok()
                            .flatten()
                            .map(|t| t.title)
                            .unwrap_or_else(|| format!("задача #{id}"));
                        send_notify(&ev_app, "answer", "Задача выполнена", &title, Some(json!({ "event": "task_done", "task_id": id })));
                    } else if status == "doing" && harness::db::watch_list().contains(&id) {
                        // проактивное слежение (секретарь: tool task_watch):
                        // каждый шаг плана — уведомление «шаг X/Y — стадия»
                        if let Some(t) = harness::db::get(id).ok().flatten() {
                            let stage = t.current_stage.as_deref().unwrap_or("работает");
                            let prog = t.plan_progress.as_deref().unwrap_or("");
                            let body = if prog.is_empty() {
                                format!("«{}»: {}", t.title, stage)
                            } else {
                                format!("«{}»: шаг {} — {}", t.title, prog, stage)
                            };
                            send_notify(&ev_app, "task", "Прогресс задачи", &body, Some(json!({ "event": "task_progress", "task_id": id })));
                        }
                    }
                }
                if name == "task_error" {
                    send_notify(
                        &ev_app,
                        "error",
                        "Ошибка задачи",
                        payload["error"].as_str().unwrap_or(""),
                        Some(json!({ "event": "task_error", "task_id": payload["task_id"].clone() })),
                    );
                }
            });

            // Разрешение на тосты Windows живёт в настройках ОС; плагинный
            // request_permission резолвится в Granted без промпта — в старте
            // запрашивать нечего, просто показываем тост когда окно свёрнуто.

            // Встроенный браузер: child webview в главном окне + мост для
            // инструментов preview_html и self_test_browser.
            embedded_browser::create(app).map_err(|e| anyhow::anyhow!("{e}"))?;
            harness::shell_bridge::set_preview_html(embedded_browser::preview_html_inner);
            harness::shell_bridge::set_self_test(|action, args, out_dir| {
                Box::pin(async move { self_test_browser::run(action, args, out_dir).await })
            });
            // Прогрев и закрытие headless chrome: суб-агент поднимает браузер
            // заранее при спавне и гасит его при завершении — он не висит в фоне.
            harness::shell_bridge::set_self_test_warm(|out_dir| {
                Box::pin(async move {
                    let _ = self_test_browser::run("warmup".into(), serde_json::json!({}), out_dir).await;
                })
            });
            harness::shell_bridge::set_self_test_close(|_out_dir| {
                Box::pin(async move { self_test_browser::shutdown(); })
            });

            // Задача без проекта: при запуске бэк создаёт проект в папке по
            // умолчанию (настройки → «Папка проектов по умолчанию», иначе
            // <data>/projects), имя — из заголовка, путь записывает в задачу
            let ap = app.handle().clone();
            harness::db::set_project_ensure(Box::new(move |task: &harness::db::Task| {
                auto_project_for_task(&ap, task)
            }));
            // Флоат-ассистент: если включён в настройках (config.json →
            // float_enabled), создаём окно сразу при старте — без кнопки.
            // Асинхронно: создание окна с main thread = deadlock WebView2.
            if harness::appcfg::load().float_enabled {
                let ap2 = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    // сразу свёрнутым: флоат всегда на экране, но спрятан в
                    // полоску; раскрывается кликом
                    create_float_window(&ap2, "collapsed").await.ok();
                });
            }
            // Стартер задач: todo_start создаёт сессию в workspace проекта
            // (регистрация проекта при отсутствии — активный workspace не меняется)
            // и запускает prompt задачи фоном. Повторный запуск после «Остановить»
            // продолжает прежнюю сессию задачи (история у агента перед глазами),
            // новая создаётся только если сессии у задачи нет или её файла нет.
            // Синхронная часть возвращает session_id.
            let st_app = app.handle().clone();
            harness::db::set_starter(Box::new(move |task_id| {
                let app = st_app.clone();
                let task = harness::db::get(task_id)
                    .map_err(err)?
                    .ok_or_else(|| format!("задача не найдена: {task_id}"))?;
                let ws_path = task
                    .workspace_path
                    .as_deref()
                    .filter(|p| !p.trim().is_empty())
                    .map(PathBuf::from)
                    .ok_or_else(|| "задача без workspace_path — некуда запускать".to_string())?;
                let state = app.state::<AppState>();
                // совпадение с уже зарегистрированным проектом или регистрация нового
                let ws =
                    workspaces::add_workspace(&state.conf, ws_path, None, None).map_err(err)?;
                let settings = providers::load_settings(&state.conf);
                let provider = task
                    .model_id
                    .as_deref()
                    .and_then(|m| {
                        settings
                            .providers
                            .iter()
                            .find(|p| p.models.iter().any(|x| x.id == m))
                            .map(|p| p.id.clone())
                    })
                    .or_else(|| Some(settings.active_provider.clone()));
                let sid = match task
                    .session_id
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    // прежняя сессия на месте — продолжаем её
                    Some(prev) if workspaces::session_exists(&state.data, &ws, prev) => {
                        prev.to_string()
                    }
                    _ => workspaces::create_session(
                        &state.data,
                        &ws,
                        Some(task.title.as_str()),
                        Some(settings.profile_id.as_str()),
                        provider.as_deref(),
                        task.model_id.as_deref(),
                    )
                    .map_err(err)?
                    .id,
                };
                // сам ход — фоном, чтобы tool-вызов todo_start не ждал всю работу
                let app2 = app.clone();
                let ws2 = ws.clone();
                let tid = task.id;
                let ttitle = task.title.clone();
                // отдельный флаг отмены хода задачи: «Остановить» на карточке гасит
                // именно этот ход, не трогая чат и другие задачи
                let task_stop = harness::cancel::stop_ref();
                state
                    .task_stops
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(tid, task_stop.clone());
                let prompt = task
                    .prompt
                    .clone()
                    .filter(|p| !p.trim().is_empty())
                    .unwrap_or_else(|| task.title.clone());
                let sid_out = sid.clone();
                tokio::spawn(async move {
                    let state = app2.state::<AppState>();
                    if let Err(e) = run_text(
                        app2.clone(),
                        state,
                        ws2,
                        sid,
                        prompt,
                        Vec::new(),
                        None,
                        None,
                        None,
                        Some(PLAN_INSTRUCTION.to_string()),
                        Some(task_stop),
                    )
                    .await
                    {
                        eprintln!("ход задачи Todo: {}", harness::redact::redact(&e.to_string()));
                        // ошибка хода видна и в GUI: баннер сверху, не только в консоли
                        harness::events::emit(
                            "task_error",
                            json!({"task_id": tid, "title": ttitle, "error": format!("{e:#}")}),
                        );
                    }
                });
                Ok(sid_out)
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_root,
            list_workspaces,
            add_workspace,
            remove_workspace,
            archive_workspace,
            list_archives,
            restore_workspace,
            list_sessions,
            delete_session,
            archive_session,
            list_archived_sessions,
            restore_session,
            load_session,
            read_image,
            project_files,
            read_text,
            embedded_browser::browser_navigate,
            embedded_browser::browser_back,
            embedded_browser::browser_forward,
            embedded_browser::browser_reload,
            embedded_browser::browser_current_url,
            embedded_browser::browser_slot,
            embedded_browser::preview_html,
            create_session,
            get_settings,
            save_settings,
            audit_events,
            list_profiles,
            set_session_profile,
            set_session_model,
            set_session_subagents,
            set_session_approval_mode,
            save_profile,
            delete_profile,
            list_mcp,
            save_mcp,
            delete_mcp,
            mcp_tools,
            list_tools,
            tool_catalog,
            context_report,
            session_stats,
            compact_now,
            project_info,
            build_project_docs,
            fetch_models,
            run_turn,
            subagents_list,
            subagents_chat,
            subagents_stop,
            subagents_open,
            subagents_send,
            read_attachment,
            reveal_in_explorer,
            bg_list,
            bg_output,
            bg_stop,
            win_minimize,
            win_toggle_maximize,
            win_hide,
            float_open,
            float_close,
            float_state,
            float_set_mode,
            mic_start,
            mic_stop,
            stt_status,
            stt_transcribe,
            stop_turn,
            answer_question,
            pending_questions,
            answer_approval,
            pending_approvals,
            computer_control_stop,
            pick_folder,
            todo_list,
            todo_get,
            todo_add,
            todo_update,
            todo_delete,
            todo_start,
            todo_stop,
            todo_complete,
            todo_queue_list,
            todo_reorder_queue,
            todo_start_next,
            todo_remove_from_queue,
            todo_pin,
            task_types_list,
            task_types_upsert,
            task_types_delete,
            notes_list,
            notes_get,
            notes_create,
            notes_update,
            notes_delete,
            plan_get_cmd,
            secretary_messages_list,
            secretary_send,
            secretary_stop,
            secretary_tools_default,
            secretary_clear_history,
            tts_speak,
            tts_set_muted,
            tts_fetch_models,
            tts_fetch_voices,
            app_cfg_get,
            app_cfg_set,
            skills_list,
            skill_read,
            skill_save,
            skill_create,
            skill_delete,
            skill_validate,
            files_search,
            api::phone_status,
            api::phone_offer,
            api::phone_devices,
            api::phone_revoke,
            api::phone_revoke_offer,
            api::phone_regenerate_cert
        ])
        .run(tauri::generate_context!())
        .expect("error while running Moh shell");
        })
        .expect("поток Moh shell не поднялся")
        .join()
        .ok();
}

#[cfg(test)]
mod tests {
    use super::{notify_excerpt, prune_answered};
    use serde_json::{json, Value};
    use std::collections::HashMap;

    #[test]
    fn answered_item_of_multi_call_keeps_the_rest() {
        let mut map: HashMap<String, Vec<Value>> = HashMap::new();
        map.insert(
            "a".to_string(),
            vec![json!({"id": "call1", "items": [{"id": "q1"}, {"id": "q2"}]})],
        );
        // один пункт отвечен: вызов остаётся с неотвеченным пунктом
        assert_eq!(prune_answered(&mut map, "q1").as_deref(), Some("a"));
        assert_eq!(
            map["a"],
            vec![json!({"id": "call1", "items": [{"id": "q2"}]})]
        );
        // последний пункт: вызов и сессия уходят
        assert_eq!(prune_answered(&mut map, "q2").as_deref(), Some("a"));
        assert!(!map.contains_key("a"));
    }

    #[test]
    fn answered_single_call_is_removed_and_other_sessions_untouched() {
        let mut map: HashMap<String, Vec<Value>> = HashMap::new();
        map.insert(
            "a".to_string(),
            vec![json!({"id": "call1", "items": [{"id": "q1"}]})],
        );
        map.insert(
            "b".to_string(),
            vec![json!({"id": "call2", "items": [{"id": "q2"}, {"id": "q3"}]})],
        );
        // одиночный вопрос сессии «a» уходит целиком, «b» не трогаем
        assert_eq!(prune_answered(&mut map, "q1").as_deref(), Some("a"));
        assert!(!map.contains_key("a"));
        assert_eq!(
            map["b"],
            vec![json!({"id": "call2", "items": [{"id": "q2"}, {"id": "q3"}]})]
        );
        // неизвестный id (в том числе id вызова) ничего не меняет
        assert_eq!(prune_answered(&mut map, "call2"), None);
        assert_eq!(map["b"].len(), 1);
        assert_eq!(map["b"][0]["items"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn excerpt_strips_code_and_markdown() {
        let s = "# Заголовок\n\n```rust\nfn main() {}\n```\n\n**Жирный** текст с `кодом` и [ссылкой](https://ex.am).\n- пункт списка";
        assert_eq!(
            notify_excerpt(s, 200),
            "Заголовок Жирный текст с кодом и ссылкой. пункт списка"
        );
    }

    #[test]
    fn excerpt_code_only_fallback() {
        assert_eq!(
            notify_excerpt("```rust\nfn main() {}\n```", 200),
            "готово — в ответе был код, подробности в чате"
        );
    }

    #[test]
    fn excerpt_truncates_at_word_boundary() {
        let out = notify_excerpt("alpha beta gamma delta epsilon zeta", 12);
        assert!(out.ends_with('…'));
        assert!(!out.contains("gamma"));
    }

    #[test]
    fn excerpt_empty_input_is_empty() {
        assert_eq!(notify_excerpt("   \n  ", 200), "");
    }
}
