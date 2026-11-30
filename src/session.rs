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
        if path.exists() {
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("read {}", path.display()))?;
            for (i, line) in raw.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(line)
                    .with_context(|| format!("bad JSON at {}:{} ", path.display(), i + 1))?;
                messages.push(v);
            }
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
    messages.iter().find_map(|m| {
        if m.get("type").and_then(Value::as_str) == Some("meta") {
            m.get("profile").and_then(Value::as_str).map(str::to_string)
        } else {
            None
        }
    })
}

pub fn is_meta(msg: &Value) -> bool {
    msg.get("type").and_then(Value::as_str) == Some("meta")
}

/// Строка meta для записи в начало новой сессии.
pub fn meta_line(profile_id: &str) -> Value {
    serde_json::json!({ "type": "meta", "profile": profile_id })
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
        if is_meta(m) {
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
    /// Сколько первых сообщений (кроме meta-строк) покрыто конспектом.
    pub covered: usize,
}

/// Строка конспекта в JSONL сессии.
pub fn compact_line(text: &str, covered: usize) -> Value {
    json!({ "type": "compact", "summary": text, "covered": covered })
}

/// Актуальный конспект сессии (последняя compact-строка).
pub fn read_summary(messages: &[Value]) -> Option<Summary> {
    messages.iter().rev().find_map(|m| {
        if m.get("type").and_then(Value::as_str) != Some("compact") {
            return None;
        }
        let text = m.get("summary").and_then(Value::as_str)?.to_string();
        let covered = m.get("covered").and_then(Value::as_u64).unwrap_or(0) as usize;
        Some(Summary { text, covered })
    })
}

/// Окно запроса с учётом конспекта: покрытые им сообщения заменяются одной
/// служебной репликой, остальные подбираются как обычно.
pub fn context_messages(messages: &[Value], budget_tokens: usize, summary: Option<&Summary>) -> Vec<Value> {
    let Some(s) = summary else {
        return window_messages(messages, budget_tokens);
    };
    let note = format!(
        "Конспект предыдущей части разговора ({} сообщений):\n{}",
        s.covered, s.text
    );
    let rest = budget_tokens.saturating_sub(estimate_tokens(&note) + 8);
    let mut out = vec![json!({ "role": "user", "content": note })];
    out.extend(window_messages(&messages[s.covered.min(messages.len())..], rest));
    out
}

/// Что занимает контекст: системный промпт, схемы инструментов, история (+конспект).
/// Оценка our-эvaluator'ом (~3 символа на токен), для панели метрик.
pub fn breakdown(system: &str, tools: &Value, messages: &[Value], summary: Option<&Summary>) -> Value {
    let history: usize = messages.iter().filter(|m| !is_meta(m)).map(request_cost).sum();
    let covered = summary.map(|s| s.covered).unwrap_or(0);
    let tail: usize = messages[covered.min(messages.len())..]
        .iter()
        .filter(|m| !is_meta(m))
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
        "compacted": summary.is_some(),
    })
}

/// Таймлайн GUI из сохранённых сообщений: `user` (+вложения из `<data_dir>/media/`),
/// `reasoning`, `answer`, `tool` с выводом. Мета-строки не выдаются, а `media`
/// присоединяется к предыдущему сообщению пользователя.
pub fn timeline_blocks(messages: &[Value], data_dir: &std::path::Path) -> Vec<Value> {
    use base64::Engine;
    let mut out: Vec<Value> = Vec::new();
    let mut tool_pos: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut last_user: Option<usize> = None;

    for m in messages {
        if is_meta(m) {
            let Some(items) = m.get("media").and_then(Value::as_array) else {
                continue;
            };
            let Some(i) = last_user else { continue };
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
                    out.push(json!({ "kind": "answer", "text": content }));
                }
                if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
                    for c in calls {
                        let f = c.get("function");
                        let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_string();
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
fn mime_of_ext(ext: &str) -> Option<String> {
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
        let s = Summary { text: "обсудили X, сделали Y".to_string(), covered: 2 };
        let w = context_messages(&msgs, 400, Some(&s));
        assert_eq!(w.len(), 2);
        assert!(w[0]["content"].as_str().unwrap().contains("обсудили X"));
        assert_eq!(w[1]["content"], "новый вопрос");
        // без конспекта окно работает как раньше: бюджет 200 оставляет только свежий вопрос
        assert_eq!(context_messages(&msgs, 200, None).len(), 1);
        // read_summary берёт последнюю compact-строку
        let with_line = vec![compact_line("первый", 1), compact_line("второй", 2)];
        let got = read_summary(&with_line).unwrap();
        assert_eq!(got.text, "второй");
        assert_eq!(got.covered, 2);
        let b = breakdown("системный промпт", &json!([{"name": "exec"}]), &msgs, Some(&s));
        assert!(b["system"].as_u64().unwrap() > 0);
        assert!(b["tools"].as_u64().unwrap() > 0);
        assert_eq!(b["covered"], 2);
        assert_eq!(b["compacted"], true);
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
}
