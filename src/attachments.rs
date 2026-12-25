//! Вложения пользователя: текст, картинки, аудио. Собираются в `content`-массив
//! OpenAI-совместимого запроса (`text` / `image_url` / `input_audio`).
//!
//! Правило простое: картинка уходит только на vision-модель, аудио — только на
//! модель с флагом `audio`. Неподдерживаемое вложение не молчит: оно возвращается
//! в списке `skipped`, и ход показывает предупреждение.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Текстовые файлы срезаются, чтобы одно вложение не съело весь бюджет.
pub const MAX_TEXT_CHARS: usize = 60_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    /// "text" | "image" | "audio"
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: usize,
    /// base64 без префикса `data:` (для image/audio)
    #[serde(default)]
    pub data: Option<String>,
    /// содержимое текстового файла
    #[serde(default)]
    pub text: Option<String>,
    /// абсолютный путь файла на диске (для «открыть в проводнике»; у старых
    /// записей и файловых вложений из проводника — None)
    #[serde(default)]
    pub path: Option<String>,
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        self.kind == "image"
    }
    pub fn is_audio(&self) -> bool {
        self.kind == "audio"
    }
}

/// Формат аудио для `input_audio.format`: расширение имени, иначе подтип mime.
pub fn audio_format(a: &Attachment) -> String {
    if let Some(dot) = a.name.rfind('.') {
        let ext = a.name[dot + 1..].to_lowercase();
        if !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return ext;
        }
    }
    a.mime
        .split('/')
        .nth(1)
        .map(|s| s.split(';').next().unwrap_or("wav").to_lowercase())
        .unwrap_or_else(|| "wav".into())
}

fn mime_or(a: &Attachment, fallback: &str) -> String {
    if a.mime.is_empty() {
        fallback.to_string()
    } else {
        a.mime.clone()
    }
}

/// Собирает `content` сообщения user. Возвращает также имена вложений,
/// которые не были отправлены (модель их не принимает).
pub fn user_content(
    text: &str,
    atts: &[Attachment],
    allow_images: bool,
    allow_audio: bool,
) -> (Value, Vec<String>) {
    if atts.is_empty() {
        return (json!(text), Vec::new());
    }

    let mut parts: Vec<Value> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();

    if !text.trim().is_empty() {
        parts.push(json!({ "type": "text", "text": text }));
    }

    for a in atts {
        if a.is_image() {
            match a.data.as_deref() {
                Some(b64) if allow_images => parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{};base64,{}", mime_or(a, "image/png"), b64) }
                })),
                _ => skipped.push(a.name.clone()),
            }
        } else if a.is_audio() {
            match a.data.as_deref() {
                Some(b64) if allow_audio => parts.push(json!({
                    "type": "input_audio",
                    "input_audio": { "data": b64, "format": audio_format(a) }
                })),
                // есть транскрипт из STT-движка — модель аудио не принимает,
                // значит уходит текстом (вложение при этом остаётся в media/)
                _ => {
                    if let Some(t) = a.text.as_deref().filter(|t| !t.trim().is_empty()) {
                        parts.push(json!({
                            "type": "text",
                            "text": format!("Транскрипт {}:\n{}", a.name, t)
                        }));
                    } else {
                        skipped.push(a.name.clone());
                        // модель должна знать, почему голоса нет: иначе она угадывает файл и пробует его открыть
                        parts.push(json!({
                            "type": "text",
                            "text": format!(
                                "Голосовое сообщение «{}» не передано модели: она не принимает аудио, а транскрипта нет (включите STT или режим «расшифровать и отправить транскрипт»). Не пытайся открыть его как файл.",
                                a.name
                            )
                        }));
                    }
                }
            }
        } else {
            let body = a.text.clone().unwrap_or_default();
            let cut = if body.chars().count() > MAX_TEXT_CHARS {
                let head: String = body.chars().take(MAX_TEXT_CHARS).collect();
                head + "\n…[обрезано]"
            } else {
                body
            };
            parts.push(json!({
                "type": "text",
                "text": format!("Файл {}:\n```\n{}\n```", a.name, cut)
            }));
        }
    }

    if parts.is_empty() {
        let names = skipped.join(", ");
        parts.push(json!({
            "type": "text",
            "text": format!("(вложения не отправлены: {})", names)
        }));
    }

    (json!(parts), skipped)
}

/// Файл → вложение из диска: картинки и аудио base64'ом (≤4 МБ), текст —
/// содержимое (≤200 КБ). `None` — тип не поддерживается или файл крупнее лимита.
/// Путь может быть абсолютным или относительным (CWD процесса).
pub fn read_file(path: &std::path::Path) -> anyhow::Result<Option<Attachment>> {
    use base64::Engine;
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Ok(None);
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let abs = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.display().to_string());
    let kind = if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg"
    ) {
        "image"
    } else if matches!(
        ext.as_str(),
        "wav" | "mp3" | "webm" | "ogg" | "m4a" | "aac" | "flac" | "opus"
    ) {
        "audio"
    } else if matches!(
        ext.as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "json"
            | "jsonl"
            | "md"
            | "txt"
            | "toml"
            | "yaml"
            | "yml"
            | "lock"
            | "css"
            | "html"
            | "xml"
            | "py"
            | "go"
            | "sh"
            | "ps1"
            | "bat"
            | "csv"
            | "log"
            | "ini"
    ) {
        "text"
    } else {
        return Ok(None);
    };
    if kind == "text" {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        let cut: String = if text.len() > 200 * 1024 {
            text.chars().take(200 * 1024).collect()
        } else {
            text
        };
        return Ok(Some(Attachment {
            kind: "text".into(),
            name,
            mime: "text/plain".into(),
            size: bytes.len(),
            data: None,
            text: Some(cut),
            path: Some(abs),
        }));
    }
    if meta.len() > 4 * 1024 * 1024 {
        return Ok(None);
    }
    let bytes = std::fs::read(path)?;
    let mime = match kind {
        "audio" => format!("audio/{}", if ext.is_empty() { "wav" } else { &ext }),
        _ => format!(
            "image/{}",
            if ext.is_empty() {
                "png"
            } else if ext == "jpg" {
                "jpeg"
            } else {
                &ext
            }
        ),
    };
    Ok(Some(Attachment {
        kind: kind.into(),
        name,
        mime,
        size: bytes.len(),
        data: Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
        text: None,
        path: Some(abs),
    }))
}

/// Имя файла в датослайде: только буквы/цифры/дефисы, без пути.
fn slug(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let s: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-');
    if s.is_empty() {
        "file".into()
    } else {
        s.chars().take(40).collect()
    }
}

/// Медиа (картинки и аудио) сохраняются в `<media_base>/media/…` — для GUI это папка
/// данных проекта рядом с exe, для REPL — папка рядом с файлом сессии.
/// Возвращает [(относительный путь, исходное имя)]. Текстовые файлы не пишем —
/// они уже в JSONL инлайном.
pub fn save_media(media_base: &std::path::Path, atts: &[Attachment]) -> Vec<(String, String)> {
    use base64::Engine;
    let dir = media_base.join("media");
    let mut out = Vec::new();
    for a in atts {
        if !(a.is_image() || a.is_audio()) {
            continue;
        }
        let Some(b64) = a.data.as_deref() else {
            continue;
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) else {
            continue;
        };
        let ext = a
            .name
            .rfind('.')
            .map(|i| a.name[i..].to_lowercase())
            .filter(|e| e.len() <= 6 && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| {
                if a.is_audio() {
                    ".webm".into()
                } else {
                    ".png".into()
                }
            });
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f");
        let file = dir.join(format!("{stamp}_{}{ext}", slug(&a.name)));
        if std::fs::write(&file, bytes).is_ok() {
            out.push((
                format!(
                    "media/{}",
                    file.file_name().unwrap_or_default().to_string_lossy()
                ),
                a.name.clone(),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn att(kind: &str, name: &str, data: Option<&str>, text: Option<&str>) -> Attachment {
        Attachment {
            kind: kind.into(),
            name: name.into(),
            mime: match kind {
                "image" => "image/png".into(),
                "audio" => "audio/webm".into(),
                _ => "text/plain".into(),
            },
            size: 1024,
            data: data.map(str::to_string),
            text: text.map(str::to_string),
            path: None,
        }
    }

    #[test]
    fn no_attachments_is_plain_string() {
        let (v, sk) = user_content("привет", &[], true, true);
        assert_eq!(v, json!("привет"));
        assert!(sk.is_empty());
    }

    #[test]
    fn image_only_for_vision_audio_only_for_audio_model() {
        let atts = vec![
            att("image", "shot.png", Some("AAA"), None),
            att("audio", "voice.webm", Some("BBB"), None),
        ];
        let (v, sk) = user_content("смотри", &atts, true, false);
        assert_eq!(sk, vec!["voice.webm".to_string()]);
        let parts = v.as_array().unwrap();
        // текст, картинка и пояснение, почему голос не ушёл модели
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["image_url"]["url"], "data:image/png;base64,AAA");
        assert!(parts[2]["text"].as_str().unwrap().contains("voice.webm"));

        let (v2, sk2) = user_content("", &atts, false, true);
        assert_eq!(sk2, vec!["shot.png".to_string()]);
        let parts2 = v2.as_array().unwrap();
        assert_eq!(parts2[0]["input_audio"]["format"], "webm");
        assert_eq!(parts2[0]["input_audio"]["data"], "BBB");
    }

    #[test]
    fn audio_with_a_transcript_goes_as_text_when_model_cannot_hear() {
        let atts = vec![att(
            "audio",
            "voice.wav",
            Some("AAA"),
            Some("привет, это тест"),
        )];
        let (v, sk) = user_content("", &atts, false, false);
        assert!(
            sk.is_empty(),
            "транскрипт отправляется, ничего не пропущено"
        );
        let parts = v.as_array().unwrap();
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[0]["text"], "Транскрипт voice.wav:\nпривет, это тест");
    }

    #[test]
    fn text_file_is_inlined_and_truncated() {
        let long = "x".repeat(MAX_TEXT_CHARS + 10);
        let atts = vec![att("text", "src/lib.rs", None, Some(&long))];
        let (v, sk) = user_content("", &atts, false, false);
        assert!(sk.is_empty());
        let txt = v.as_array().unwrap()[0]["text"].as_str().unwrap();
        assert!(txt.starts_with("Файл src/lib.rs:\n```\n"));
        assert!(txt.ends_with("…[обрезано]\n```"));
    }

    #[test]
    fn everything_skipped_still_produces_a_message() {
        let atts = vec![att("image", "a.png", Some("AAA"), None)];
        let (v, sk) = user_content("", &atts, false, false);
        assert_eq!(sk, vec!["a.png".to_string()]);
        let txt = v.as_array().unwrap()[0]["text"].as_str().unwrap();
        assert!(txt.contains("a.png"));
    }

    #[test]
    fn skipped_audio_tells_the_model_why_instead_of_staying_silent() {
        let atts = vec![att("audio", "voice.wav", Some("AAA"), None)];
        let (v, sk) = user_content("привет", &atts, false, false);
        assert_eq!(sk, vec!["voice.wav".to_string()]);
        let all = v.to_string();
        assert!(all.contains("voice.wav"));
        assert!(all.contains("не передано модели"));
        assert!(all.contains("Не пытайся открыть его как файл"));
    }

    #[test]
    fn media_lands_in_the_project_media_folder() {
        use base64::Engine;
        let base =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/attach-proj");
        std::fs::create_dir_all(&base).unwrap();
        let atts = vec![
            att("image", "Shot ONE.png", Some("iVBORw=="), None),
            att(
                "audio",
                "voice.webm",
                Some(&base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3])),
                None,
            ),
            att("text", "a.rs", None, Some("fn a(){}")),
        ];
        let saved = save_media(&base, &atts);
        assert_eq!(saved.len(), 2, "{saved:?}");
        for (rel, _) in &saved {
            assert!(rel.starts_with("media/"), "{rel}");
            let p = base.join(rel);
            assert!(p.exists(), "{p:?}");
        }
        assert!(saved[0].0.contains("shot-one"));
        assert!(!saved.iter().any(|(_, n)| n == "a.rs"));
    }
}
