use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

pub fn schemas() -> Value {
    json!([
        {"type": "function", "function": {
            "name": "read_file",
            "description": "Read a text file in parts: line-numbered content from offset (1-based), at most limit lines (default 400, max 2000). Long files (>8 MiB) are only readable via offset/limit; the reply names the next offset.",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer"},
                "limit": {"type": "integer"}
            }, "required": ["path"]}
        }},
        {"type": "function", "function": {
            "name": "write_file",
            "description": "Create or overwrite a file with the given content.",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            }, "required": ["path", "content"]}
        }},
        {"type": "function", "function": {
            "name": "edit_file",
            "description": "Replace exact old_text with new_text in a file. Strict by design: fails if old_text is absent, \
and fails when it matches more than once unless replace_all=true — so take the fragment verbatim from read_file \
(including indentation) and add context to make it unique. The reply names the replaced line range and line counts.",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string"},
                "old_text": {"type": "string"},
                "new_text": {"type": "string"},
                "replace_all": {"type": "boolean"}
            }, "required": ["path", "old_text", "new_text"]}
        }},
        {"type": "function", "function": {
            "name": "exec",
            "description": "Run a shell command in the workspace root. Returns combined stdout/stderr, truncated at ~20k chars. \
On Windows the default shell is PowerShell (pwsh when installed); pass shell='cmd' for cmd.exe. timeout_s default 60.",
            "parameters": {"type": "object", "properties": {
                "command": {"type": "string"},
                "shell": {"type": "string", "enum": ["powershell", "cmd"]},
                "timeout_s": {"type": "integer"}
            }, "required": ["command"]}
        }},
        {"type": "function", "function": {
            "name": "list_dir",
            "description": "List a directory inside the workspace (default: workspace root).",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string"}
            }}
        }},
        {"type": "function", "function": {
            "name": "screenshot",
            "description": "Capture the screen or a window as PNG into the project's temp folder \
(temp/<file>.png in the reply). \
target='list' first enumerates capturable windows (pid, title, size) — use it to pick a window. \
target='window' captures one window by title substring or pid; target='screen' captures a monitor \
(monitor index, 0 = primary). Call it after changing the GUI to get visual evidence of the result; \
on vision models the PNG is attached to the next round automatically, otherwise report the path.",
            "parameters": {"type": "object", "properties": {
                "target": {"type": "string", "enum": ["list", "window", "screen"]},
                "title": {"type": "string"},
                "pid": {"type": "integer"},
                "monitor": {"type": "integer"},
                "label": {"type": "string"}
            }}
        }}
    ])
}

/// Имена всех инструментов ядра — их показывает редактор профилей.
pub fn all_names() -> Vec<String> {
    schemas()
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s["function"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Список разрешённых имён (пустой `allowed` = всё). Порядок — как в схемах.
pub fn allowed_names(allowed: &[String]) -> Vec<String> {
    if allowed.is_empty() {
        return all_names();
    }
    all_names().into_iter().filter(|n| allowed.contains(n)).collect()
}

pub fn is_allowed(allowed: &[String], name: &str) -> bool {
    allowed.is_empty() || allowed.iter().any(|n| n == name)
}

/// Схемы только для разрешённых инструментов: модель не увидит то, чем не может работать.
pub fn schemas_for(allowed: &[String]) -> Value {
    if allowed.is_empty() {
        return schemas();
    }
    Value::Array(
        schemas()
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s["function"]["name"].as_str().is_some_and(|n| allowed.iter().any(|a| a == n)))
            .collect(),
    )
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = PathBuf::from(rel);
    let joined = if p.is_absolute() { p } else { root.join(p) };
    let lex = normalize(&joined);
    let lex_root = normalize(root);
    if lex != lex_root && !lex.starts_with(&lex_root) {
        return Err(anyhow!("path escapes the workspace: {}", rel));
    }
    Ok(lex)
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing string arg: {}", key))
}

/// Выполнить инструмент. `out_dir`/`out_prefix` — куда писать файлы (скриншоты) и
/// какой префикс показывать в ответе: GUI даёт `temp/` папки данных проекта рядом с exe.
pub async fn execute_in(root: &Path, out_dir: &Path, out_prefix: &str, name: &str, args: &Value) -> Result<String> {
    match name {
        "read_file" => {
            let path = resolve(root, arg_str(args, "path")?)?;
            let offset = args
                .get("offset")
                .and_then(Value::as_i64)
                .unwrap_or(1)
                .max(1) as usize;
            let limit = args
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(400)
                .clamp(1, 2000) as usize;
            let size = std::fs::metadata(&path)
                .with_context(|| format!("stat {}", path.display()))?
                .len();
            if size > READ_CAP {
                return Ok(format!(
                    "файл {} MiB целиком не читаю: возьми частями — read_file(path, offset, limit)",
                    size / (1024 * 1024)
                ));
            }
            // потоково: не держим весь файл и не отдаём больше limit строк за раз
            let file = std::fs::File::open(&path).with_context(|| format!("read {}", path.display()))?;
            let mut reader = std::io::BufReader::new(file);
            let mut out = String::new();
            let mut total = 0usize;
            let mut shown = 0usize;
            let mut chars = 0usize;
            let mut raw: Vec<u8> = Vec::new();
            loop {
                raw.clear();
                let n = std::io::BufRead::read_until(&mut reader, b'\n', &mut raw)
                    .with_context(|| format!("read {}", path.display()))?;
                if n == 0 {
                    break;
                }
                total += 1;
                if total < offset || shown >= limit {
                    continue;
                }
                // нумерация по фактической длине файла: «22| …» вместо «   22| …» —
                // широкий gutter съедал место в карточке инструмента
                let width = total.to_string().len().max(2);
                let row = format!("{total:>width$}| {}\n", String::from_utf8_lossy(&raw).trim_end());
                chars += row.chars().count();
                if chars > 16_000 {
                    out.push_str("…[ответ обрезан по размеру, продолжи с следующей строки]\n");
                    break;
                }
                out.push_str(&row);
                shown += 1;
            }
            if shown > 0 && total > offset + shown - 1 {
                out.push_str(&format!(
                    "…показано {} строк из {}. продолжение: offset={}\n",
                    shown,
                    total,
                    offset + shown
                ));
            }
            Ok(out)
        }
        "write_file" => {
            let path = resolve(root, arg_str(args, "path")?)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, arg_str(args, "content")?)?;
            Ok(format!("wrote {} ({} bytes)", path.display(), arg_str(args, "content")?.len()))
        }
        "edit_file" => {
            let path = resolve(root, arg_str(args, "path")?)?;
            let old = arg_str(args, "old_text")?;
            let new = arg_str(args, "new_text")?;
            let all = args.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
            if old == new {
                return Err(anyhow!("old_text и new_text одинаковы — правки нет"));
            }
            if old.is_empty() {
                return Err(anyhow!("old_text пуст — правка «в никуда» заменила бы весь файл"));
            }
            let content = std::fs::read_to_string(&path)
                .with_context(|| format!("read {}", path.display()))?;
            // точное совпадение; если файл CRLF, а фрагмент пришёл с \n — второй заход
            let count = content.matches(old).count();
            let (hay, needle, normalized) = if count > 0 {
                (content.clone(), old.to_string(), false)
            } else {
                (content.replace("\r\n", "\n"), old.replace("\r\n", "\n"), true)
            };
            let hits = hay.matches(&needle).count();
            if hits == 0 {
                return Err(anyhow!(
                    "old_text не найден в {} — перечитай файл (read_file) и возьми фрагмент дословно, включая отступы",
                    path.display()
                ));
            }
            if hits > 1 && !all {
                return Err(anyhow!(
                    "old_text встречается {} раз — правка неоднозначна: добавь контекст или replace_all:true",
                    hits
                ));
            }
            let updated = if all {
                hay.replace(&needle, &new)
            } else {
                let idx = hay.find(&needle).unwrap();
                format!("{}{}{}", &hay[..idx], &new, &hay[idx + needle.len()..])
            };
            let from = hay[..hay.find(&needle).unwrap()].lines().count() + 1;
            let to = from + needle.lines().count().max(1) - 1;
            let write_back = if normalized { updated.replace("\n", "\r\n") } else { updated.clone() };
            std::fs::write(&path, write_back)?;
            Ok(format!(
                "правка {}: заменено {} (строки {}–{}), было {} строк → стало {}",
                path.display(),
                if all { hits } else { 1 },
                from,
                to,
                content.lines().count(),
                updated.lines().count()
            ))
        }
        "exec" => {
            let command = arg_str(args, "command")?;
            let timeout = args
                .get("timeout_s")
                .and_then(Value::as_i64)
                .unwrap_or(60)
                .clamp(1, 600);
            let shell = args.get("shell").and_then(Value::as_str);
            #[cfg(windows)]
            let (prog, flags) = pick_shell_windows(shell);
            #[cfg(not(windows))]
            let (prog, flags) = ("sh", vec!["-c"]);
            let mut cmd = Command::new(prog);
            for f in flags {
                cmd.arg(f);
            }
            // Русская Windows пишет в консоль OEM (cp866). Просим PowerShell выставить
            // UTF-8 до запуска дочерней программы; если она всё равно выдала OEM —
            // декодируем ниже по таблице cp866.
            #[cfg(windows)]
            let command = if prog.contains("powershell") || prog == "pwsh" {
                format!("try {{ [Console]::OutputEncoding=[System.Text.Encoding]::UTF8 }} catch {{}}; {command}")
            } else {
                command.to_string()
            };
            cmd.arg(&command);
            cmd.current_dir(root);
            cmd.kill_on_drop(true);
            let out = tokio::time::timeout(Duration::from_secs(timeout as u64), cmd.output())
                .await
                .map_err(|_| anyhow!("exec timed out after {}s: {}", timeout, command))?
                .with_context(|| format!("spawn failed: {} ({})", command, prog))?;
            let mut text = decode_console(&out.stdout);
            let err = decode_console(&out.stderr);
            if !err.trim().is_empty() {
                text.push_str("\n[stderr]\n");
                text.push_str(&err);
            }
            let code = out.status.code().unwrap_or(-1);
            if code != 0 {
                text.push_str(&format!("\n[exit code: {}]", code));
            }
            if text.trim().is_empty() {
                text = "(no output)".into();
            }
            Ok(trunc_out(text, 20_000))
        }
        "list_dir" => {
            let path = match args.get("path").and_then(Value::as_str) {
                Some(p) => resolve(root, p)?,
                None => root.to_path_buf(),
            };
            let mut entries: Vec<_> = std::fs::read_dir(&path)
                .with_context(|| format!("list {}", path.display()))?
                .filter_map(|e| e.ok())
                .collect();
            entries.sort_by_key(|e| e.file_name());
            let mut out = String::new();
            for e in entries.iter().take(200) {
                let is_dir = e.path().is_dir();
                let size = e.path().metadata().map(|m| m.len()).unwrap_or(0);
                out.push_str(&format!(
                    "{}{} ({})\n",
                    if is_dir { "d " } else { "  " },
                    e.file_name().to_string_lossy(),
                    if is_dir { "dir".into() } else { format!("{} B", size) }
                ));
            }
            Ok(if out.is_empty() { "(empty)".into() } else { out })
        }
        "screenshot" => {
            let req = crate::screenshots::ShotRequest {
                target: args.get("target").and_then(Value::as_str).unwrap_or("screen").to_string(),
                title: args.get("title").and_then(Value::as_str).map(str::to_string),
                pid: args.get("pid").and_then(Value::as_i64),
                monitor: args.get("monitor").and_then(Value::as_u64).map(|v| v as usize),
                label: args.get("label").and_then(Value::as_str).map(str::to_string),
            };
            // xcap блокирующий: захват и перечисление окон уводим в отдельный поток.
            if req.target == "list" {
                let out = tokio::task::spawn_blocking(crate::screenshots::window_list)
                    .await
                    .context("spawn window_list")??;
                return Ok(trunc_out(out, 6_000));
            }
            let dir = out_dir.to_path_buf();
            let prefix = out_prefix.to_string();
            let shot = tokio::task::spawn_blocking(move || crate::screenshots::capture(&dir, &prefix, &req))
                .await
                .context("spawn screenshot")??;
            Ok(format!(
                "saved {} ({}x{}, {} КБ) — {}",
                shot.rel,
                shot.width,
                shot.height,
                shot.bytes / 1024,
                shot.subject
            ))
        }
        other => Err(anyhow!("unknown tool: {}", other)),
    }
}

/// REPL/тесты: файлы пишутся в `<воркспейс>/shots` (исторически).
pub async fn execute(root: &Path, name: &str, args: &Value) -> Result<String> {
    execute_in(root, &root.join("shots"), "shots", name, args).await
}

/// Есть ли exe в PATH (без внешних crates).
#[cfg(windows)]
fn have_exe(exe: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|d| d.join(format!("{exe}.exe")).is_file())
    })
}

/// Windows: PowerShell по умолчанию (современный pwsh, иначе windows PowerShell),
/// `shell="cmd"` — классический cmd.exe.
#[cfg(windows)]
fn pick_shell_windows(pref: Option<&str>) -> (&'static str, Vec<&'static str>) {
    match pref {
        Some("cmd") => ("cmd.exe", vec!["/C"]),
        Some("powershell") => ("powershell", vec!["-NoProfile", "-Command"]),
        _ => {
            if have_exe("pwsh") {
                ("pwsh", vec!["-NoProfile", "-Command"])
            } else if have_exe("powershell") {
                ("powershell", vec!["-NoProfile", "-Command"])
            } else {
                ("cmd.exe", vec!["/C"])
            }
        }
    }
}

/// read_file не глотает файлы целиком: больше — только частями по offset/limit
const READ_CAP: u64 = 8 * 1024 * 1024;

/**
 * Вывод дочерних процессов: UTF-8 как есть, иначе — OEM-кодpage русской Windows
 * (cp866: кириллица и псевдографика), иначе — lossy. Это чинит «кракозябры» в ping/dir.
 */
fn decode_console(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(bytes.len());
    for b in bytes {
        out.push(if *b < 0x80 {
            *b as char
        } else {
            CP866[*b as usize - 0x80]
        });
    }
    out
}

/// таблица cp866 для байт 0x80–0xFF
const CP866: [char; 128] = [
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П',
    'Р', 'С', 'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я',
    'а', 'б', 'в', 'г', 'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п',
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
    'Ё', 'ё', 'Є', 'є', 'Ї', 'ї', 'Ў', 'ў', '°', '∙', '·', '√', '№', '¤', '■', ' ',
];

fn trunc_out(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        s
    } else {
        let head: String = s.chars().take(max).collect();
        head + "\n…[output truncated]"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_filter_drops_other_tools() {
        let all = all_names();
        assert!(all.contains(&"screenshot".to_string()));
        assert!(all.contains(&"exec".to_string()));
        assert!(is_allowed(&[], "write_file"));
        assert!(!is_allowed(&["read_file".to_string()], "write_file"));
        let filtered = schemas_for(&["read_file".to_string(), "exec".to_string()]);
        let names: Vec<&str> = filtered
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["read_file", "exec"]);
        assert_eq!(allowed_names(&["nope".to_string()]), Vec::<String>::new());
    }

    #[cfg(windows)]
    #[test]
    fn windows_default_shell_is_powershell() {
        assert_eq!(pick_shell_windows(Some("cmd")).0, "cmd.exe");
        let (prog, flags) = pick_shell_windows(None);
        assert_eq!(prog, if have_exe("pwsh") { "pwsh" } else { "powershell" });
        assert_eq!(flags, vec!["-NoProfile", "-Command"]);
    }

    #[test]
    fn oem_console_output_decodes_to_cyrillic() {
        // «Пинг ──» в cp866: UTF-8 проходит как есть, OEM — по таблице
        let oem: Vec<u8> = vec![0x8F, 0xA8, 0xAD, 0xA3, 0x20, 0xC4, 0xC4];
        assert_eq!(decode_console(&oem), "Пинг ──");
        assert_eq!(decode_console("Пинг".as_bytes()), "Пинг");
    }

    #[tokio::test]
    async fn read_file_returns_parts_with_hint() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/readfile");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("big.txt");
        std::fs::write(&file, (1..=900).map(|i| format!("строка {i}\n")).collect::<String>()).unwrap();
        let first = execute(&dir, "read_file", &json!({"path": "big.txt", "limit": 10}))
            .await
            .unwrap();
        assert!(first.contains("строка 1\n"), "начало на месте");
        assert!(first.contains("строка 10"), "дошёл до лимита");
        assert!(!first.contains("строка 11"), "дальше лимита не отдаёт");
        assert!(first.contains("900"), "известно общее число строк");
        assert!(first.contains("offset=11"), "сказан следующий offset");
        let next = execute(&dir, "read_file", &json!({"path": "big.txt", "offset": 11, "limit": 5}))
            .await
            .unwrap();
        assert!(next.contains("строка 11") && next.contains("строка 15") && !next.contains("строка 16"));
    }

    #[tokio::test]
    async fn edit_file_requires_unique_exact_old_text() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/editfile");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.rs");
        std::fs::write(&file, "fn a() {\n    x\n}\nfn b() {\n    x\n}\n").unwrap();

        // нет совпадения — ошибка, файл не тронут
        let miss = execute(&dir, "edit_file", &json!({"path": "a.rs", "old_text": "nope", "new_text": "y"}))
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(miss.contains("не найден"), "{miss}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fn a() {\n    x\n}\nfn b() {\n    x\n}\n");

        // дважды — правка неоднозначна
        let dup = execute(&dir, "edit_file", &json!({"path": "a.rs", "old_text": "    x", "new_text": "    y"}))
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(dup.contains("встречается 2 раз"), "{dup}");

        // с контекстом — одна замена и отчёт по строкам
        let ok = execute(
            &dir,
            "edit_file",
            &json!({"path": "a.rs", "old_text": "fn b() {\n    x\n}", "new_text": "fn b() {\n    y\n    z\n}"}),
        )
        .await
        .unwrap();
        assert!(ok.contains("строки 4–6"), "{ok}");
        assert!(ok.contains("было 6 строк → стало 7"), "{ok}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "fn a() {\n    x\n}\nfn b() {\n    y\n    z\n}\n"
        );

        // replace_all — явно разрешено
        let all = execute(
            &dir,
            "edit_file",
            &json!({"path": "a.rs", "old_text": "    x", "new_text": "    q", "replace_all": true}),
        )
        .await
        .unwrap();
        assert!(all.contains("заменено 1"), "{all}");
        assert!(std::fs::read_to_string(&file).unwrap().contains("    q"));

        // identical / empty guardrails
        assert!(execute(&dir, "edit_file", &json!({"path": "a.rs", "old_text": "    q", "new_text": "    q"}))
            .await
            .err()
            .is_some());
        assert!(execute(&dir, "edit_file", &json!({"path": "a.rs", "old_text": "", "new_text": "q"}))
            .await
            .err()
            .is_some());
    }

    #[tokio::test]
    async fn edit_file_survives_crlf_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/editcrlf");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("crlf.txt");
        std::fs::write(&file, "одна\nдве\nтри\r\n").unwrap();
        let ok = execute(&dir, "edit_file", &json!({"path": "crlf.txt", "old_text": "две\nтри", "new_text": "две\nТРИ"}))
            .await
            .unwrap();
        assert!(ok.contains("правка"), "{ok}");
        let after = std::fs::read_to_string(&file).unwrap();
        assert!(after.contains("ТРИ"), "{after}");
        assert!(after.contains("\r\n"), "CRLF сохранён");
    }
}
