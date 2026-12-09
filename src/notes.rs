//! Глобальные Заметки: все заметки одним JSON-файлом (`<exe>/data/notes.json`),
//! атомарная запись (temp + rename). Личные, без привязки к проекту.
//! Поиск — подстрочный по title/content/tags (без регистра).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct NotesFile {
    notes: Vec<Note>,
}

static NOTES_PATH: OnceLock<PathBuf> = OnceLock::new();
/// Один мутекс на весь файл: load/save под ним — не два процесса, но защита
/// от гонки между командами Tauri (spawn_blocking).
static LOCK: Mutex<()> = Mutex::new(());

pub fn init(data_dir: &Path) -> PathBuf {
    let path = data_dir.join("notes.json");
    std::fs::create_dir_all(data_dir).ok();
    NOTES_PATH.set(path.clone()).ok();
    path
}

fn path() -> PathBuf {
    NOTES_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("notes.json"))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn new_id() -> String {
    // Псевдо-UUID v4 без crate: наносекунды времени как 128-бит hex
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:032x}", nanos as u128)
}

fn read_file() -> NotesFile {
    let p = path();
    if !p.exists() {
        return NotesFile::default();
    }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_file(f: &NotesFile) -> anyhow::Result<()> {
    let p = path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(f)?)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

/// Список (свежие первыми) + подстрочный поиск по title/content/tags.
pub fn list(query: Option<&str>) -> Vec<Note> {
    let mut notes = read_file().notes;
    if let Some(q) = query
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty())
    {
        notes.retain(|n| {
            n.title.to_lowercase().contains(&q)
                || n.content.to_lowercase().contains(&q)
                || n.tags.iter().any(|t| t.to_lowercase().contains(&q))
        });
    }
    notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    notes
}

pub fn get(id: &str) -> Option<Note> {
    read_file().notes.into_iter().find(|n| n.id == id)
}

pub fn create(title: &str, content: &str, tags: Vec<String>) -> anyhow::Result<Note> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = read_file();
    let note = Note {
        id: new_id(),
        title: title.to_string(),
        content: content.to_string(),
        tags,
        created_at: now(),
        updated_at: now(),
    };
    f.notes.push(note.clone());
    write_file(&f)?;
    Ok(note)
}

/// Патч: меняются только переданные поля.
pub fn update(
    id: &str,
    title: Option<&str>,
    content: Option<&str>,
    tags: Option<Vec<String>>,
) -> anyhow::Result<Option<Note>> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = read_file();
    let Some(n) = f.notes.iter_mut().find(|n| n.id == id) else {
        return Ok(None);
    };
    if let Some(t) = title {
        n.title = t.to_string();
    }
    if let Some(c) = content {
        n.content = c.to_string();
    }
    if let Some(t) = tags {
        n.tags = t;
    }
    n.updated_at = now();
    let out = n.clone();
    write_file(&f)?;
    Ok(Some(out))
}

pub fn delete(id: &str) -> anyhow::Result<bool> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = read_file();
    let before = f.notes.len();
    f.notes.retain(|n| n.id != id);
    write_file(&f)?;
    Ok(f.notes.len() < before)
}

/// Диспетчер инструментов `note_*` (текст ответа модели).
pub fn exec_tool(name: &str, args: &serde_json::Value) -> anyhow::Result<String> {
    use serde_json::json;
    match name {
        "note_list" => {
            let q = args.get("query").and_then(|v| v.as_str());
            let notes = list(q);
            Ok(json!(notes).to_string())
        }
        "note_get" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("нет id"))?;
            get(id)
                .map(|n| json!(n).to_string())
                .ok_or_else(|| anyhow::anyhow!("заметка не найдена: {id}"))
        }
        "note_create" => {
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let tags = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let n = create(title, content, tags)?;
            Ok(json!({ "created": n.id }).to_string())
        }
        "note_update" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("нет id"))?;
            let title = args.get("title").and_then(|v| v.as_str());
            let content = args.get("content").and_then(|v| v.as_str());
            let tags = args.get("tags").and_then(|v| v.as_array()).map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            });
            update(id, title, content, tags)?
                .map(|n| json!({ "updated": n.id }).to_string())
                .ok_or_else(|| anyhow::anyhow!("заметка не найдена: {id}"))
        }
        "note_delete" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("нет id"))?;
            Ok(json!({ "deleted": delete(id)? }).to_string())
        }
        _ => Err(anyhow::anyhow!("неизвестный инструмент заметок: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("test-tmp")
            .join(tag);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn notes_crud_and_search() {
        let dir = tmp("notes_crud");
        init(&dir);
        let a = create("Идея A", "содержимое про бета", vec!["работа".into()]).unwrap();
        let b = create("Заметка B", "текст про альфа", vec![]).unwrap();
        assert_eq!(list(None).len(), 2);
        assert_eq!(list(Some("альфа")).len(), 1);
        assert_eq!(list(Some("бета")).len(), 1);
        assert_eq!(list(Some("работа")).len(), 1);
        // поиск без регистра
        assert_eq!(list(Some("АЛЬФА")).len(), 1);

        update(&a.id, Some("Идея A2"), None, None).unwrap().unwrap();
        assert_eq!(get(&a.id).unwrap().title, "Идея A2");
        assert!(delete(&b.id).unwrap());
        assert_eq!(list(None).len(), 1);
        assert!(!delete(&b.id).unwrap());
        std::fs::remove_dir_all(&dir).ok();
    }
}
