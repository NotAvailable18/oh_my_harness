//! Что известно о проекте для панели «проект открыт, чат ещё не выбран»:
//! фрагмент README, стек, карта файлов, как запускать, скриншоты и уже
//! собранные `Project_Docs/`. Всё читается с диска, без обращений к модели;
//! «собрать информацию» — это обычный ход агента, который пишет в `Project_Docs/`.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Папка собранной документации проекта (создаёт её агент по команде GUI).
pub const DOCS_DIR: &str = "Project_Docs";

/// Раундов на сборку документации: прочитать README, карту файлов и пять файлов
/// записывается обычно за 15–20 раундов. Общий лимит хода (24) тут может кончиться
/// на середине, поэтому сборка просит минимум столько.
pub const DOCS_ROUNDS: usize = 30;

/// Куда агент пишет подсказку для себя в начале сборки документации.
pub const BUILD_PROMPT: &str = "Собери информацию о проекте и запиши её в папку Project_Docs (создай её, если её нет).\n\
Файлы: 01_obzor.md (о чём проект и зачем), 02_stek.md (языки, фреймворки, библиотеки — как понял по файлам), \
03_karta.md (структура: ключевые папки и файлы, что в них), 04_zapusk.md (как собирать, запускать, тестировать — точные команды), \
05_zametki.md (остальное: особенности, чего не хватает). \n\
Пиши по-русски, коротко и по делу, без воды. Сначала изучи проект (list_dir, read_file), потом запиши файлы write_file. \
В ответе перечисли созданные файлы.";

#[derive(Debug, Clone, Serialize)]
pub struct TreeItem {
    /** относительный путь от корня проекта */
    pub path: String,
    /** "dir" | "file" */
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocFile {
    pub name: String,
    /** начало файла, не весь текст */
    pub preview: String,
}

#[derive(Debug, Default, Serialize)]
pub struct ProjectInfo {
    pub path: String,
    pub readme: Option<String>,
    pub readme_name: String,
    pub stack: Vec<String>,
    pub tree: Vec<TreeItem>,
    pub run: Vec<String>,
    /** скриншоты проекта: temp/<имя>.png (рядом с exe) */
    pub screenshots: Vec<String>,
    pub docs: Vec<DocFile>,
    /** есть ли хотя бы README или собранная документация */
    pub has_any: bool,
}

const SKIP: [&str; 12] = [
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
];

pub fn docs_dir(root: &Path) -> PathBuf {
    root.join(DOCS_DIR)
}

fn head(text: &str, chars: usize) -> String {
    if text.len() <= chars {
        return text.to_string();
    }
    let cut = text
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|i| *i <= chars)
        .last()
        .unwrap_or(0);
    // режем по границе строки, чтобы не рвать Markdown-блок посередине
    let body = &text[..cut];
    match body.rfind('\n') {
        Some(n) if n > chars / 2 => body[..n].to_string(),
        _ => body.to_string(),
    }
}

/** Стек по маркерам файлов. Никакой магии: просто что лежит в корне. */
pub fn detect_stack(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    };
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();

    if let Some(pkg) = read("package.json") {
        push("Node/JS");
        if pkg.contains("\"typescript\"") || root.join("tsconfig.json").exists() {
            push("TypeScript");
        }
        if pkg.contains("\"react\"") {
            push("React");
        }
        if pkg.contains("vite") {
            push("Vite");
        }
        if pkg.contains("vitest") {
            push("Vitest");
        }
        if pkg.contains("@tauri-apps") {
            push("Tauri");
        }
    }
    if root.join("Cargo.toml").exists() || root.join("src-tauri").is_dir() {
        push("Rust");
    }
    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        push("Python");
    }
    if root.join("go.mod").exists() {
        push("Go");
    }
    if root.join("Makefile").exists() {
        push("Make");
    }
    if root.join("docker-compose.yml").exists() || root.join("Dockerfile").exists() {
        push("Docker");
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".csproj") || name.ends_with(".sln") {
                push("C#");
                break;
            }
        }
    }
    out
}

/** Карта проекта: два уровня глубины, мусорные папки пропущены. */
pub fn project_tree(root: &Path, limit: usize) -> Vec<TreeItem> {
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut files: Vec<TreeItem> = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || SKIP.contains(&name.as_str()) {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
            files.push(TreeItem { path: format!("{name}/"), kind: "dir".into() });
        } else {
            files.push(TreeItem { path: name, kind: "file".into() });
        }
    }
    files.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.path.cmp(&b.path)));
    for d in dirs {
        if out.len() >= limit {
            break;
        }
        let Ok(rd2) = std::fs::read_dir(&d) else { continue };
        let parent = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut count = 0;
        for e in rd2.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || SKIP.contains(&name.as_str()) {
                continue;
            }
            let kind = if e.path().is_dir() { "dir" } else { "file" };
            out.push(TreeItem { path: format!("{parent}/{name}{}", if kind == "dir" { "/" } else { "" }), kind: kind.into() });
            count += 1;
            if count >= 12 || out.len() >= limit {
                break;
            }
        }
    }
    out.extend(files);
    out.truncate(limit);
    out
}

fn push_unique(out: &mut Vec<String>, s: impl Into<String>) {
    let s: String = s.into();
    if !s.trim().is_empty() && !out.iter().any(|x| *x == s) {
        out.push(s);
    }
}

/** Как запускать: скрипты package.json + команды из README. */
pub fn run_hints(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(root.join("package.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(scripts) = v.get("scripts").and_then(|s| s.as_object()) {
                for k in scripts.keys() {
                    push_unique(&mut out, format!("npm run {k}"));
                }
            }
        }
    }
    if let Some(readme) = find_readme(root).and_then(|(_, text)| Some(text)) {
        for line in readme.lines() {
            let l = line.trim().trim_start_matches('$').trim();
            if ["npm ", "pnpm ", "yarn ", "cargo ", "python ", "pip ", "go run", "go build", "make ", "docker ", "uv ", "pytest"]
                .iter()
                .any(|p| l.starts_with(p))
            {
                push_unique(&mut out, l.split('`').next().unwrap_or(l).to_string());
            }
            if out.len() >= 12 {
                break;
            }
        }
    }
    if root.join("Cargo.toml").exists() {
        push_unique(&mut out, "cargo build");
        push_unique(&mut out, "cargo test");
    }
    out.truncate(12);
    out
}

pub fn find_readme(root: &Path) -> Option<(String, String)> {
    for name in ["README.md", "readme.md", "README.rst", "README.txt", "README"] {
        let p = root.join(name);
        if let Ok(text) = std::fs::read_to_string(&p) {
            return Some((name.to_string(), text));
        }
    }
    None
}

pub fn read_docs(root: &Path) -> Vec<DocFile> {
    let dir = docs_dir(root);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<DocFile> = rd
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("md"))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            DocFile { name, preview: head(&text, 900) }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/** Собирает всё: для команды shell `project_info`. `temp` — папка temp проекта. */
pub fn collect(root: &Path, temp: &Path) -> ProjectInfo {
    let readme = find_readme(root).map(|(name, text)| {
        let trimmed = head(&text, 2600);
        (name, trimmed)
    });
    let screenshots: Vec<String> = std::fs::read_dir(temp)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("png"))
                .map(|e| format!("temp/{}", e.file_name().to_string_lossy()))
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    let docs = read_docs(root);
    let info = ProjectInfo {
        path: root.display().to_string(),
        readme: readme.as_ref().map(|(_, t)| t.clone()),
        readme_name: readme.map(|(n, _)| n).unwrap_or_default(),
        stack: detect_stack(root),
        tree: project_tree(root, 70),
        run: run_hints(root),
        screenshots,
        docs,
        has_any: false,
    };
    let has_any = info.readme.is_some() || !info.docs.is_empty();
    ProjectInfo { has_any, ..info }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("test-tmp")
            .join(tag);
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn collects_readme_stack_tree_and_run() {
        let root = tmp("pi_full");
        fs::write(root.join("README.md"), "# Moh\n\nЗапуск:\n\n```\nnpm run dev\ncargo test\n```\n").unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"react":"19","vite":"6"},"scripts":{"dev":"vite","build":"vite build"}}"#,
        )
        .unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"harness\"\n").unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "pub mod x;").unwrap();
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        let temp = tmp("pi_temp");
        fs::write(temp.join("shot.png"), b"png").unwrap();

        let info = collect(&root, &temp);
        assert!(info.has_any);
        assert_eq!(info.readme_name, "README.md");
        assert!(info.readme.as_deref().unwrap().contains("npm run dev"));
        assert!(info.stack.contains(&"Rust".to_string()));
        assert!(info.stack.contains(&"React".to_string()));
        assert!(info.tree.iter().any(|t| t.path == "src/lib.rs"));
        assert!(!info.tree.iter().any(|t| t.path.contains("node_modules")), "мусор не в карте");
        assert!(info.run.iter().any(|r| r == "npm run dev"));
        assert_eq!(info.screenshots, vec!["temp/shot.png".to_string()]);
        assert!(info.docs.is_empty());
    }

    #[test]
    fn empty_project_has_nothing_and_docs_are_read() {
        let root = tmp("pi_empty");
        let temp = tmp("pi_empty_temp");
        let info = collect(&root, &temp);
        assert!(!info.has_any, "пустой проект → кнопка «собрать»");

        fs::create_dir_all(docs_dir(&root)).unwrap();
        fs::write(docs_dir(&root).join("01_obzor.md"), "# Обзор\n\nтут много текста\n").unwrap();
        let with_docs = collect(&root, &temp);
        assert!(with_docs.has_any);
        assert_eq!(with_docs.docs.len(), 1);
        assert!(with_docs.docs[0].preview.contains("Обзор"));
    }
}
