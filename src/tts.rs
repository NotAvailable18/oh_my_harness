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
use std::time::Duration;

fn normalize(base: &str) -> String {
    let b = base.trim().trim_end_matches('/').to_string();
    if b.ends_with("/v1") {
        b
    } else {
        format!("{b}/v1")
    }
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
    let resp = client().post(&url).json(&body).send().await.map_err(|e| anyhow!("{url}: {e}"))?;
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
