//! Workspace registry for the GUI: workspaces live in `<root>/gui/workspaces.json`,
//! each workspace keeps its sessions under `<workspace>/.moh/sessions/*.jsonl`.

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SESSIONS_DIR: &str = ".moh/sessions";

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
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RegistryFile {
    workspaces: Vec<Workspace>,
}

/// Loads/saves the workspace list. The registry itself lives in the app root.
pub fn registry_path(root: &Path) -> PathBuf {
    root.join("gui").join("workspaces.json")
}

pub fn load_workspaces(root: &Path) -> Result<Vec<Workspace>> {
    let path = registry_path(root);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let file: RegistryFile = serde_json::from_str(&raw)
        .with_context(|| format!("parse {}", path.display()))?;
    Ok(file
        .workspaces
        .into_iter()
        .map(|mut w| {
            w.path = strip_device_prefix(w.path);
            w
        })
        .collect())
}

pub fn save_workspaces(root: &Path, items: &[Workspace]) -> Result<()> {
    let path = registry_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&RegistryFile { workspaces: items.to_vec() })?)?;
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

pub fn add_workspace(root: &Path, path: PathBuf, name: Option<String>, icon: Option<String>) -> Result<Workspace> {
    let canonical = strip_device_prefix(
        path.canonicalize()
            .with_context(|| format!("not a directory: {}", path.display()))?,
    );
    if !canonical.is_dir() {
        return Err(anyhow!("not a directory: {}", canonical.display()));
    }
    let id = workspace_id(&canonical);
    let mut items = load_workspaces(root)?;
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
    save_workspaces(root, &items)?;
    Ok(ws)
}

/// Смена профиля в ещё не начатом чате: если в сессии нет сообщений,
/// служебная строка перезаписывается. Иначе — ошибка.
pub fn set_session_profile(ws: &Workspace, session_id: &str, profile: &str) -> Result<bool> {
    let path = sessions_dir(ws).join(format!("{session_id}.jsonl"));
    if !path.exists() {
        return Err(anyhow!("сессия не найдена: {session_id}"));
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let real = raw.lines().filter(|l| {
        let l = l.trim();
        !l.is_empty() && !serde_json::from_str::<serde_json::Value>(l).is_ok_and(|v| crate::session::is_meta(&v))
    }).count();
    if real > 0 {
        return Err(anyhow!("в этом чате уже есть сообщения — профиль не меняется"));
    }
    std::fs::write(&path, format!("{}\n", crate::session::meta_line(profile).to_string()))?;
    Ok(true)
}

pub fn remove_workspace(root: &Path, id: &str) -> Result<bool> {
    let mut items = load_workspaces(root)?;
    let before = items.len();
    items.retain(|w| w.id != id);
    save_workspaces(root, &items)?;
    Ok(items.len() < before)
}

/// Проект в архив: запись убрана из активного списка, а `<ws>/.moh` (сессии и медиа)
/// переезжает в `<root>/archive/<stamp>_<id>/moh`. Папка пользователя не трогается —
/// иначе архивирование ломало бы рабочий проект.
pub fn archive_workspace(root: &Path, id: &str) -> Result<ArchivedWorkspace> {
    let mut items = load_workspaces(root)?;
    let ws = items
        .iter()
        .find(|w| w.id == id)
        .ok_or_else(|| anyhow!("workspace not found: {id}"))?
        .clone();

    let dest = root
        .join("archive")
        .join(format!("{}_{}", Utc::now().format("%Y%m%d-%H%M%S"), ws.id));
    std::fs::create_dir_all(&dest)?;
    let moh = dest.join("moh");
    let src = ws.path.join(".moh");
    if src.is_dir() {
        move_tree(&src, &moh).with_context(|| format!("archive {}: {}", src.display(), moh.display()))?;
    } else {
        std::fs::create_dir_all(&moh)?;
    }

    items.retain(|w| w.id != id);
    save_workspaces(root, &items)?;

    let rec = ArchivedWorkspace {
        id: ws.id.clone(),
        name: ws.name.clone(),
        path: ws.path.clone(),
        archive_dir: dest,
        archived_at: Utc::now(),
        sessions: count_sessions(&moh.join("sessions")),
    };
    let mut arch = load_archives(root)?;
    arch.retain(|a| a.id != rec.id);
    arch.push(rec.clone());
    save_archives(root, &arch)?;
    Ok(rec)
}

/// Вернуть проект из архива: `.moh` сливается обратно (свежие файлы не перезаписываются),
/// запись снова появляется в списке.
pub fn restore_workspace(root: &Path, id: &str) -> Result<Workspace> {
    let mut arch = load_archives(root)?;
    let rec = arch
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| anyhow!("в архиве нет проекта: {id}"))?
        .clone();
    let src = rec.archive_dir.join("moh");
    if src.is_dir() {
        merge_tree(&src, &rec.path.join(".moh")).with_context(|| {
            format!("restore {} → {}", src.display(), rec.path.display())
        })?;
    }
    let ws = Workspace {
        id: rec.id.clone(),
        name: rec.name.clone(),
        path: rec.path.clone(),
        icon: default_icon(),
        added_at: Utc::now(),
    };
    let mut items = load_workspaces(root)?;
    if !items.iter().any(|w| w.id == ws.id) {
        items.push(ws.clone());
        save_workspaces(root, &items)?;
    }
    arch.retain(|a| a.id != id);
    save_archives(root, &arch)?;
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

pub fn archive_registry_path(root: &Path) -> PathBuf {
    root.join("gui").join("archive.json")
}

pub fn load_archives(root: &Path) -> Result<Vec<ArchivedWorkspace>> {
    let path = archive_registry_path(root);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let file: ArchiveFile = serde_json::from_str(&raw)
        .with_context(|| format!("parse {}", path.display()))?;
    Ok(file.archived)
}

fn save_archives(root: &Path, items: &[ArchivedWorkspace]) -> Result<()> {
    let path = archive_registry_path(root);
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

pub fn sessions_dir(ws: &Workspace) -> PathBuf {
    ws.path.join(SESSIONS_DIR)
}

/// Create a new session file; returns its metadata. Профиль записывается служебной
/// строкой в начало файла — с тех пор он «заморожен» для этой сессии.
pub fn create_session(ws: &Workspace, title: Option<&str>, profile: Option<&str>) -> Result<SessionMeta> {
    let dir = sessions_dir(ws);
    std::fs::create_dir_all(&dir)?;
    let id = format!("s-{}", Utc::now().timestamp_millis());
    let path = dir.join(format!("{id}.jsonl"));
    let profile = profile.unwrap_or(crate::profiles::DEFAULT_PROFILE);
    std::fs::write(&path, format!("{}\n", crate::session::meta_line(profile).to_string()))?;
    Ok(SessionMeta {
        id,
        path,
        title: title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "новая сессия".into()),
        messages: 0,
        est_tokens: 0,
        updated_at: Utc::now(),
        profile: Some(profile.to_string()),
    })
}

/// Summarize one session file for the sidebar row.
pub fn session_meta(path: &Path) -> Result<SessionMeta> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let mut messages = 0usize;
    let mut est_tokens = 0usize;
    let mut title = String::new();
    let mut profile: Option<String> = None;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if crate::session::is_meta(&v) {
            profile = v.get("profile").and_then(serde_json::Value::as_str).map(str::to_string);
            continue;
        }
        messages += 1;
        est_tokens += crate::session::estimate_tokens(&v.to_string());
        if title.is_empty() && v.get("role").and_then(serde_json::Value::as_str) == Some("user") {
            if let Some(c) = v.get("content").and_then(serde_json::Value::as_str) {
                title = c.trim().chars().take(60).collect();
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
        title: if title.is_empty() { "новая сессия".into() } else { title },
        messages,
        est_tokens,
        updated_at,
        profile,
    })
}

/// Sessions of a workspace, newest first.
pub fn list_sessions(ws: &Workspace) -> Result<Vec<SessionMeta>> {
    let dir = sessions_dir(ws);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir)? {
        let e = e?;
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
            out.push(session_meta(&p)?);
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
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
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn ids_are_stable_and_unique() {
        assert_eq!(workspace_id(Path::new("D:/a/b")), workspace_id(Path::new("d:/A/B")));
        assert_ne!(workspace_id(Path::new("D:/a")), workspace_id(Path::new("D:/b")));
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
        let ws = add_workspace(&root, target.clone(), Some("Тест".into()), Some("▤".into())).unwrap();
        assert_eq!(ws.name, "Тест");
        let again = add_workspace(&root, target.clone(), None, None).unwrap();
        assert_eq!(again.id, ws.id, "re-adding is a no-op");
        assert_eq!(load_workspaces(&root).unwrap().len(), 1);
        assert!(remove_workspace(&root, &ws.id).unwrap());
        assert!(load_workspaces(&root).unwrap().is_empty());
    }

    #[test]
    fn archive_moves_sessions_and_restore_brings_them_back() {
        let root = tmp("archiveroot");
        let target = tmp("archivetarget");
        std::fs::write(target.join("keep.txt"), "код на месте").unwrap();
        let sess = target.join(".moh").join("sessions");
        std::fs::create_dir_all(&sess).unwrap();
        std::fs::write(sess.join("s-1.jsonl"), "{\"role\":\"user\",\"content\":\"x\"}\n").unwrap();
        std::fs::create_dir_all(sess.join("media")).unwrap();
        std::fs::write(sess.join("media").join("voice.wav"), b"RIFF").unwrap();

        let ws = add_workspace(&root, target.clone(), Some("П".into()), None).unwrap();
        let rec = archive_workspace(&root, &ws.id).unwrap();
        assert_eq!(rec.sessions, 1);
        assert!(load_workspaces(&root).unwrap().is_empty(), "проект ушёл из списка");
        assert!(!sess.exists(), "сессии переехали в архив");
        assert!(target.join("keep.txt").exists(), "папка пользователя не трогается");
        assert!(rec.archive_dir.join("moh").join("sessions").join("media").join("voice.wav").exists());
        assert_eq!(load_archives(&root).unwrap().len(), 1);

        let back = restore_workspace(&root, &ws.id).unwrap();
        assert_eq!(back.id, ws.id);
        assert!(sess.join("s-1.jsonl").exists());
        assert!(sess.join("media").join("voice.wav").exists());
        assert!(load_archives(&root).unwrap().is_empty());
        assert_eq!(list_sessions(&back).unwrap().len(), 1);
    }

    #[test]
    fn session_meta_reads_title_and_counts() {
        let root = tmp("sess");
        let ws = Workspace {
            id: "ws-1".into(),
            name: "x".into(),
            path: root.clone(),
            icon: default_icon(),
            added_at: Utc::now(),
        };
        let s = create_session(&ws, None, Some("codex")).unwrap();
        std::fs::write(
            &s.path,
            "{\"role\":\"user\",\"content\":\"привет мир\"}\n{\"role\":\"assistant\",\"content\":\"ok\"}\n",
        )
        .unwrap();
        let m = session_meta(&s.path).unwrap();
        assert_eq!(m.title, "привет мир");
        assert_eq!(m.messages, 2);
        assert!(m.est_tokens > 0);
        let listed = list_sessions(&ws).unwrap();
        assert_eq!(listed.len(), 1);
        std::fs::remove_dir_all(root.join(SESSIONS_DIR)).ok();
    }
}
