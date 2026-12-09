use serde_json::json;

fn wav(ms: u64, rate: u32) -> Vec<u8> {
    let data_len = (ms as u32) * rate * 2 / 1000;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVE");
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    b
}

#[test]
fn duration_is_read_from_the_header() {
    assert_eq!(harness::stt::wav_duration_ms(&wav(1500, 16000)), Some(1500));
    assert_eq!(harness::stt::wav_duration_ms(b"not a wav"), None);
}

#[tokio::test]
async fn transcribe_refuses_when_stt_is_off() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/stt-off");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.wav"), wav(1000, 16000)).unwrap();
    let err = harness::tools::execute(&dir, "transcribe", &json!({"path": "a.wav"}))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("STT выключен"), "{err}");
}

#[tokio::test]
async fn transcribe_accepts_files_from_the_temp_folder() {
    // temp/ папка данных проекта лежит вне workspace: instrument должен её пускать
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/stt-roots");
    let temp = root.join("temp");
    std::fs::create_dir_all(&temp).unwrap();
    std::fs::write(temp.join("x.wav"), wav(500, 16000)).unwrap();
    let settings = harness::stt::SttSettings {
        enabled: false,
        ..Default::default()
    };
    let err = match harness::tools::execute_in_out(
        &root,
        &temp,
        "temp",
        "transcribe",
        &json!({"path": temp.join("x.wav").display().to_string()}),
        &settings,
        &harness::websearch::WebSettings::default(),
    )
    .await
    {
        Err(e) => e,
        Ok(o) => panic!("ожидали отказ по настройке, получили: {}", o.text),
    };
    // до сетевой просьбы дело не доходит: отказ по настройке, а не по пути
    assert!(err.to_string().contains("STT выключен"), "{err}");

    let settings_on = harness::stt::SttSettings {
        enabled: true,
        timeout_s: 1,
        base_url: "http://127.0.0.1:1".into(),
        ..Default::default()
    };
    let err = match harness::tools::execute_in_out(
        &root,
        &temp,
        "temp",
        "transcribe",
        &json!({"path": temp.join("x.wav").display().to_string()}),
        &settings_on,
        &harness::websearch::WebSettings::default(),
    )
    .await
    {
        Err(e) => e,
        Ok(o) => panic!(
            "сервер на 127.0.0.1:1 не должен ответить, получили: {}",
            o.text
        ),
    };
    assert!(!err.to_string().contains("escapes"), "{err}");
    assert!(err.to_string().contains("POST"), "{err}");
}
