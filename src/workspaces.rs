//! Workspace registry for the GUI: workspaces live in `<root>/gui/workspaces.json`.
//! Данные проекта лежат рядом с exe: `<exe>/.moh/projects/<slug>-<id>/` с подпапками
//! `sessions/` (jsonl), `media/` (вложения) и `temp/` (временные файлы проекта).

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Legacy: раньше сессии жили внутри папки проекта.
pub const SESSIONS_DIR: &str = ".moh/sessions";
/// Имя папки данных рядом с exe.
pub const DATA_DIR: &str = ".moh";

/// Все пути данных одного проекта (созданы, готовы к записи).
#[derive(Debug, Clone)]
pub struct ProjectDirs {
    /// `<exe>/.moh/projects/<slug>-<ws id>`
    pub root: PathBuf,
    pub sessions: PathBuf,
    pub media: PathBuf,
    pub temp: PathBuf,
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "project".into()
    } else {
        trimmed
    }
}

fn default_icon() -> String {
    "⧉".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    /// Glyph shown on the sidebar card (user picks it when adding the project).
    #[serde(default = "default_icon")]
    pub icon: String,
    pub added_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub messages: usize,
    pub est_tokens: usize,
    pub updated_at: DateTime<Utc>,
    /// профиль, зафиксированный при создании сессии (меняется только до первого хода)
    #[serde(default)]
    pub profile: Option<String>,
    /// провайдер, привязанный к сессии (пусто = глобально активный)
    #[serde(default)]
    pub provider: Option<String>,
    /// модель, привязанная к сессии (пусто = глобально активная)
    #[serde(default)]
    pub model: Option<String>,
    /// командная работа (суб-агенты) включена для этого чата; запись в мета-строке,
    /// меняется в любой момент (чекбокс у композера)
    #[serde(default)]
    pub subagents: bool,
    /// уровень подтверждений сессии: "read" | "project" | "full"; запись в
    /// мета-строке, меняется в любой момент (селектор в чате). По умолчанию —
    /// "project" (запись в папку проекта).
    #[serde(default = "default_approval_mode")]
    pub approval_mode: String,
}

fn default_approval_mode() -> String {
    "project".to_string()
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RegistryFile {
    workspaces: Vec<Workspace>,
}

/// Реестр проектов: `<exe>/.moh/gui/workspaces.json`. `conf` — каталог конфигурации GUI
/// ([`crate::config::gui_dir`]), а не папка проекта.
pub fn registry_path(conf: &Path) -> PathBuf {
    conf.join("workspaces.json")
}

/// Каталог конфигурации GUI (`<exe>/.moh/gui`): инициализируется при старте
/// (Tauri и CLI), чтобы инструмент агента `project_list` читал реестр проектов
/// без доступа к состоянию Tauri. До инициализации инструмент отдаёт пустой список.
static REGISTRY_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(conf: &Path) {
    let _ = REGISTRY_DIR.set(conf.to_path_buf());
}

/// Список проектов для инструмента агента `project_list`: JSON [{name, path, id}].
/// Реестр не инициализирован или не читается — пустой массив (инструмент не роняет ход).
pub fn list_for_agent() -> Result<String> {
    let Some(conf) = REGISTRY_DIR.get() else {
        return Ok("[]".to_string());
    };
    let items = load_workspaces(conf)?;
    let arr: Vec<serde_json::Value> = items
        .iter()
        .map(|w| {
            serde_json::json!({
                "name": w.name,
                "path": w.path.to_string_lossy(),
                "id": w.id,
            })
        })
        .collect();
    serde_json::to_string_pretty(&arr).context("serialize projects")
}

pub fn load_workspaces(conf: &Path) -> Result<Vec<Workspace>> {
    let path = registry_path(conf);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let file: RegistryFile =
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(file
        .workspaces
        .into_iter()
        .map(|mut w| {
            w.path = strip_device_prefix(w.path);
            w
        })
        .collect())
}

pub fn save_workspaces(conf: &Path, items: &[Workspace]) -> Result<()> {
    let path = registry_path(conf);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&RegistryFile {
            workspaces: items.to_vec(),
        })?,
    )?;
    Ok(())
}

/// Short stable id from the path (FNV-1a, no hashing crate).
pub fn workspace_id(path: &Path) -> String {
    let s = path.to_string_lossy().to_lowercase();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("ws-{:08x}", (h & 0xffff_ffff) as u32)
}

/// Диалог выбора папки Windows возвращает `\\?\D:\...`, а `canonicalize()`
/// сохраняет префикс устройства: он уродует отображение и мешает части API.
/// Снимаем его: `\\?\D:\x` → `D:\x`, `\\?\UNC\srv\share` → `\\srv\share`.
pub fn strip_device_prefix(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") {
        return PathBuf::from(format!("\\\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        return PathBuf::from(rest);
    }
    path
}

pub fn add_workspace(
    conf: &Path,
    path: PathBuf,
    name: Option<String>,
    icon: Option<String>,
) -> Result<Workspace> {
    let canonical = strip_device_prefix(
        path.canonicalize()
            .with_context(|| format!("not a directory: {}", path.display()))?,
    );
    if !canonical.is_dir() {
        return Err(anyhow!("not a directory: {}", canonical.display()));
    }
    let id = workspace_id(&canonical);
    let mut items = load_workspaces(conf)?;
    if let Some(existing) = items
        .iter()
        .find(|w| w.id == id || strip_device_prefix(w.path.clone()) == canonical)
    {
        return Ok(existing.clone());
    }
    let name = name.unwrap_or_else(|| {
        canonical
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| canonical.display().to_string())
    });
    let ws = Workspace {
        id,
        name,
        path: canonical,
        icon: icon.unwrap_or_else(default_icon),
        added_at: Utc::now(),
    };
    items.push(ws.clone());
    save_workspaces(conf, &items)?;
    Ok(ws)
}

/// Смена профиля в ещё не начатом чате: если в сессии нет сообщений,
/// служебная строка перезаписывается. Иначе — ошибка.
pub fn set_session_profile(
    data_root: &Path,
    ws: &Workspace,
    session_id: &str,
    profile: &str,
) -> Result<bool> {
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    let path = [
        dirs.sessions.join(&name),
        legacy_sessions_dir(ws).join(&name),
    ]
    .into_iter()
    .find(|p| p.exists())
    .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let real = raw
        .lines()
        .filter(|l| {
            let l = l.trim();
            !l.is_empty()
                && !serde_json::from_str::<serde_json::Value>(l)
                    .is_ok_and(|v| crate::session::is_meta(&v))
        })
        .count();
    if real > 0 {
        return Err(anyhow!(
            "в этом чате уже есть сообщения — профиль не меняется"
        ));
    }
    // патчим существующую мета-строку: привязанная модель не должна потеряться
    let existing = raw
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(crate::session::is_meta);
    let line = crate::session::patch_meta(existing.as_ref(), Some(profile), None, None, None);
    std::fs::write(&path, format!("{}\n", line))?;
    Ok(true)
}

pub fn remove_workspace(conf: &Path, id: &str) -> Result<bool> {
    let mut items = load_workspaces(conf)?;
    let before = items.len();
    items.retain(|w| w.id != id);
    save_workspaces(conf, &items)?;
    Ok(items.len() < before)
}

/// Проект в архив: запись убрана из активного списка, а папка данных проекта
/// (`sessions/ media/ temp/`) переезжает в `<data>/archive/<stamp>_<id>/project`.
/// Папка пользователя не трогается.
pub fn archive_workspace(conf: &Path, data_root: &Path, id: &str) -> Result<ArchivedWorkspace> {
    let mut items = load_workspaces(conf)?;
    let ws = items
        .iter()
        .find(|w| w.id == id)
        .ok_or_else(|| anyhow!("workspace not found: {id}"))?
        .clone();

    let dirs = ensure_project(data_root, &ws);
    let dest =
        data_root
            .join("archive")
            .join(format!("{}_{}", Utc::now().format("%Y%m%d-%H%M%S"), ws.id));
    std::fs::create_dir_all(&dest)?;
    let pack = dest.join("project");
    if dirs.root.is_dir() {
        move_tree(&dirs.root, &pack)
            .with_context(|| format!("archive {}: {}", dirs.root.display(), pack.display()))?;
    }
    std::fs::create_dir_all(&pack)?;

    items.retain(|w| w.id != id);
    save_workspaces(conf, &items)?;

    let rec = ArchivedWorkspace {
        id: ws.id.clone(),
        name: ws.name.clone(),
        path: ws.path.clone(),
        archive_dir: dest,
        archived_at: Utc::now(),
        sessions: count_sessions(&pack.join("sessions")),
    };
    let mut arch = load_archives(conf)?;
    arch.retain(|a| a.id != rec.id);
    arch.push(rec.clone());
    save_archives(conf, &arch)?;
    Ok(rec)
}

/// Вернуть проект из архива: папка данных сливается обратно (свежие файлы не
/// перезаписываются), запись снова появляется в списке. Архивы старой формы
/// (`…/moh/sessions`) тоже поддерживаются.
pub fn restore_workspace(conf: &Path, data_root: &Path, id: &str) -> Result<Workspace> {
    let mut arch = load_archives(conf)?;
    let rec = arch
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| anyhow!("в архиве нет проекта: {id}"))?
        .clone();
    let ws = Workspace {
        id: rec.id.clone(),
        name: rec.name.clone(),
        path: rec.path.clone(),
        icon: default_icon(),
        added_at: Utc::now(),
    };
    let dirs = ensure_project(data_root, &ws);
    let pack = rec.archive_dir.join("project");
    if pack.is_dir() {
        merge_tree(&pack, &dirs.root)
            .with_context(|| format!("restore {} → {}", pack.display(), dirs.root.display()))?;
    } else {
        let legacy = rec.archive_dir.join("moh").join("sessions");
        if legacy.is_dir() {
            merge_tree(&legacy, &dirs.sessions).ok();
            let media = legacy.join("media");
            if media.is_dir() {
                merge_tree(&media, &dirs.media).ok();
            }
        }
    }
    if !load_workspaces(conf)?.iter().any(|w| w.id == ws.id) {
        let mut items = load_workspaces(conf)?;
        items.push(ws.clone());
        save_workspaces(conf, &items)?;
    }
    arch.retain(|a| a.id != id);
    save_archives(conf, &arch)?;
    Ok(ws)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivedWorkspace {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub archive_dir: PathBuf,
    pub archived_at: DateTime<Utc>,
    pub sessions: usize,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ArchiveFile {
    archived: Vec<ArchivedWorkspace>,
}

/// Реестр архивов: `<exe>/.moh/gui/archive.json`. Пути внутри записи абсолютные,
/// поэтому старые архивы (из папки проекта) остаются читаемыми.
pub fn archive_registry_path(conf: &Path) -> PathBuf {
    conf.join("archive.json")
}

pub fn load_archives(conf: &Path) -> Result<Vec<ArchivedWorkspace>> {
    let path = archive_registry_path(conf);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let file: ArchiveFile =
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(file.archived)
}

fn save_archives(conf: &Path, items: &[ArchivedWorkspace]) -> Result<()> {
    let path = archive_registry_path(conf);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&ArchiveFile {
            archived: items.to_vec(),
        })?,
    )?;
    Ok(())
}

/// Переименование — быстрый путь; если разделы разные, копируем и удаляем.
fn move_tree(src: &Path, dst: &Path) -> Result<()> {
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_tree(src, dst)?;
    std::fs::remove_dir_all(src).ok();
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let e = entry?;
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            copy_tree(&p, &target)?;
        } else {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Слить дерево: то, что уже есть на месте, не трогаем.
fn merge_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let e = entry?;
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            merge_tree(&p, &target)?;
        } else if !target.exists() {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

fn count_sessions(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
                .count()
        })
        .unwrap_or(0)
}

/// Папка данных проекта рядом с exe.
pub fn project_dir(data_root: &Path, ws: &Workspace) -> PathBuf {
    data_root
        .join("projects")
        .join(format!("{}-{}", slug(&ws.name), ws.id))
}

/// Создать `sessions/ media/ temp/` и перетащить сюда старые данные из папки проекта.
pub fn ensure_project(data_root: &Path, ws: &Workspace) -> ProjectDirs {
    let root = project_dir(data_root, ws);
    let sessions = root.join("sessions");
    let media = root.join("media");
    let temp = root.join("temp");
    for d in [&sessions, &media, &temp] {
        std::fs::create_dir_all(d).ok();
    }
    migrate_legacy(ws, &sessions, &media, &temp);
    ProjectDirs {
        root,
        sessions,
        media,
        temp,
    }
}

/// `<папка проекта>/.moh/sessions` (и `sessions/media`) и `<папка проекта>/shots`
/// переезжают к exe. Вложения при слиянии не перезаписываются.
fn migrate_legacy(ws: &Workspace, sessions: &Path, media: &Path, temp: &Path) {
    let old = ws.path.join(".moh");
    if old.is_dir() {
        let old_sessions = old.join("sessions");
        if old_sessions.is_dir() {
            let old_media = old_sessions.join("media");
            if old_media.is_dir() {
                merge_tree(&old_media, media).ok();
                std::fs::remove_dir_all(&old_media).ok();
            }
            move_tree(&old_sessions, sessions).ok();
        }
        let old_media = old.join("media");
        if old_media.is_dir() {
            merge_tree(&old_media, media).ok();
        }
        std::fs::remove_dir_all(&old).ok();
    }
    let shots = ws.path.join("shots");
    if shots.is_dir() {
        move_tree(&shots, temp).ok();
    }
}

/// Legacy-путь сессий внутри папки проекта (для миграции и чтения старых архивов).
pub fn legacy_sessions_dir(ws: &Workspace) -> PathBuf {
    ws.path.join(SESSIONS_DIR)
}

/// Папка архива отдельных сессий проекта (рядом с `sessions/`).
pub const ARCHIVE_SESSIONS_DIR: &str = "archive_sessions";

pub fn archived_sessions_dir(dirs: &ProjectDirs) -> PathBuf {
    dirs.root.join(ARCHIVE_SESSIONS_DIR)
}

/// Где лежит файл сессии: новая (рядом с exe) или legacy (в папке проекта).
pub fn locate_session(data_root: &Path, ws: &Workspace, session_id: &str) -> Option<PathBuf> {
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    [
        dirs.sessions.join(&name),
        legacy_sessions_dir(ws).join(&name),
    ]
    .into_iter()
    .find(|p| p.exists())
}

/// Удалить сессию: jsonl стирается безвозвратно. Медиа остаётся —
/// на записи голоса и картинки могут ссылаться другие чаты проекта.
pub fn delete_session(data_root: &Path, ws: &Workspace, session_id: &str) -> Result<bool> {
    let path = locate_session(data_root, ws, session_id)
        .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    std::fs::remove_file(&path).with_context(|| format!("удалить {}", path.display()))?;
    Ok(true)
}

/// Сессия в архив: файл переезжает в `archive_sessions/` и пропадает из списка.
/// Обратимо — `restore_session`.
pub fn archive_session(data_root: &Path, ws: &Workspace, session_id: &str) -> Result<bool> {
    let path = locate_session(data_root, ws, session_id)
        .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    let dirs = ensure_project(data_root, ws);
    let dest = archived_sessions_dir(&dirs);
    std::fs::create_dir_all(&dest)?;
    std::fs::rename(&path, dest.join(format!("{session_id}.jsonl")))
        .with_context(|| format!("в архив: {} → {}", path.display(), dest.display()))?;
    Ok(true)
}

/// Вернуть сессию из архива обратно в `sessions/`.
pub fn restore_session(data_root: &Path, ws: &Workspace, session_id: &str) -> Result<bool> {
    let dirs = ensure_project(data_root, ws);
    let src = archived_sessions_dir(&dirs).join(format!("{session_id}.jsonl"));
    if !src.exists() {
        return Err(anyhow!("в архиве нет сессии: {session_id}"));
    }
    std::fs::create_dir_all(&dirs.sessions)?;
    std::fs::rename(&src, dirs.sessions.join(format!("{session_id}.jsonl")))
        .with_context(|| format!("из архива: {} → {}", src.display(), dirs.sessions.display()))?;
    Ok(true)
}

/// Архивированные сессии проекта, свежие первыми.
pub fn list_archived_sessions(data_root: &Path, ws: &Workspace) -> Result<Vec<SessionMeta>> {
    let dir = archived_sessions_dir(&ensure_project(data_root, ws));
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir)? {
        let p = e?.path();
        if p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
            out.push(session_meta(&p)?);
        }
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.updated_at));
    Ok(out)
}

/// Файл сессии уже есть на диске (новый или старый путь): повторный запуск
/// задачи продолжает прежнюю сессию, а не создаёт новую.
pub fn session_exists(data_root: &Path, ws: &Workspace, session_id: &str) -> bool {
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    dirs.sessions.join(&name).exists() || legacy_sessions_dir(ws).join(&name).exists()
}

/// Create a new session file; returns its metadata. Профиль записывается служебной
/// строкой в начало файла — с тех пор он «заморожен» для этой сессии.
pub fn create_session(
    data_root: &Path,
    ws: &Workspace,
    title: Option<&str>,
    profile: Option<&str>,
    provider: Option<&str>,
    model: Option<&str>,
) -> Result<SessionMeta> {
    let dir = ensure_project(data_root, ws).sessions;
    std::fs::create_dir_all(&dir)?;
    let id = format!("s-{}", Utc::now().timestamp_millis());
    let path = dir.join(format!("{id}.jsonl"));
    let profile = profile.unwrap_or(crate::profiles::DEFAULT_PROFILE);
    let title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    std::fs::write(
        &path,
        format!(
            "{}\n",
            crate::session::meta_line(profile, provider, model, title.as_deref())
        ),
    )?;
    // GUI-клиенты (десктоп и телефон) обновляют списки сессий без ожидания хода:
    // новая сессия могла создаться с другого экрана
    crate::events::emit(
        "sessions_changed",
        serde_json::json!({ "workspace_id": ws.id }),
    );
    Ok(SessionMeta {
        id,
        path,
        title: title.unwrap_or_else(|| "новая сессия".into()),
        messages: 0,
        est_tokens: 0,
        updated_at: Utc::now(),
        profile: Some(profile.to_string()),
        provider: provider.map(str::to_string),
        model: model.map(str::to_string),
        subagents: false,
        approval_mode: default_approval_mode(),
    })
}

/// Привязка модели к сессии: в отличие от профиля, менять можно в любой момент —
/// следующий ход этого чата пойдёт уже новой моделью. Мета-строка обновляется
/// на месте, остальные строки (история) не трогаются.
pub fn set_session_model(
    data_root: &Path,
    ws: &Workspace,
    session_id: &str,
    provider: &str,
    model: &str,
) -> Result<bool> {
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    let path = [
        dirs.sessions.join(&name),
        legacy_sessions_dir(ws).join(&name),
    ]
    .into_iter()
    .find(|p| p.exists())
    .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let mut lines = raw.lines();
    let first_meta = lines
        .next()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(crate::session::is_meta);
    let patched =
        crate::session::patch_meta(first_meta.as_ref(), None, Some(provider), Some(model), None);
    let rest: String = lines.map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, format!("{}\n{}", patched, rest))?;
    Ok(true)
}

/// Включить/выключить командную работу (суб-агентов) для сессии: флаг пишется
/// в мета-строку, менять можно в любой момент. Включено — оболочка даёт ходу
/// хаб проекта (инструменты `subagent_*` + инструкция командной работы);
/// выключено — суб-агенты в этом чате недоступны.
pub fn set_session_subagents(
    data_root: &Path,
    ws: &Workspace,
    session_id: &str,
    enabled: bool,
) -> Result<bool> {
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    let path = [
        dirs.sessions.join(&name),
        legacy_sessions_dir(ws).join(&name),
    ]
    .into_iter()
    .find(|p| p.exists())
    .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let mut lines = raw.lines();
    let first_meta = lines
        .next()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(crate::session::is_meta);
    let mut patched = crate::session::patch_meta(first_meta.as_ref(), None, None, None, None);
    patched["subagents"] = serde_json::Value::Bool(enabled);
    let rest: String = lines.map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, format!("{}\n{}", patched, rest))?;
    Ok(true)
}

/// Уровень подтверждений сессии («только чтение» / «запись в папку проекта» /
/// «фулл доступ»): флаг пишется в мета-строку, менять можно в любой момент —
/// следующий ход этого чата пойдёт уже с новым режимом.
pub fn set_session_approval_mode(
    data_root: &Path,
    ws: &Workspace,
    session_id: &str,
    mode: &str,
) -> Result<bool> {
    let mode = match mode {
        "read" | "project" | "full" => mode.to_string(),
        other => anyhow::bail!("неизвестный режим подтверждений: {other}"),
    };
    let dirs = ensure_project(data_root, ws);
    let name = format!("{session_id}.jsonl");
    let path = [
        dirs.sessions.join(&name),
        legacy_sessions_dir(ws).join(&name),
    ]
    .into_iter()
    .find(|p| p.exists())
    .ok_or_else(|| anyhow!("сессия не найдена: {session_id}"))?;
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let mut lines = raw.lines();
    let first_meta = lines
        .next()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(crate::session::is_meta);
    let mut patched = crate::session::patch_meta(first_meta.as_ref(), None, None, None, None);
    patched["approval_mode"] = serde_json::Value::String(mode);
    let rest: String = lines.map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, format!("{}\n{}", patched, rest))?;
    Ok(true)
}

/// Summarize one session file for the sidebar row.
pub fn session_meta(path: &Path) -> Result<SessionMeta> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let mut messages = 0usize;
    let mut est_tokens = 0usize;
    let mut title = String::new();
    let mut meta_title: Option<String> = None;
    let mut profile: Option<String> = None;
    let mut provider: Option<String> = None;
    let mut model: Option<String> = None;
    let mut subagents = false;
    let mut approval_mode = default_approval_mode();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if crate::session::is_meta(&v) {
            profile = v
                .get("profile")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            provider = v
                .get("provider")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            model = v
                .get("model")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            subagents = v
                .get("subagents")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            approval_mode = v
                .get("approval_mode")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .filter(|m| matches!(m.as_str(), "read" | "project" | "full"))
                .unwrap_or_else(default_approval_mode);
            meta_title = v
                .get("title")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            continue;
        }
        messages += 1;
        est_tokens += crate::session::estimate_tokens(&v.to_string());
        if title.is_empty() && v.get("role").and_then(serde_json::Value::as_str) == Some("user") {
            if let Some(c) = v.get("content").and_then(serde_json::Value::as_str) {
                // короткое название: максимум 20 символов, длинное — с многоточием
                let t: String = c.trim().chars().take(20).collect();
                title = if c.trim().chars().count() > 20 {
                    format!("{t}…")
                } else {
                    t
                };
            }
        }
    }
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "s-0".into());
    let updated_at = path
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now);
    Ok(SessionMeta {
        id,
        path: path.to_path_buf(),
        title: meta_title.filter(|t| !t.is_empty()).unwrap_or_else(|| {
            if title.is_empty() {
                "новая сессия".into()
            } else {
                title
            }
        }),
        messages,
        est_tokens,
        updated_at,
        profile,
        provider,
        model,
        subagents,
        approval_mode,
    })
}

/// Sessions of a workspace, newest first. Новые — рядом с exe, старые (если миграция
/// ещё не случилась) — внутри папки проекта.
pub fn list_sessions(data_root: &Path, ws: &Workspace) -> Result<Vec<SessionMeta>> {
    let dirs = ensure_project(data_root, ws);
    let mut out = Vec::new();
    for dir in [dirs.sessions.as_path(), legacy_sessions_dir(ws).as_path()] {
        if !dir.exists() {
            continue;
        }
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                out.push(session_meta(&p)?);
            }
        }
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.updated_at));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        // Sandbox-friendly: keep test scratch inside the crate's target dir.
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(name);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ids_are_stable_and_unique() {
        assert_eq!(
            workspace_id(Path::new("D:/a/b")),
            workspace_id(Path::new("d:/A/B"))
        );
        assert_ne!(
            workspace_id(Path::new("D:/a")),
            workspace_id(Path::new("D:/b"))
        );
    }

    #[test]
    fn strips_windows_device_prefix() {
        assert_eq!(
            strip_device_prefix(PathBuf::from("\\\\?\\D:\\AI\\proj")).to_string_lossy(),
            "D:\\AI\\proj"
        );
        assert_eq!(
            strip_device_prefix(PathBuf::from("\\\\?\\UNC\\srv\\share")).to_string_lossy(),
            "\\\\srv\\share"
        );
        assert_eq!(
            strip_device_prefix(PathBuf::from("D:\\AI\\proj")).to_string_lossy(),
            "D:\\AI\\proj"
        );
    }

    #[test]
    fn add_list_remove_roundtrip() {
        let root = tmp("roundtrip");
        let target = tmp("target");
        std::fs::write(target.join("marker.txt"), "x").ok();
        let ws =
            add_workspace(&root, target.clone(), Some("Тест".into()), Some("▤".into())).unwrap();
        assert_eq!(ws.name, "Тест");
        let again = add_workspace(&root, target.clone(), None, None).unwrap();
        assert_eq!(again.id, ws.id, "re-adding is a no-op");
        assert_eq!(load_workspaces(&root).unwrap().len(), 1);
        assert!(remove_workspace(&root, &ws.id).unwrap());
        assert!(load_workspaces(&root).unwrap().is_empty());
    }

    #[test]
    fn archive_moves_project_data_and_restore_brings_it_back() {
        let root = tmp("archiveroot");
        let data = tmp("archivedata");
        let target = tmp("archivetarget");
        std::fs::write(target.join("keep.txt"), "код на месте").unwrap();
        let sess = target.join(".moh").join("sessions");
        std::fs::create_dir_all(&sess).unwrap();
        std::fs::write(
            sess.join("s-1.jsonl"),
            "{\"role\":\"user\",\"content\":\"x\"}\n",
        )
        .unwrap();
        std::fs::create_dir_all(sess.join("media")).unwrap();
        std::fs::write(sess.join("media").join("voice.wav"), b"RIFF").unwrap();

        let ws = add_workspace(&root, target.clone(), Some("П".into()), None).unwrap();
        let rec = archive_workspace(&root, &data, &ws.id).unwrap();
        assert_eq!(rec.sessions, 1);
        assert!(
            load_workspaces(&root).unwrap().is_empty(),
            "проект ушёл из списка"
        );
        assert!(
            target.join("keep.txt").exists(),
            "папка пользователя не трогается"
        );
        assert!(!target.join(".moh").exists(), "старые данные уехали к exe");
        let pack = rec.archive_dir.join("project");
        assert!(pack.join("sessions").join("s-1.jsonl").exists());
        assert!(
            pack.join("media").join("voice.wav").exists(),
            "медиа — отдельной папкой"
        );
        assert!(pack.join("temp").is_dir(), "temp есть у каждого проекта");
        assert_eq!(load_archives(&root).unwrap().len(), 1);

        let back = restore_workspace(&root, &data, &ws.id).unwrap();
        assert_eq!(back.id, ws.id);
        assert_eq!(list_sessions(&data, &back).unwrap().len(), 1);
        assert_eq!(load_archives(&root).unwrap().len(), 0);
    }

    #[test]
    fn sessions_live_next_to_the_exe_and_legacy_data_migrates() {
        let root = tmp("dataroot");
        let data = tmp("datadir");
        let target = tmp("datatarget");
        // старая форма: сессия внутри папки проекта
        let old = target.join(".moh").join("sessions");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(
            old.join("s-old.jsonl"),
            "{\"role\":\"user\",\"content\":\"старое\"}\n",
        )
        .unwrap();
        std::fs::create_dir_all(target.join("shots")).unwrap();
        std::fs::write(target.join("shots").join("a.png"), b"png").unwrap();

        let ws = add_workspace(&root, target.clone(), Some("Миг".into()), None).unwrap();
        let dirs = ensure_project(&data, &ws);
        assert!(dirs.sessions.is_dir() && dirs.media.is_dir() && dirs.temp.is_dir());
        assert!(
            dirs.sessions.join("s-old.jsonl").exists(),
            "сессии переехали к exe"
        );
        assert!(
            dirs.temp.join("a.png").exists(),
            "скриншоты — в temp проекта"
        );
        assert!(!target.join(".moh").exists());
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 1);

        let fresh = create_session(&data, &ws, Some("новая"), Some("chat"), None, None).unwrap();
        assert_eq!(fresh.path.parent(), Some(dirs.sessions.as_path()));
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 2);
    }

    #[test]
    fn session_meta_reads_title_and_counts() {
        let root = tmp("sess");
        let data = tmp("sessdata");
        let ws = Workspace {
            id: "ws-1".into(),
            name: "x".into(),
            path: root.clone(),
            icon: default_icon(),
            added_at: Utc::now(),
        };
        let s = create_session(&data, &ws, None, Some("codex"), None, None).unwrap();
        std::fs::write(
            &s.path,
            "{\"role\":\"user\",\"content\":\"привет мир\"}\n{\"role\":\"assistant\",\"content\":\"ok\"}\n",
        )
        .unwrap();
        let m = session_meta(&s.path).unwrap();
        assert_eq!(m.title, "привет мир");
        assert_eq!(m.messages, 2);
        assert!(m.est_tokens > 0);
        let listed = list_sessions(&data, &ws).unwrap();
        assert_eq!(listed.len(), 1);
        std::fs::remove_dir_all(ensure_project(&data, &ws).sessions).ok();
    }

    #[test]
    fn delete_and_archive_session_roundtrip() {
        let root = tmp("sessops");
        let data = tmp("sessopsdata");
        let target = tmp("sessopstarget");
        std::fs::create_dir_all(&target).unwrap();
        let ws = add_workspace(&root, target.clone(), Some("С".into()), None).unwrap();

        let s1 = create_session(&data, &ws, Some("первая"), Some("chat"), None, None).unwrap();
        let s2 = create_session(&data, &ws, Some("вторая"), Some("chat"), None, None).unwrap();
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 2);

        // архив: сессия уходит из списка и появляется в архиве
        assert!(archive_session(&data, &ws, &s1.id).unwrap());
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 1);
        let arch = list_archived_sessions(&data, &ws).unwrap();
        assert_eq!(arch.len(), 1);
        assert_eq!(arch[0].id, s1.id);

        // возврат из архива
        assert!(restore_session(&data, &ws, &s1.id).unwrap());
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 2);
        assert!(list_archived_sessions(&data, &ws).unwrap().is_empty());

        // удаление
        assert!(delete_session(&data, &ws, &s2.id).unwrap());
        assert_eq!(list_sessions(&data, &ws).unwrap().len(), 1);
        assert!(!s2.path.exists());
        assert!(
            delete_session(&data, &ws, "s-нет").is_err(),
            "нет такой — ошибка, не тишина"
        );
        std::fs::remove_dir_all(ensure_project(&data, &ws).root).ok();
    }

    #[test]
    fn session_model_binding_survives_history_and_profile() {
        let root = tmp("bindroot");
        let data = tmp("binddata");
        let target = tmp("bindtarget");
        std::fs::create_dir_all(&target).unwrap();
        let ws = add_workspace(&root, target.clone(), Some("B".into()), None).unwrap();

        // создание сразу с привязкой модели и названием
        let s = create_session(
            &data,
            &ws,
            Some("документация проекта"),
            Some("chat"),
            Some("local"),
            Some("gyro-m"),
        )
        .unwrap();
        assert_eq!(s.provider.as_deref(), Some("local"));
        assert_eq!(s.model.as_deref(), Some("gyro-m"));
        let m = session_meta(&s.path).unwrap();
        assert_eq!(
            m.title, "документация проекта",
            "название видно до первого сообщения"
        );

        // ход записал сообщения — модель можно сменить, история и профиль остаются
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&s.path)
                .unwrap();
            writeln!(f, "{{\"role\":\"user\",\"content\":\"привет\"}}").unwrap();
        }
        assert!(set_session_model(&data, &ws, &s.id, "cloud", "llama-3.3").unwrap());
        let m = session_meta(&s.path).unwrap();
        assert_eq!(m.provider.as_deref(), Some("cloud"));
        assert_eq!(m.model.as_deref(), Some("llama-3.3"));
        assert_eq!(m.title, "документация проекта");
        assert_eq!(m.messages, 1);
        let raw = std::fs::read_to_string(&s.path).unwrap();
        assert!(raw.contains("\"profile\":\"chat\""), "профиль не потерян");
        assert!(raw.contains("привет"), "история не тронута");

        // профиль меняем на пустой сессии — привязка модели не исчезает
        let s2 = create_session(
            &data,
            &ws,
            None,
            Some("chat"),
            Some("local"),
            Some("gyro-m"),
        )
        .unwrap();
        assert!(set_session_profile(&data, &ws, &s2.id, "codex").unwrap());
        let m2 = session_meta(&s2.path).unwrap();
        assert_eq!(m2.profile.as_deref(), Some("codex"));
        assert_eq!(m2.model.as_deref(), Some("gyro-m"));

        std::fs::remove_dir_all(ensure_project(&data, &ws).root).ok();
    }

    #[test]
    fn subagents_flag_roundtrips_via_meta() {
        let root = tmp("subflagroot");
        let data = tmp("subflagdata");
        let target = tmp("subflagtarget");
        std::fs::create_dir_all(&target).unwrap();
        let ws = add_workspace(&root, target.clone(), Some("SF".into()), None).unwrap();

        // новая сессия: командная работа выключена
        let s = create_session(&data, &ws, None, Some("chat"), None, None).unwrap();
        assert!(!s.subagents);
        let m = session_meta(&s.path).unwrap();
        assert!(!m.subagents);

        // включаем: флаг в мета-строке, история и привязки не трогаются
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&s.path)
                .unwrap();
            writeln!(f, "{{\"role\":\"user\",\"content\":\"привет\"}}").unwrap();
        }
        assert!(set_session_subagents(&data, &ws, &s.id, true).unwrap());
        let m = session_meta(&s.path).unwrap();
        assert!(m.subagents, "флаг читается из мета-строки");
        assert_eq!(m.messages, 1);
        let raw = std::fs::read_to_string(&s.path).unwrap();
        assert!(raw.contains("\"subagents\":true"));
        assert!(raw.contains("привет"), "история не тронута");

        // выключаем так же на лету
        assert!(set_session_subagents(&data, &ws, &s.id, false).unwrap());
        assert!(!session_meta(&s.path).unwrap().subagents);

        // старая сессия без поля — false (не паника)
        std::fs::write(
            &s.path,
            "{\"type\":\"meta\",\"profile\":\"chat\"}\n{\"role\":\"user\",\"content\":\"x\"}\n",
        )
        .unwrap();
        assert!(!session_meta(&s.path).unwrap().subagents);

        std::fs::remove_dir_all(ensure_project(&data, &ws).root).ok();
    }
}
