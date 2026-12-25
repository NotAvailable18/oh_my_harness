use std::path::Path;
fn main() {
    let root =
        Path::new(r"D:\AI\Documents\oh_my_harness\release\moh-v0.1.0-2026-12-23\.moh\skills");
    let mut bad = 0usize;
    let mut ok = 0usize;
    for entry in std::fs::read_dir(root).unwrap() {
        let e = entry.unwrap();
        if !e.path().is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let f = e.path().join("SKILL.md");
        match std::fs::read_to_string(&f) {
            Err(err) => {
                println!("ERR {name}: читается не выходит: {err}");
                bad += 1;
            }
            Ok(content) => {
                let issues = harness::skills::validate(&content);
                if issues.is_empty() {
                    ok += 1;
                } else {
                    println!(
                        "ERR {name}: {}",
                        issues
                            .iter()
                            .map(|i| i.message.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    );
                    bad += 1;
                }
                // имя в frontmatter должно совпадать с папкой
                if let Ok(doc) = harness::skills::parse_skill(&content) {
                    if doc.name != name {
                        println!("ERR {name}: имя в файле '{}' != папка", doc.name);
                        bad += 1;
                    }
                }
            }
        }
    }
    println!("итог: ок={ok}, ошибок={bad}");
}
