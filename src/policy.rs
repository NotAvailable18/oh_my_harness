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
//!    `always_allow`: стоп-лист — жёсткая сетка, а не рекомендация.
//! 3. Режим подтверждений ([`ApprovalMode`], выбирается в чате сессии):
//!    `Full` → Allow; `Read` → только read-инструменты ([`is_read_tool`]) и
//!    `always_allow` проходят, остальное → Ask; `Project` → read + `always_allow`
//!    проходят, запись ВНУТРИ рабочей папки и `exec`/`bg_exec` → Allow,
//!    запись СНАРУЖИ и сеть (`web_fetch`/`preview_html`/`self_test_browser`) →
//!    Ask, `levels.ask` → Ask; прочее → Allow.
//!
//! MCP-вызовы гейтит [`decide_mcp`] (диспетчер `agent.rs`): `Full` → Allow,
//! read-only имена ([`mcp_read_only`]) → Allow, остальное → Ask.
//!
//! Проверка «внутри рабочей папки» ЛЕКСИЧЕСКАЯ (нормализация `.`/`..`,
//! регистронезависимая): symlink-побег она не поймает — каноническая защита
//! живёт в `tools::resolve()` (все файловые инструменты, этап 8) и в
//! `check_ipc_path` (IPC, этап 8); здесь достаточно уровня «модель не соврёт
//! про путь, но обещает Besedku рядом».

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Component, Path};

/// Три уровня подтверждений сессии (выбираются прямо в чате, живут в мета-
/// строке сессии `approval_mode`). [`decide`] и [`decide_mcp`] фильтруют
/// вердикты по режиму: чтение всегда пропускается, запись — по режиму.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalMode {
    /// Только чтение: всё, кроме read-инструментов, — с подтверждением.
    Read,
    /// Запись в папку проекта: чтение и запись ВНУТРИ рабочей папки — без
    /// вопросов; всё, что вне рабочей папки (сеть, внешние пути, MCP-действия),
    /// — спрашивает. Команды исполняются внутри проекта: жёсткая стоп-лист-
    /// сетка `tools::check_exec_safety` остаётся, подтверждение не нужно.
    #[default]
    Project,
    /// Фулл доступ: без вопросов (кроме deny-паттернов и стоп-листа команд).
    Full,
}

/// Короткая подпись режима для карточек подтверждения и журнала решений.
pub fn mode_label(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Read => "только чтение",
        ApprovalMode::Project => "запись в папку проекта",
        ApprovalMode::Full => "фулл доступ",
    }
}

/// Инструкция режима для системного промпта: модель должна знать, что её
/// спросят, и не обещать пользователю «всё пройдёт само».
pub fn mode_prompt_note(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Read => "Режим подтверждений: только чтение. Чтение и списки проходят сами; всё остальное (запись, команды, сеть, действия на рабочем столе) требует подтверждения пользователя.",
        ApprovalMode::Project => "Режим подтверждений: запись в папку проекта. Чтение и запись внутри рабочей папки проходят сами; вопросы касаются только того, что вне рабочей папки (сеть, внешние пути, действия на рабочем столе).",
        ApprovalMode::Full => "Режим подтверждений: фулл доступ. Все инструменты исполняются без вопросов.",
    }
}

/// Read-инструменты: проходят в любом режиме без подтверждения. Сюда же —
/// служебное состояние приложения (планы/заметки/todo на чтение, статусы
/// суб-агентов) и снимок экрана: они ничего не меняют в проекте.
pub fn is_read_tool(tool: &str) -> bool {
    matches!(
        tool,
        "read_file"
            | "list_dir"
            | "search"
            | "task_watch"
            | "project_list"
            | "bg_output"
            | "bg_list"
            | "bg_stop"
            | "todo_list"
            | "todo_get"
            | "note_list"
            | "note_get"
            | "plan_get"
            | "list_skills"
            | "load_skill"
            | "mcp_list"
            | "screenshot"
            | "web_search"
            | "ask_user"
            | "subagent_status"
            | "subagent_chat"
            | "subagent_wait"
    )
}

/// Эвристика «read-only» для MCP-имени `mcp__<id>__<tool>`: инструмент лишь
/// смотрит (screenshot/snapshot/list/get/find/…), а не действует. Имена
/// действий (click/type/press/launch/set/…) под него не попадают.
pub fn mcp_read_only(full: &str) -> bool {
    let name = full.rsplit("__").next().unwrap_or(full).to_lowercase();
    [
        "screenshot", "snapshot", "list", "get", "find", "read", "status",
        "wait", "search", "describe", "show", "count", "observe", "locate",
    ]
    .iter()
    .any(|k| name.contains(k))
}

/// Решение для MCP-вызова по режиму подтверждений. Полный доступ — Allow;
/// read-only имена — Allow; остальное — Ask (карточку показывает GUI).
pub fn decide_mcp(full: &str, mode: ApprovalMode) -> Verdict {
    if mode == ApprovalMode::Full || mcp_read_only(full) {
        Verdict::Allow
    } else {
        Verdict::Ask {
            reason: format!(
                "режим «{}»: MCP-вызов «{}» действует вне папки проекта — подтверди",
                mode_label(mode),
                full
            ),
        }
    }
}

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

/// Решить: можно ли исполнять этот вызов инструмента (см. порядок в шапке
/// модуля; `mode` — уровень подтверждений сессии).
pub fn decide(
    tool: &str,
    args: &Value,
    workspace: &Path,
    levels: &PolicyLevels,
    mode: ApprovalMode,
) -> Verdict {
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
    // 3) фулл доступ: всё остальное — без вопросов.
    if mode == ApprovalMode::Full {
        return Verdict::Allow;
    }
    // 3.5) Пути вне рабочей папки — вопрос во всех режимах, кроме фулла:
    // песочница инструмента (tools::resolve) пропускает только то, что
    // политика подтвердила, иначе карточка обещала запись, а инструмент
    // отвечал «path escapes the workspace».
    if matches!(
        tool,
        "read_file" | "write_file" | "edit_file" | "restore_file" | "list_dir"
    ) {
        if let Some(rel) = args.get("path").and_then(Value::as_str) {
            let p = std::path::PathBuf::from(rel);
            if p.is_absolute() {
                let wl = crate::tools::normalize(workspace);
                let lex = crate::tools::normalize(&p);
                if !lex.starts_with(&wl) {
                    return Verdict::Ask {
                        reason: format!("путь вне рабочей папки: {rel} — подтверди"),
                    };
                }
            }
        }
    }
    // 4) чтение и доверенные профилем имена — в любом режиме без вопроса.
    if is_read_tool(tool) || levels.always_allow.iter().any(|t| t == tool) {
        return Verdict::Allow;
    }
    // 5) только чтение: всё, что меняет состояние, — с подтверждением.
    if mode == ApprovalMode::Read {
        return Verdict::Ask {
            reason: format!(
                "режим «только чтение»: инструмент «{tool}» меняет состояние — подтверди"
            ),
        };
    }
    // 6) режим «запись в папку проекта»: вопросы — только про то, что ВНЕ
    //    рабочей папки. Команды исполняются внутри проекта (жёсткая сетка уже
    //    проверена выше), запись внутрь папки — без вопроса, наружу — спрашиваем.
    match tool {
        "exec" | "bg_exec" => Verdict::Allow,
        "write_file" | "edit_file" | "restore_file" => {
            let outside = args
                .get("path")
                .and_then(Value::as_str)
                .map(|p| !inside_workspace(workspace, p))
                .unwrap_or(true);
            if outside {
                Verdict::Ask {
                    reason: "вне рабочей папки проекта — подтверди запись".into(),
                }
            } else {
                Verdict::Allow
            }
        }
        "web_fetch" | "preview_html" | "self_test_browser" => Verdict::Ask {
            reason: "сеть — вне папки проекта, подтверди".into(),
        },
        _ => {
            // профиль явно пометил инструмент как требующий подтверждения.
            if levels.ask.iter().any(|t| t == tool) {
                Verdict::Ask {
                    reason: "инструмент помечен профилем как требующий подтверждения".into(),
                }
            } else {
                // неизвестный инструмент: их гейтит профиль/сервер.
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
    fn exec_asks_in_read_mode_and_passes_in_project() {
        // только чтение: команда — изменение состояния, спрашиваем
        let v = decide(
            "exec",
            &json!({"command": "echo hi"}),
            &pb(),
            &PolicyLevels::default(),
            ApprovalMode::Read,
        );
        assert!(matches!(v, Verdict::Ask { .. }), "получено {v:?}");
        // запись в папку проекта: команда исполняется внутри проекта — пропускаем
        let v = decide(
            "bg_exec",
            &json!({"command": "ping -t localhost"}),
            &pb(),
            &PolicyLevels::default(),
            ApprovalMode::Project,
        );
        assert_eq!(v, Verdict::Allow);
    }

    #[test]
    fn always_allow_list_is_honored() {
        let lv = PolicyLevels {
            always_allow: vec!["exec".into()],
            ..Default::default()
        };
        // в режиме «только чтение» always_allow профиля — мостик доверия:
        // exec по-прежнему проходит без вопроса
        assert_eq!(
            decide(
                "exec",
                &json!({"command": "cargo test"}),
                &pb(),
                &lv,
                ApprovalMode::Read
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn exec_safety_net_beats_always_allow() {
        // даже «доверенный» профиль и фулл доступ не исполнят format/rm -rf /
        let lv = PolicyLevels {
            always_allow: vec!["exec".into()],
            ..Default::default()
        };
        let v = decide("exec", &json!({"command": "format c:"}), &pb(), &lv, ApprovalMode::Full);
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
        let v = decide("exec", &json!({"command": "rm -rf /"}), &pb(), &lv, ApprovalMode::Full);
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
            ApprovalMode::Full,
        );
        assert!(matches!(v, Verdict::Deny { .. }), "получено {v:?}");
        // подстрока ищется и в имени инструмента
        let lv2 = PolicyLevels {
            deny_patterns: vec!["exec_".into()],
            ..Default::default()
        };
        let v2 = decide("exec_rm", &json!({}), &pb(), &lv2, ApprovalMode::Full);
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
                &lv,
                ApprovalMode::Project
            ),
            Verdict::Allow
        );
        assert_eq!(
            decide(
                "write_file",
                &json!({"path": "src/deep/../../x.txt"}),
                &pb(),
                &lv,
                ApprovalMode::Project
            ),
            Verdict::Allow,
            "лексическая нормализация схлопывает .."
        );
        assert!(matches!(
            decide(
                "write_file",
                &json!({"path": "..\\secret.txt"}),
                &pb(),
                &lv,
                ApprovalMode::Project
            ),
            Verdict::Ask { .. }
        ));
        assert!(
            matches!(
                decide(
                    "edit_file",
                    &json!({"path": r"D:\other\a.txt"}),
                    &pb(),
                    &lv,
                    ApprovalMode::Project
                ),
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
                &lv,
                ApprovalMode::Project
            ),
            Verdict::Ask { .. }
        ));
        // пустой путь — вне workspace
        assert!(matches!(
            decide(
                "write_file",
                &json!({"path": ""}),
                &pb(),
                &lv,
                ApprovalMode::Project
            ),
            Verdict::Ask { .. }
        ));
    }

    #[test]
    fn network_tools_are_ask() {
        let lv = PolicyLevels::default();
        for t in ["web_fetch", "preview_html", "self_test_browser"] {
            let v = decide(
                t,
                &json!({"url": "https://example.com"}),
                &pb(),
                &lv,
                ApprovalMode::Project,
            );
            assert!(matches!(v, Verdict::Ask { .. }), "{t} → {v:?}");
        }
    }

    #[test]
    fn profile_ask_list_and_unknown_tools() {
        let lv = PolicyLevels {
            ask: vec!["screenshot".into()],
            ..Default::default()
        };
        // screenshot — read-инструмент: профильный ask не может его остановить
        assert_eq!(
            decide("screenshot", &json!({}), &pb(), &lv, ApprovalMode::Project),
            Verdict::Allow
        );
        let lv2 = PolicyLevels {
            ask: vec!["mcp_add_server".into()],
            always_allow: Vec::new(),
            ..Default::default()
        };
        assert!(matches!(
            decide(
                "mcp_add_server",
                &json!({}),
                &pb(),
                &lv2,
                ApprovalMode::Project
            ),
            Verdict::Ask { .. }
        ));
        // неизвестный инструмент — allow (в режиме проекта)
        assert_eq!(
            decide(
                "ue5__spawn_plugin",
                &json!({}),
                &pb(),
                &PolicyLevels::default(),
                ApprovalMode::Project
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn read_mode_passes_only_reads() {
        let lv = PolicyLevels::default();
        for t in ["read_file", "list_dir", "search", "screenshot", "bg_list"] {
            let v = decide(t, &json!({"path": "a.txt"}), &pb(), &lv, ApprovalMode::Read);
            assert_eq!(v, Verdict::Allow, "{t} → {v:?}");
        }
        // note_create/todo_add не здесь: они в default always_allow — профильный
        // мостик доверия пропускает их даже в режиме только чтения
        for t in ["write_file", "exec", "web_fetch", "preview_html"] {
            let v = decide(t, &json!({"path": "a.txt"}), &pb(), &lv, ApprovalMode::Read);
            assert!(matches!(v, Verdict::Ask { .. }), "{t} → {v:?}");
        }
    }

    #[test]
    fn full_mode_allows_everything_except_hard_net() {
        let lv = PolicyLevels {
            deny_patterns: vec!["git push".into()],
            ..Default::default()
        };
        // запись наружу и сеть — без вопросов
        assert_eq!(
            decide(
                "write_file",
                &json!({"path": "..\\x.txt"}),
                &pb(),
                &lv,
                ApprovalMode::Full
            ),
            Verdict::Allow
        );
        assert_eq!(
            decide(
                "web_fetch",
                &json!({"url": "https://example.com"}),
                &pb(),
                &lv,
                ApprovalMode::Full
            ),
            Verdict::Allow
        );
        // но deny-паттерн и стоп-лист команд остаются
        assert!(matches!(
            decide(
                "exec",
                &json!({"command": "git push"}),
                &pb(),
                &lv,
                ApprovalMode::Full
            ),
            Verdict::Deny { .. }
        ));
    }

    #[test]
    fn mcp_decide_follows_mode() {
        // read-only имена проходят в любом режиме
        for t in [
            "mcp__agent-desktop__desktop_screenshot",
            "mcp__agent-desktop__desktop_list_windows",
            "mcp__agent-desktop__desktop_snapshot",
        ] {
            for m in [ApprovalMode::Read, ApprovalMode::Project] {
                assert_eq!(decide_mcp(t, m), Verdict::Allow, "{t} / {m:?}");
            }
        }
        // действия — подтверждение, кроме фулла
        for t in [
            "mcp__agent-desktop__desktop_click",
            "mcp__agent-desktop__desktop_type",
            "mcp__agent-desktop__desktop_set_value",
        ] {
            for m in [ApprovalMode::Read, ApprovalMode::Project] {
                assert!(
                    matches!(decide_mcp(t, m), Verdict::Ask { .. }),
                    "{t} / {m:?}"
                );
            }
            assert_eq!(decide_mcp(t, ApprovalMode::Full), Verdict::Allow);
        }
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

}
