//! TTS: OpenAI-совместимый локальный сервер (как в `local_ai_assist`:
//! `src-tauri/src/tts.rs` — POST `{base}/v1/audio/speech` с JSON
//! `{model, input, voice}`, ответ — аудиофайл в body). Только локально, без облака;
//! ключ не требуется. Воспроизведение — на стороне GUI (событие `tts_audio`
//! с base64, `<audio>` в webview) либо напрямую командой `tts_speak`.

use crate::appcfg::AppCfg;
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

fn normalize(base: &str) -> String {
    let b = base.trim().trim_end_matches('/').to_string();
    if b.ends_with("/v1") {
        b
    } else {
        format!("{b}/v1")
    }
}

/// Корень сервера без `/v1` — для не-OpenAI эндпоинтов (`/engines/tts`).
fn root(base: &str) -> String {
    let b = normalize(base);
    b.strip_suffix("/v1").unwrap_or(&b).to_string()
}

fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .expect("reqwest client")
}

/// Сгенерировать speech → байты аудио (wav/mp3 — как вернул сервер).
pub async fn synthesize(cfg: &AppCfg, text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    if text.is_empty() {
        return Err(anyhow!("пустой текст для TTS"));
    }
    let url = format!("{}/audio/speech", normalize(&cfg.tts_base_url));
    let body = serde_json::json!({
        "model": cfg.tts_model.clone().unwrap_or_else(|| "tts-1".to_string()),
        "input": text,
        "voice": cfg.tts_voice.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| "default".to_string()),
    });
    let resp = client()
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow!("{url}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let t = resp.text().await.unwrap_or_default();
        return Err(anyhow!("{status}: {t}"));
    }
    let bytes = resp.bytes().await.map_err(|e| anyhow!("{url}: {e}"))?;
    Ok(bytes.to_vec())
}

/// Озвучить текст: сгенерировать и вернуть base64 для `<audio>` в GUI.
/// Mute/enabled решает вызывающий (команда `tts_speak`, секретарь).
pub async fn speak_b64(cfg: &AppCfg, text: &str) -> Result<String> {
    let bytes = synthesize(cfg, text).await?;
    Ok(B64.encode(bytes))
}

/// Список TTS-моделей сервера: GET `{base}/v1/models` → `data[].id`
/// (как `tts_models` в local_ai_assist).
pub async fn models(base: &str) -> Result<Vec<String>> {
    let url = format!("{}/models", normalize(base));
    let resp = client()
        .get(&url)
        .send()
        .await
        .map_err(|e| anyhow!("{url}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let t = resp.text().await.unwrap_or_default();
        return Err(anyhow!("{status}: {t}"));
    }
    let body: Value = resp.json().await.map_err(|e| anyhow!("{url}: {e}"))?;
    let ids = body
        .get("data")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(|i| i.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok(ids)
}

/// Движки и голоса сервера (как `tts_voices` в local_ai_assist):
/// GET `{base}/engines/tts` → `{active, backends:[{id, display_name, available, preset_voices}]}`
/// GET `{base}/v1/audio/voices` → `{voices:[{id, name, type, language}]}`
/// Возврат: `{active, engines, voices}`.
pub async fn voices(base: &str) -> Result<Value> {
    let r = root(base);
    let eng_url = format!("{r}/engines/tts");
    let eng = client()
        .get(&eng_url)
        .send()
        .await
        .map_err(|e| anyhow!("{eng_url}: {e}"))?;
    let eng_status = eng.status();
    if !eng_status.is_success() {
        let t = eng.text().await.unwrap_or_default();
        return Err(anyhow!("{eng_status}: {t}"));
    }
    let eng_v: Value = eng.json().await.map_err(|e| anyhow!("{eng_url}: {e}"))?;

    let voc_url = format!("{}/audio/voices", normalize(base));
    let voc = client()
        .get(&voc_url)
        .send()
        .await
        .map_err(|e| anyhow!("{voc_url}: {e}"))?;
    let voc_status = voc.status();
    if !voc_status.is_success() {
        let t = voc.text().await.unwrap_or_default();
        return Err(anyhow!("{voc_status}: {t}"));
    }
    let voc_v: Value = voc.json().await.map_err(|e| anyhow!("{voc_url}: {e}"))?;

    Ok(json!({
        "active": eng_v.get("active").cloned().unwrap_or(Value::Null),
        "engines": eng_v.get("backends").cloned().unwrap_or(json!([])),
        "voices": voc_v.get("voices").cloned().unwrap_or(json!([])),
    }))
}
