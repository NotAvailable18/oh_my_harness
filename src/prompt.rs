use crate::config::Config;
use crate::tools;

/// Буллит пропкта про карточки GenUI. Отдельная константа: внутри literal'а
/// формат-строки фигурные скобки пришлось бы удваивать, здесь их не экранируем.
const GENU_RULES: &str = "- Структурируй ответы: сравнения, числа, шаги, статусы, риски — карточками в fence-блоке\n```moh-ui с JSON-спекой {\"items\":[…]} (GUI рисует карточки, консоль показывает как есть).\nТипы: text{content}, callout{tone,content,title?}, list{items}, table{columns,rows},\nkeyvalue{pairs:[{key,value}]}, stat{label,value,delta?}, progress{value,label?},\nbadge{label,tone?}, steps{steps:[{title,desc?}]}, timeline{items:[{title,desc?,time?}]},\ndivider{label?}, code{code,lang?}, link{label,href}, chart{kind:bars|line|donut,data:[{label,value}]},\nplot{series:[{expr}],xMin?,xMax?}, svg{code}, quiz{question,options:[{label,correct?}]},\nbutton/input/select/checkbox/radio/switch/slider/textarea/submit{…} — интерактив, только\nкогда нужен ввод пользователя; JSON строгий, внутри текстовых полей без markdown и вложенных fence.\n";

/// Identity + task + workspace context. Deliberately ~1k tokens, not 14k:
/// tool schemas travel separately in the `tools` parameter.
///
/// Профиль может полностью заменить тело промпта (`cfg.profile_prompt`); шапка
/// (имя, корень воркспейса, платформа, дата) и список доступных инструментов
/// добавляются всегда — иначе модель не знает, где она и чем может работать.
pub fn build_system_prompt(cfg: &Config) -> String {
    let platform = if cfg!(windows) {
        "Windows (exec runs PowerShell: pwsh, else powershell/cmd — pass shell='cmd' if you need cmd.exe)"
    } else {
        "Unix (shell: sh)"
    };
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();

    // harness.md целиком, но с потолком: карта доков и отпечатки источников в его
    // хвосте должны попадать агенту, а не обрезаться на середине (было 3000).
    let task = std::fs::read_to_string(cfg.workspace.join("harness.md"))
        .map(|t| t.chars().take(8000).collect::<String>())
        .unwrap_or_else(|_| "(no harness.md yet — ask the user for the task)".into());

    let allowed = tools::allowed_names(&cfg.allowed_tools);
    let note = crate::mcp::prompt_note(&cfg.mcp_servers);
    // Язык ответов — настройка «Язык ответов» (GuiSettings.language):
    // «program» — язык программы (русский), иначе — язык обращения пользователя.
    let lang_rule = match cfg.language.as_deref() {
        Some("program") => {
            "- Отвечай на языке программы: русском. Be concise; act rather than narrate.\n"
        }
        _ => "- Answer in the user's language. Be concise; act rather than narrate.\n",
    };
    // Суб-агенты: модель должна знать про делегирование, пока у хода есть хаб
    let sub_note = if cfg.subagents.is_some() {
        "\nSub-agents: `spawn_subagent(task)` делегирует самодостаточную задачу \
         фоновому агенту (он не видит историю чата — формулируй задачу полностью). \
         `subagent_status`/`subagent_wait` — отслеживание итогов, `subagent_chat` — \
         просмотр его чата, `subagent_send` — сообщение исполняющемуся суб-агенту, \
         `subagent_stop` — остановка. Делегируй независимые куски работы, а не мелочи."
            .to_string()
    } else {
        String::new()
    };
    let tools_line = if note.is_empty() {
        format!("Allowed tools: {}.{sub_note}", allowed.join(", "))
    } else {
        format!("Allowed tools: {}.\n{note}{sub_note}", allowed.join(", "))
    };

    let body = match cfg.profile_prompt.as_deref() {
        Some(custom) => format!(
            "Профиль «{profile}». Системный промпт профиля:\n{custom}\n\n\
             {lang_rule}\
             Задача проекта (harness.md):\n{task}",
            profile = cfg.profile_id,
            custom = custom.trim(),
            task = task,
        ),
        None => format!(
            "Task context (harness.md):\n{task}\n\n\
             Rules:\n\
             {lang_rule}\
             - Never guess file contents — read_file first, then edit_file with exact old_text.\n\
             - Use exec for builds/tests; its output may be truncated, read the file for more.\n\
             - Долгоживущие процессы (тестовый сервер, ping, долгая сборка) — `bg_exec`: запуск в фон \
             без ожидания, ход продолжается. Вывод потом — `bg_output(id)`, список — `bg_list`, \
             остановка — `bg_stop(id)`. Не держи ход в exec ради таких команд.\n\
             - Computer use: рабочий стол (чужие программы и окна) управляется ТОЛЬКО MCP-\n\
             инструментами `mcp__agent-desktop__desktop_*`: `desktop_list_windows` — список\n\
             окон, `desktop_snapshot` — дерево accessibility (работает и по свёрнутым\n\
             окнам), `desktop_find` — ref по роли/имени, затем `desktop_click` / `desktop_type`\n\
             / `desktop_press`; снимки — `desktop_screenshot`. Не запускай CLI agent-desktop\n\
             через exec и не кликай координатами, если дерева достаточно. Пока идёт MCP-\n\
             вызов, в GUI висит оверлей «Moh управляет» с кнопкой остановки, а на экране —\n\
             крашеный курсор.\n\
             - MCP-инструменты вызывай напрямую по имени `mcp__<id>__<tool>`; CLI серверов\n\
             (agent-desktop, blender-mcp …) через exec не поднимай — exec вернёт подсказку.\n\
             Схемы инструментов конкретного сервера — `mcp_list` с `server=<id>`.\n\
             - Visual evidence: окна — `mcp__agent-desktop__desktop_screenshot`, вёрстку\n\
             проверяй `self_test_browser`; на vision-моделях снимок прикладывается к\n\
             следующему раунду сам.\n\
             - Paths are relative to the workspace root; you cannot touch anything outside it.\n\
             - Создаёшь задачу через `todo_add`? `workspace_path` бери из `project_list`, не выдумывай путь.\n\
             - Если для решения не хватает данных — спроси (`ask_user`): 2-6 коротких вариантов, \
             «свой вариант» интерфейс добавляет последним сам; без вариантов — открытый вопрос. \
             Один вопрос на решение, не цепочка уточнений.\n\
             {GENU_RULES}\
             - End each task with a 2-3 line summary of what changed.",
        ),
    };

    format!(
        "You are {name}, a minimal coding agent running on your own Rust harness.\n\
         You are not a hosted assistant: you operate a local workspace, run real commands, and edit files.\n\n\
         Workspace root: {root}\n\
         Platform: {platform}. Date: {date}.\n\
         {tools_line}\n\n\
         {body}",
        name = cfg.name,
        root = cfg.workspace.display(),
        platform = platform,
        date = date,
        tools_line = tools_line,
        body = match cfg.extra_system.as_deref() {
            Some(extra) if !extra.trim().is_empty() => format!("{body}\n\n{extra}"),
            _ => body,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cfg(prompt: Option<&str>, tools: Vec<&str>) -> Config {
        Config {
            name: "Moh".into(),
            base_url: "http://x/v1".into(),
            model: "m".into(),
            api_key: "k".into(),
            workspace: std::env::current_dir().unwrap(),
            session_path: PathBuf::from("s.jsonl"),
            media_dir: std::env::current_dir().unwrap(),
            temp_dir: std::env::current_dir().unwrap().join("shots"),
            context_budget_tokens: 8000,
            auto_compact: true,
            compact_trigger: crate::compact::DEFAULT_TRIGGER,
            max_tokens: None,
            max_tool_rounds: 12,
            loop_repeats: crate::loopguard::DEFAULT_LOOP_REPEATS,
            show_reasoning: true,
            pretty: true,
            enable_thinking: None,
            reasoning_effort: None,
            reasoning_mode: None,
            reasoning_format: None,
            http2: false,
            http_pool_idle_secs: None,
            fake: true,
            vision: false,
            audio: false,
            stt: crate::stt::SttSettings::default(),
            web: Default::default(),
            stop: crate::cancel::stop_ref(),
            profile_id: "chat".into(),
            profile_prompt: prompt.map(str::to_string),
            allowed_tools: tools.iter().map(|t| t.to_string()).collect(),
            mcp_servers: Vec::new(),
            extra_system: None,
            ask: crate::ask::AskRegistry::new(),
            responder: crate::ask::Responder::Event,
            skills: None,
            subagents: None,
            extra_tools: None,
            policy: Default::default(),
            approval: crate::approval::ApprovalRegistry::new(),
            approval_timeout_secs: 5,
            computer_auto_approve: false,
            approval_mode: Default::default(),
            language: None,
        }
    }

    #[test]
    fn profile_prompt_replaces_rules_but_keeps_header() {
        let p = build_system_prompt(&cfg(Some("Только читай и молчи."), vec!["read_file"]));
        assert!(p.contains("Только читай и молчи."));
        assert!(p.contains("Профиль «chat»"));
        assert!(p.contains("Allowed tools: read_file."));
        assert!(!p.contains("End each task with"));
    }

    #[test]
    fn default_profile_lists_every_tool() {
        let p = build_system_prompt(&cfg(None, vec![]));
        assert!(p.contains("Rules:"));
        assert!(p.contains("screenshot"));
        assert!(
            p.contains("ask_user"),
            "модель должна знать, что может спросить"
        );
        assert!(p.contains("write_file"));
    }

    #[test]
    fn prompt_teaches_genui_fence() {
        let p = build_system_prompt(&cfg(None, vec![]));
        assert!(
            p.contains("```moh-ui"),
            "модель должна знать про fence карточек"
        );
        assert!(p.contains("callout"));
        // профиль со своим промптом rules не получает — это его осознанный выбор
        let c = build_system_prompt(&cfg(Some("Молчи."), vec![]));
        assert!(!c.contains("```moh-ui"));
    }

    #[test]
    fn subagent_tools_mentioned_only_with_a_hub() {
        let mut c = cfg(None, vec![]);
        assert!(!build_system_prompt(&c).contains("spawn_subagent"));
        let dir = std::env::temp_dir().join(format!("moh-prompt-sub-{}", std::process::id()));
        c.subagents = Some(std::sync::Arc::new(crate::subagents::SubagentHub::new(
            dir.clone(),
        )));
        let p = build_system_prompt(&c);
        assert!(
            p.contains("spawn_subagent"),
            "модель знает про делегирование"
        );
        assert!(p.contains("subagent_chat"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn language_setting_switches_the_answer_language_rule() {
        let mut c = cfg(None, vec![]);
        assert!(
            build_system_prompt(&c).contains("Answer in the user's language"),
            "по умолчанию — язык обращения"
        );
        c.language = Some("program".to_string());
        assert!(
            build_system_prompt(&c).contains("Отвечай на языке программы"),
            "«program» — язык программы"
        );
        // правило действует и при собственном промпте профиля
        let mut p = cfg(Some("Молчи."), vec![]);
        assert!(
            build_system_prompt(&p).contains("Answer in the user's language"),
            "профиль по умолчанию не ломает правило"
        );
        p.language = Some("program".to_string());
        assert!(
            build_system_prompt(&p).contains("Отвечай на языке программы"),
            "«program» работает и в ветке профиля"
        );
    }
}
