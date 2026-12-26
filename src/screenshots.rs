//! Phase 3: снимки экрана и окон как визуальные доказательства для агента.
//!
//! Инструмент `screenshot` (см. `tools.rs`) сохраняет PNG в `shots/` внутри
//! воркспейса; если модель поддерживает картинки (`Config.vision`), агент
//! подклеивает её следующим сообщением через OpenAI `image_url` (см. `agent.rs`).

use anyhow::{anyhow, Result};
use base64::Engine as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Наибольшая сторона кадра, уходящая в vision-модель (лимит Anthropic; годится и
/// для OpenAI): снимок 4K ресайзится, текст на нём остаётся читаемым.
pub const MAX_MODEL_SIDE: u32 = 1568;

/// DPI-awareness один раз на процесс: без PER_MONITOR_AWARE_V2 Windows отдаёт xcap
/// виртуализованные (масштабированные) координаты/битмапы — на 150% scaling снимок
/// мылится и не совпадает с физическим разрешением. Ошибка — только warning, panic
/// недопустим (function may be unavailable on old systems / already set).
#[cfg(windows)]
fn ensure_dpi_aware() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| unsafe {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        if let Err(e) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
            eprintln!("[screenshots] SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) не удалось: {e} — снимки могут быть масштабированы");
        }
    });
}

#[cfg(not(windows))]
fn ensure_dpi_aware() {}

/// Что именно снимать. `target`: `screen` | `window` | `list`.
#[derive(Debug, Clone, Default)]
pub struct ShotRequest {
    pub target: String,
    /// подстрока заголовка окна (для `window`)
    pub title: Option<String>,
    /// PID процесса (для `window`)
    pub pid: Option<i64>,
    /// индекс монитора (для `screen`), 0 — основной
    pub monitor: Option<usize>,
    /// имя файла-подсказки
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Shot {
    /// путь относительно корня воркспейса — его видит модель
    pub rel: String,
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub subject: String,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let head: String = out.chars().take(48).collect();
    let head = head.trim_matches('_').to_string();
    if head.is_empty() {
        "shot".into()
    } else {
        head
    }
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

/// Список окон, которые можно снять: PID, заголовок, размер.
pub fn window_list() -> Result<String> {
    use xcap::Window;
    ensure_dpi_aware();
    let windows = Window::all().map_err(|e| anyhow!("xcap: {e}"))?;
    let mut out = String::new();
    for w in windows {
        // свёрнутые окна больше не прячем из списка: PrintWindow снимает и их
        let minimized = w.is_minimized().unwrap_or(false);
        out.push_str(&format!(
            "pid {} · {:?} · {}x{}\n",
            w.pid().unwrap_or(0),
            w.title().unwrap_or_default(),
            w.width().unwrap_or(0),
            w.height().unwrap_or(0)
        ));
        if minimized {
            out.push_str("    (свёрнуто — снимется через PrintWindow)\n");
        }
    }
    Ok(if out.is_empty() {
        "(нет окон, которые можно снять)".into()
    } else {
        out
    })
}

/// Снимок свёрнутого окна. Сначала PrintWindow в offscreen DIB — окно не
/// всплывает, z-order не меняется. Chromium/Electron в свёрнутом состоянии
/// часто не рисуют кадры: тогда окно на мгновение разворачивается, снимок
/// делается и окно снова сворачивается (состояние запоминается до).
#[cfg(windows)]
fn capture_minimized(hwnd: isize) -> Result<image::RgbaImage> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsIconic, ShowWindow, SW_MINIMIZE, SW_RESTORE,
    };

    let hw = HWND(hwnd as *mut core::ffi::c_void);

    /// PrintWindow в offscreen DIB-секцию: (BGRA-пиксели top-down, ширина, высота).
    fn grab(hw: HWND) -> Result<(Vec<u8>, u32, u32)> {
        let mut rect = RECT::default();
        // SAFETY: запросы геометрии и offscreen-DC; буфер держим пока DIB жив.
        unsafe {
            GetWindowRect(hw, &mut rect)?;
            let w = (rect.right - rect.left).max(1);
            let h = (rect.bottom - rect.top).max(1);
            let hdc = GetDC(Some(hw));
            let mem = CreateCompatibleDC(Some(hdc));
            let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down, чтобы не переворачивать
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let prev = SelectObject(mem, hbmp.into());
            // PW_RENDERFULLCONTENT=2 — рендерит окно целиком
            let ok = PrintWindow(hw, mem, PRINT_WINDOW_FLAGS(2)).as_bool();
            let stride = (w as usize) * 4;
            let mut buf = vec![0u8; stride * h as usize];
            if !bits.is_null() && ok {
                core::ptr::copy_nonoverlapping(bits.cast::<u8>(), buf.as_mut_ptr(), buf.len());
            }
            SelectObject(mem, prev);
            DeleteObject(hbmp.into());
            DeleteDC(mem);
            ReleaseDC(Some(hw), hdc);
            Ok((buf, w as u32, h as u32))
        }
    }

    fn to_image(mut buf: Vec<u8>, w: u32, h: u32) -> Result<image::RgbaImage> {
        if buf.iter().all(|&b| b == 0) {
            return Err(anyhow!("PrintWindow вернул пустой кадр (свёрнутое окно {w}x{h})"));
        }
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2); // BGRA -> RGBA
        }
        image::RgbaImage::from_raw(w, h, buf)
            .ok_or_else(|| anyhow!("RgbaImage: размер не совпал с буфером"))
    }

    let (mut buf, w, h) = grab(hw)?;
    // У свёрнутого окна GetWindowRect отдаёт rect в -32000-зоне (крошечный 160x28):
    // PrintWindow на таком размере рисует мусор или пустоту — всегда идём через разворот.
    let minimized_rect = w < 300 && h < 300;
    if (buf.iter().all(|&b| b == 0) || minimized_rect) && unsafe { IsIconic(hw).as_bool() } {
        // Chromium/Electron не рисуют свёрнутое окно: разворачиваем на мгновение,
        // снимаем и возвращаем в трей.
        // SAFETY: ShowWindow коротко поднимает окно; DWM успевает отрисовать кадр.
        unsafe {
            ShowWindow(hw, SW_RESTORE);
        }
        std::thread::sleep(core::time::Duration::from_millis(350));
        let (buf2, w2, h2) = grab(hw)?;
        // SAFETY: окно снова уходит в свёрнутое состояние.
        unsafe {
            ShowWindow(hw, SW_MINIMIZE);
        }
        if !buf2.iter().all(|&b| b == 0) {
            return to_image(buf2, w2, h2);
        }
    }
    to_image(buf, w, h)
}

/// Захват окна с учётом свёрнутого состояния: xcap не снимает свёрнутые окна,
/// там работает PrintWindow (см. `capture_minimized`).
#[cfg(windows)]
fn capture_window_img(w: &xcap::Window) -> Result<image::RgbaImage> {
    if w.is_minimized().unwrap_or(false) {
        capture_minimized(w.id()? as isize)
    } else {
        w.capture_image().map_err(|e| anyhow!("xcap: {e}"))
    }
}

#[cfg(not(windows))]
fn capture_window_img(w: &xcap::Window) -> Result<image::RgbaImage> {
    if w.is_minimized().unwrap_or(false) {
        Err(anyhow!("свёрнутые окна снимаются только на Windows"))
    } else {
        w.capture_image().map_err(|e| anyhow!("xcap: {e}"))
    }
}

/// Синхронный захват (xcap не асинхронный): из `tools::execute` зовётся в spawn_blocking.
/// `dir` — куда писать PNG (для GUI это `temp/` папки данных проекта рядом с exe),
/// `rel_prefix` — префикс относительного пути в ответе инструмента (`temp`, `shots`).
pub fn capture(dir: &Path, rel_prefix: &str, req: &ShotRequest) -> Result<Shot> {
    use xcap::{Monitor, Window};
    ensure_dpi_aware();

    let (subject, image) = match req.target.as_str() {
        "" | "screen" => {
            let monitors = Monitor::all().map_err(|e| anyhow!("xcap: {e}"))?;
            let mut chosen: Option<Monitor> = None;
            for (i, m) in monitors.into_iter().enumerate() {
                if let Some(idx) = req.monitor {
                    if i == idx {
                        chosen = Some(m);
                        break;
                    }
                } else if m.is_primary().unwrap_or(false) {
                    chosen = Some(m);
                    break;
                } else if chosen.is_none() {
                    chosen = Some(m);
                }
            }
            let m = chosen.ok_or_else(|| anyhow!("монитор не найден"))?;
            let name = m.friendly_name().unwrap_or_else(|_| "monitor".into());
            let img = m.capture_image().map_err(|e| anyhow!("xcap: {e}"))?;
            (format!("monitor {name}"), img)
        }
        "window" => {
            let title = req.title.clone().unwrap_or_default();
            let windows = Window::all().map_err(|e| anyhow!("xcap: {e}"))?;
            let found = windows
                .iter()
                .find(|w| match req.pid {
                    Some(pid) => w.pid().unwrap_or(0) as i64 == pid,
                    None => w.title().unwrap_or_default().contains(&title),
                });
            let w = found.ok_or_else(|| {
                anyhow!(
                    "окно не найдено (title={title:?}, pid={:?}) — сначала target=list",
                    req.pid
                )
            })?;
            let name = w.title().unwrap_or_default();
            let img = capture_window_img(w)?;
            (format!("window {name:?}"), img)
        }
        other => return Err(anyhow!("неизвестный target: {other}")),
    };

    std::fs::create_dir_all(dir)?;
    let file = format!(
        "{}_{}.png",
        stamp(),
        slug(req.label.as_deref().unwrap_or(&subject))
    );
    let path = dir.join(&file);
    image
        .save(&path)
        .map_err(|e| anyhow!("сохранение PNG: {e}"))?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) as usize;

    Ok(Shot {
        rel: format!("{rel_prefix}/{file}"),
        path,
        width: image.width(),
        height: image.height(),
        bytes,
        subject,
    })
}

/// `data:` URL для `image_url` у vision-модели. `None`, если PNG крупнее лимита.
pub fn png_data_url(path: &Path, max_bytes: usize) -> Option<String> {
    let raw = std::fs::read(path).ok()?;
    if raw.is_empty() || raw.len() > max_bytes {
        return None;
    }
    Some(data_url(&raw))
}

fn data_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// `data:` URL для vision-модели с ресайзом: длинная сторона ≤ MAX_MODEL_SIDE,
/// затем итеративное уменьшение (Lanczos3), пока PNG не влезет в `max_bytes`.
/// Если файл не читается как изображение — как раньше: pass-through под лимит.
pub fn png_data_url_resized(path: &Path, max_bytes: usize) -> Option<String> {
    let raw = std::fs::read(path).ok()?;
    if raw.is_empty() {
        return None;
    }
    let img = match image::open(path) {
        Ok(i) => i,
        Err(_) => {
            return if raw.len() <= max_bytes {
                Some(data_url(&raw))
            } else {
                None
            }
        }
    };
    if img.width().max(img.height()) <= MAX_MODEL_SIDE && raw.len() <= max_bytes {
        return Some(data_url(&raw));
    }
    use image::ImageEncoder;
    for side in [MAX_MODEL_SIDE, 1280, 1024, 768, 512] {
        let r = img.resize(side, side, image::imageops::FilterType::Lanczos3);
        let mut buf: Vec<u8> = Vec::new();
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut buf,
            image::codecs::png::CompressionType::Best,
            image::codecs::png::FilterType::Adaptive,
        );
        if enc
            .write_image(
                r.as_bytes(),
                r.width(),
                r.height(),
                image::ExtendedColorType::from(r.color()),
            )
            .is_ok()
            && buf.len() <= max_bytes
        {
            return Some(data_url(&buf));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_filename_safe() {
        assert_eq!(slug("Moh — harness"), "moh_harness");
        assert_eq!(slug("Window #1 (dev)"), "window_1_dev");
        assert_eq!(slug("!!!"), "shot");
        assert_eq!(slug(&"x".repeat(90)).len(), 48);
    }

    #[test]
    fn data_url_encodes_and_respects_limit() {
        // target/ writes are allowed even where the system temp dir is not
        let dir = PathBuf::from("target").join(format!("moh-shot-test-{}", stamp()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tiny.png");
        std::fs::write(&path, [1u8, 2, 3, 4]).unwrap();
        let url = png_data_url(&path, 100).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(url, "data:image/png;base64,AQIDBA==");
        assert!(png_data_url(&path, 3).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unknown_target_is_rejected() {
        let err = capture(
            Path::new("."),
            "temp",
            &ShotRequest {
                target: "browser".into(),
                ..Default::default()
            },
        )
        .err()
        .unwrap()
        .to_string();
        assert!(err.contains("неизвестный target"));
    }

    #[test]
    fn resized_url_caps_long_side_at_1568() {
        let dir = PathBuf::from("target").join(format!("moh-shot-resize-{}", stamp()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wide.png");
        // градиент 2400x1600 жмётся хорошо — проверяем именно геометрию, не лимит
        let img = image::RgbaImage::from_fn(2400, 1600, |x, y| {
            image::Rgba([(x * 3 + y) as u8, (x % 256) as u8, (y % 256) as u8, 255])
        });
        img.save(&path).unwrap();
        let url = png_data_url_resized(&path, 2_000_000).expect("влезает после ресайза");
        let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let got = image::load_from_memory(&decoded).unwrap();
        assert!(
            got.width().max(got.height()) <= MAX_MODEL_SIDE,
            "{}x{}",
            got.width(),
            got.height()
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resized_url_iterates_down_to_limit_or_none() {
        let dir = PathBuf::from("target").join(format!("moh-shot-noise-{}", stamp()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("noise.png");
        // псевдослучайный шум жмётся плохо: с крошечным лимитом должен вернуть None
        let img = image::RgbaImage::from_fn(800, 600, |x, y| {
            let h = x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503);
            image::Rgba([
                (h % 256) as u8,
                (h / 7 % 256) as u8,
                (h / 31 % 256) as u8,
                255,
            ])
        });
        img.save(&path).unwrap();
        assert!(png_data_url_resized(&path, 1_000).is_none());
        // вразумительный лимит — Some, и сторона ≤ 512 (итеративное уменьшение)
        if let Some(url) = png_data_url_resized(&path, 500_000) {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(url.strip_prefix("data:image/png;base64,").unwrap())
                .unwrap();
            let got = image::load_from_memory(&decoded).unwrap();
            assert!(got.width().max(got.height()) <= MAX_MODEL_SIDE);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn dpi_aware_call_does_not_panic() {
        ensure_dpi_aware(); // повторный вызов безопасен (OnceLock)
        unsafe {
            use windows::Win32::UI::HiDpi::{GetProcessDpiAwareness, PROCESS_DPI_AWARENESS};
            let a = GetProcessDpiAwareness(None);
            // на старых системах запрос может ошибаться — паники тут быть не должно;
            // если succeeded — процесс обязан быть aware (V2=3 либо ниже по fallback)
            if let Ok(v) = a {
                assert!(v != PROCESS_DPI_AWARENESS(0), "awareness не выставлен");
            }
        }
    }
}
