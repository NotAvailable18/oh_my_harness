//! Provider/settings layer for the GUI shell: a list of OpenAI-compatible
//! providers, model discovery via `GET /v1/models`, token budget, image support.
//! Stored in `<root>/gui/settings.json`.

use crate::config::Config;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasoningLevel {
    /// уровень в UI: off / low / medium / high …
    pub level: String,
    /// значение, которое уходит в API
    pub api_value: String,
}

fn default_levels() -> Vec<ReasoningLevel> {
    ["off", "low", "medium", "high"]
        .iter()
        .map(|l| ReasoningLevel {
            level: l.to_string(),
            api_value: l.to_string(),
        })
        .collect()
}

fn default_protocol() -> String {
    "openai".to_string()
}

fn yes_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    /// имя для показа; если пусто — сам id
    #[serde(default)]
    pub display: Option<String>,
    /// Context window if the server exposes it (`context_length`, `max_model_len`).
    pub context: Option<usize>,
    /// лимит генерации, который подставляем в max_tokens
    #[serde(default)]
    pub max_output: Option<usize>,
    /// Vision support detected from `architecture.input_modalities`.
    pub images: Option<bool>,
    /// Аудио (`input_audio`) — detection по модалитям, правится галкой в настройках.
    #[serde(default)]
    pub audio: Option<bool>,
    /// у этой модели есть уровни раздумий
    #[serde(default = "yes_bool")]
    pub reasoning_enabled: bool,
    #[serde(default = "default_levels")]
    pub reasoning_levels: Vec<ReasoningLevel>,
    /// Выбранный уровень раздумий **именно этой модели**: имя уровня из её списка,
    /// `"off"` (выключить) или `None` — «авто» (ничего не слать). Пустое значение
    /// означает «как в общей настройке», так что старые settings.json работают.
    #[serde(default)]
    pub reasoning_selected: Option<String>,
    /// модель осталась из прежнего списка, но сервер в этот раз её не вернул
    /// (остановлена/удалена) — в чате она видна и помечена
    #[serde(default)]
    pub missing: bool,
}

impl ModelInfo {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display: None,
            context: None,
            max_output: None,
            images: None,
            audio: None,
            reasoning_enabled: true,
            reasoning_levels: default_levels(),
            reasoning_selected: None,
            missing: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    /// Direct key (local servers accept anything) or the env var name to read.
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub models: Vec<ModelInfo>,
    pub selected_model: Option<String>,
    /// Force image sending when detection said nothing ("нет инфы" → решаем сами).
    pub send_images: Option<bool>,
    /// протокол API: openai | anthropic | gemini
    #[serde(default = "default_protocol")]
    pub protocol: String,
    /// "custom" — добавлен пользователем; иначе встроенный
    #[serde(default)]
    pub kind: Option<String>,
    /// false — провайдер выключен: не висит в пикере моделей и не берётся
    /// по умолчанию. В старых settings.json поля нет — значит включён.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Provider {
    pub fn key(&self) -> String {
        if let Some(k) = &self.api_key {
            if !k.is_empty() {
                return k.clone();
            }
        }
        self.api_key_env
            .as_deref()
            .map(|env| std::env::var(env).unwrap_or_default())
            .unwrap_or_default()
    }
}

/// Окно и панели: альфа базовой вуали под acrylic, альфа чёрных панелей, базовый цвет окна.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiPrefs {
    /// альфа серой вуали окна (0..1)
    pub veil: f32,
    /// альфа панелей (0..1)
    pub panel: f32,
    /// базовый цвет окна, `#rrggbb`
    pub bg: String,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            veil: 0.24,
            panel: 0.28,
            bg: "#2a2a2e".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiSettings {
    pub providers: Vec<Provider>,
    pub active_provider: String,
    /// Model picked in the Providers settings; overrides the provider's own.
    pub selected_model: Option<String>,
    pub context_budget_tokens: usize,
    /// Автоматическое сжатие контекста перед ходом (вручную всегда можно `/compact`).
    #[serde(default = "default_auto_compact")]
    pub auto_compact: bool,
    /// Процент бюджета контекста, при котором начинается автосжатие (5–95).
    #[serde(default = "default_compact_trigger")]
    pub compact_trigger_percent: u32,
    pub max_tool_rounds: usize,
    /// Сколько повторов одного вызова (или блока вызовов) считается циклом.
    #[serde(default = "default_loop_repeats")]
    pub loop_repeats: usize,
    pub show_reasoning: bool,
    pub pretty: bool,
    pub reasoning_mode: Option<String>,
    /// Формат ключа `reasoning` на проводе: авто (ключ не слать, только
    /// `reasoning_effort`) | string («on»/«off» строкой) | object (OpenRouter
    /// `{"enabled": true, "effort": …}`) | none (ничего). Пусто — авто.
    #[serde(default)]
    pub reasoning_format: Option<String>,
    /// HTTP/2 вместо HTTP/1.1. Выключено по умолчанию — запросы прибиты к 1.1.
    #[serde(default)]
    pub http2: bool,
    /// Пул keep-alive: сколько секунд держать простое соединение (None —
    /// дефолт reqwest, 90 с; 0 — соединения не переиспользовать вовсе).
    #[serde(default)]
    pub http_pool_idle_secs: Option<u64>,
    /// Папка для проектов по умолчанию: задача без проекта при запуске получает
    /// проект здесь (имя — из заголовка задачи). None — `<data>/projects`.
    #[serde(default)]
    pub projects_dir: Option<String>,
    /// Scripted provider: no network, for tests and UI screenshots.
    pub fake: bool,
    /// Локальный STT-сервер (voice_input / GigaAM-v4): url, режим, язык и головка (e2e/raw).
    #[serde(default)]
    pub stt: crate::stt::SttSettings,
    /// Поиск в сети: движки keyless с приоритетом, лимиты и блок-лист доменов.
    #[serde(default)]
    pub web: crate::websearch::WebSettings,
    /// Карточки GenUI в ответах: что модель может рисовать, а что выключено.
    #[serde(default)]
    pub genui: GenUiSettings,
    /// Внешность окна (прозрачность/цвет), применяется к CSS-переменным.
    #[serde(default)]
    pub ui: UiPrefs,
    /// Профиль по умолчанию для новых чатов (для уже начатой сессии он заморожен).
    #[serde(default = "default_profile_id")]
    pub profile_id: String,
    /// Язык ответов: None/«user» — на языке обращения пользователя;
    /// «program» — на языке программы (русском). Идёт в системный промпт.
    #[serde(default)]
    pub language: Option<String>,
}

fn default_profile_id() -> String {
    crate::profiles::DEFAULT_PROFILE.to_string()
}

/// «Карточки» (GenUI): какие структурированные блоки модель рисует в ответах.
/// Конвенция Moh: всё есть, всё отключается и настраивается.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenUiSettings {
    /// Главный выключатель: выкл — fence'ы показываются как обычный код.
    #[serde(default = "default_true")]
    pub cards: bool,
    /// chart и plot.
    #[serde(default = "default_true")]
    pub charts: bool,
    /// image, image-group, audio, video.
    #[serde(default = "default_true")]
    pub media: bool,
    /// button, input, select, radio, checkbox, switch, slider, textarea, submit, quiz.
    #[serde(default = "default_true")]
    pub interactive: bool,
    /// Отправка onAction-событий агенту как сообщения [genui-action].
    #[serde(default)]
    pub actions: bool,
    /// mermaid-диаграммы (ленивая зависимость).
    #[serde(default)]
    pub mermaid: bool,
    /// 3D-сцены на three.js (ленивая зависимость).
    #[serde(default)]
    pub scene3d: bool,
}

impl Default for GenUiSettings {
    fn default() -> Self {
        Self {
            cards: true,
            charts: true,
            media: true,
            interactive: true,
            actions: false,
            mermaid: false,
            scene3d: false,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_auto_compact() -> bool {
    true
}

fn default_compact_trigger() -> u32 {
    (crate::compact::DEFAULT_TRIGGER * 100.0) as u32
}

fn default_loop_repeats() -> usize {
    crate::config::DEFAULT_LOOP_REPEATS
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            // По умолчанию провайдеры не сеются: «Локальный (v1)» был бесполезен
            // и не редактировался нормально — пользователь сам добавит свой
            // провайдер в «Провайдерах».
            providers: Vec::new(),
            active_provider: String::new(),
            selected_model: None,
            context_budget_tokens: 16_000,
            auto_compact: true,
            compact_trigger_percent: default_compact_trigger(),
            max_tool_rounds: crate::config::DEFAULT_MAX_ROUNDS,
            loop_repeats: crate::config::DEFAULT_LOOP_REPEATS,
            show_reasoning: true,
            pretty: true,
            reasoning_mode: Some("on".into()),
            reasoning_format: None,
            http2: false,
            http_pool_idle_secs: None,
            projects_dir: None,
            fake: false,
            stt: crate::stt::SttSettings::default(),
            web: crate::websearch::WebSettings::default(),
            genui: GenUiSettings::default(),
            ui: UiPrefs::default(),
            profile_id: crate::profiles::DEFAULT_PROFILE.to_string(),
            language: None,
        }
    }
}

/// Файл настроек GUI: `<exe>/.moh/gui/settings.json`. `conf` — каталог конфигурации
/// ([`crate::config::gui_dir`]), а не папка проекта.
pub fn settings_path(conf: &Path) -> PathBuf {
    conf.join("settings.json")
}

pub fn load_settings(conf: &Path) -> GuiSettings {
    let path = settings_path(conf);
    if !path.exists() {
        return GuiSettings::default();
    }
    match std::fs::read_to_string(&path)
        .with_context(|| format!("read {}", path.display()))
        .and_then(|raw| {
            serde_json::from_str::<GuiSettings>(&raw)
                .with_context(|| format!("parse {}", path.display()))
        }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[settings] {e:#}, using defaults");
            GuiSettings::default()
        }
    }
}

pub fn save_settings(conf: &Path, s: &GuiSettings) -> Result<()> {
    let path = settings_path(conf);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(s)?)?;
    Ok(())
}

/// Списки модальностей: `architecture.input_modalities`, `modalities`, `supported_inputs`.
fn modality_hit(v: &Value, names: &[&str]) -> Option<bool> {
    let lists: [Option<&Value>; 3] = [
        v.get("architecture")
            .and_then(|a| a.get("input_modalities")),
        v.get("modalities"),
        v.get("supported_inputs"),
    ];
    for list in lists.into_iter().flatten() {
        if let Some(arr) = list.as_array() {
            return Some(
                arr.iter()
                    .filter_map(Value::as_str)
                    .any(|m| names.iter().any(|n| m.eq_ignore_ascii_case(n))),
            );
        }
    }
    None
}

/// Прямой bool в `capabilities` (так возвращают некоторые мобильные серверы).
fn cap_flag(v: &Value, keys: &[&str]) -> Option<bool> {
    let caps = v.get("capabilities")?;
    keys.iter()
        .find_map(|k| caps.get(k).and_then(Value::as_bool))
}

/// Vision: модальности со "image"/"vision", иначе `capabilities.image`.
fn detect_images(v: &Value) -> Option<bool> {
    modality_hit(v, &["image", "vision"]).or_else(|| cap_flag(v, &["image", "vision"]))
}

/// Аудио: модальности с "audio"/"speech", иначе `capabilities.audio`.
fn detect_audio(v: &Value) -> Option<bool> {
    modality_hit(v, &["audio", "speech"]).or_else(|| cap_flag(v, &["audio", "speech"]))
}

/// Parse `GET /v1/models` responses (OpenAI shape; tolerant to extra fields).
pub fn parse_models(v: &Value) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    if let Some(data) = v.get("data").and_then(Value::as_array) {
        for m in data {
            let Some(id) = m.get("id").and_then(Value::as_str) else {
                continue;
            };
            let context = ["context_length", "max_model_len", "n_ctx"]
                .iter()
                .find_map(|k| m.get(k).and_then(Value::as_u64))
                .or_else(|| {
                    m.get("meta")
                        .and_then(|meta| meta.get("n_ctx"))
                        .and_then(Value::as_u64)
                })
                .map(|n| n as usize);
            out.push(ModelInfo {
                id: id.to_string(),
                context,
                images: detect_images(m),
                audio: detect_audio(m),
                ..ModelInfo::new(id.to_string())
            });
        }
    }
    out
}

/// Fetch the model list from a provider. No cache: the caller stores it back.
pub async fn fetch_models(p: &Provider) -> Result<Vec<ModelInfo>> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()?;
    let url = format!("{}/models", p.base_url.trim_end_matches('/'));
    let mut req = client.get(&url);
    let key = p.key();
    if !key.is_empty() {
        req = req.bearer_auth(key);
    }
    let resp = req.send().await.with_context(|| {
        format!("GET {url}: сервер не ответил — проверь IP устройства и что сервер слушает 0.0.0.0")
    })?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!("HTTP {}: {}", status, &body[..body.len().min(300)]));
    }
    let v: Value = resp.json().await.with_context(|| format!("parse {url}"))?;
    Ok(parse_models(&v))
}

/// Merge fetched models, keeping the user's own settings (имя, лимиты, раздумья).
/// Модель, которую сервер в этот раз не вернул (остановили llama → запустили gemma),
/// НЕ удаляется: она остаётся помеченной `missing`, а remove — только вручную.
pub fn merge_models(existing: &[ModelInfo], fetched: Vec<ModelInfo>) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    for f in fetched {
        let kept = existing.iter().find(|e| e.id == f.id);
        out.push(ModelInfo {
            display: kept.and_then(|k| k.display.clone()).or(f.display),
            images: kept.and_then(|k| k.images).or(f.images),
            audio: kept.and_then(|k| k.audio).or(f.audio),
            max_output: kept.and_then(|k| k.max_output).or(f.max_output),
            reasoning_enabled: kept
                .map(|k| k.reasoning_enabled)
                .unwrap_or(f.reasoning_enabled),
            reasoning_levels: match kept {
                Some(k) if !k.reasoning_levels.is_empty() => k.reasoning_levels.clone(),
                _ => f.reasoning_levels,
            },
            reasoning_selected: kept.and_then(|k| k.reasoning_selected.clone()),
            missing: false,
            ..f
        });
    }
    for e in existing {
        if !out.iter().any(|m| m.id == e.id) {
            let mut keep = e.clone();
            keep.missing = true;
            out.push(keep);
        }
    }
    out
}

/// Уровень раздумий для запроса: `(reasoning_effort, переключатель reasoning)`.
/// Берётся из **выбранного уровня самой модели**; `setting` — общая настройка
/// («on»/«off»/«auto»/пусто) как значение по умолчанию для моделей без выбора.
/// «auto» ничего не шлёт, «off» — тоже ничего: выключенные раздумья означают
/// ОТСУТСТВИЕ ключа `reasoning`, а не строку «off» — строковый ключ роняет
/// Go-серверы (new-api: «cannot unmarshal string into openRouterReasoning»).
/// Имя уровня — свой api_value.
pub fn reasoning_for(
    model: Option<&ModelInfo>,
    setting: Option<&str>,
) -> (Option<String>, Option<String>) {
    let m = match model {
        Some(m) if m.reasoning_enabled => m,
        _ => return (None, None),
    };
    let sel = m
        .reasoning_selected
        .as_deref()
        .or(setting)
        .unwrap_or("auto");
    match sel {
        "auto" => (None, None),
        "off" => (None, None),
        level => {
            // «on» из старой настройки = самый высокий уровень таблицы
            let want = if level == "on" { "high" } else { level };
            let api = m
                .reasoning_levels
                .iter()
                .find(|l| l.level == want)
                .map(|l| l.api_value.clone())
                .filter(|v| !v.is_empty());
            (api, Some("on".into()))
        }
    }
}

/// Нижняя граница бюджета: даже если сервер сообщает крошечное окно, историю
/// сжимать ниже 1024 токенов бессмысленно.
pub const MIN_CONTEXT_BUDGET: usize = 1024;

/// Бюджет контекста для хода: окно **самой модели** (`/models`: `context_length`,
/// `max_model_len`, `n_ctx`), за вычетом резерва на генерацию. Настройка
/// `context_budget_tokens` остаётся запасным значением — она используется, только
/// когда модель своё окно не сообщает (или сообщает меньше минимума).
pub fn context_budget(model: Option<&ModelInfo>, fallback: usize) -> usize {
    match model.and_then(|m| m.context) {
        Some(win) if win >= MIN_CONTEXT_BUDGET => {
            // Резерв на генерацию не может съесть больше четверти окна: иначе
            // «Максимум токенов генерации» 200000 при окне 262144 схлопывает
            // бюджет в 62k, и автосжатие начинается почти сразу. Реалистичные
            // значения (≤ win/4) вычитаются как раньше, без изменений.
            let reserve = model.and_then(|m| m.max_output).unwrap_or(0).min(win / 4);
            win.saturating_sub(reserve).max(MIN_CONTEXT_BUDGET)
        }
        _ => fallback,
    }
}

/// Откуда взялся бюджет: из модели или из настроек — для панели метрик.
pub fn context_source(model: Option<&ModelInfo>) -> &'static str {
    match model.and_then(|m| m.context) {
        Some(win) if win >= MIN_CONTEXT_BUDGET => "model",
        _ => "settings",
    }
}

impl GuiSettings {
    pub fn provider(&self) -> Option<&Provider> {
        self.providers
            .iter()
            .find(|p| p.id == self.active_provider && p.enabled)
    }

    /// Модель, которая реально будет использована в этом тре.
    /// Сессия могла быть привязана к модели из другого провайдера: тогда ищем её
    /// по всем провайдерам, иначе флаги `images`/`audio` теряются и GUI с ядром
    /// утверждают, что модель «не принимает» вложения, которые она принимает.
    pub fn active_model(&self) -> Option<&ModelInfo> {
        let p = self.provider();
        let id = self
            .selected_model
            .as_deref()
            .or(p.and_then(|x| x.selected_model.as_deref()))
            .or_else(|| p.and_then(|x| x.models.first()).map(|m| m.id.as_str()))?;
        p.and_then(|pr| pr.models.iter().find(|m| m.id == id))
            .or_else(|| {
                self.providers
                    .iter()
                    .find_map(|pr| pr.models.iter().find(|m| m.id == id))
            })
    }

    /// Build the runtime Config for a workspace out of the active provider.
    /// Собирает `Config` для хода. `profiles` — реестр профилей; профиль даёт
    /// системный промпт и набор разрешённых инструментов.
    pub fn effective_config(
        &self,
        workspace: PathBuf,
        session: PathBuf,
        profiles: &[crate::profiles::Profile],
        stop: crate::cancel::StopRef,
    ) -> Config {
        let model = self.active_model();
        // Модель может принадлежать провайдеру, отличному от глобально активного
        // (привязка сессии, поиск по всем провайдерам в active_model). Ход должен
        // уйти на base_url и ключ ВЛАДЕЛЬЦА модели: иначе GUI показывает одну
        // модель, а запрос долбится в айпишник другого провайдера.
        let p = model
            .and_then(|m| {
                self.provider()
                    .filter(|pr| pr.models.iter().any(|x| x.id == m.id))
            })
            .or_else(|| {
                model.and_then(|m| {
                    self.providers
                        .iter()
                        .find(|pr| pr.models.iter().any(|x| x.id == m.id))
                })
            })
            .or_else(|| self.provider());
        let profile = crate::profiles::find(profiles, Some(&self.profile_id));
        // уровень раздумий — из таблицы самой модели (её выбранный уровень)
        let (effort, wire) = reasoning_for(model, self.reasoning_mode.as_deref());
        Config {
            name: p.map(|x| x.name.clone()).unwrap_or_else(|| "Moh".into()),
            base_url: p
                .map(|x| x.base_url.clone())
                .unwrap_or_else(|| "http://127.0.0.1:8080/v1".into()),
            model: self
                .selected_model
                .clone()
                .or_else(|| p.and_then(|x| x.selected_model.clone()))
                .or_else(|| p.and_then(|x| x.models.first()).map(|m| m.id.clone()))
                .unwrap_or_else(|| "unknown-model".into()),
            api_key: p.map(|x| x.key()).unwrap_or_else(|| "local".into()),
            workspace: workspace.clone(),
            session_path: session.clone(),
            media_dir: session
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| workspace.clone()),
            temp_dir: workspace.join("shots"),
            // бюджет берётся из окна модели, настройка — только как запасное значение
            context_budget_tokens: context_budget(model, self.context_budget_tokens),
            auto_compact: self.auto_compact,
            compact_trigger: (self.compact_trigger_percent.clamp(5, 95) as f64) / 100.0,
            max_tokens: model.and_then(|m| m.max_output),
            max_tool_rounds: self.max_tool_rounds,
            loop_repeats: self.loop_repeats.max(2),
            show_reasoning: self.show_reasoning,
            pretty: self.pretty,
            enable_thinking: None,
            reasoning_effort: effort,
            reasoning_mode: wire,
            reasoning_format: self.reasoning_format.clone(),
            http2: self.http2,
            http_pool_idle_secs: self.http_pool_idle_secs,
            fake: self.fake,
            // vision включаем только когда модель помечена как принимающая картинки
            vision: model.and_then(|m| m.images).unwrap_or(false),
            audio: model.and_then(|m| m.audio).unwrap_or(false),
            stt: self.stt.clone(),
            web: self.web.clone(),
            stop,
            profile_id: profile
                .map(|x| x.id.clone())
                .unwrap_or_else(|| self.profile_id.clone()),
            profile_prompt: profile.and_then(|x| x.prompt.clone()),
            allowed_tools: profile.map(|x| x.tools.clone()).unwrap_or_default(),
            mcp_servers: Vec::new(),
            extra_system: None,
            ask: crate::ask::AskRegistry::new(),
            responder: crate::ask::Responder::Event,
            // реестр скилов подставляет оболочка (session_ctx/run_text)
            skills: None,
            subagents: None,
            extra_tools: None,
            // Policy engine (этап 6): профиль переопределяет уровни инструментов;
            // реестр подтверждений подставляет оболочка (как и ask).
            policy: profile.and_then(|x| x.policy.clone()).unwrap_or_default(),
            approval: crate::approval::ApprovalRegistry::new(),
            approval_timeout_secs: 300,
            computer_auto_approve: false,
            approval_mode: Default::default(),
            language: self.language.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reasoning_level_is_taken_from_the_model_table() {
        let mut m = ModelInfo::new("m1");
        m.reasoning_levels = vec![
            ReasoningLevel {
                level: "low".into(),
                api_value: "low".into(),
            },
            ReasoningLevel {
                level: "high".into(),
                api_value: "think-hard".into(),
            },
        ];
        // выбранный уровень самой модели важнее общей настройки
        m.reasoning_selected = Some("low".into());
        assert_eq!(
            reasoning_for(Some(&m), Some("on")),
            (Some("low".into()), Some("on".into()))
        );
        // выключенные раздумья: ключ `reasoning` не шлём вовсе (строка «off»
        // роняет Go-серверы), effort тоже
        m.reasoning_selected = Some("off".into());
        assert_eq!(reasoning_for(Some(&m), Some("on")), (None, None));
        // без выбора — старая общая настройка; «on» = самый высокий уровень таблицы
        m.reasoning_selected = None;
        assert_eq!(
            reasoning_for(Some(&m), Some("on")),
            (Some("think-hard".into()), Some("on".into()))
        );
        assert_eq!(reasoning_for(Some(&m), Some("auto")), (None, None));
        // модель без раздумий — ничего не шлём, даже если уровень выбран
        m.reasoning_enabled = false;
        m.reasoning_selected = Some("high".into());
        assert_eq!(reasoning_for(Some(&m), Some("on")), (None, None));
        // уровня нет в таблице — только переключатель, без effort
        m.reasoning_enabled = true;
        m.reasoning_selected = Some("minimal".into());
        assert_eq!(reasoning_for(Some(&m), None), (None, Some("on".into())));

        // повторная загрузка моделей не сбрасывает выбранный уровень
        let merged = merge_models(std::slice::from_ref(&m), vec![ModelInfo::new("m1")]);
        assert_eq!(merged[0].reasoning_selected, Some("minimal".into()));
    }

    #[test]
    fn fetch_keeps_models_the_server_no_longer_returns() {
        let mut g = ModelInfo::new("gemma-x");
        g.reasoning_selected = Some("low".into());
        let old = vec![ModelInfo::new("llama-3.3-70b"), g];
        // сервер вернул только gemma (llama остановили)
        let merged = merge_models(&old, vec![ModelInfo::new("gemma-x")]);
        assert_eq!(merged.len(), 2, "остановленная модель не удаляется");
        assert_eq!(merged[0].id, "gemma-x");
        assert!(!merged[0].missing);
        assert_eq!(
            merged[0].reasoning_selected.as_deref(),
            Some("low"),
            "настройки живые"
        );
        assert_eq!(merged[1].id, "llama-3.3-70b");
        assert!(
            merged[1].missing,
            "её нет в /models — помечаем, а не выбрасываем"
        );
    }

    #[test]
    fn parses_openai_and_llama_model_shapes() {
        let v = json!({
            "object": "list",
            "data": [
                {"id": "qwen-vl", "context_length": 262144,
                 "architecture": {"input_modalities": ["text", "image", "audio"]}},
                {"id": "qwen-text", "max_model_len": 8192,
                 "architecture": {"input_modalities": ["text"]}},
                {"id": "no-meta"},
                {"no_id": 1}
            ]
        });
        let m = parse_models(&v);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].images, Some(true));
        assert_eq!(m[0].audio, Some(true));
        assert_eq!(m[0].context, Some(262144));
        assert_eq!(m[1].images, Some(false));
        assert_eq!(m[1].audio, Some(false));
        assert_eq!(m[1].context, Some(8192));
        assert_eq!(m[2].images, None);
        assert_eq!(m[2].audio, None);
        assert_eq!(m[2].context, None);
    }

    #[test]
    fn detects_capabilities_object_from_mobile_servers() {
        // OlliteRT (телефон) отдаёт capabilities вместо architecture.input_modalities
        let v = json!({
            "object": "list",
            "data": [
                {"id": "Gemma-4-E4B-it", "owned_by": "ollitert",
                 "capabilities": {"image": true, "audio": true, "thinking": false}},
                {"id": "text-only", "capabilities": {"image": false, "audio": false}}
            ]
        });
        let m = parse_models(&v);
        assert_eq!(m[0].images, Some(true));
        assert_eq!(m[0].audio, Some(true));
        assert_eq!(m[1].images, Some(false));
        assert_eq!(m[1].audio, Some(false));
    }

    #[test]
    fn merge_keeps_selection_and_manual_image_flag() {
        let mut own = ModelInfo::new("a");
        own.images = Some(true);
        own.audio = Some(true);
        own.display = Some("Qwen VL".into());
        own.max_output = Some(8192);
        own.reasoning_levels = vec![ReasoningLevel {
            level: "off".into(),
            api_value: "".into(),
        }];
        let existing = vec![own];
        let fetched = vec![
            ModelInfo {
                context: Some(4096),
                images: None,
                ..ModelInfo::new("a")
            },
            ModelInfo::new("b"),
        ];
        let m = merge_models(&existing, fetched);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].context, Some(4096));
        assert_eq!(m[0].images, Some(true));
        assert_eq!(m[0].audio, Some(true));
        assert_eq!(m[0].display.as_deref(), Some("Qwen VL"));
        assert_eq!(m[0].max_output, Some(8192));
        assert_eq!(m[0].reasoning_levels.len(), 1);
        assert_eq!(m[1].reasoning_levels.len(), 4);
    }

    #[test]
    fn budget_comes_from_the_model_not_the_settings() {
        // модель сообщает окно → бюджет его (за вычетом резерва на генерацию)
        let mut m = ModelInfo::new("qwen-vl");
        m.context = Some(262_144);
        m.max_output = Some(4096);
        assert_eq!(context_budget(Some(&m), 16_000), 262_144 - 4096);
        assert_eq!(context_source(Some(&m)), "model");

        // модель без окна — запасное значение настройки
        let plain = ModelInfo::new("no-meta");
        assert_eq!(context_budget(Some(&plain), 16_000), 16_000);
        assert_eq!(context_source(Some(&plain)), "settings");
        assert_eq!(context_budget(None, 8_000), 8_000);

        // окно меньше минимума (сервер сообщает 512) — не сжимаемся ниже MIN
        let tiny = ModelInfo {
            context: Some(512),
            ..ModelInfo::new("tiny")
        };
        assert_eq!(context_budget(Some(&tiny), 16_000), 16_000);

        // резерва нет — всё окно идёт в историю; окно ровно минимум — минимум
        let exact = ModelInfo {
            context: Some(MIN_CONTEXT_BUDGET),
            ..ModelInfo::new("exact")
        };
        assert_eq!(context_budget(Some(&exact), 16_000), MIN_CONTEXT_BUDGET);

        // «Максимум токенов генерации» больше четверти окна не вычитается:
        // 200000 при окне 262144 больше не схлопывает бюджет в 62k
        let greedy = ModelInfo {
            context: Some(262_144),
            max_output: Some(200_000),
            ..ModelInfo::new("greedy")
        };
        assert_eq!(context_budget(Some(&greedy), 16_000), 262_144 - 65_536);
    }

    #[test]
    fn settings_roundtrip_and_effective_config() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join("settings");
        std::fs::create_dir_all(&root).ok();
        let s = GuiSettings {
            fake: true,
            selected_model: Some("scripted-1".into()),
            ..Default::default()
        };
        save_settings(&root, &s).unwrap();
        let loaded = load_settings(&root);
        assert!(loaded.fake);
        let cfg = loaded.effective_config(
            root.clone(),
            root.join("s.jsonl"),
            &crate::profiles::default_profiles(),
            crate::cancel::stop_ref(),
        );
        assert_eq!(cfg.model, "scripted-1");
        assert!(cfg.fake);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn model_of_another_provider_still_keeps_its_flags() {
        // сессия привязана к модели из другого провайдера, активный — первый:
        // без поиска по всем провадерам active_model() даёт None, vision выключается
        // и чат утверждает, что модель «не принимает» картинки
        let mut vision_model = ModelInfo::new("vision-x");
        vision_model.images = Some(true);
        let s = GuiSettings {
            providers: vec![
                Provider {
                    id: "text".into(),
                    name: "Text".into(),
                    base_url: "http://x/v1".into(),
                    api_key: Some("k".into()),
                    api_key_env: None,
                    models: vec![ModelInfo::new("text-only")],
                    selected_model: Some("text-only".into()),
                    send_images: None,
                    protocol: "openai".into(),
                    kind: None,
                    enabled: true,
                },
                Provider {
                    id: "vision".into(),
                    name: "Vision".into(),
                    base_url: "http://y/v1".into(),
                    api_key: Some("k".into()),
                    api_key_env: None,
                    models: vec![vision_model],
                    selected_model: Some("vision-x".into()),
                    send_images: None,
                    protocol: "openai".into(),
                    kind: None,
                    enabled: true,
                },
            ],
            active_provider: "text".into(),
            selected_model: Some("vision-x".into()),
            ..Default::default()
        };
        let m = s
            .active_model()
            .expect("модель находится по всем провадерам");
        assert_eq!(m.id, "vision-x");
        assert_eq!(m.images, Some(true));
        // ход уходит на base_url ВЛАДЕЛЬЦА модели, а не активного провайдера:
        // иначе GUI показывает vision-x, а запрос летит в http://x/v1
        let cfg = s.effective_config(
            PathBuf::from("/tmp"),
            PathBuf::from("/tmp/s.jsonl"),
            &crate::profiles::default_profiles(),
            crate::cancel::stop_ref(),
        );
        assert_eq!(cfg.model, "vision-x");
        assert_eq!(cfg.base_url, "http://y/v1");
        assert_eq!(cfg.name, "Vision");
    }
}
