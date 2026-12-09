//! Обзор файлов проекта для правой панели: дерево (папки, затем файлы по типу),
//! чтение текстовых файлов (текст для подсветки), картинки — через существующий read_image.

use anyhow::{anyhow, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const MAX_FILES: usize = 400;
pub const MAX_CHARS: usize = 12_000;

const SKIP: [&str; 14] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".git",
    ".venv",
    "venv",
    "__pycache__",
    ".moh",
    "shots",
    "archive",
    "refs",
    "assets",
];

const TEXT_EXT: [&str; 16] = [
    "md", "rs", "ts", "tsx", "js", "jsx", "json", "css", "py", "toml", "yaml", "yml", "txt",
    "html", "sh", "ps1",
];

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileEntry {
    pub rel: String,
    pub size: u64,
    /// dir | text | image | other
    pub kind: String,
}

pub fn kind_of(rel: &str) -> String {
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if TEXT_EXT.contains(&ext.as_str()) {
        "text".into()
    } else if IMAGE_EXT.contains(&ext.as_str()) {
        "image".into()
    } else {
        "other".into()
    }
}

/// Порядок обхода панели: сначала папки, затем файлы по типу (текст, картинка, прочее),
/// внутри группы — по имени. Без этого список был плоским и строки разных типов
/// шли вперемешку, что выглядело как «сортировка не по типу».
fn rank(kind: &str) -> u8 {
    match kind {
        "dir" => 0,
        "text" => 1,
        "image" => 2,
        _ => 3,
    }
}

/// имя файла/папки по относительному пути — по нему сортируем внутри группы
pub fn name_of(rel: &str) -> String {
    Path::new(rel)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| rel.to_lowercase())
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
    out
}

struct Node {
    name: String,
    rel: String,
    size: u64,
    kind: String,
    is_dir: bool,
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<FileEntry>, max: usize) {
    if out.len() >= max {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut nodes: Vec<Node> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && name != ".moh" {
            continue;
        }
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        let path = e.path();
        let is_dir = path.is_dir();
        let rel = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or(name.clone());
        let size = if is_dir {
            0
        } else {
            e.metadata().map(|m| m.len()).unwrap_or(0)
        };
        let kind = if is_dir { "dir".into() } else { kind_of(&rel) };
        nodes.push(Node {
            name,
            rel,
            size,
            kind,
            is_dir,
        });
        if out.len() >= max {
            break;
        }
    }
    // сортировка по типу, затем по имени; обход в этом порядке даёт дерево
    nodes.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    for n in nodes {
        if out.len() >= max {
            return;
        }
        out.push(FileEntry {
            rel: n.rel.clone(),
            size: n.size,
            kind: n.kind.clone(),
        });
        if n.is_dir {
            walk(root, &root.join(&n.rel), out, max);
        }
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
    fn list_skips_build_dirs_and_sorts_by_type() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        // лимит завышен: в проекте бывают папки с сотнями файлов (refs/, gui/)
        let files = list(root, 4000);
        assert!(!files.is_empty(), "в проекте есть файлы");
        assert!(files.iter().any(|f| f.rel == "src/lib.rs"));
        assert!(
            !files.iter().any(|f| f.rel.starts_with("target/")),
            "target пропущен"
        );
        assert!(
            !files.iter().any(|f| f.rel.starts_with("node_modules/")),
            "node_modules пропущен"
        );

        // папки в списке есть — без них дерево не построить
        assert!(files.iter().any(|f| f.kind == "dir"), "папки в списке");

        // на каждом уровне папки идут раньше файлов: проверяем корень
        let root_level: Vec<&FileEntry> = files.iter().filter(|f| !f.rel.contains('/')).collect();
        let first_file = root_level.iter().position(|f| f.kind != "dir");
        let last_dir = root_level.iter().rposition(|f| f.kind == "dir");
        if let (Some(f), Some(d)) = (first_file, last_dir) {
            assert!(d < f, "папки раньше файлов: {root_level:?}");
        }

        // внутри одной группы порядок по имени не убывает
        let texts: Vec<&FileEntry> = root_level
            .iter()
            .filter(|f| rank(&f.kind) == 1)
            .map(|f| *f)
            .collect();
        for w in texts.windows(2) {
            assert!(
                name_of(&w[0].rel) <= name_of(&w[1].rel),
                "файлы по имени: {texts:?}"
            );
        }
    }

    #[test]
    fn rank_puts_dirs_before_types() {
        assert!(rank("dir") < rank("text"));
        assert!(rank("text") < rank("image"));
        assert!(rank("image") < rank("other"));
    }

    #[test]
    fn long_file_is_truncated_not_dropped() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (text, truncated) = read_text(root, "STATUS.md", 200).unwrap();
        assert_eq!(text.chars().count(), 200);
        assert!(truncated, "STATUS.md длиннее 200 символов");
    }
}
