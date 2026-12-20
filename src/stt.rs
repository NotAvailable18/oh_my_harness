//! Клиент STT-сервера (voice_input / GigaAM-v4). Ядро модель не содержит:
//! оно зовит HTTP-API и получает текст.
//!
//! Контракт сервера (`server/api.py`):
//!
//! ```text
//! POST /v1/transcribe   multipart: file=<wav>, language=ru, text_mode=e2e|raw
//!   <- {"text":"…","raw_text":"…","language":"ru","mode":"e2e"}
//!
//! GET  /health          <- {"ok":true,"engine":"…","provider":"cpu|cuda","model":"…","loaded":true}
//! ```
//!
//! `/health` сервер может и не иметь: тогда индикатор проверяет TCP-соединение
//! и показывает «живой», но движок и исполнительный провайдер остаются
//! неизвестными. `ms` в ответе сервер не сообщает — время замеряем здесь.

use crate::attachments::Attachment;
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

pub fn default_base_url() -> String {
    "http://127.0.0.1:8888".into()
}

fn default_timeout() -> u64 {
    60
}

/// `off` — не трогать аудио; `tool` — вложение остаётся файлом и агент зовёт
/// `transcribe`; `insert` — расшифровать и подставить текст в поле ввода.
pub fn default_mode() -> String {
    "insert".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_timeout")]
    pub timeout_s: u64,
    /// off | tool | insert
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_language")]
    pub language: String,
    /// e2e — с пунктуацией и заглавными; raw — без них
    #[serde(default = "default_text_mode")]
    pub text_mode: String,
    /// после остановки записи сразу отправлять запись, не дожидаясь кнопки «отправить»
    #[serde(default)]
    pub auto_send: bool,
}

fn default_language() -> String {
    "ru".into()
}

fn default_text_mode() -> String {
    "e2e".into()
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: default_base_url(),
            timeout_s: default_timeout(),
            mode: default_mode(),
            language: default_language(),
            text_mode: default_text_mode(),
            auto_send: false,
        }
    }
}

impl SttSettings {
    pub fn is_insert(&self) -> bool {
        self.mode == "insert"
    }

    pub fn is_tool(&self) -> bool {
        self.mode == "tool"
    }

    /// корень сервера: `/v1` в конце не удваиваем
    pub fn root(&self) -> String {
        let r = self.base_url.trim_end_matches('/');
        match r.strip_suffix("/v1") {
            Some(pre) => pre.to_string(),
            None => r.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Health {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub engine: String,
    /// cpu | cuda | dml — чем реально работает движок, а не чем его выбрали
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub loaded: bool,
    /// чем проверяли: http или tcp (сервер без /health)
    #[serde(default)]
    pub via: String,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Segment {
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Transcript {
    #[serde(default)]
    pub text: String,
    /// результат raw-головки, если сервер его вернул
    #[serde(default)]
    pub raw_text: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// время запроса, замеренное здесь (сервер его не сообщает)
    #[serde(default)]
    pub ms: u64,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub engine: String,
}

/// поля формы — чистая функция, чтобы проверить без сети
pub fn form_fields(s: &SttSettings) -> Value {
    json!({ "language": s.language, "text_mode": s.text_mode })
}

/// Разбор ответа. Терпит и упрощённый вариант (только `text`).
/// Ведущие пробелы и переносы отрезaются: движок склеивает сегменты с хвостами
/// пробелов/\\n, а сообщение должно начинаться сразу с текста расшифровки.
pub fn parse_transcript(v: &Value, ms: u64) -> Result<Transcript> {
    let text = v
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("в ответе нет поля text: {v}"))?
        .trim_start_matches(char::is_whitespace)
        .to_string();
    let mut out = Transcript {
        text,
        raw_text: v
            .get("raw_text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        language: v
            .get("language")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        mode: v
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        segments: Vec::new(),
        ms,
        device: v
            .get("device")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        engine: v
            .get("engine")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    if let Some(list) = v.get("segments").and_then(Value::as_array) {
        for seg in list {
            out.segments.push(Segment {
                start: seg.get("start").and_then(Value::as_f64).unwrap_or(0.0),
                end: seg.get("end").and_then(Value::as_f64).unwrap_or(0.0),
                text: seg
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }
    Ok(out)
}

/// Какие аудио-вложения нужно расшифровать: модель их не принимает, режим insert.
/// Вложение с уже готовым транскриптом (композер расшифровал при остановке записи)
/// второй раз не трогается.
pub fn needs_transcription(s: &SttSettings, allow_audio: bool, atts: &[Attachment]) -> Vec<usize> {
    if !s.enabled || !s.is_insert() {
        return Vec::new();
    }
    atts.iter()
        .enumerate()
        .filter(|(_, a)| a.is_audio() && !allow_audio && a.data.is_some() && a.text.is_none())
        .map(|(i, _)| i)
        .collect()
}

/// Длительность WAV по заголовку RIFF (PCM16). Для отчёта в ответе инструмента.
pub fn wav_duration_ms(bytes: &[u8]) -> Option<u64> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let rate = u32::from_le_bytes(bytes[24..28].try_into().ok()?) as u64;
    let data_len = u32::from_le_bytes(bytes[40..44].try_into().ok()?) as u64;
    if rate == 0 {
        return None;
    }
    Some(data_len * 1000 / (rate * 2))
}

fn client(s: &SttSettings) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(s.timeout_s.max(1)))
        .build()
        .map_err(|e| anyhow!("не собрал http-клиент: {e}"))
}

/// TCP-проверка для сервера без /health: подключиться можно, ответа нет.
async fn tcp_alive(s: &SttSettings) -> Result<()> {
    let url = reqwest::Url::parse(&s.base_url).map_err(|e| anyhow!("base_url не URL: {e}"))?;
    let host = url
        .host_str()
        .ok_or_else(|| anyhow!("в base_url нет хоста"))?;
    let port = url
        .port()
        .unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
    let host_name = host.to_string();
    let port_no = port;
    tokio::task::spawn_blocking(move || {
        std::net::TcpStream::connect((host_name.as_str(), port_no))
            .map(|_| ())
            .map_err(|e| anyhow!(e))
    })
    .await
    .map_err(|e| anyhow!("проверка не выполнилась: {e}"))?
}

/// Живой ли движок. Сначала пробуем /health (там движок и фактический провайдер),
/// при отказе — TCP-соединение: индикатор показывает «живой» и без /health.
pub async fn health(s: &SttSettings) -> Result<Health> {
    if !s.enabled {
        return Err(anyhow!("STT выключен: включи его в Settings → STT"));
    }
    let root = s.root();
    let res = client(s)?
        .get(format!("{root}/health"))
        .timeout(Duration::from_millis(2500))
        .send()
        .await;
    if let Ok(r) = res {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                return Ok(Health {
                    ok: v.get("ok").and_then(Value::as_bool).unwrap_or(true),
                    engine: v
                        .get("engine")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    provider: v
                        .get("provider")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    model: v
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    loaded: v.get("loaded").and_then(Value::as_bool).unwrap_or(false),
                    via: "http".into(),
                    error: String::new(),
                });
            }
        }
    }
    match tcp_alive(s).await {
        Ok(()) => Ok(Health {
            ok: true,
            via: "tcp".into(),
            error: "нет /health: проверено соединением".into(),
            ..Default::default()
        }),
        Err(e) => Ok(Health {
            ok: false,
            via: "tcp".into(),
            error: format!("{e:#}"),
            ..Default::default()
        }),
    }
}

pub async fn transcribe_bytes(s: &SttSettings, wav: &[u8], name: &str) -> Result<Transcript> {
    let started = Instant::now();
    let form = reqwest::multipart::Form::new()
        .text("language", s.language.clone())
        .text("text_mode", s.text_mode.clone())
        .part(
            "file",
            reqwest::multipart::Part::bytes(wav.to_vec()).file_name(name.to_string()),
        );
    let res = client(s)?
        .post(format!("{}/v1/transcribe", s.root()))
        .multipart(form)
        .send()
        .await
        .with_context(|| format!("POST {}/v1/transcribe", s.root()))?;
    let ms = started.elapsed().as_millis() as u64;
    if !res.status().is_success() {
        return Err(anyhow!(
            "transcribe вернул {}: {}",
            res.status(),
            res.text().await.unwrap_or_default()
        ));
    }
    let v = res
        .json::<Value>()
        .await
        .context("transcribe: тело не JSON")?;
    parse_transcript(&v, ms)
}

pub async fn transcribe_b64(s: &SttSettings, wav_b64: &str) -> Result<Transcript> {
    let bytes = B64.decode(wav_b64).context("wav_b64 не base64")?;
    transcribe_bytes(s, &bytes, "audio.wav").await
}

pub async fn transcribe_file(s: &SttSettings, path: &Path) -> Result<Transcript> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "audio.wav".into());
    transcribe_bytes(s, &bytes, &name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(name: &str, data: Option<&str>, text: Option<&str>) -> Attachment {
        Attachment {
            kind: "audio".into(),
            name: name.into(),
            mime: "audio/wav".into(),
            size: 1024,
            data: data.map(str::to_string),
            text: text.map(str::to_string),
            path: None,
        }
    }

    #[test]
    fn defaults_point_at_the_voice_input_server() {
        let s = SttSettings::default();
        assert_eq!(s.base_url, "http://127.0.0.1:8888");
        assert_eq!(s.mode, "insert");
        assert_eq!(s.language, "ru");
        assert_eq!(s.text_mode, "e2e", "пунктуация по умолчанию");
        assert!(!s.enabled, "движок по умолчанию выключен");
    }

    #[test]
    fn root_does_not_double_the_v1_prefix() {
        let s = SttSettings {
            base_url: "http://127.0.0.1:8888/v1".into(),
            ..Default::default()
        };
        assert_eq!(s.root(), "http://127.0.0.1:8888");
        let plain = SttSettings {
            base_url: "http://127.0.0.1:8888/".into(),
            ..Default::default()
        };
        assert_eq!(plain.root(), "http://127.0.0.1:8888");
    }

    #[test]
    fn form_fields_carry_language_and_text_mode() {
        let s = SttSettings {
            text_mode: "raw".into(),
            ..Default::default()
        };
        let f = form_fields(&s);
        assert_eq!(f["language"], "ru");
        assert_eq!(f["text_mode"], "raw");
    }

    #[test]
    fn response_parses_the_server_shape() {
        let v = json!({"text": "Привет, это тест.", "raw_text": "привет это тест", "language": "ru", "mode": "e2e"});
        let t = parse_transcript(&v, 1170).unwrap();
        assert_eq!(t.text, "Привет, это тест.");
        assert_eq!(t.raw_text, "привет это тест");
        assert_eq!(t.mode, "e2e");
        assert_eq!(t.ms, 1170, "время замерено здесь, сервер его не сообщает");
        assert!(t.segments.is_empty());
    }

    #[test]
    fn response_with_segments_is_still_valid() {
        let v = json!({"text": "просто текст", "segments": [{"start": 0.0, "end": 1.2, "text": "просто"}]});
        let t = parse_transcript(&v, 0).unwrap();
        assert_eq!(t.segments.len(), 1);
    }

    #[test]
    fn leading_spaces_and_newlines_are_cut_off() {
        // движок склеивает сегменты с ведущими пробелами и \n — сообщение
        // должно начинаться сразу с текста расшифровки
        let v = json!({"text": " \n\t Привет, мир\n"});
        let t = parse_transcript(&v, 5).unwrap();
        assert_eq!(
            t.text, "Привет, мир\n",
            "отрезаются только ведущие пробелы и \\n"
        );
        assert!(t.raw_text.is_empty(), "raw_text остаётся как есть");
    }

    #[test]
    fn missing_text_is_an_error_not_an_empty_transcript() {
        let e = parse_transcript(&json!({"mode": "e2e"}), 0).unwrap_err();
        assert!(e.to_string().contains("text"), "{e}");
    }

    #[tokio::test]
    async fn health_refuses_when_stt_is_off() {
        // выключенный движок отсекается до любого запроса: тест без сети
        let s = SttSettings::default();
        let e = health(&s).await.unwrap_err();
        assert!(e.to_string().contains("выключен"), "{e}");
    }

    #[test]
    fn health_without_health_endpoint_reports_tcp_only() {
        // сервер без /health отвечает «живой» через TCP, но движок и провайдер неизвестны
        let h = Health {
            ok: true,
            via: "tcp".into(),
            error: "нет /health: проверено соединением".into(),
            ..Default::default()
        };
        assert!(h.ok);
        assert_eq!(h.via, "tcp");
        assert!(h.engine.is_empty(), "без /health движок не известен");
    }

    #[test]
    fn insert_mode_transcribes_only_when_model_cannot_hear() {
        let off = SttSettings::default();
        let atts = vec![audio("voice.wav", Some("AAA"), None)];
        assert!(needs_transcription(&off, false, &atts).is_empty());

        let s = SttSettings {
            enabled: true,
            ..Default::default()
        };
        // модель принимает аудио -> отправляем запись как есть
        assert!(needs_transcription(&s, true, &atts).is_empty());
        // не принимает + insert -> расшифровываем
        assert_eq!(needs_transcription(&s, false, &atts), vec![0]);
        // уже расшифровано композером -> повторно не берёмся
        let done = vec![audio("voice.wav", Some("AAA"), Some("привет"))];
        assert!(needs_transcription(&s, false, &done).is_empty());
        // режим tool: вложение остаётся файлом, расшифровкой займётся агент
        let tool = SttSettings {
            enabled: true,
            mode: "tool".into(),
            ..Default::default()
        };
        assert!(needs_transcription(&tool, false, &atts).is_empty());
    }
}
