//! Сжатие контекста (compaction): старая часть разговора превращается в конспект,
//! и модели отправляется конспект + свежий хвост, а не дословная история.
//! Сам чат на диске не меняется — GUI по-прежнему видит все сообщения.

use crate::config::Config;
use crate::llm::chat_stream;
use crate::session::{estimate_tokens, is_service, request_cost, Summary};
use anyhow::Result;
use serde_json::{json, Value};

/// Значение порога по умолчанию (доля бюджета контекста); настраивается в GUI
/// («Автосжатие» + «Порог, %») и попадает в `Config::compact_trigger`.
pub const DEFAULT_TRIGGER: f64 = 0.72;
/// Сколько последних групп (сообщение + его tool-ответы) оставляем дословно.
pub const KEEP_GROUPS: usize = 5;
/// Транскрипт для конспектора: гигантские дампы тулов не гоняем целиком.
const MAX_MSG_CHARS: usize = 1400;

const SYSTEM: &str = "Ты сжимаешь историю диалога в конспект для продолжения работы. \
Пиши по-русски, плотными фактами: что пользователь хотел, что уже сделано, какие файлы \
и команды затронуты, какие решения и договорённости действуют, что осталось. Никаких \
восклицаний и оценок, только факты; объём — до 300 слов.";

/// Индексы групп: `assistant` с `tool_calls` склеен со своими `tool`-сообщениями,
/// чтобы сжатие не разорвало вызов и его результат.
pub fn groups(messages: &[Value]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, m) in messages.iter().enumerate() {
        if is_service(m) {
            continue;
        }
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "tool" && !out.is_empty() {
            out.last_mut().unwrap().1 = i + 1;
        } else {
            out.push((i, i + 1));
        }
    }
    out
}

/// Оценка всего запроса: системный промпт + схемы инструментов + история.
pub fn estimate_total(system: &str, tools: &Value, messages: &[Value]) -> usize {
    estimate_tokens(system)
        + estimate_tokens(&tools.to_string())
        + messages
            .iter()
            .filter(|m| !is_service(m))
            .map(request_cost)
            .sum::<usize>()
}

/// Индекс, до которого сообщения можно заменить конспектом (первое оставшееся
/// сообщение). `None` — сжимать нечего (история короткая или весь хвост не влезает
/// в `keep_budget`).
pub fn cut_index(messages: &[Value], keep_groups: usize, keep_budget: usize) -> Option<usize> {
    let gs = groups(messages);
    // смысл есть только если old-части хотя бы на 3 группы больше, чем хвост
    if gs.len() <= keep_groups + 2 {
        return None;
    }
    let mut used = 0usize;
    let mut keep_from = gs.len();
    for (gi, (start, end)) in gs.iter().rev().enumerate() {
        let cost: usize = messages[*start..*end].iter().map(request_cost).sum();
        if gi >= keep_groups || used + cost > keep_budget {
            break;
        }
        used += cost;
        keep_from = *start;
    }
    if keep_from == 0 || keep_from >= messages.len() {
        return None;
    }
    Some(keep_from)
}

/// Транскрипт старых сообщений для конспектора.
fn transcript(messages: &[Value]) -> String {
    let mut out = String::new();
    for m in messages {
        if is_service(m) {
            continue;
        }
        let role = m.get("role").and_then(Value::as_str).unwrap_or("?");
        let text = match m.get("content") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => String::new(),
        };
        let text = if text.chars().count() > MAX_MSG_CHARS {
            let head: String = text.chars().take(MAX_MSG_CHARS).collect();
            format!("{head}…[дальше обрезано]")
        } else {
            text
        };
        if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
            let names: Vec<String> = calls
                .iter()
                .map(|c| {
                    c.get("function")
                        .and_then(|f| f.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_string()
                })
                .collect();
            out.push_str(&format!("{role}: {text}\nвызвал: {}\n", names.join(", ")));
        } else {
            out.push_str(&format!("{role}: {text}\n"));
        }
    }
    out
}

/// Просит модель сжать `dropped` в конспект. Стриминг не показываем в UI:
/// это служебный запрос, его результат придёт как notice.
pub async fn summarize(cfg: &Config, dropped: &[Value]) -> Result<String> {
    let ask = json!({
        "role": "user",
        "content": format!("Сожми эту историю в конспект:\n\n{}", transcript(dropped))
    });
    let res = chat_stream(cfg, SYSTEM, &[ask], &mut |_| {}).await?;
    Ok(res.text.trim().to_string())
}

/// Есть ли что сжимать: хвост длиннее «держать»-групп и бюджета удержания.
/// Нужно, чтобы порог, превышенный только фиксированным оверхедом (системный
/// промпт + схемы инструментов), не рождал CompactStart на пустом чате.
pub fn can_cut(cfg: &Config, messages: &[Value], current: Option<&Summary>) -> bool {
    let start = current.map(|s| s.covered).unwrap_or(0);
    let keep_budget = (cfg.context_budget_tokens.max(1) as f64 * 0.45) as usize;
    cut_index(&messages[start..], KEEP_GROUPS, keep_budget).is_some()
}

/// Пора ли сжимать (авто): запрос занял больше `cfg.compact_trigger` бюджета.
pub fn should_compact(cfg: &Config, system: &str, tools: &Value, messages: &[Value]) -> bool {
    if !cfg.auto_compact {
        return false;
    }
    let budget = cfg.context_budget_tokens.max(1);
    (estimate_total(system, tools, messages) as f64) >= budget as f64 * cfg.compact_trigger
}

/// Если история перевалила порог — возвращает новый конспект. Ошибки конспектора
/// не роняют ход: тогда просто ничего не сжимается.
pub async fn maybe_compact(
    cfg: &Config,
    system: &str,
    tools: &Value,
    messages: &[Value],
    current: Option<&Summary>,
) -> Option<Summary> {
    if !should_compact(cfg, system, tools, messages) {
        return None;
    }
    run_compact(cfg, messages, current, KEEP_GROUPS).await
}

/// Ручной `/compact`: сжимает независимо от порога (хвост держим короче — 2 группы).
pub async fn force_compact(
    cfg: &Config,
    messages: &[Value],
    current: Option<&Summary>,
) -> Option<Summary> {
    run_compact(cfg, messages, current, 2).await
}

/// Собственно сжатие: режет хвост, просит модель свернуть старую часть.
pub async fn run_compact(
    cfg: &Config,
    messages: &[Value],
    current: Option<&Summary>,
    keep: usize,
) -> Option<Summary> {
    let start = current.map(|s| s.covered).unwrap_or(0);
    let keep_budget = (cfg.context_budget_tokens.max(1) as f64 * 0.45) as usize;
    let cut = cut_index(&messages[start..], keep, keep_budget)?;
    let covered = start + cut;
    let dropped = &messages[start..covered];
    let count = dropped.iter().filter(|m| !is_service(m)).count();
    let mut text = summarize(cfg, dropped).await.ok()?;
    if text.is_empty() {
        return None;
    }
    // Постфикс скилов: загруженные скилы перечисляются в конспекте, чтобы после
    // сжатия модель знала, что они загружены, и могла перечитать тело через
    // load_skill. Старый блок <compacted_skills> из прежнего конспекта не входит
    // в транскрипт (compact-строка служебная) — новая строка его полностью заменяет.
    if let Some(lock) = &cfg.skills {
        if let Ok(reg) = lock.read() {
            let loaded = crate::session::skills_loaded(messages);
            if let Some(header) = crate::skills::build_compacted_skills_header(&loaded, &reg) {
                text = format!("{text}\n\n{header}");
            }
        }
    }
    Some(Summary {
        text,
        covered,
        count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn msgs(n: usize, pad: usize) -> Vec<Value> {
        let mut v = vec![json!({ "type": "meta", "profile": "chat" })];
        for i in 0..n {
            v.push(json!({ "role": "user", "content": format!("q{i} {}", "х".repeat(pad)) }));
            v.push(json!({ "role": "assistant", "content": format!("a{i} {}", "у".repeat(pad)) }));
        }
        v
    }

    #[test]
    fn groups_glue_tool_results() {
        let m = vec![
            json!({"role": "user", "content": "q"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "1", "function": {"name": "exec", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "1", "content": "ok"}),
            json!({"role": "assistant", "content": "a"}),
        ];
        assert_eq!(groups(&m), vec![(0, 1), (1, 3), (3, 4)]);
    }

    #[test]
    fn cut_keeps_recent_groups_and_never_cuts_a_group() {
        let m = msgs(8, 300);
        let cut = cut_index(&m, 2, 10_000).expect("должно быть что сжать");
        // leftover не больше хвоста из 2 групп: последние две группы точно остаются
        assert!(cut <= m.len() - 2);
        // срез не разрывает пару user/assistant
        assert_eq!(m[cut]["role"].as_str(), Some("user"));
        // короткая история не сжимается
        assert!(cut_index(&msgs(2, 300), 2, 10_000).is_none());
    }

    #[test]
    fn estimate_counts_system_tools_and_history() {
        let m = msgs(3, 300);
        let only_history = estimate_total("", &json!([]), &m);
        let with_all = estimate_total(
            "системный промпт на тысячу символов".repeat(3).as_str(),
            &json!([{"name": "exec"}]),
            &m,
        );
        assert!(with_all > only_history);
    }
}
