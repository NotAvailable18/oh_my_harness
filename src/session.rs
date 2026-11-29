use anyhow::{Context, Result};
use serde_json::Value;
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
fn request_cost(msg: &Value) -> usize {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
