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

/// Подсказка агента при команде «собрать информацию о проекте»: сначала проверка
/// уже собранного `Project_Docs/` и карты в `harness.md`, выборочное чтение
/// источников команд вместо перечитывания всего проекта.
pub const BUILD_PROMPT: &str = r#"Твоя задача — поддерживать документацию проекта в актуальном состоянии и вести карту документов в harness.md.

1. Сначала проверь:
   - Существует ли папка Project_Docs/ и какие файлы в ней уже есть.
   - Есть ли в harness.md раздел «Документация проекта» (его пишет система,
     см. пункт 5 — руки в harness.md не кладём).

2. Если Project_Docs/ уже содержит все пять файлов (01_obzor.md, 02_stek.md, 03_karta.md, 04_zapusk.md, 05_zametki.md):
   - Не перечитывай весь проект заново.
   - Проверь только файлы-источники команд (package.json / Cargo.toml / Makefile / README / CI-конфиги), чтобы убедиться, что 04_zapusk.md актуален.
   - harness.md руками не трогай: карту «Документация проекта» перепишет система
     сама после сборки (пункт 5).

3. Если каких-то файлов нет — создай их, читая проект выборочно:
   - 01_obzor.md — о чём проект, какие задачи решает, кто пользователи.
   - 02_stek.md — языки, фреймворки, ключевые зависимости и их версии.
   - 03_karta.md — структура папок, назначение ключевых файлов.
   - 04_zapusk.md — ОБЯЗАТЕЛЬНО включи разделы:
       ## Сборка
       (команда сборки: cargo build / npm run build / make и т.п.)
       ## Запуск
       (как запустить локально, какие переменные окружения нужны, см. .env.example)
       ## Тестирование
       (как прогнать тесты, линтеры, форматтеры)
       ## Версии окружения
       (версия языка/рантайма из rust-toolchain.toml, .nvmrc, .python-version и т.п.)
       ## CI
       (что делает CI, какой файл конфигурации)
   - 05_zametki.md — особенности, ограничения, TODO.

4. Источники команд ищи в первую очередь в:
   package.json (scripts), Cargo.toml, Makefile, justfile, Taskfile.yml,
   pyproject.toml, go.mod, README.md, .github/workflows/, .gitlab-ci.yml,
   Dockerfile, docker-compose.yml, .env.example.
   Не читай весь проект ради этого — открывай только эти файлы.

5. Разделы harness.md «Документация проекта» и «Быстрый справочник команд» пишет
   сама система после сборки документации — не правь harness.md руками. Карта
   отражает файлы, реально лежащие в Project_Docs/: агент по ней всегда знает,
   что где лежит. Карта устарела? Обнови файлы Project_Docs/ — систему перепишет.

6. Пиши по-русски, коротко и по делу. В ответе перечисли, какие файлы были созданы или обновлены.

Формат `04_zapusk.md` уже задан пунктом 3 (обязательные разделы) и картой в
harness.md; держи в файле bash-блоки с точными командами и ссылки на источники."#;

/// Эталонный формат `04_zapusk.md` в коде: требования, установка зависимостей и
/// обязательные разделы Сборка / Запуск / Тестирование / CI. В промпт не
/// прикладывается: формат агент берёт из пункта 3 BUILD_PROMPT и карты в
/// harness.md (она читается каждый ход); константа — источник истины и база
/// для проверки формата тестами.
pub const ZAPUSK_TEMPLATE: &str = r#"# Запуск проекта

## Требования
- Язык/рантайм и версия (например, Rust 1.78 из rust-toolchain.toml)
- Системные зависимости (если есть)

## Установка зависимостей
```bash
<команда>
```

## Сборка
```bash
<команда>
```

## Запуск
```bash
<команда>
```
Переменные окружения: см. `.env.example`. Обязательные: <список>.

## Тестирование
```bash
# unit
<команда>
# линтер
<команда>
# форматтер
<команда>
```

## Версии окружения
- Rust: <версия> (rust-toolchain.toml)
- Node: <версия> (.nvmrc / engines в package.json)
- Прочее: <рантаймы> (.python-version и т.п.)

## CI
Файл: `.github/workflows/<name>.yml`. Что делает: <кратко>.
"#;

/// Обновляет раздел "Документация проекта" в harness.md, не затирая остальной
/// контент файла. карту пишет САМА система (после сборки доков), а не агент:
/// список файлов берётся из реального содержимого `Project_Docs/`, поэтому
/// агент всегда знает, что уже есть, а чего ещё нет.
pub fn update_harness_docs_map(harness_path: &Path) -> std::io::Result<()> {
    let root = harness_path.parent().unwrap_or(Path::new("."));
    let docs = docs_dir(root);
    let described = [
        ("01_obzor.md", "обзор: о чём проект, задачи, пользователи"),
        (
            "02_stek.md",
            "стек: языки, фреймворки, зависимости и версии",
        ),
        (
            "03_karta.md",
            "карта: структура папок, назначение ключевых файлов",
        ),
        (
            "04_zapusk.md",
            "сборка, запуск, тестирование, версии окружения, CI",
        ),
        ("05_zametki.md", "заметки: особенности, ограничения, TODO"),
    ];
    let mut lines = String::new();
    let mut missing: Vec<String> = Vec::new();
    for (name, desc) in described {
        if docs.join(name).exists() {
            lines.push_str(&format!("- `Project_Docs/{name}` — {desc}.\n"));
        } else {
            missing.push(name.to_string());
        }
    }
    if !missing.is_empty() {
        let list = missing
            .iter()
            .map(|m| format!("`{m}`"))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push_str(&format!(
            "- ещё не созданы: {list} — агент создаст их при сборке документации.\n"
        ));
    }
    let map = format!(
        "\n## Документация проекта\n{lines}\n## Быстрый справочник команд\n\
         - Сборка: см. `Project_Docs/04_zapusk.md#сборка`\n\
         - Запуск: см. `Project_Docs/04_zapusk.md#запуск`\n\
         - Тесты: см. `Project_Docs/04_zapusk.md#тестирование`\n\
         - Переменные окружения: `.env.example` + `Project_Docs/04_zapusk.md#запуск`\n"
    );

    let existing = std::fs::read_to_string(harness_path).unwrap_or_default();

    // Удаляем старый блок, если он есть (от "## Документация проекта" до конца файла
    // — упрощённо до конца; карта всегда последние секции harness.md).
    let cleaned = match existing.find("## Документация проекта") {
        Some(idx) => existing[..idx].trim_end().to_string(),
        None => existing.trim_end().to_string(),
    };

    let new_content = format!("{}\n{}\n", cleaned, map);
    std::fs::write(harness_path, new_content)
}

/// Источники команд для доков: отпечатки хешей позволяют повторной сборке
/// документации не перечитывать их, если они не менялись.
pub const FINGERPRINT_SOURCES: [&str; 3] = ["Cargo.toml", "package.json", "Makefile"];

/// Короткий хеш содержимого файла (std DefaultHasher — детерминирован между
/// запусками процесса); отсутствующий файл — хеш от пустоты.
pub fn source_fingerprint(root: &Path, name: &str) -> String {
    let bytes = std::fs::read(root.join(name)).unwrap_or_default();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    use std::hash::Hasher;
    h.write(&bytes);
    format!("{:016x}", h.finish())
}

/// Секция «Отпечатки источников» для harness.md: какие источники и с каким хешем.
fn fingerprints_section(root: &Path) -> String {
    let mut s = String::from("## Отпечатки источников\n");
    for name in FINGERPRINT_SOURCES {
        if root.join(name).exists() {
            s.push_str(&format!("- `{name}`: {}\n", source_fingerprint(root, name)));
        }
    }
    s.push('\n');
    s
}

/// Обновляет секцию «Отпечатки источников» в harness.md. Ставится ПЕРЕД картой
/// документов (если она есть), остальной контент не трогает.
pub fn update_source_fingerprints(harness_path: &Path) -> std::io::Result<()> {
    let root = harness_path.parent().unwrap_or(Path::new("."));
    let section = fingerprints_section(root);
    let existing = std::fs::read_to_string(harness_path).unwrap_or_default();
    // старый блок: от своего заголовка до карты документов или конца файла
    let (prefix, suffix) = match (
        existing.find("## Отпечатки источников"),
        existing.find("## Документация проекта"),
    ) {
        (Some(s), Some(e)) if e > s => (existing[..s].to_string(), existing[e..].to_string()),
        (Some(s), None) => (existing[..s].to_string(), String::new()),
        _ => (existing.clone(), String::new()),
    };
    let prefix = prefix.trim_end();
    let new = if prefix.is_empty() {
        format!("{section}{suffix}")
    } else {
        format!("{prefix}\n\n{section}{suffix}")
    };
    std::fs::write(harness_path, new)
}

/// Сравнение сохранённых в harness.md отпечатков с текущими на диске:
/// Some(true) — все совпали (повторной сборке источники не перечитывать);
/// Some(false) — что-то изменилось; None — секции в harness.md нет.
pub fn sources_fingerprint_status(root: &Path, harness_path: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(harness_path).ok()?;
    let start = text.find("## Отпечатки источников")?;
    let end = text.find("## Документация проекта").unwrap_or(text.len());
    let saved: Vec<(&str, &str)> = text[start..end]
        .lines()
        .filter_map(|l| {
            let l = l.strip_prefix("- `")?;
            let (name, rest) = l.split_once('`')?;
            let hash = rest.trim().strip_prefix(": ")?;
            Some((name, hash))
        })
        .collect();
    if saved.is_empty() {
        return None;
    }
    Some(
        saved.iter().all(|(name, hash)| {
            !root.join(name).exists() || source_fingerprint(root, name) == *hash
        }),
    )
}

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

/// Папки, которые обходят list_dir/search/карта файла не трогают.
pub const SKIP: [&str; 12] = [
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
            files.push(TreeItem {
                path: format!("{name}/"),
                kind: "dir".into(),
            });
        } else {
            files.push(TreeItem {
                path: name,
                kind: "file".into(),
            });
        }
    }
    files.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.path.cmp(&b.path)));
    for d in dirs {
        if out.len() >= limit {
            break;
        }
        let Ok(rd2) = std::fs::read_dir(&d) else {
            continue;
        };
        let parent = d
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut count = 0;
        for e in rd2.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || SKIP.contains(&name.as_str()) {
                continue;
            }
            let kind = if e.path().is_dir() { "dir" } else { "file" };
            out.push(TreeItem {
                path: format!("{parent}/{name}{}", if kind == "dir" { "/" } else { "" }),
                kind: kind.into(),
            });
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
    if !s.trim().is_empty() && !out.contains(&s) {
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
    if let Some(readme) = find_readme(root).map(|(_, text)| text) {
        for line in readme.lines() {
            let l = line.trim().trim_start_matches('$').trim();
            if [
                "npm ", "pnpm ", "yarn ", "cargo ", "python ", "pip ", "go run", "go build",
                "make ", "docker ", "uv ", "pytest",
            ]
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
    for name in [
        "README.md",
        "readme.md",
        "README.rst",
        "README.txt",
        "README",
    ] {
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
            DocFile {
                name,
                preview: head(&text, 900),
            }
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
        fs::write(
            root.join("README.md"),
            "# Moh\n\nЗапуск:\n\n```\nnpm run dev\ncargo test\n```\n",
        )
        .unwrap();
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
        assert!(
            !info.tree.iter().any(|t| t.path.contains("node_modules")),
            "мусор не в карте"
        );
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
        fs::write(
            docs_dir(&root).join("01_obzor.md"),
            "# Обзор\n\nтут много текста\n",
        )
        .unwrap();
        let with_docs = collect(&root, &temp);
        assert!(with_docs.has_any);
        assert_eq!(with_docs.docs.len(), 1);
        assert!(with_docs.docs[0].preview.contains("Обзор"));
    }

    #[test]
    fn harness_docs_map_is_appended_without_overwrite() {
        let root = tmp("pi_hmap");
        let harness = root.join("harness.md");
        fs::write(
            &harness,
            "# harness.md — задача проекта\n\n## Что должно быть\n\n1. Пункт\n\n## Документация проекта\n- старый блок\n",
        )
        .unwrap();
        update_harness_docs_map(&harness).unwrap();
        let text = fs::read_to_string(&harness).unwrap();
        assert!(
            text.starts_with("# harness.md — задача проекта"),
            "шапка цела"
        );
        assert!(text.contains("## Что должно быть"), "середина цела");
        assert!(!text.contains("старый блок"), "старая карта удалена");
        assert!(
            text.contains("## Документация проекта"),
            "новая карта на месте"
        );
        assert!(text.contains("## Быстрый справочник команд"));
        assert!(text.contains("04_zapusk.md#сборка"), "якоря на месте");
        // Project_Docs пуст: карта честно пишет, каких файлов ещё нет
        assert!(text.contains("ещё не созданы"), "нет файлов — помечены");
        assert!(
            text.contains("`01_obzor.md`"),
            "имена отсутствующих перечислены"
        );
        // повторный вызов идемпотентен: карта не дублируется
        update_harness_docs_map(&harness).unwrap();
        let twice = fs::read_to_string(&harness).unwrap();
        assert_eq!(twice.matches("## Документация проекта").count(), 1);
    }

    #[test]
    fn harness_docs_map_lists_real_files_only() {
        let root = tmp("pi_hmap_real");
        let harness = root.join("harness.md");
        fs::create_dir_all(docs_dir(&root)).unwrap();
        fs::write(docs_dir(&root).join("01_obzor.md"), "# обзор\n").unwrap();
        fs::write(docs_dir(&root).join("04_zapusk.md"), "# запуск\n").unwrap();
        update_harness_docs_map(&harness).unwrap();
        let text = fs::read_to_string(&harness).unwrap();
        assert!(
            text.contains("- `Project_Docs/01_obzor.md` — обзор"),
            "существующий — строкой"
        );
        assert!(
            text.contains("- `Project_Docs/04_zapusk.md` — сборка"),
            "существующий — строкой"
        );
        assert_eq!(
            text.matches("- `Project_Docs/").count(),
            2,
            "только реальные файлы"
        );
        assert!(text.contains("`02_stek.md`"), "отсутствующие — в списке");
    }

    #[test]
    fn zapusk_template_has_required_sections() {
        for section in [
            "## Требования",
            "## Сборка",
            "## Запуск",
            "## Тестирование",
            "## Версии окружения",
            "## CI",
        ] {
            assert!(
                ZAPUSK_TEMPLATE.contains(section),
                "в шаблоне нет раздела {section}"
            );
        }
        assert!(
            ZAPUSK_TEMPLATE.contains("```bash"),
            "команды — bash-блоками"
        );
    }

    #[test]
    fn harness_docs_map_creates_file_when_missing() {
        let root = tmp("pi_hmap_new");
        let harness = root.join("harness.md");
        update_harness_docs_map(&harness).unwrap();
        let text = fs::read_to_string(&harness).unwrap();
        assert!(text.contains("## Документация проекта"));
        assert!(text.contains("## Быстрый справочник команд"));
    }

    #[test]
    fn fingerprints_saved_and_compared() {
        let root = tmp("pi_fp");
        let harness = root.join("harness.md");
        fs::write(root.join("Cargo.toml"), "[package]\n").unwrap();
        assert_eq!(
            sources_fingerprint_status(&root, &harness),
            None,
            "нет секции — нет вердикта"
        );
        update_source_fingerprints(&harness).unwrap();
        assert_eq!(
            sources_fingerprint_status(&root, &harness),
            Some(true),
            "хеш совпал"
        );
        let text = fs::read_to_string(&harness).unwrap();
        assert!(text.contains("## Отпечатки источников"));
        fs::write(root.join("Cargo.toml"), "[package]\nchanged\n").unwrap();
        assert_eq!(
            sources_fingerprint_status(&root, &harness),
            Some(false),
            "файл изменился — вердикт «перечитать»"
        );
        update_source_fingerprints(&harness).unwrap();
        assert_eq!(sources_fingerprint_status(&root, &harness), Some(true));
        assert_eq!(
            fs::read_to_string(&harness)
                .unwrap()
                .matches("## Отпечатки источников")
                .count(),
            1,
            "секция не дублируется"
        );
    }
}
