//! Acceptance 1.1: 100 МБ вывода exec не раздувают RSS процесса harness.
//! Отдельный интеграционный бинарь = отдельный процесс: никаких аллокаций
//! сторонних тестов рядом с измерением.

#[cfg(windows)]
fn rss_bytes() -> usize {
    unsafe {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            pmc.WorkingSetSize
        } else {
            0
        }
    }
}

#[cfg(windows)]
#[tokio::test]
async fn exec_hundred_megabytes_keeps_ram_under_10mb() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/exec-ram");
    std::fs::create_dir_all(&dir).unwrap();
    let before = rss_bytes();
    let out = harness::tools::execute(
        &dir,
        "exec",
        &serde_json::json!({"command": "Write-Output ('x' * 100000000)", "timeout_s": 120}),
    )
    .await
    .unwrap();
    let delta = rss_bytes().saturating_sub(before);
    // Замер стабилен: ~2.3 МБ на 10 прогонах подряд (разброс <1%); порог 10 МБ —
    // четырёхкратный запас. Рост — шум WorkingSetSize (подкачка страниц кода/DLL),
    // а не память приложения: на вывод держим максимум MAX_OUTPUT_BYTES на поток
    // (~128 КБ суммарно). Дельту печатаем для CI-логов.
    eprintln!("RSS delta после 100-МБ exec: {delta} байт");
    assert!(
        out.contains(&format!(
            "[output truncated at {} bytes]",
            harness::tools::MAX_OUTPUT_BYTES
        )),
        "маркер обрезки на месте, а получен: {:?}",
        out.chars().take(300).collect::<String>()
    );
    assert!(
        delta < 10 * 1024 * 1024,
        "RSS вырос на {delta} байт (>10 МБ)"
    );
}
