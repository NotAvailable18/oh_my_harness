use crate::config::Config;
use crate::metrics::{ProviderTimings, RoundMetrics};
use crate::tools;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Сбой запроса с классификацией ретрая (по мотивам DSH llm-retry):
/// экспоненциальный бэкофф только для 429/5xx/сети/обрыва потока.
#[derive(Debug)]
pub struct LlmFail {
    pub retryable: bool,
    pub msg: String,
}

/// Потолк попыток: 1 исходная + 2 повтора. Бэкофф 1с → 2с + джиттер 0–500мс.
const MAX_RETRIES: u32 = 2;

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Token accounting, when the provider reports it.
#[derive(Debug, Default, Clone, Copy)]
pub struct Usage {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub reasoning_tokens: usize,
    /// Сколько prompt-токенов сервер взял из кеша (`prompt_tokens_details.cached_tokens`).
    pub cached_tokens: usize,
}

pub struct ChatResult {
    pub text: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish: String,
    pub usage: Usage,
    /// Local wall-clock split of this round + whatever the server reported.
    pub metrics: RoundMetrics,
}

/// One streamed slice, tagged by what the model produced it as.
#[derive(Debug, PartialEq, Eq)]
pub enum LlmDelta {
    Content(String),
    Reasoning(String),
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// Providers disagree on the thinking key: DeepSeek streams `reasoning_content`,
/// OpenRouter and o-series stream `reasoning`, some llama.cpp builds `reasoning_text`.
fn reasoning_of(v: &Value) -> Option<&str> {
    ["reasoning_content", "reasoning", "reasoning_text"]
        .iter()
        .find_map(|k| str_field(v, k))
}

/// `content` is a string on most providers, an array of parts on some.
fn content_of(v: &Value) -> Option<String> {
    match v.get("content") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Array(parts)) => {
            let mut joined = String::new();
            for p in parts {
                if let Some(t) = p.as_str().or_else(|| str_field(p, "text")) {
                    joined.push_str(t);
                }
            }
            Some(joined)
        }
        _ => None,
    }
}

fn usage_of(v: &Value) -> Usage {
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
    let completion = n("completion_tokens");
    // DeepSeek/vLLM report thinking tokens inside completion_tokens_details.
    let reasoning = v
        .get("completion_tokens_details")
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    Usage {
        prompt_tokens: n("prompt_tokens"),
        completion_tokens: completion.max(reasoning),
        reasoning_tokens: reasoning,
        cached_tokens: v
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
    }
}

/// Incremental SSE reader. Buffers raw bytes so a UTF-8 character split across
/// network chunks is decoded whole, and accumulates fragmented tool_calls by index.
#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
    text: String,
    reasoning: String,
    calls: Vec<ToolCall>,
    finish: String,
    usage: Usage,
    timings: Option<ProviderTimings>,
    /// сервер может прислать ошибку внутри потока (HTTP 200 + `{"error": …}`)
    error: Option<String>,
}

impl SseParser {
    /// Feed one transport chunk; returns the deltas decoded out of it.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<LlmDelta> {
        self.buf.extend_from_slice(chunk);
        let mut deltas = Vec::new();
        while let Some(pos) = memchr(b'\n', &self.buf) {
            let line: Vec<u8> = self.buf[..pos].to_vec();
            self.buf.drain(..=pos);
            self.handle_line(&String::from_utf8_lossy(&line), &mut deltas);
        }
        deltas
    }

    /// Handle a trailing line that never got its newline (stream ended).
    pub fn flush(&mut self) -> Vec<LlmDelta> {
        if self.buf.is_empty() {
            return Vec::new();
        }
        let line: Vec<u8> = std::mem::take(&mut self.buf);
        let mut deltas = Vec::new();
        self.handle_line(&String::from_utf8_lossy(&line), &mut deltas);
        deltas
    }

    fn handle_line(&mut self, raw: &str, deltas: &mut Vec<LlmDelta>) {
        let line = raw.trim_end();
        let Some(payload) = line.strip_prefix("data:") else {
            return; // event:/id:/retry:/comments and blank separators carry no payload
        };
        let payload = payload.trim();
        if payload == "[DONE]" {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(payload) else {
            return; // keep-going: a malformed frame must not kill the turn
        };

        if let Some(e) = v.get("error") {
            let msg = e
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| e.as_str())
                .unwrap_or("ошибка сервера в потоке")
                .to_string();
            self.error = Some(msg);
            return;
        }

        if let Some(u) = v.get("usage").and_then(usage_of_opt) {
            self.usage = u;
        }
        if let Some(t) = ProviderTimings::from_json(&v) {
            self.timings = Some(t);
        }
        let choice = v.get("choices").and_then(|c| c.get(0));
        if let Some(f) = choice.and_then(|c| str_field(c, "finish_reason")) {
            self.finish = f.to_string();
        }
        // Non-streaming-ish providers put the whole message in the last frame.
        if let Some(msg) = choice.and_then(|c| c.get("message")) {
            if self.reasoning.is_empty() {
                if let Some(r) = reasoning_of(msg) {
                    self.reasoning.push_str(r);
                    deltas.push(LlmDelta::Reasoning(r.to_string()));
                }
            }
            if self.text.is_empty() {
                if let Some(c) = content_of(msg) {
                    if !c.is_empty() {
                        self.text.push_str(&c);
                        deltas.push(LlmDelta::Content(c));
                    }
                }
            }
        }
        let Some(d) = choice.and_then(|c| c.get("delta")) else {
            return;
        };

        if let Some(r) = reasoning_of(d) {
            if !r.is_empty() {
                self.reasoning.push_str(r);
                deltas.push(LlmDelta::Reasoning(r.to_string()));
            }
        }
        if let Some(c) = content_of(d) {
            if !c.is_empty() {
                self.text.push_str(&c);
                deltas.push(LlmDelta::Content(c));
            }
        }
        if let Some(arr) = d.get("tool_calls").and_then(Value::as_array) {
            for tc in arr {
                self.push_call(tc);
            }
        }
    }

    fn push_call(&mut self, tc: &Value) {
        let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        while self.calls.len() <= idx {
            self.calls.push(ToolCall {
                id: String::new(),
                name: String::new(),
                arguments: String::new(),
            });
        }
        if let Some(id) = str_field(tc, "id") {
            self.calls[idx].id.push_str(id);
        }
        let Some(f) = tc.get("function") else { return };
        if let Some(n) = str_field(f, "name") {
            self.calls[idx].name.push_str(n);
        }
        match f.get("arguments") {
            Some(Value::String(a)) => self.calls[idx].arguments.push_str(a),
            // Some local servers send the arguments as an object instead of a string.
            Some(Value::Object(_)) | Some(Value::Array(_)) => {
                self.calls[idx]
                    .arguments
                    .push_str(&f["arguments"].to_string());
            }
            _ => {}
        }
    }

    pub fn into_result(mut self) -> ChatResult {
        drop_nameless_calls(&mut self.calls);
        ChatResult {
            text: self.text,
            reasoning: self.reasoning,
            tool_calls: self.calls,
            finish: self.finish,
            usage: self.usage,
            metrics: RoundMetrics {
                provider: self.timings,
                ..Default::default()
            },
        }
    }
}

fn usage_of_opt(v: &Value) -> Option<Usage> {
    if !v.is_object() {
        return None;
    }
    let u = usage_of(v);
    (u.prompt_tokens + u.completion_tokens > 0).then_some(u)
}

/// Drop frames that carried only an index placeholder (no name ever arrived).
fn drop_nameless_calls(calls: &mut Vec<ToolCall>) {
    calls.retain(|c| !c.name.is_empty());
}

fn trunc(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        s
    } else {
        let head: String = s.chars().take(max).collect();
        head + "\n…[truncated]"
    }
}

fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
    haystack.iter().position(|b| *b == needle)
}

/// Сервер мог не прислать usage в потоке (тогда токены и скорости хода — нули).
/// В этом случае оцениваем токены по тексту: те же ~3 символа на токен, что и
/// в сессионной панели; честная помечается не будет, но нули хуже оценки.
fn estimate_missing_usage(result: &mut ChatResult, system: &str, history: &[Value]) {
    if result.usage.prompt_tokens + result.usage.completion_tokens > 0 {
        return;
    }
    let est_prompt = crate::session::estimate_tokens(system)
        + history
            .iter()
            .map(crate::session::request_cost)
            .sum::<usize>();
    let est_reasoning = crate::session::estimate_tokens(&result.reasoning);
    let est_answer = crate::session::estimate_tokens(&result.text);
    result.usage.prompt_tokens = est_prompt;
    result.usage.completion_tokens = est_answer + est_reasoning;
    result.usage.reasoning_tokens = est_reasoning;
}

/// OpenAI-compatible streaming chat with incremental tool_calls accumulation.
/// `on_delta` receives content and reasoning slices separately.
pub async fn chat_stream(
    cfg: &Config,
    system: &str,
    history: &[Value],
    on_delta: &mut (dyn FnMut(&LlmDelta) + Send),
) -> Result<ChatResult> {
    chat_stream_opts(cfg, system, history, on_delta, true).await
}

/// Тот же стрим, но со schemas по выбору: `send_tools = false` — запрос без
/// инструментов, чтобы модель на финальном раунде подвела итог текстом.
pub async fn chat_stream_opts(
    cfg: &Config,
    system: &str,
    history: &[Value],
    on_delta: &mut (dyn FnMut(&LlmDelta) + Send),
    send_tools: bool,
) -> Result<ChatResult> {
    let started = Instant::now();
    let mut first_reasoning: Option<Instant> = None;
    let mut first_content: Option<Instant> = None;
    let emitted = std::sync::atomic::AtomicBool::new(false);
    let mut track = |d: &LlmDelta| {
        emitted.store(true, std::sync::atomic::Ordering::Relaxed);
        match d {
            LlmDelta::Reasoning(_) => {
                if first_reasoning.is_none() {
                    first_reasoning = Some(Instant::now());
                }
            }
            LlmDelta::Content(_) => {
                if first_content.is_none() {
                    first_content = Some(Instant::now());
                }
            }
        }
        on_delta(d);
    };

    let mut result = if cfg.fake {
        crate::fake::chat_fake(system, history, &mut track).await
    } else {
        // Ретраи: только если ничего ещё не отдано модели/GUI (иначе дубли
        // контента) и ход не остановлен.
        let mut attempt = 0u32;
        loop {
            match http_stream(cfg, system, history, &mut track, send_tools).await {
                Ok(r) => break r,
                Err(f) if f.retryable && attempt < MAX_RETRIES && !emitted.load(std::sync::atomic::Ordering::Relaxed) && !cfg.stop.stopped() => {
                    attempt += 1;
                    let jitter = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.subsec_millis() as u64 % 500)
                        .unwrap_or(0);
                    let delay = Duration::from_millis(500 * 2u64.pow(attempt) + jitter);
                    eprintln!("[llm] повтор {}/{} через {:?}: {}", attempt, MAX_RETRIES, delay, f.msg);
                    tokio::time::sleep(delay).await;
                }
                Err(f) => return Err(anyhow!(f.msg)),
            }
        }
    };

    let end = Instant::now();
    let stream_ms = end.duration_since(started).as_millis();
    result.metrics.stream_ms = stream_ms;
    result.metrics.ttft_ms = first_reasoning
        .or(first_content)
        .map(|t| t.duration_since(started).as_millis())
        .unwrap_or(stream_ms);
    result.metrics.reasoning_ms = match (first_reasoning, first_content) {
        (Some(r), Some(c)) => c.duration_since(r).as_millis(),
        (Some(r), None) => end.duration_since(r).as_millis(),
        (None, _) => 0,
    };
    result.metrics.answer_ms = first_content
        .map(|c| end.duration_since(c).as_millis())
        .unwrap_or(0);
    estimate_missing_usage(&mut result, system, history);
    result.metrics.prompt_tokens = result.usage.prompt_tokens;
    result.metrics.completion_tokens = result.usage.completion_tokens;
    result.metrics.reasoning_tokens = result.usage.reasoning_tokens;
    result.metrics.cached_tokens = result.usage.cached_tokens;
    Ok(result)
}

async fn http_stream(
    cfg: &Config,
    system: &str,
    history: &[Value],
    on_delta: &mut (dyn FnMut(&LlmDelta) + Send),
    send_tools: bool,
) -> Result<ChatResult, LlmFail> {
    if cfg.api_key.is_empty() {
        return Err(LlmFail {
            retryable: false,
            msg: anyhow!(
            "API key is empty — set the env var named by harness.json api_key_env"
            ).to_string(),
        });
    }

    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(history.iter().cloned());

    let body = chat_body(cfg, system, history, send_tools);

    let mut builder = reqwest::Client::builder()
        // спящий телефон или умерший сервер не должен вешать ход навсегда
        .connect_timeout(Duration::from_secs(10));
    // HTTP/2 выключен по умолчанию: запросы прибиты к HTTP/1.1. Настройка
    // `http2` над TLS договорится об h2 через ALPN; по http:// останется 1.1
    // (h2c без prior knowledge reqwest не использует).
    if !cfg.http2 {
        builder = builder.http1_only();
    }
    // «Залипшие» соединения — переиспользованные полумёртвые keep-alive.
    // 0 секунд: соединение не возвращается в пул, каждый запрос на новом TCP.
    if let Some(secs) = cfg.http_pool_idle_secs {
        builder = builder.pool_idle_timeout(Duration::from_secs(secs));
    }
    let client = builder.build().map_err(|e| LlmFail {
        retryable: false,
        msg: format!("клиент: {e:#}"),
    })?;
    let url = format!("{}/chat/completions", cfg.base_url);
    eprintln!("[llm] POST {}", crate::redact::redact(&url));
    let resp = client
        .post(&url)
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| LlmFail {
            retryable: true,
            msg: format!("сеть: {e:#}"),
        })?;
    eprintln!("[llm] status {}", resp.status());

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let retryable = status.as_u16() == 429 || status.is_server_error();
        return Err(LlmFail {
            retryable,
            msg: format!("HTTP {}: {}", status, trunc(text, 600)),
        });
    }

    let mut parser = SseParser::default();
    let mut stream = resp.bytes_stream();
    let mut cancelled = false;
    while let Some(chunk) = stream.next().await {
        // «стоп» из GUI: читаем ровно до ближайшего фрагмента, соединение закрывается,
        // собранный ответ остаётся (он уже в history и на диске)
        if cfg.stop.stopped() {
            cancelled = true;
            break;
        }
        let chunk = chunk.map_err(|e| LlmFail {
            retryable: true,
            msg: format!("обрыв потока: {e:#}"),
        })?;
        for delta in parser.feed(&chunk) {
            if cfg.stop.stopped() {
                cancelled = true;
                break;
            }
            on_delta(&delta);
        }
        if cancelled {
            break;
        }
    }
    if !cancelled {
        for delta in parser.flush() {
            on_delta(&delta);
        }
    }
    eprintln!("[llm] stream done cancelled={cancelled}");
    if let Some(msg) = parser.error.clone() {
        return Err(LlmFail {
            retryable: false,
            msg: format!("сервер: {msg}"),
        });
    }
    let mut result = parser.into_result();
    if cancelled {
        result.finish = "cancelled".to_string();
        return Ok(result);
    }
    if result.text.is_empty() && result.reasoning.is_empty() && result.tool_calls.is_empty() {
        return Err(LlmFail {
            retryable: true,
            msg: anyhow!(
            "сервер вернул пустой ответ ({}/chat/completions, модель {})",
            cfg.base_url,
            cfg.model
            ).to_string(),
        });
    }
    Ok(result)
}

/// Тело `/chat/completions`. Ключи раздумий собираются отдельно по формату
/// `reasoning_format`: строгие серверы (new-api и Go-каналы внутри) падают на
/// строковом `reasoning` («cannot unmarshal string into openRouterReasoning»),
/// поэтому по умолчанию ключ не отправляется вовсе — только OpenAI-стандартный
/// `reasoning_effort`.
fn chat_body(cfg: &Config, system: &str, history: &[Value], send_tools: bool) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(history.iter().cloned());

    let mut body = json!({
        "model": cfg.model,
        "messages": messages,
        "stream": true,
        // OpenAI-совместимые серверы отдают usage в последнем кадре только по
        // этому флагу; без него все токен-метрики хода остаются нулевыми.
        "stream_options": {"include_usage": true},
    });
    if send_tools {
        // cfg.extra_tools — полный набор схем хода (разрешённые + MCP + скилы +
        // суб-агенты), подставляет цикл агента; None — собираем из allowed_tools.
        body["tools"] = match cfg.extra_tools.as_ref() {
            Some(v) => v.clone(),
            None => json!(crate::mcp::merged(
                &tools::schemas_for(&cfg.allowed_tools),
                &cfg.mcp_servers
            )),
        };
        body["tool_choice"] = json!("auto");
    }
    // Optional thinking knobs: only sent when configured, so strict servers stay happy.
    if let Some(n) = cfg.max_tokens {
        body["max_tokens"] = json!(n);
    }
    if let Some(on) = cfg.enable_thinking {
        body["enable_thinking"] = json!(on);
    }
    match cfg.reasoning_format.as_deref().unwrap_or("auto") {
        // Старый формат llama.cpp-серверов: переключатель строкой «on»/«off».
        "string" => {
            if let Some(mode) = &cfg.reasoning_mode {
                body["reasoning"] = json!(mode);
            }
            if let Some(effort) = &cfg.reasoning_effort {
                body["reasoning_effort"] = json!(effort);
            }
        }
        // OpenRouter: объект {"enabled": true, "effort": …}. Выключено — ключа нет.
        "object" => {
            if cfg.reasoning_mode.as_deref() == Some("on") {
                let mut r = json!({ "enabled": true });
                if let Some(effort) = &cfg.reasoning_effort {
                    r["effort"] = json!(effort);
                }
                body["reasoning"] = r;
            }
            if let Some(effort) = &cfg.reasoning_effort {
                body["reasoning_effort"] = json!(effort);
            }
        }
        // Ничего reasoning-подобного не отправляем.
        "none" => {}
        // По умолчанию — OpenAI-стандарт: только `reasoning_effort`, ключ
        // `reasoning` отсутствует всегда (даже при «off» — отсутствие ключа,
        // а не строка «off»/«none»).
        _ => {
            if let Some(effort) = &cfg.reasoning_effort {
                body["reasoning_effort"] = json!(effort);
            }
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: Value) -> String {
        format!("data: {}\n", v)
    }

    fn delta(content: &str, reasoning: Option<&str>) -> String {
        frame(json!({
            "choices": [{"delta": {"content": content, "reasoning_content": reasoning}}]
        }))
    }

    fn cfg(format: Option<&str>, mode: Option<&str>, effort: Option<&str>) -> Config {
        Config {
            name: "Moh".into(),
            base_url: "http://x/v1".into(),
            model: "m".into(),
            api_key: "k".into(),
            workspace: std::env::current_dir().unwrap(),
            session_path: std::path::PathBuf::from("s.jsonl"),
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
            reasoning_effort: effort.map(str::to_string),
            reasoning_mode: mode.map(str::to_string),
            reasoning_format: format.map(str::to_string),
            http2: false,
            http_pool_idle_secs: None,
            fake: true,
            vision: false,
            audio: false,
            stt: crate::stt::SttSettings::default(),
            web: Default::default(),
            stop: crate::cancel::stop_ref(),
            profile_id: "chat".into(),
            profile_prompt: None,
            allowed_tools: Vec::new(),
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
    fn reasoning_field_follows_the_format_setting() {
        // по умолчанию (auto): ключ `reasoning` не отправляется — только effort
        let b = chat_body(&cfg(None, Some("on"), Some("high")), "s", &[], false);
        assert!(
            b.get("reasoning").is_none(),
            "ключа reasoning быть не должно"
        );
        assert_eq!(b["reasoning_effort"], json!("high"));
        // выключено: ни ключа, ни effort — отсутствие, а не «off» строкой
        let b = chat_body(&cfg(None, None, None), "s", &[], false);
        assert!(b.get("reasoning").is_none());
        assert!(b.get("reasoning_effort").is_none());
        // string: старый переключатель строкой
        let b = chat_body(
            &cfg(Some("string"), Some("on"), Some("high")),
            "s",
            &[],
            false,
        );
        assert_eq!(b["reasoning"], json!("on"));
        assert_eq!(b["reasoning_effort"], json!("high"));
        // object: OpenRouter-объект
        let b = chat_body(
            &cfg(Some("object"), Some("on"), Some("high")),
            "s",
            &[],
            false,
        );
        assert_eq!(b["reasoning"], json!({"enabled": true, "effort": "high"}));
        // none: ничего reasoning-подобного
        let b = chat_body(
            &cfg(Some("none"), Some("on"), Some("high")),
            "s",
            &[],
            false,
        );
        assert!(b.get("reasoning").is_none());
        assert!(b.get("reasoning_effort").is_none());
    }

    #[test]
    fn tools_come_from_extra_tools_when_present() {
        // без extra_tools тело собирает схемы из allowed_tools (дефолт)
        let b = chat_body(&cfg(None, None, None), "s", &[], true);
        assert!(b["tools"].is_array());
        // с extra_tools отправляется ровно он: динамические схемы (суб-агенты,
        // скилы) попадают в запрос — раньше тела их не видели
        let mut c = cfg(None, None, None);
        c.extra_tools = Some(json!([
            {"type": "function", "function": {"name": "spawn_subagent"}},
            {"type": "function", "function": {"name": "read_file"}},
        ]));
        let b = chat_body(&c, "s", &[], true);
        let names: Vec<&str> = b["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["spawn_subagent", "read_file"]);
        // send_tools=false — ни tools, ни tool_choice, даже с extra_tools
        let b = chat_body(&c, "s", &[], false);
        assert!(b.get("tools").is_none());
    }

    #[test]
    fn splits_content_from_reasoning() {
        let mut p = SseParser::default();
        p.feed(&delta("pri", Some("думал ")).into_bytes());
        let d = p.feed(&delta("vet", Some("много")).into_bytes());
        assert_eq!(
            d,
            vec![
                LlmDelta::Reasoning("много".into()),
                LlmDelta::Content("vet".into())
            ]
        );
        let r = p.into_result();
        assert_eq!(r.text, "privet");
        assert_eq!(r.reasoning, "думал много");
    }

    #[test]
    fn captures_in_stream_error_frame() {
        let mut p = SseParser::default();
        p.feed(
            &frame(json!({"error": {"message": "WebM/Matroska audio is not supported"}}))
                .into_bytes(),
        );
        assert_eq!(
            p.error.as_deref(),
            Some("WebM/Matroska audio is not supported")
        );
    }

    #[test]
    fn accepts_reasoning_variants() {
        let mut p = SseParser::default();
        p.feed(&frame(json!({"choices": [{"delta": {"reasoning": "think"}}]})).into_bytes());
        p.feed(&frame(json!({"choices": [{"delta": {"reasoning_text": " more"}}]})).into_bytes());
        // `reasoning` is read once per frame; the second key is a different provider.
        assert_eq!(p.into_result().reasoning, "think more");
    }

    #[test]
    fn accumulates_fragmented_tool_calls() {
        let mut p = SseParser::default();
        p.feed(
            &frame(json!({"choices": [{"delta": {"tool_calls": [{
                "index": 0,
                "id": "call_1",
                "function": {"name": "read", "arguments": "{\"pa"}
            }]}}]}))
            .into_bytes(),
        );
        p.feed(
            &frame(json!({"choices": [{"delta": {"tool_calls": [{
                "index": 0,
                "function": {"arguments": "th\":\"a.rs\"}"}
            }]}}]}))
            .into_bytes(),
        );
        p.feed(
            &frame(json!({"choices": [{"delta": {"tool_calls": [{
                "index": 1,
                "id": "call_2",
                "function": {"name": "exec", "arguments": "{}"}
            }]}}]}))
            .into_bytes(),
        );
        let r = p.into_result();
        assert_eq!(r.tool_calls.len(), 2);
        assert_eq!(r.tool_calls[0].id, "call_1");
        assert_eq!(r.tool_calls[0].arguments, "{\"path\":\"a.rs\"}");
        assert_eq!(r.tool_calls[1].name, "exec");
    }

    #[test]
    fn survives_crlf_split_multibyte_and_garbage() {
        let mut p = SseParser::default();
        let line = delta("пр", Some("x")).replace("\n", "\r\n");
        let bytes = line.as_bytes();
        // cut mid-multibyte character and feed in two chunks
        let cut = bytes.len() - 2;
        p.feed(&bytes[..cut]);
        p.feed(&bytes[cut..]);
        p.feed(b"not sse at all\n");
        p.feed(b"data: {broken json\n");
        let r = p.into_result();
        assert_eq!(r.text, "пр");
        assert_eq!(r.reasoning, "x");
    }

    #[test]
    fn flushes_final_line_without_newline() {
        let mut p = SseParser::default();
        let without_nl = format!(
            "data: {}",
            json!({"choices": [{"delta": {"content": "tail"}, "finish_reason": "stop"}]})
        );
        p.feed(without_nl.as_bytes());
        p.flush();
        let r = p.into_result();
        assert_eq!(r.text, "tail");
        assert_eq!(r.finish, "stop");
    }

    #[test]
    fn reads_usage_and_finish_message() {
        let mut p = SseParser::default();
        p.feed(
            &frame(json!({"choices": [{"message": {"content": "hi", "reasoning_content": "r"}}]}))
                .into_bytes(),
        );
        p.feed(
            &frame(
                json!({"usage": {"prompt_tokens": 10, "completion_tokens": 4,
                "completion_tokens_details": {"reasoning_tokens": 2}}}),
            )
            .into_bytes(),
        );
        let r = p.into_result();
        assert_eq!(r.text, "hi");
        assert_eq!(r.reasoning, "r");
        assert_eq!(r.usage.prompt_tokens, 10);
        assert_eq!(r.usage.reasoning_tokens, 2);
    }

    #[test]
    fn estimates_usage_when_server_sends_none() {
        let mut r = ChatResult {
            text: "длинный ответ".to_string(),
            reasoning: "думал".to_string(),
            tool_calls: Vec::new(),
            finish: "stop".to_string(),
            usage: Usage::default(),
            metrics: RoundMetrics::default(),
        };
        let history = vec![json!({"role": "user", "content": "вопрос"})];
        estimate_missing_usage(&mut r, "система", &history);
        assert!(
            r.usage.prompt_tokens > 0,
            "prompt оценён по системе+истории"
        );
        assert!(r.usage.completion_tokens > 0);
        assert_eq!(
            r.usage.completion_tokens,
            r.usage.reasoning_tokens + crate::session::estimate_tokens("длинный ответ")
        );
        // серверные usage не перетираются оценкой
        r.usage.prompt_tokens = 5;
        r.usage.completion_tokens = 3;
        estimate_missing_usage(&mut r, "система", &history);
        assert_eq!((r.usage.prompt_tokens, r.usage.completion_tokens), (5, 3));
    }
}
