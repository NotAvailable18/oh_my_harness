//! Индекс файлов рабочего проекта для `@`-автодополнения в поле ввода.
//! Вся логика живёт в Rust: фронтенд не трогает файловую систему и только
//! вызывает `search(query, limit)` через Tauri-команду `files_search`.
//!
//! Индекс — это список относительных путей (через `/` на всех платформах)
//! от корня workspace с пересечением-подпоследовательностью (fuzzy), а не
//! `startsWith`: запрос `@ses` находит `src/session.rs`.
//!
//! Пересборка ограничена: глубина обхода ≤ [`MAX_DEPTH`], размер индекса
//! ≤ [`MAX_FILES`] (при превышении — предупреждение в лог и обрезанный индекс).
//! Каталог-мусор (target/node_modules/.git/...) и бинарники не индексируются.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Каталоги, которые никогда не индексируются (сравнение по имени папки).
pub const IGNORE_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    "dist",
    "build",
    "__pycache__",
    ".venv",
];

/// Относительные пути от корня, игнорируемые целиком (по префиксу).
pub const IGNORE_REL_PREFIXES: &[&str] = &[".moh/gui", ".moh/archive"];

/// Расширения файлов, которые не индексируются (бинарники и архивы).
/// `*.lock` покрывается расширением `lock`; `pnpm-lock.yaml` — отдельной строкой.
pub const IGNORE_EXTS: &[&str] = &[
    "exe", "dll", "pdb", "o", "obj", "wasm", "zip", "7z", "rar", "gz", "tar", "png", "jpg", "jpeg",
    "gif", "bmp", "ico", "webp", "pdf", "mp4", "mov", "mp3", "wav", "woff", "woff2", "ttf", "lock",
];

/// Имена файлов-локеров без расширения (например `pnpm-lock.yaml` отсечён ниже).
const IGNORE_FILE_SUFFIXES: &[&str] = &["-lock.yaml", "-lock.json5"];

/// Максимальная глубина обхода от корня (уровень вложенности папок).
pub const MAX_DEPTH: usize = 12;

/// Максимальный размер индекса: при превышении обход прекращается.
pub const MAX_FILES: usize = 50_000;

/// Результат поиска: относительный путь (`src/session.rs`), оценка и тип.
#[derive(Clone, Serialize)]
pub struct FileHit {
    /// относительный путь от корня workspace, через `/` на всех платформах
    pub path: String,
    /// оценка совпадения (пустой запрос — 0); больше = лучше
    pub score: i32,
    /// каталог (в индексе хранятся и папки — удобно для навигации)
    pub is_dir: bool,
}

/// Индекс файлов одного workspace: корень + отсортированный список
/// (относительный путь, is_dir). Пересборка заменяет индекс целиком.
pub struct FileIndex {
    root: PathBuf,
    // spec-структура: `RwLock<Vec<...>>`; вместо чистого `Vec<PathBuf>` —
    // пары (путь, is_dir), иначе `FileHit.is_dir` пришлось бы вычислять
    // обходом ФС при каждом поиске.
    entries: std::sync::RwLock<Vec<(PathBuf, bool)>>,
}

impl FileIndex {
    /// Строит индекс от корня `root`: обход в глубину с лимитами [`MAX_DEPTH`]
    /// и [`MAX_FILES`], пропуск ignore-каталогов, бинарников и ссылок.
    /// Ошибки отдельных папок/файлов не ломают обход.
    pub fn rebuild(root: &Path) -> Result<Self, String> {
        if !root.is_dir() {
            return Err(format!("корень workspace не найден: {}", root.display()));
        }
        let entries = build_entries(root, MAX_DEPTH, MAX_FILES);
        Ok(Self {
            root: root.to_path_buf(),
            entries: std::sync::RwLock::new(entries),
        })
    }

    /// Корень индекса (для отладки/тестов).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Поиск подпоследовательностью: пустой запрос → первые `limit` путей
    /// по алфавиту; иначе ранжируем совпадения и режем по `limit`.
    pub fn search(&self, query: &str, limit: usize) -> Vec<FileHit> {
        let guard = match self.entries.read() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        let q = query.trim();
        if q.is_empty() {
            return guard
                .iter()
                .take(limit)
                .map(|(p, is_dir)| FileHit {
                    path: to_slash(p),
                    score: 0,
                    is_dir: *is_dir,
                })
                .collect();
        }
        let q_lower = q.to_lowercase();
        let mut hits: Vec<(i32, String, bool)> = Vec::new();
        for (p, is_dir) in guard.iter() {
            let path_s = to_slash(p);
            if let Some(score) = fuzzy_score(&path_s.to_lowercase(), &q_lower) {
                hits.push((score, path_s, *is_dir));
            }
        }
        // по убыванию оценки, при равенстве — по алфавиту (стабильно, Foo/foo)
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        hits.truncate(limit);
        hits.into_iter()
            .map(|(score, path, is_dir)| FileHit {
                path,
                score,
                is_dir,
            })
            .collect()
    }
}

/// Относительный путь через `/` на всех платформах.
fn to_slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn is_ignored_dir_name(name: &str) -> bool {
    IGNORE_DIRS.contains(&name)
}

fn is_ignored_file(rel: &Path, name: &str) -> bool {
    // игнор по относительному префиксу (`.moh/gui`, `.moh/archive`)
    let rel_s = to_slash(rel);
    if IGNORE_REL_PREFIXES.iter().any(|pfx| rel_s.starts_with(pfx)) {
        return true;
    }
    // `*.lock` и локеры пакетных менеджеров
    if let Some(ext) = rel.extension().and_then(|e| e.to_str()) {
        if IGNORE_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
            return true;
        }
    }
    let lower = name.to_ascii_lowercase();
    IGNORE_FILE_SUFFIXES.iter().any(|sfx| lower.ends_with(sfx))
}

/// Обход с лимитами; вынесен из `rebuild`, чтобы тесты могли задать
/// маленькие лимиты без создания 50 тысяч файлов.
fn build_entries(root: &Path, max_depth: usize, max_files: usize) -> Vec<(PathBuf, bool)> {
    let mut out: Vec<(PathBuf, bool)> = Vec::with_capacity(1024);
    let mut truncated = false;

    // рекурсивный обход: состояние (путь, глубина, лимиты, аккумулятор) не укладывается в 7 аргументов
    #[allow(clippy::too_many_arguments)]
    fn walk(
        dir: &Path,
        rel: &Path,
        depth: usize,
        root: &Path,
        max_depth: usize,
        max_files: usize,
        out: &mut Vec<(PathBuf, bool)>,
        truncated: &mut bool,
    ) {
        if *truncated || depth > max_depth {
            return;
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(_) => return, // недоступную папку просто пропускаем
        };
        for entry in rd.flatten() {
            if *truncated {
                return;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            // ссылки пропускаем: во избежание циклов и висящих сетевых путей
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let rel_child = rel.join(&name);
            if file_type.is_dir() {
                if is_ignored_dir_name(&name) {
                    continue;
                }
                // каталоги тоже в индексе (is_dir=true), но ignore-префиксы режем
                if IGNORE_REL_PREFIXES
                    .iter()
                    .any(|pfx| to_slash(&rel_child).starts_with(pfx))
                {
                    continue;
                }
                out.push((rel_child.clone(), true));
                let abs = root.join(&rel_child);
                walk(
                    &abs,
                    &rel_child,
                    depth + 1,
                    root,
                    max_depth,
                    max_files,
                    out,
                    truncated,
                );
            } else if file_type.is_file() {
                if is_ignored_file(&rel_child, &name) {
                    continue;
                }
                if out.len() >= max_files {
                    *truncated = true;
                    return;
                }
                out.push((rel_child, false));
            }
        }
    }

    walk(
        root,
        Path::new(""),
        1,
        root,
        max_depth,
        max_files,
        &mut out,
        &mut truncated,
    );
    if truncated {
        eprintln!(
            "[fileindex] индекс обрезан на {} файлах (лимит {}) — результат неполный",
            MAX_FILES, max_files
        );
    }
    out.sort();
    out
}

/// Оценка совпадения подпоследовательностью: `q` должна быть подпоследовательностью
/// `path` (без учёта регистра). Возвращает `None`, если совпадения нет.
///
/// Эвристики (без внешних крейтов):
/// - бонус за границу слова в пути: `/`, `_`, `-`, `.` перед совпавшим символом;
/// - бонус за camelCase-переход (`lower`→`Upper`);
/// - бонус за совпадение с начала строки и за короткие пути;
/// - штраф за разрывы между совпавшими символами.
pub fn fuzzy_score(path_lower: &str, q_lower: &str) -> Option<i32> {
    if q_lower.is_empty() {
        return Some(0);
    }
    let b: Vec<char> = path_lower.chars().collect();
    let qc: Vec<char> = q_lower.chars().collect();
    let mut score = 0i32;
    let mut at = 0usize; // курсор по пути
    let mut last = Option::<usize>::None;
    for &c in &qc {
        let mut found = None;
        while at < b.len() {
            if b[at].eq_ignore_ascii_case(&c) {
                found = Some(at);
                break;
            }
            at += 1;
        }
        let pos = found?;
        if pos > 0 {
            let prev = b[pos - 1];
            if matches!(prev, '/' | '_' | '-' | '.') {
                score += 6; // граница слова
            } else if prev.is_lowercase() && b[pos].is_uppercase() {
                score += 4; // camelCase
            }
        } else {
            score += 4; // совпадение с самого начала
        }
        if let Some(lp) = last {
            let gap = pos.saturating_sub(lp + 1);
            if gap > 0 {
                score -= gap.min(10) as i32; // штраф за разрыв
            }
        }
        score += 2; // база за каждый совпавший символ
        last = Some(pos);
        at = pos + 1;
    }
    // короткие пути предпочтительнее длинных: плотность совпадений выше
    score += (40 - (b.len() as i32).min(40)) / 4;
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        // пишем в target/ проекта: глобальный temp в песочнице закрыт
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let p = Path::new(&dir)
            .join("target")
            .join("tmp")
            .join(format!("moh_files_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }

    #[test]
    fn rebuild_extracts_ignore_dirs_and_bins() {
        let r = tmp("ignore");
        touch(&r, "src/session.rs");
        touch(&r, "src/main.py");
        touch(&r, "target/debug/app.exe");
        touch(&r, "node_modules/pkg/index.js");
        touch(&r, ".git/config");
        touch(&r, "dist/bundle.js");
        touch(&r, "Cargo.lock");
        touch(&r, "ui/src/logo.png");
        touch(&r, ".moh/gui/settings.json");
        touch(&r, ".moh/archive/old.md");
        let idx = FileIndex::rebuild(&r).unwrap();
        let hits = idx.search("", 100);
        let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
        assert!(
            paths.contains(&"src/session.rs"),
            "исходники индексируются: {paths:?}"
        );
        assert!(paths.contains(&"src/main.py"));
        assert!(
            !paths.iter().any(|p| p.starts_with("target/")),
            "target исключён"
        );
        assert!(
            !paths.iter().any(|p| p.starts_with("node_modules/")),
            "node_modules исключён"
        );
        assert!(
            !paths.iter().any(|p| p.starts_with(".git/")),
            ".git исключён"
        );
        assert!(
            !paths.iter().any(|p| p.starts_with("dist/")),
            "dist исключён"
        );
        assert!(!paths.contains(&"Cargo.lock"), "*.lock исключён");
        assert!(
            !paths.iter().any(|p| p.ends_with(".png")),
            "бинарники исключены"
        );
        assert!(
            !paths.iter().any(|p| p.starts_with(".moh/")),
            ".moh не индексируется"
        );
    }

    #[test]
    fn at_ses_finds_src_session_rs() {
        // ключевой сценарий DoD: @ses находит src/session.rs (не startsWith)
        let r = tmp("fuzzy");
        touch(&r, "src/session.rs");
        touch(&r, "src/session_store.rs");
        touch(&r, "docs/guide.md");
        let idx = FileIndex::rebuild(&r).unwrap();
        let hits = idx.search("ses", 30);
        let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
        assert!(paths.contains(&"src/session.rs"), "ses → {paths:?}");
        assert!(paths.contains(&"src/session_store.rs"));
        assert!(!paths.contains(&"docs/guide.md"));
        // путь через `/` даже на Windows
        for h in &hits {
            assert!(!h.path.contains('\\'));
        }
    }

    #[test]
    fn boundary_and_short_paths_score_higher() {
        // `sess` в src/session.rs бьётся лучше, чем размазанный вариант
        let good = fuzzy_score("src/session.rs", "sess");
        let bad = fuzzy_score("services/specialized_session_handler.py", "sess");
        assert!(good.is_some() && bad.is_some());
        assert!(
            good.unwrap() > bad.unwrap(),
            "короткий путь с границей выше"
        );
    }

    #[test]
    fn no_subsequence_is_none_and_case_insensitive() {
        assert_eq!(fuzzy_score("src/session.rs", "xyz"), None);
        assert!(fuzzy_score("src/session.rs", "SES").is_some());
        assert!(fuzzy_score("src/FileStore.rs", "fs").is_some()); // F...s subsequence
        assert_eq!(fuzzy_score("a.rs", ""), Some(0));
    }

    #[test]
    fn empty_query_is_alphabetical_and_dirs_flagged() {
        let r = tmp("alpha");
        touch(&r, "b.rs");
        touch(&r, "a.rs");
        touch(&r, "src/lib.rs");
        fs::create_dir_all(r.join("src/deep")).unwrap();
        let idx = FileIndex::rebuild(&r).unwrap();
        let hits = idx.search("", 10);
        assert_eq!(hits[0].path, "a.rs");
        assert_eq!(hits[1].path, "b.rs");
        let deep = hits.iter().find(|h| h.path == "src/deep");
        assert!(
            deep.map(|h| h.is_dir).unwrap_or(false),
            "папки помечаются is_dir"
        );
    }

    #[test]
    fn max_files_truncates_without_panic() {
        let r = tmp("cap");
        for i in 0..20 {
            touch(&r, &format!("f{i:02}.rs"));
        }
        // лимит 5 → индекс обрезан, но валиден
        let entries = build_entries(&r, MAX_DEPTH, 5);
        assert_eq!(entries.len(), 5);
        let idx = FileIndex::rebuild(&r).unwrap();
        assert_eq!(idx.search("", 100).len(), 20); // реальный лимит 50000 не мешает
    }

    #[test]
    fn missing_root_is_error_not_panic() {
        let err = FileIndex::rebuild(Path::new("Z:/нет/такого/корня"));
        assert!(err.is_err());
    }
}
