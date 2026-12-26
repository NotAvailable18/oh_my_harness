//! Policy Engine — единая точка решения перед каждым инструментом (этап 6
//! `GPT_Audit/11_security_foundation.md`): `decide(tool, args, context) ->
//! Allow | Ask | Deny`. Вызывается диспетчем `agent.rs` (и циклом суб-агентов)
//! ТОЛЬКО для «обычных» инструментов: MCP гейтится профилем и сервером, скилы —
//! read-only мета, `ask_user` — отдельный механизм (приёмка 3), суб-агенты
//! создают свои ходы.
//!
//! Порядок проверок в `decide`:
//! 1. `deny_patterns` — подстрочное совпадение по имени инструмента и строковым
//!    аргументам → Deny. Проверяются ПЕРВЫМИ: профиль может вырезать команду
//!    даже если она стоит в `always_allow`.
//! 2. `exec`/`bg_exec` — статический стоп-лист `tools::check_exec_safety`
//!    (`format …`, `rm -rf /`, download-and-execute и т. п.) → Deny, тоже до
//!    `always_allow`: у_stop-лист — жёсткая сетка, а не рекомендация.
//! 3. `always_allow` — точное имя инструмента → Allow.
//! 4. Специфика: `exec`/`bg_exec` → Ask; `write_file`/`edit_file` — путь ВНЕ
//!    рабочей папки → Ask, ВНУТРИ → Allow (лексическая проверка, см. ниже);
//!    `web_fetch`/`preview_html`/`self_test_browser` → Ask.
//! 5. `levels.ask` содержит имя → Ask; иначе Allow. Неизвестный инструмент
//!    (включая MCP-вызовы вида `server__tool`, которые до decide всё равно не
//!    доходят) → Allow: их гейтит профиль/сервер.
//!
//! Проверка «внутри рабочей папки» ЛЕКСИЧЕСКАЯ (нормализация `.`/`..`,
//! регистронезависимая): symlink-побег она не поймает — каноническая защита
//! живёт в `tools::resolve()` (все файловые инструменты, этап 8) и в
//! `check_ipc_path` (IPC, этап 8); здесь достаточно уровня «модель не соврёт
//! про путь, но обещает Besedku рядом».

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Component, Path};

/// Уровни политики инструмента: настраиваются профилем (`profiles.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyLevels {
    /// Инструменты, исполняемые без подтверждения (точные имена).
    #[serde(default = "default_always_allow")]
    pub always_allow: Vec<String>,
    /// Дополнительные инструменты, всегда требующие подтверждения.
    #[serde(default)]
    pub ask: Vec<String>,
    /// Подстроки команды/аргументов → немедленный Deny (проверяются раньше всего).
    #[serde(default)]
    pub deny_patterns: Vec<String>,
}

/// По умолчанию: чтение, навигация, служебные списки, скилы, суб-агенты и
/// медиа-инструменты не требуют подтверждения. Письмо, исполнение команд и
/// сеть — за подтверждением. `ask_user` сюда не нужен: он не проходит через
/// decide вообще (отдельная ветка диспетча), перечислен для наглядности.
fn default_always_allow() -> Vec<String> {
    [
        // чтение и навигация
        "read_file",
        "list_dir",
        "search",
        "task_watch",
        "project_list",
        // фоновые задачи: только просмотр и остановка (запуск — bg_exec → Ask)
        "bg_output",
        "bg_list",
        "bg_stop",
        // планировщик и заметки
        "todo_list",
        "todo_get",
        "todo_add",
        "todo_update",
        "todo_delete",
        "todo_start",
        "todo_stop",
        "todo_complete",
        "todo_queue_list",
        "todo_remove_from_queue",
        "note_list",
        "note_get",
        "note_create",
        "note_update",
        "note_delete",
        "plan_set",
        "plan_update_step",
        "plan_get",
        // суб-агенты: их инструменты проходят через decide отдельно
        "spawn_subagent",
        "subagent_status",
        "subagent_chat",
        "subagent_send",
        "subagent_wait",
        "subagent_stop",
        // скилы и MCP-список (read-only)
        "list_skills",
        "load_skill",
        "mcp_list",
        // конфигурация и медиа
        "profile_save",
        "mcp_add_server",
        "screenshot",
        "transcribe",
        "attach_file",
        "web_search",
        // отдельный механизм (в decide не попадает)
        "ask_user",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl Default for PolicyLevels {
    fn default() -> Self {
        Self {
            always_allow: default_always_allow(),
            ask: Vec::new(),
            deny_patterns: Vec::new(),
        }
    }
}

/// Решение по одному вызову инструмента.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Ask { reason: String },
    Deny { reason: String },
}

/// Решить: можно ли исполнять этот вызов инструмента.
pub fn decide(tool: &str, args: &Value, workspace: &Path, levels: &PolicyLevels) -> Verdict {
    // 1) deny_patterns — раньше всего, в том числе поверх always_allow.
    let haystack = args_text(tool, args);
    for pat in &levels.deny_patterns {
        let pat = pat.trim();
        if !pat.is_empty() && haystack.contains(pat) {
            return Verdict::Deny {
                reason: format!("профиль запрещает: «{pat}»"),
            };
        }
    }
    // 2) статический стоп-лист команд — жёсткая сетка, до always_allow.
    if matches!(tool, "exec" | "bg_exec") {
        if let Some(cmd) = args.get("command").and_then(Value::as_str) {
            if let Err(e) = crate::tools::check_exec_safety(cmd) {
                return Verdict::Deny { reason: e };
            }
        }
    }
    // 3) always_allow — точное совпадение имени.
    if levels.always_allow.iter().any(|t| t == tool) {
        return Verdict::Allow;
    }
    // 4) специфические правила.
    match tool {
        "exec" | "bg_exec" => Verdict::Ask {
            reason: "команда вне списка always_allow".into(),
        },
        "write_file" | "edit_file" | "restore_file" => {
            let outside = args
                .get("path")
                .and_then(Value::as_str)
                .map(|p| !inside_workspace(workspace, p))
                .unwrap_or(true);
            if outside {
                Verdict::Ask {
                    reason: "запись вне рабочей папки проекта".into(),
                }
            } else {
                Verdict::Allow
            }
        }
        "web_fetch" | "preview_html" | "self_test_browser" => Verdict::Ask {
            reason: "обращение к сети/браузеру требует подтверждения".into(),
        },
        "computer" => {
            // Этап 10b (контракт): чтение состояния — window_list/tree/focus/move
            // — Allow; ввод координат в окно (click/double_click/type/key/
            // scroll/drag) — Ask. Неизвестное действие — Ask (консервативно).
            let action = args.get("action").and_then(Value::as_str).unwrap_or("");
            match action {
                "window_list" | "tree" | "focus" | "move" => Verdict::Allow,
                _ => Verdict::Ask {
                    reason: "computer use: ввод в окно требует подтверждения".into(),
                },
            }
        }
        _ => {
            // 5) профиль явно пометил инструмент как требующий подтверждения.
            if levels.ask.iter().any(|t| t == tool) {
                Verdict::Ask {
                    reason: "инструмент помечен профилем как требующий подтверждения".into(),
                }
            } else {
                // неизвестный инструмент (MCP-вызовы до decide не доходят):
                // их гейтит профиль/сервер.
                Verdict::Allow
            }
        }
    }
}

/// Строка для подстрочного сопоставления с deny_patterns: имя инструмента и
/// все строковые значения аргументов (плоские, без вложенности).
fn args_text(tool: &str, args: &Value) -> String {
    let mut parts = vec![tool.to_string()];
    collect_strings(args, &mut parts);
    parts.join(" ")
}

fn collect_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|i| collect_strings(i, out)),
        Value::Object(map) => map.values().for_each(|v| collect_strings(v, out)),
        _ => {}
    }
}

/// Лексическая нормализация пути: убрать `.` и свернуть `..`, сохранив порядок
/// компонентов (без чтения диска — см. шапку модуля).
fn normalize_lexical(p: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str().to_string_lossy().to_string()),
        }
    }
    out
}

/// Лексическая проверка «путь внутри рабочей папки»: относительный путь
/// приклеивается к workspace, абсолютный подменяет его (семантика `Path::join`);
/// затем покомпонентное сравнение префикса, регистронезависимое.
pub fn inside_workspace(workspace: &Path, path: &str) -> bool {
    if path.trim().is_empty() {
        return false;
    }
    let joined = workspace.join(path);
    let lower = |v: &[String]| v.iter().map(|s| s.to_lowercase()).collect::<Vec<String>>();
    let norm = lower(&normalize_lexical(&joined));
    let ws = lower(&normalize_lexical(workspace));
    norm.len() >= ws.len() && norm[..ws.len()] == ws[..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn pb() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"D:\proj"
        } else {
            "/tmp/proj"
        })
    }

    #[test]
    fn exec_outside_always_allow_is_ask() {
        let v = decide(
            "exec",
            &json!({"command": "echo hi"}),
            &pb(),
            &PolicyLevels::default(),
        );
        assert_eq!(
            v,
            Verdict::Ask {
                reason: "команда вне списка always_allow".into()
            }
        );
        let v = decide(
            "bg_exec",
            &json!({"command": "ping -t localhost"}),
            &pb(),
            &PolicyLevels::default(),
        );
        assert!(matches!(v, Verdict::Ask { .. }));
    }

    #[test]
    fn always_allow_list_is_honored() {
        let lv = PolicyLevels {
            always_allow: vec!["exec".into()],
            ..Default::default()
        };
        assert_eq!(
            decide("exec", &json!({"command": "cargo test"}), &pb(), &lv),
            Verdict::Allow
        );
    }

    #[test]
    fn exec_safety_net_beats_always_allow() {
        // даже «доверенный» профиль не исполнит format/rm -rf /
        let lv = PolicyLevels {
            always_allow: vec!["exec".into()],
            ..Default::default()
        };
        let v = decide("exec", &json!({"command": "format c:"}), &pb(), &lv);
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
        let v = decide("exec", &json!({"command": "rm -rf /"}), &pb(), &lv);
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
    }

    #[test]
    fn deny_patterns_win_over_everything() {
        let lv = PolicyLevels {
            always_allow: vec!["exec".into()],
            deny_patterns: vec!["git push".into()],
            ..Default::default()
        };
        let v = decide(
            "exec",
            &json!({"command": "git push origin main"}),
            &pb(),
            &lv,
        );
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
        // подстрока ищется и в имени инструмента
        let lv2 = PolicyLevels {
            deny_patterns: vec!["exec_".into()],
            ..Default::default()
        };
        let v2 = decide("exec_rm", &json!({}), &pb(), &lv2);
        assert!(matches!(v2, Verdict::Deny { .. }), "получено {v2:?}");
    }

    #[test]
    fn write_inside_workspace_is_allowed_outside_is_ask() {
        let lv = PolicyLevels::default();
        assert_eq!(
            decide(
                "write_file",
                &json!({"path": "src/main.rs", "content": "x"}),
                &pb(),
                &lv
            ),
            Verdict::Allow
        );
        assert_eq!(
            decide(
                "write_file",
                &json!({"path": "src/deep/../../x.txt"}),
                &pb(),
                &lv
            ),
            Verdict::Allow,
            "лексическая нормализация схлопывает .."
        );
        assert!(matches!(
            decide("write_file", &json!({"path": "..\\secret.txt"}), &pb(), &lv),
            Verdict::Ask { .. }
        ));
        assert!(
            matches!(
                decide("edit_file", &json!({"path": r"D:\other\a.txt"}), &pb(), &lv),
                Verdict::Ask { .. }
            ),
            "абсолютный путь вне workspace"
        );
        // похожий префикс строкой не обманет: D:\projects != D:\proj
        assert!(matches!(
            decide(
                "write_file",
                &json!({"path": r"D:\projects\a.txt"}),
                &pb(),
                &lv
            ),
            Verdict::Ask { .. }
        ));
        // пустой путь — вне workspace
        assert!(matches!(
            decide("write_file", &json!({"path": ""}), &pb(), &lv),
            Verdict::Ask { .. }
        ));
    }

    #[test]
    fn network_tools_are_ask() {
        let lv = PolicyLevels::default();
        for t in ["web_fetch", "preview_html", "self_test_browser"] {
            let v = decide(t, &json!({"url": "https://example.com"}), &pb(), &lv);
            assert!(matches!(v, Verdict::Ask { .. }), "{t} → {v:?}");
        }
    }

    #[test]
    fn profile_ask_list_and_unknown_tools() {
        let lv = PolicyLevels {
            ask: vec!["screenshot".into()],
            ..Default::default()
        };
        // screenshot по умолчанию в always_allow: профильный ask не может
        // отменить always_allow — это documented-порядок (п.3 раньше п.5)
        assert_eq!(decide("screenshot", &json!({}), &pb(), &lv), Verdict::Allow);
        let lv2 = PolicyLevels {
            ask: vec!["mcp_add_server".into()],
            always_allow: Vec::new(),
            ..Default::default()
        };
        assert!(matches!(
            decide("mcp_add_server", &json!({}), &pb(), &lv2),
            Verdict::Ask { .. }
        ));
        // неизвестный инструмент (MCP) — allow
        assert_eq!(
            decide(
                "ue5__spawn_plugin",
                &json!({}),
                &pb(),
                &PolicyLevels::default()
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn inside_workspace_is_lexical_and_case_insensitive() {
        let w = Path::new(if cfg!(windows) {
            r"C:\Proj"
        } else {
            "/tmp/proj"
        });
        assert!(inside_workspace(w, "a/b.txt"));
        assert!(inside_workspace(w, "./a.txt"));
        assert!(inside_workspace(w, "a/../b.txt"));
        assert!(!inside_workspace(w, "../b.txt"));
        assert!(inside_workspace(
            w,
            if cfg!(windows) {
                r"c:\PROJ\a.txt"
            } else {
                "/tmp/proj/a.txt"
            }
        ));
        assert!(!inside_workspace(w, ""));
    }

    #[test]
    fn computer_read_is_allow_input_is_ask() {
        // Этап 10b: чтение состояния (window_list/tree/focus/move) — Allow.
        for action in ["window_list", "tree", "focus", "move"] {
            let v = decide(
                "computer",
                &json!({"action": action}),
                &pb(),
                &PolicyLevels::default(),
            );
            assert_eq!(v, Verdict::Allow, "чтение {action} должно быть Allow");
        }
        // Ввод (click/double_click/type/key/scroll/drag) и неизвестное — Ask.
        for action in ["click", "double_click", "type", "key", "scroll", "drag", "что-то"] {
            let v = decide(
                "computer",
                &json!({"action": action}),
                &pb(),
                &PolicyLevels::default(),
            );
            assert!(
                matches!(v, Verdict::Ask { .. }),
                "ввод {action} должен быть Ask, получено {v:?}"
            );
        }
        // Без поля action — консервативный Ask.
        let v = decide("computer", &json!({}), &pb(), &PolicyLevels::default());
        assert!(matches!(v, Verdict::Ask { .. }));
    }

    #[test]
    fn computer_deny_pattern_beats_read_allow() {
        // deny_patterns — раньше всего: «notepad» в аргументе запрещает и чтение.
        let lv = PolicyLevels {
            deny_patterns: vec!["notepad".into()],
            ..Default::default()
        };
        let v = decide(
            "computer",
            &json!({"action": "tree", "window": "notepad"}),
            &pb(),
            &lv,
        );
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
    }
}
