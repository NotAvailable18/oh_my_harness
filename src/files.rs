//! Обзор файлов проекта для правой панели: список с типами и чтение текстовых
//! файлов (текст для подсветки), картинки — через существующий read_image.

use anyhow::{anyhow, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const MAX_FILES: usize = 400;
pub const MAX_CHARS: usize = 12_000;

const SKIP: [&str; 14] = [
    "node_modules", "target", "dist", "build", "out", ".git", ".venv", "venv",
    "__pycache__", ".moh", "shots", "archive", "refs", "assets",
];

const TEXT_EXT: [&str; 16] = [
    "md", "rs", "ts", "tsx", "js", "jsx", "json", "css", "py", "toml", "yaml", "yml",
    "txt", "html", "sh", "ps1",
];

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileEntry {
    pub rel: String,
    pub size: u64,
    /// text | image | other
    pub kind: String,
}

pub fn kind_of(rel: &str) -> String {
    let ext = Path::new(rel).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if TEXT_EXT.contains(&ext.as_str()) {
        "text".into()
    } else if IMAGE_EXT.contains(&ext.as_str()) {
        "image".into()
    } else {
        "other".into()
    }
}

/// путь внутри проекта: наружу не выпускаем
pub fn resolve_inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let joined = root.join(rel);
    let clean = joined
        .components()
        .filter(|c| c.as_os_str() != "..")
        .collect::<PathBuf>();
    if !clean.starts_with(root) {
        return Err(anyhow!("файл вне папки проекта: {rel}"));
    }
    Ok(clean)
}

pub fn list(root: &Path, max: usize) -> Vec<FileEntry> {
    let mut out: Vec<FileEntry> = Vec::new();
    walk(root, root, &mut out, max);
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<FileEntry>, max: usize) {
    if out.len() >= max {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for e in entries.flatten() {
        if out.len() >= max {
            return;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && name != ".moh" {
            continue;
        }
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            walk(root, &path, out, max);
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or(name.clone());
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        let kind = kind_of(&rel);
        out.push(FileEntry {
            rel,
            size,
            kind,
        });
    }
}

/// Текстовый файл для просмотра: utf-8 с потерями, тронутый по количеству символов.
pub fn read_text(root: &Path, rel: &str, max_chars: usize) -> Result<(String, bool)> {
    let path = resolve_inside(root, rel)?;
    let bytes = std::fs::read(&path).map_err(|e| anyhow!("read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    let truncated = text.chars().count() > max_chars;
    let shown: String = text.chars().take(max_chars).collect();
    Ok((shown, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_recognises_text_and_images() {
        assert_eq!(kind_of("src/agent.rs"), "text");
        assert_eq!(kind_of("ui/src/styles.css"), "text");
        assert_eq!(kind_of("shots/a.png"), "image");
        assert_eq!(kind_of("run.bat"), "other");
    }

    #[test]
    fn reading_stays_inside_the_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(resolve_inside(root, "README.md").unwrap().starts_with(root));
        // ".." вычищается: наружу не выпускаем, путь остаётся внутри проекта
        let inside = resolve_inside(root, "../outside.md").unwrap();
        assert!(inside.starts_with(root), "{inside:?}");
        assert_eq!(inside, root.join("outside.md"));
    }

    #[test]
    fn list_skips_build_dirs_and_sorts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        // лимит завышен: в проекте бывают папки с сотнями файлов (refs/, gui/)
        let files = list(root, 4000);
        assert!(!files.is_empty(), "в проекте есть файлы");
        assert!(files.iter().any(|f| f.rel == "src/lib.rs"));
        assert!(!files.iter().any(|f| f.rel.starts_with("target/")), "target пропущен");
        assert!(!files.iter().any(|f| f.rel.starts_with("node_modules/")), "node_modules пропущен");
        let mut sorted = files.clone();
        sorted.sort_by(|a, b| a.rel.cmp(&b.rel));
        assert_eq!(sorted, files, "список отсортирован");
    }

    #[test]
    fn long_file_is_truncated_not_dropped() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (text, truncated) = read_text(root, "STATUS.md", 200).unwrap();
        assert_eq!(text.chars().count(), 200);
        assert!(truncated, "STATUS.md длиннее 200 символов");
    }
}
