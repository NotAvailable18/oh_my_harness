//! Акцепт 3.1 на живом снимке: снимок монитора (если есть в shots/) уходит в модель
//! ≤1568px по длинной стороне и ≤2 МБ; декод сохраняем для визуальной проверки.
use base64::Engine as _;

#[test]
fn live_shot_fits_model_limits() {
    let shots = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shots");
    let mut newest: Option<std::path::PathBuf> = None;
    if let Ok(rd) = std::fs::read_dir(&shots) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("png") {
                let newer = |a: &std::path::Path, b: &std::path::Path| {
                    let t = |x: &std::path::Path| {
                        x.metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
                    };
                    t(a) >= t(b)
                };
                let replace = match &newest {
                    Some(cur) => newer(&p, cur),
                    None => true,
                };
                if replace {
                    newest = Some(p);
                }
            }
        }
    }
    let Some(src) = newest else {
        eprintln!("нет снимков в shots/ — тест пропущен (сначала harness shot)");
        return;
    };
    let url = harness::screenshots::png_data_url_resized(&src, 2_000_000)
        .expect("живой снимок обязан влезать в 2 МБ после ресайза");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(url.strip_prefix("data:image/png;base64,").unwrap())
        .unwrap();
    let img = image::load_from_memory(&decoded).unwrap();
    assert!(img.width().max(img.height()) <= harness::screenshots::MAX_MODEL_SIDE);
    assert!(decoded.len() <= 2_000_000);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/live-resized.png");
    std::fs::write(&out, &decoded).unwrap();
    println!(
        "{} ({}x{}) -> {} байт, long side {}",
        src.display(),
        img.width(),
        img.height(),
        decoded.len(),
        img.width().max(img.height())
    );
}
