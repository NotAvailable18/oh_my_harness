use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;

/// JSONL-backed conversation: survives restarts, append-only on disk.
#[derive(Debug, Clone)]
pub struct Session {
    pub path: PathBuf,
    pub messages: Vec<Value>,
}

impl Session {
    pub fn load(path: PathBuf) -> Result<Self> {
        let mut messages = Vec::new();
        let mut repaired = 0usize;
        if path.exists() {
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("read {}", path.display()))?;
            for (i, line) in raw.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                // Ремонт как в DSH session-persistence-jsonl: краш во время записи
                // оставляет усечённую последнюю строку — раньше это убивало всю
                // сессию при загрузке. Битые строки пропускаем с предупреждением.
                match serde_json::from_str::<Value>(line) {
                    Ok(v) => messages.push(v),
                    Err(e) => {
                        repaired += 1;
                        eprintln!(
                            "[session] пропущена битая строка {}:{} ({e})",
                            path.display(),
                            i + 1
                        );
                    }
                }
            }
        }
        if repaired > 0 {
            eprintln!("[session] восстановлено: пропущено битых строк: {repaired}");
        }
        Ok(Self { path, messages })
    }

    pub fn push(&mut self, msg: Value) -> Result<()> {
        self.messages.push(msg.clone());
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(f, "{}", serde_json::to_string(&msg)?)?;
        Ok(())
    }

    pub fn reset(&mut self) -> Result<()> {
        self.messages.clear();
        std::fs::write(&self.path, "")?;
        Ok(())
    }
}

/// Cheap estimate: ~3 chars per token for mixed ru/en text.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count() / 3 + 1
}

/// Display-only keys: kept on disk for replay, never sent back to the provider.
const DISPLAY_ONLY_KEYS: [&str; 1] = ["reasoning"];

/// Первая строка сессии может быть служебной (`{"type":"meta", ...}`): она описывает
/// сессию (например, профиль), но не участвует в запросе к модели.
pub fn session_profile(messages: &[Value]) -> Option<String> {
    meta_field(messages, "profile")
}

/// Провайдер, привязанный к сессии (пусто — использовать глобально активный).
pub fn session_provider(messages: &[Value]) -> Option<String> {
    meta_field(messages, "provider")
}

/// Модель, привязанная к сессии (пусто — использовать глобально активную).
pub fn session_model(messages: &[Value]) -> Option<String> {
    meta_field(messages, "model")
}

/// Название сессии, записанное при создании (например, «документация проекта»).
/// Пусто — название выводится из первого сообщения.
pub fn session_title(messages: &[Value]) -> Option<String> {
    meta_field(messages, "title")
}

fn meta_field(messages: &[Value], key: &str) -> Option<String> {
    messages.iter().find_map(|m| {
        if m.get("type").and_then(Value::as_str) == Some("meta") {
            m.get(key).and_then(Value::as_str).map(str::to_string)
        } else {
            None
        }
    })
}

pub fn is_meta(msg: &Value) -> bool {
    msg.get("type").and_then(Value::as_str) == Some("meta")
}

/// Служебные строки JSONL: `meta`, конспект сжатия, метрики хода. У них нет `role`,
/// поэтому в запрос к модели они не попадают ни в каком окне.
pub fn is_service(msg: &Value) -> bool {
    msg.get("type").and_then(Value::as_str).is_some()
}

/// Строка meta для записи в начало новой сессии. Профиль обязателен;
/// `provider`/`model` привязывают модель к этой сессии (иначе — глобально активная),
/// `title` фиксирует название до первого сообщения.
pub fn meta_line(
    profile_id: &str,
    provider: Option<&str>,
    model: Option<&str>,
    title: Option<&str>,
) -> Value {
    let mut m = serde_json::json!({ "type": "meta", "profile": profile_id });
    if let Some(p) = provider {
        m["provider"] = Value::String(p.to_string());
    }
    if let Some(md) = model {
        m["model"] = Value::String(md.to_string());
    }
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        m["title"] = Value::String(t.to_string());
    }
    m
}

/// Обновляет существующую мета-строку, сохраняя прочие поля: меняет только
/// переданные (`profile`/`provider`/`model`/`title`). Если мета-строки нет — создаёт.
pub fn patch_meta(
    existing: Option<&Value>,
    profile: Option<&str>,
    provider: Option<&str>,
    model: Option<&str>,
    title: Option<&str>,
) -> Value {
    let mut m = existing
        .cloned()
        .unwrap_or_else(|| json!({ "type": "meta" }));
    if let Some(p) = profile {
        m["profile"] = Value::String(p.to_string());
    }
    if let Some(p) = provider {
        m["provider"] = Value::String(p.to_string());
    }
    if let Some(md) = model {
        m["model"] = Value::String(md.to_string());
    }
    if let Some(t) = title {
        m["title"] = Value::String(t.to_string());
    }
    m["type"] = Value::String("meta".to_string());
    m
}

/// Булево поле из первой мета-строки сессии (например `subagents` — включена ли
/// командная работа). None — поле отсутствует (старые сессии: по умолчанию выкл).
pub fn meta_bool(messages: &[Value], key: &str) -> Option<bool> {
    messages
        .iter()
        .find(|m| is_meta(m))
        .and_then(|m| m.get(key))
        .and_then(Value::as_bool)
}

/// Строковое поле из первой мета-строки сессии (например `approval_mode` —
/// уровень подтверждений). None — поле отсутствует (старые сессии).
pub fn meta_str(messages: &[Value], key: &str) -> Option<String> {
    messages
        .iter()
        .find(|m| is_meta(m))
        .and_then(|m| m.get(key))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// base64-вложения не считаем по длине: картинка/аудио стоят константу,
/// иначе одно фото выбрасывало бы всю историю из окна.
const MEDIA_TOKENS: usize = 800;

fn part_cost(part: &Value) -> usize {
    match part.get("type").and_then(Value::as_str) {
        Some("text") => estimate_tokens(part.get("text").and_then(Value::as_str).unwrap_or("")),
        Some("image_url") | Some("input_audio") => MEDIA_TOKENS,
        _ => estimate_tokens(&part.to_string()),
    }
}

/// Стоимость сообщения для бюджета окна.
pub(crate) fn request_cost(msg: &Value) -> usize {
    let mut cost = match msg.get("content") {
        Some(Value::Array(parts)) => parts.iter().map(part_cost).sum::<usize>(),
        Some(Value::String(s)) => estimate_tokens(s),
        _ => estimate_tokens(&requestable(msg).to_string()),
    };
    if let Some(calls) = msg.get("tool_calls") {
        cost += estimate_tokens(&calls.to_string());
    }
    cost + 8
}

/// A message as it should appear in the request body.
fn requestable(msg: &Value) -> Value {
    let mut m = msg.clone();
    if let Some(obj) = m.as_object_mut() {
        for k in DISPLAY_ONLY_KEYS {
            obj.remove(k);
        }
    }
    m
}

/// Builds the request window: keeps the most recent groups that fit the budget.
/// An assistant message with tool_calls stays glued to its following tool results,
/// so the model never sees a tool result without its call (or vice versa).
pub fn window_messages(messages: &[Value], budget_tokens: usize) -> Vec<Value> {
    let mut groups: Vec<Vec<&Value>> = Vec::new();
    for m in messages {
        if is_service(m) {
            continue;
        }
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "tool" && !groups.is_empty() {
            groups.last_mut().unwrap().push(m);
        } else {
            groups.push(vec![m]);
        }
    }

    let mut picked: Vec<&Value> = Vec::new();
    let mut used = 0usize;
    for g in groups.iter().rev() {
        let cost: usize = g.iter().map(|m| request_cost(m)).sum();
        if used + cost > budget_tokens && !picked.is_empty() {
            break;
        }
        used += cost;
        for m in g.iter().rev() {
            picked.push(m);
        }
    }
    picked.reverse();
    picked.into_iter().map(requestable).collect()
}

/// Конспект старой части разговора: модели отправляется он + свежий хвост,
/// а на диске остаются все сообщения (GUI видит полный чат).
#[derive(Debug, Clone)]
pub struct Summary {
    pub text: String,
    /// Позиция в `session.messages`, до которой всё свернуто (первое оставшееся сообщение).
    pub covered: usize,
    /// Сколько обычных сообщений (без служебных строк) вошло в конспект — для показа.
    pub count: usize,
}

/// Строка конспекта в JSONL сессии.
pub fn compact_line(text: &str, covered: usize, count: usize) -> Value {
    json!({ "type": "compact", "summary": text, "covered": covered, "count": count })
}

/// Актуальный конспект сессии (последняя compact-строка).
pub fn read_summary(messages: &[Value]) -> Option<Summary> {
    messages.iter().rev().find_map(|m| {
        if m.get("type").and_then(Value::as_str) != Some("compact") {
            return None;
        }
        let text = m.get("summary").and_then(Value::as_str)?.to_string();
        let covered = m.get("covered").and_then(Value::as_u64).unwrap_or(0) as usize;
        let count = m
            .get("count")
            .and_then(Value::as_u64)
            .unwrap_or(covered as u64) as usize;
        Some(Summary {
            text,
            covered,
            count,
        })
    })
}

/// Строка метрик завершённого хода: их не отправляем модели, но по ним GUI
/// восстанавливает статистику сессии при открытии старой истории.
pub fn turn_stats_line(stats: &crate::metrics::TurnStats) -> Value {
    let mut v = serde_json::to_value(stats).unwrap_or_else(|_| json!({}));
    v["type"] = json!("turn_stats");
    v
}

/// Служебная строка загруженных скилов сессии: модель её не видит (`is_service`),
/// но при replay из JSONL состояние восстанавливается. Последняя строка побеждает.
pub fn skills_line(loaded: &[String]) -> Value {
    json!({ "type": "skills", "loaded": loaded })
}

/// Загруженные скилы сессии (последняя skills-строка).
pub fn skills_loaded(messages: &[Value]) -> Vec<String> {
    messages
        .iter()
        .rev()
        .find_map(|m| {
            if m.get("type").and_then(Value::as_str) != Some("skills") {
                return None;
            }
            m.get("loaded").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect::<Vec<String>>()
            })
        })
        .unwrap_or_default()
}

/// Observability: одна JSONL-строка на вызов инструмента. Сервисная (её `type`
/// excluded из запроса модели через `is_service`), args и error — после секретной
/// чистки `redact` (этап 2): модель не видит значений секретов в истории.
/// При ошибке — `ok:false` + краткий `error`.
pub fn tool_call_line(
    name: &str,
    args: Value,
    ok: bool,
    duration_ms: u64,
    truncated: bool,
    error: Option<&str>,
) -> Value {
    let mut line = json!({
        "type": "tool_call",
        "ts": chrono::Utc::now().to_rfc3339(),
        "name": name,
        "args": crate::redact::redact_value(&args),
        "ok": ok,
        "duration_ms": duration_ms,
        "truncated": truncated,
    });
    if let Some(e) = error {
        line["error"] = json!(crate::redact::redact(e));
    }
    line
}

/// Все записанные метрики ходов, в порядке появления (включая частичные).
pub fn read_turn_stats(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .filter(|m| m.get("type").and_then(Value::as_str) == Some("turn_stats"))
        .cloned()
        .collect()
}

/// Последняя запись метрик каждого хода. Во время хода ядро пишет частичные строки
/// (`partial: true`) с тем же `turn_id`, поэтому один ход считается один раз, а не
/// столько раз, сколько раундов в нём было. Строки старых сессий без `turn_id`
/// считаются отдельными ходами.
pub fn turn_entries(messages: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut pos: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    let mut fallback = 0u64;
    for m in messages {
        if m.get("type").and_then(Value::as_str) != Some("turn_stats") {
            continue;
        }
        let id = match m.get("turn_id").and_then(Value::as_u64) {
            Some(v) => v,
            None => {
                fallback += 1;
                fallback
            }
        };
        match pos.get(&id) {
            Some(&i) => out[i] = m.clone(),
            None => {
                pos.insert(id, out.len());
                out.push(m.clone());
            }
        }
    }
    out
}

/// Сколько ходов уже лежит в сессии — по нему нумеруется следующий ход.
pub fn completed_turns(messages: &[Value]) -> usize {
    turn_entries(messages).len()
}

/// Сводка по сессии для нижней панели: считается из метрик каждого хода (последняя
/// запись хода, частичные строки не удваивают); если метрик нет (старые сессии),
/// ходов — число вопросов пользователя, метрик — ноль.
pub fn session_summary(messages: &[Value], budget: usize, model: &str, source: &str) -> Value {
    let stats = turn_entries(messages);
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut prompt = 0usize;
    let mut completion = 0usize;
    let mut cached = 0usize;
    let mut steps = 0usize;
    let mut llm = 0usize;
    let mut tools = 0usize;
    for s in &stats {
        prompt += num(s, "prompt_tokens");
        completion += num(s, "completion_tokens");
        cached += num(s, "cached_tokens");
        steps += num(s, "tool_calls");
        llm += num(s, "reasoning_ms") + num(s, "answer_ms");
        tools += num(s, "tools_ms");
    }
    let user_turns = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("user"))
        .count();
    // в старых сессиях метрик нет: токены оцениваем по тексту сообщений,
    // чтобы панель не показывала нули вместо «токенов за сессию»
    let est_prompt: usize = messages
        .iter()
        .filter(|m| !is_service(m))
        .map(request_cost)
        .sum();
    let est_completion: usize = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
        .map(|m| estimate_tokens(m.get("content").and_then(Value::as_str).unwrap_or("")))
        .sum();
    let last = stats.last();
    let estimated = stats.is_empty();
    json!({
        "turns": if stats.is_empty() { user_turns } else { stats.len() },
        "steps": steps,
        "promptTokens": if estimated { est_prompt } else { prompt },
        "completionTokens": if estimated { est_completion } else { completion },
        "cachedTokens": cached,
        "llmMs": llm,
        "toolsMs": tools,
        // в старых сессиях метрик нет — оцениваем историю, чтобы полоса не была пустой
        "contextTokens": last
            .map(|s| num(s, "context_tokens"))
            .unwrap_or_else(|| messages.iter().filter(|m| !is_service(m)).map(request_cost).sum()),
        "hasStats": !stats.is_empty(),
        // токены посчитаны по тексту, а не по метрикам провайдера
        "estimated": estimated,
        "lastTurn": last.cloned().unwrap_or(Value::Null),
        "contextBudget": budget,
        // откуда взят бюджет: окно активной модели или настройка
        "budgetSource": source,
        "model": model,
    })
}

/// Окно запроса с учётом конспекта: покрытые им сообщения заменяются одной
/// служебной репликой, остальные подбираются как обычно.
pub fn context_messages(
    messages: &[Value],
    budget_tokens: usize,
    summary: Option<&Summary>,
) -> Vec<Value> {
    let Some(s) = summary else {
        return window_messages(messages, budget_tokens);
    };
    let note = format!(
        "Конспект предыдущей части разговора ({} сообщений):\n{}",
        s.count, s.text
    );
    let rest = budget_tokens.saturating_sub(estimate_tokens(&note) + 8);
    let mut out = vec![json!({ "role": "user", "content": note })];
    let tail: Vec<Value> = messages[s.covered.min(messages.len())..]
        .iter()
        .filter(|m| !is_service(m))
        .cloned()
        .collect();
    out.extend(window_messages(&tail, rest));
    out
}

/// Что занимает контекст: системный промпт, схемы инструментов, история (+конспект).
/// Оценка our-эvaluator'ом (~3 символа на токен), для панели метрик.
pub fn breakdown(
    system: &str,
    tools: &Value,
    messages: &[Value],
    summary: Option<&Summary>,
) -> Value {
    let history: usize = messages
        .iter()
        .filter(|m| !is_service(m))
        .map(request_cost)
        .sum();
    let covered = summary.map(|s| s.covered).unwrap_or(0);
    let tail: usize = messages[covered.min(messages.len())..]
        .iter()
        .filter(|m| !is_service(m))
        .map(request_cost)
        .sum();
    let summary_tok = summary.map(|s| estimate_tokens(&s.text)).unwrap_or(0);
    json!({
        "system": estimate_tokens(system),
        "tools": estimate_tokens(&tools.to_string()),
        "messages": tail + summary_tok,
        "history_total": history,
        "summary": summary_tok,
        "covered": covered,
        "count": summary.map(|s| s.count).unwrap_or(0),
        "compacted": summary.is_some(),
    })
}

/// Таймлайн GUI из сохранённых сообщений: `user` (+вложения из `<data_dir>/media/`),
/// `reasoning`, `answer`, `tool` с выводом. Мета-строки не выдаются, а `media`
/// привязывается к последнему сообщению пользователя либо к последнему ответу —
/// медиа, прикреплённое агентом через attach_file, относится к его ответу.
pub fn timeline_blocks(messages: &[Value], data_dir: &std::path::Path) -> Vec<Value> {
    use base64::Engine;
    let mut out: Vec<Value> = Vec::new();
    let mut tool_pos: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut last_user: Option<usize> = None;
    let mut last_answer: Option<usize> = None;

    for m in messages {
        if is_service(m) && !is_meta(m) {
            match m.get("type").and_then(Value::as_str) {
                // сжатие показываем в истории как строку сжатия
                Some("compact") => out.push(json!({
                    "kind": "compact",
                    "text": format!(
                        "контекст сжат: {} сообщений → конспект ~{} ток.",
                        m.get("count").and_then(Value::as_u64).unwrap_or(0),
                        estimate_tokens(m.get("summary").and_then(Value::as_str).unwrap_or(""))
                    ),
                    "meta": { "done": true },
                })),
                // метрики хода — строка под ответом; незавершённый ход (частичная
                // строка) в истории не показываем: он ещё пишется
                Some("turn_stats") => {
                    if m.get("partial").and_then(Value::as_bool).unwrap_or(false) {
                        continue;
                    }
                    out.push(json!({
                        "kind": "turn",
                        "meta": {
                            "total_ms": m.get("total_ms").and_then(Value::as_u64).unwrap_or(0),
                            "ttft_ms": m.get("ttft_ms").and_then(Value::as_u64).unwrap_or(0),
                            "tok_per_sec": m
                                .get("provider_tok_per_sec")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0),
                            "answer_tokens": m.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0)
                                - m.get("reasoning_tokens").and_then(Value::as_u64).unwrap_or(0),
                            "completion_tokens": m.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0),
                            "prompt_tokens": m.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0),
                            "cached_tokens": m.get("cached_tokens").and_then(Value::as_u64).unwrap_or(0),
                            "context_tokens": m.get("context_tokens").and_then(Value::as_u64).unwrap_or(0),
                            "finish": m.get("finish").and_then(Value::as_str).unwrap_or(""),
                            "rounds": m.get("rounds").and_then(Value::as_u64).unwrap_or(0),
                            "steps": m.get("tool_calls").and_then(Value::as_u64).unwrap_or(0),
                            "compacted": m.get("compacted").and_then(Value::as_bool).unwrap_or(false),
                            "turn_id": m.get("turn_id").and_then(Value::as_u64).unwrap_or(0),
                        },
                    }));
                }
                _ => {}
            }
            continue;
        }
        if is_meta(m) {
            let Some(items) = m.get("media").and_then(Value::as_array) else {
                continue;
            };
            // вложения привязываются к последнему блоку: user-вложения — к сообщению
            // пользователя, медиа агента (attach_file) — к его ответу
            let Some(i) = [last_user, last_answer].into_iter().flatten().max() else {
                continue;
            };
            let atts: Vec<Value> = items
                .iter()
                .filter_map(|it| {
                    let rel = it.get("path").and_then(Value::as_str)?;
                    let name = it.get("name").and_then(Value::as_str).unwrap_or(rel);
                    let file = data_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                    let bytes = std::fs::read(&file).ok()?;
                    let ext = file
                        .extension()
                        .map(|e| e.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    let mime = mime_of_ext(&ext)?;
                    Some(json!({
                        "kind": if mime.starts_with("audio") { "audio" } else { "image" },
                        "name": name,
                        "mime": mime,
                        "size": bytes.len(),
                        "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
                    }))
                })
                .collect();
            if !atts.is_empty() {
                out[i]["meta"]["attachments"] = Value::Array(atts);
            }
            continue;
        }

        match m.get("role").and_then(Value::as_str) {
            Some("user") => {
                last_user = Some(out.len());
                out.push(json!({ "kind": "user", "text": text_of(&m["content"]) }));
            }
            Some("assistant") => {
                if let Some(r) = m.get("reasoning").and_then(Value::as_str) {
                    if !r.is_empty() {
                        out.push(json!({ "kind": "reasoning", "text": r }));
                    }
                }
                let content = text_of(m.get("content").unwrap_or(&Value::Null));
                if !content.is_empty() {
                    last_answer = Some(out.len());
                    out.push(json!({ "kind": "answer", "text": content }));
                }
                if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
                    for c in calls {
                        let f = c.get("function");
                        let id = c
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let pos = out.len();
                        out.push(json!({
                            "kind": "tool",
                            "meta": {
                                "name": f.and_then(|x| x.get("name")).and_then(Value::as_str).unwrap_or("tool"),
                                "arguments": f.and_then(|x| x.get("arguments")).and_then(Value::as_str).unwrap_or(""),
                                "done": false,
                            }
                        }));
                        tool_pos.insert(id, pos);
                    }
                }
            }
            Some("tool") => {
                let id = m.get("tool_call_id").and_then(Value::as_str).unwrap_or("");
                let content = m.get("content").and_then(Value::as_str).unwrap_or("");
                if let Some(&i) = tool_pos.get(id) {
                    out[i]["meta"]["done"] = json!(true);
                    out[i]["meta"]["ok"] = json!(!content.starts_with("ERROR:"));
                    out[i]["meta"]["output"] = json!(content);
                }
            }
            _ => {}
        }
    }
    out
}

/// Текст message.content: строка или склейка text-частей content-parts.
fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// MIME по расширению сохранённого медиа (в сессии mime не хранится).
pub fn mime_of_ext(ext: &str) -> Option<String> {
    let audio = ["wav", "mp3", "ogg", "flac", "m4a", "aac", "webm", "opus"];
    let image = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];
    if audio.contains(&ext) {
        Some(format!("audio/{ext}"))
    } else if image.contains(&ext) {
        Some(format!("image/{ext}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Этап 2 (redact): секреты в аргументах и ошибках не попадают в session.jsonl.
    #[test]
    fn tool_call_line_redacts_secrets() {
        let line = tool_call_line(
            "mcp_add_server",
            json!({
                "command": "gh api --token *** repo",
                "env": ["TOKEN=***", "NODE_ENV=prod"]
            }),
            true,
            5,
            false,
            Some("failed: TOKEN=***"),
        );
        let s = serde_json::to_string(&line).unwrap();
        assert!(!s.contains("supersecret123"), "{s}");
        assert!(!s.contains("abc123"), "{s}");
        // контракт приёмки: в линии есть `TOKEN=***`
        assert!(s.contains("TOKEN=***"), "{s}");
        assert!(s.contains("--token ***"), "{s}");
        // не-секретное не тронуто
        assert!(s.contains("NODE_ENV=prod"), "{s}");
        assert!(s.contains("gh api"), "{s}");
        assert!(line["ok"] == json!(true));
        assert!(line["error"].as_str().unwrap().contains("TOKEN=***"));
    }

    #[test]
    fn meta_bool_reads_first_meta_line() {
        let msgs = vec![
            json!({"type": "meta", "profile": "chat", "subagents": true}),
            json!({"role": "user", "content": "привет"}),
        ];
        assert_eq!(meta_bool(&msgs, "subagents"), Some(true));
        // поле отсутствует (старая сессия) — None, не false
        assert_eq!(meta_bool(&msgs, "missing"), None);
        // не-булево значение — тоже None
        let msgs = vec![json!({"type": "meta", "subagents": "yes"})];
        assert_eq!(meta_bool(&msgs, "subagents"), None);
        // нет мета-строки вовсе — None
        let msgs = vec![json!({"role": "user", "content": "x"})];
        assert_eq!(meta_bool(&msgs, "subagents"), None);
    }

    #[test]
    fn timeline_replays_messages_and_saved_media() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target/test-tmp/timeline");
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        std::fs::write(media.join("20260101-000000.000_voice.wav"), b"RIFFdata").unwrap();

        let msgs = vec![
            json!({"type": "meta", "profile": "chat"}),
            json!({"role": "user", "content": [
                {"type": "text", "text": "привет"},
                {"type": "input_audio", "data": "AAA", "format": "wav"}
            ]}),
            json!({"type": "meta", "media": [
                {"path": "media/20260101-000000.000_voice.wav", "name": "voice-1.wav"}
            ]}),
            json!({"role": "assistant", "content": "", "reasoning": "думаю",
                   "tool_calls": [{"id": "c1", "function": {"name": "exec", "arguments": "{\"command\":\"ls\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "файлов: 1"}),
            json!({"role": "assistant", "content": "готово"}),
        ];
        let b = timeline_blocks(&msgs, &dir);
        assert_eq!(b.len(), 4);
        assert_eq!(b[0]["kind"], "user");
        assert_eq!(b[0]["text"], "привет");
        let atts = b[0]["meta"]["attachments"].as_array().unwrap();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0]["kind"], "audio");
        assert_eq!(atts[0]["name"], "voice-1.wav");
        assert_eq!(atts[0]["mime"], "audio/wav");
        assert_eq!(b[1]["kind"], "reasoning");
        assert_eq!(b[2]["kind"], "tool");
        assert_eq!(b[2]["meta"]["name"], json!("exec"));
        assert_eq!(b[2]["meta"]["done"], json!(true));
        assert_eq!(b[2]["meta"]["output"], json!("файлов: 1"));
        assert_eq!(b[3]["kind"], "answer");
        assert_eq!(b[3]["text"], "готово");
    }

    #[test]
    fn agent_media_attaches_to_the_answer_block() {
        // медиа агента (attach_file): мета-строка идёт после ответа — вложение
        // привязывается к answer-блоку, а не к сообщению пользователя
        let dir = std::env::current_dir()
            .unwrap()
            .join("target/test-tmp/timeline-att");
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        std::fs::write(
            media.join("20260101-000000.000_pic.png"),
            [137u8, 80, 78, 71],
        )
        .unwrap();

        let msgs = vec![
            json!({"role": "user", "content": "прикрепи картинку"}),
            json!({"role": "assistant", "content": "прикрепил"}),
            json!({"type": "meta", "media": [
                {"path": "media/20260101-000000.000_pic.png", "name": "pic.png"}
            ]}),
        ];
        let b = timeline_blocks(&msgs, &dir);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0]["kind"], "user");
        assert!(b[0]["meta"].get("attachments").is_none());
        assert_eq!(b[1]["kind"], "answer");
        let atts = b[1]["meta"]["attachments"].as_array().unwrap();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0]["kind"], "image");
        assert_eq!(atts[0]["name"], "pic.png");
    }

    #[test]
    fn window_keeps_tool_groups_intact() {
        let msgs = vec![
            json!({"role": "user", "content": "old question ".repeat(200)}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "1", "function": {"name": "exec", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "1", "content": "result ".repeat(200)}),
            json!({"role": "user", "content": "new question"}),
        ];
        let w = window_messages(&msgs, 100);
        // only the cheap recent message fits; the big old group must be gone as a whole
        assert_eq!(w.len(), 1);
        assert_eq!(w[0]["content"], "new question");

        let w2 = window_messages(&msgs, 10_000);
        assert_eq!(w2.len(), 4);
    }

    #[test]
    fn media_attachments_cost_a_constant_not_their_base64_length() {
        let big = "A".repeat(200_000);
        let msgs = vec![
            json!({"role": "user", "content": "вопрос до картинки ".repeat(30)}),
            json!({"role": "user", "content": [
                {"type": "text", "text": "вот снимок"},
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", big)}}
            ]}),
        ];
        // ~800 токенов на фото: при бюджете 10k в окно попадает вся история,
        // хотя base64 тут на ~66k токенов, если считать его по длине
        let w = window_messages(&msgs, 10_000);
        assert_eq!(w.len(), 2);
        let cost = request_cost(&msgs[1]);
        assert!(cost < 1000, "cost={cost}");
        // маленький бюджет оставляет только самое свежее (само фото не выбрасывается)
        let tight = window_messages(&msgs, 300);
        assert_eq!(tight.len(), 1);
        assert!(tight[0]["content"].is_array());
    }

    #[test]
    fn compact_summary_replaces_old_messages_in_the_request() {
        let msgs = vec![
            json!({"role": "user", "content": "старый вопрос ".repeat(60)}),
            json!({"role": "assistant", "content": "старый ответ ".repeat(60)}),
            json!({"role": "user", "content": "новый вопрос"}),
        ];
        let s = Summary {
            text: "обсудили X, сделали Y".to_string(),
            covered: 2,
            count: 2,
        };
        let w = context_messages(&msgs, 400, Some(&s));
        assert_eq!(w.len(), 2);
        assert!(w[0]["content"].as_str().unwrap().contains("обсудили X"));
        assert_eq!(w[1]["content"], "новый вопрос");
        // без конспекта окно работает как раньше: бюджет 200 оставляет только свежий вопрос
        assert_eq!(context_messages(&msgs, 200, None).len(), 1);
        // read_summary берёт последнюю compact-строку
        let with_line = vec![compact_line("первый", 1, 1), compact_line("второй", 2, 2)];
        let got = read_summary(&with_line).unwrap();
        assert_eq!(got.text, "второй");
        assert_eq!(got.covered, 2);
        assert_eq!(got.count, 2);
        let b = breakdown(
            "системный промпт",
            &json!([{"name": "exec"}]),
            &msgs,
            Some(&s),
        );
        assert!(b["system"].as_u64().unwrap() > 0);
        assert!(b["tools"].as_u64().unwrap() > 0);
        assert_eq!(b["covered"], 2);
        assert_eq!(b["compacted"], true);
    }

    #[test]
    fn turn_stats_and_compact_lines_stay_out_of_the_request() {
        use crate::metrics::TurnStats;
        let st = TurnStats {
            rounds: 2,
            tool_calls: 1,
            prompt_tokens: 900,
            completion_tokens: 120,
            cached_tokens: 600,
            answer_ms: 3000,
            context_tokens: 900,
            finish: "stop".to_string(),
            ..Default::default()
        };
        let msgs = vec![
            meta_line("codex", None, None, None),
            json!({"role": "user", "content": "вопрос"}),
            compact_line("конспект", 1, 1),
            turn_stats_line(&st),
            json!({"role": "user", "content": "второй вопрос"}),
        ];
        // в запросе только обычные сообщения
        let w = window_messages(&msgs, 10_000);
        assert_eq!(w.len(), 2);
        assert!(w.iter().all(|m| m.get("role").is_some()));
        // сводка сессии считает метрики
        let sum = session_summary(&msgs, 8000, "test-model", "model");
        assert_eq!(sum["turns"], 1);
        assert_eq!(sum["steps"], 1);
        assert_eq!(sum["promptTokens"], 900);
        assert_eq!(sum["cachedTokens"], 600);
        assert_eq!(sum["llmMs"], 3000);
        assert_eq!(sum["contextTokens"], 900);
        assert_eq!(sum["hasStats"], true);
        assert_eq!(sum["model"], "test-model");
        // старая сессия без метрик: ходы = число вопросов, hasStats = false
        let legacy = vec![
            json!({"role": "user", "content": "а"}),
            json!({"role": "assistant", "content": "б"}),
        ];
        let s2 = session_summary(&legacy, 8000, "m", "settings");
        assert_eq!(s2["turns"], 1);
        assert_eq!(s2["hasStats"], false);
        assert_eq!(s2["estimated"], true);
        assert!(
            s2["promptTokens"].as_u64().unwrap_or(0) > 0,
            "токены вход оцениваются по истории: {:?}",
            s2["promptTokens"]
        );
        assert!(
            s2["completionTokens"].as_u64().unwrap_or(0) > 0,
            "выход оценивается по ответам"
        );
        assert!(
            s2["contextTokens"].as_u64().unwrap_or(0) > 0,
            "без метрик полоса контекста считается по истории: {:?}",
            s2["contextTokens"]
        );
        // таймлайн показывает и конспект, и строку хода
        let blocks = timeline_blocks(&msgs, std::path::Path::new("."));
        assert!(blocks.iter().any(|b| b["kind"] == "compact"));
        let turn = blocks
            .iter()
            .find(|b| b["kind"] == "turn")
            .expect("блок метрик хода");
        assert_eq!(turn["meta"]["finish"], "stop");
        assert_eq!(turn["meta"]["context_tokens"], 900);
    }

    #[test]
    fn keeps_reasoning_on_disk_but_out_of_the_request() {
        let msgs = vec![
            json!({"role": "user", "content": "q"}),
            json!({"role": "assistant", "content": "a", "reasoning": "тайна для UI"}),
        ];
        let w = window_messages(&msgs, 10_000);
        assert_eq!(w[1]["content"], "a");
        assert!(w[1].get("reasoning").is_none());
    }

    #[test]
    fn live_round_lines_update_the_same_turn_and_stay_out_of_history() {
        let mut msgs = vec![
            meta_line("codex", None, None, None),
            json!({"role": "user", "content": "вопрос"}),
        ];
        let mut live = crate::metrics::TurnStats {
            turn_id: 1,
            partial: true,
            rounds: 1,
            prompt_tokens: 900,
            completion_tokens: 120,
            ..Default::default()
        };
        msgs.push(turn_stats_line(&live)); // метрика после первого раунда
        live.rounds = 2;
        live.prompt_tokens = 1800;
        msgs.push(turn_stats_line(&live)); // тот же ход, второй раунд
        let mut done = live;
        done.partial = false;
        done.total_ms = 4000;
        msgs.push(turn_stats_line(&done));

        assert_eq!(completed_turns(&msgs), 1, "следующий ход получит id 2");
        let sum = session_summary(&msgs, 8000, "m", "model");
        assert_eq!(
            sum["turns"], 1,
            "ход считается один раз, несмотря на частичные строки"
        );
        assert_eq!(sum["promptTokens"], 1800, "берётся последняя запись хода");
        assert_eq!(sum["budgetSource"], "model");
        let blocks = timeline_blocks(&msgs, std::path::Path::new("."));
        let turns: Vec<&Value> = blocks.iter().filter(|b| b["kind"] == "turn").collect();
        assert_eq!(turns.len(), 1, "живой ход в истории не показывается");
        assert_eq!(turns[0]["meta"]["rounds"], 2);

        // старый формат без turn_id: каждая строка метрик — отдельный ход
        let legacy = vec![
            json!({"type": "turn_stats", "rounds": 1}),
            json!({"type": "turn_stats", "rounds": 1}),
        ];
        assert_eq!(session_summary(&legacy, 8000, "m", "settings")["turns"], 2);
    }

    #[test]
    fn tool_call_line_is_one_parseable_service_line() {
        let line = tool_call_line(
            "exec",
            json!({"command": "ls\n\"x\""}),
            true,
            123,
            false,
            None,
        );
        let s = serde_json::to_string(&line).unwrap();
        assert!(!s.contains('\n'), "одна строка JSONL");
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["type"], "tool_call");
        assert_eq!(v["name"], "exec");
        assert_eq!(v["ok"], true);
        assert_eq!(v["duration_ms"], 123);
        assert_eq!(v["truncated"], false);
        assert_eq!(v["args"]["command"], "ls\n\"x\"");
        assert!(v["ts"].as_str().unwrap().contains('T'), "ts в RFC3339");
        let err = tool_call_line(
            "exec",
            json!({"command": "x"}),
            false,
            5,
            false,
            Some("boom"),
        );
        assert_eq!(err["ok"], false);
        assert_eq!(err["error"], "boom");

        // сервисная строка: не попадает в запрос модели, таймлайн не падает
        let msgs = vec![
            meta_line("codex", None, None, None),
            json!({"role": "user", "content": "вопрос"}),
            line.clone(),
            json!({"role": "assistant", "content": "ответ"}),
        ];
        let w = window_messages(&msgs, 10_000);
        assert_eq!(w.len(), 2, "tool_call-строка не уходит модели");
        let blocks = timeline_blocks(&msgs, std::path::Path::new("."));
        assert!(
            !blocks.iter().any(|b| b["kind"] == "tool_call"),
            "GUI-таймлайн игнорирует неизвестный тип"
        );
    }
}
