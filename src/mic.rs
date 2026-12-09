//! Нативная запись микрофона (cpal) в WAV PCM16.
//!
//! Браузерный MediaRecorder отдаёт WebM/Opus, который локальные серверы
//! (OlliteRT, llama.cpp) отказываются принимать, плюс WebView просит доступ к
//! микрофону. Здесь: capture → mono → WAV, base64 для `input_audio`.
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Идёт запись: samples накапливаются в callback, stop() забирает их.
pub struct MicRecorder {
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    channels: u16,
    sample_rate: u32,
    started: Instant,
    /// Последний RMS-уровень (биты f32) — «слушание» из local_ai_assist
    /// (`audio.rs`: энергетический VAD, авто-остановка по тишине).
    pub last_rms: Arc<AtomicU32>,
    _stream: cpal::Stream,
}

/// Записанное: WAV-байты, их base64 и длительность.
#[derive(serde::Serialize, Clone)]
pub struct Recording {
    pub wav_b64: String,
    pub ms: u64,
    pub sample_rate: u32,
}

/// Запустить запись с дефолтного входного устройства.
pub fn start() -> Result<MicRecorder> {
    start_with_vad(0)
}

/// Энергетический порог тишины (RMS на f32-сэмплах) — как tuning в
/// `local_ai_assist/audio.rs`: ниже — тишина, выше — речь.
pub const SILENCE_RMS: f32 = 0.003;

/// То же, но с авто-остановкой: если RMS держится ниже порога `silence_ms`
/// подряд — поток сам поднимает stop (endpointer без UI). `silence_ms = 0` — выкл.
pub fn start_with_vad(silence_ms: u64) -> Result<MicRecorder> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow!("нет микрофона: не найдено входное устройство"))?;
    let config = device.default_input_config()?;
    let channels = config.channels();
    let sample_rate = config.sample_rate();

    // WASAPI shared mode: дефолтный ring-буфер маленький (период устройства, часто
    // <10 мс) — если callback не успевает, драйвер перезаписывает буфер, и cpal
    // рапортует ErrorKind::Xrun («buffer underrun or overrun»). Для записи буфер
    // ~200 мс (в пределах диапазона устройства) ни на что не влияет, но xrun'ы
    // в основном исчезают: данные при этом всё равно продолжают приходить.
    let mut stream_config = config.config();
    if let cpal::SupportedBufferSize::Range { min, max } = config.buffer_size() {
        stream_config.buffer_size = cpal::BufferSize::Fixed((sample_rate / 5).clamp(*min, *max));
    }

    let stop = Arc::new(AtomicBool::new(false));
    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let last_rms = Arc::new(AtomicU32::new(0));
    let err_count = Arc::new(AtomicU32::new(0));
    let (s, st, rms, errs) = (
        samples.clone(),
        stop.clone(),
        last_rms.clone(),
        err_count.clone(),
    );
    let stream = device.build_input_stream(
        stream_config,
        move |data: &[f32], _| {
            if st.load(Ordering::Relaxed) {
                return;
            }
            // RMS блока — для VAD и индикатора уровня
            let mut sum_sq = 0.0f32;
            for v in data {
                sum_sq += v * v;
            }
            let level = if data.is_empty() {
                0.0
            } else {
                (sum_sq / data.len() as f32).sqrt()
            };
            rms.store(level.to_bits(), Ordering::Relaxed);
            if let Ok(mut v) = s.lock() {
                v.extend_from_slice(data);
            }
        },
        move |err: cpal::Error| {
            // Xrun (buffer underrun/overrun) — штатное состояние shared-буфера:
            // cpal рапортует discontinuity, но данные продолжают идти — не спамим
            // консоль. Прочие ошибки (устройство пропало и т.п.) печатаем первую
            // и каждую 100-ю, чтобы зациклившийся поток не забивал вывод.
            let n = errs.fetch_add(1, Ordering::Relaxed) + 1;
            if !matches!(err.kind(), cpal::ErrorKind::Xrun) && (n == 1 || n % 100 == 0) {
                eprintln!("mic error: {err} (×{n})");
            }
        },
        None,
    )?;
    stream.play()?;
    let rec = MicRecorder {
        stop: stop.clone(),
        samples,
        channels,
        sample_rate,
        started: Instant::now(),
        last_rms,
        _stream: stream,
    };
    if silence_ms > 0 {
        // Монитор тишины: 100 мс тики, streak по RMS (идея silence_streak из
        // local_ai_assist). Поток гаснет сам — GUI получает mic_stop по событию.
        let stop2 = stop.clone();
        let rms2 = rec.last_rms.clone();
        std::thread::spawn(move || {
            let mut streak_ms: u64 = 0;
            // первые 300 мс — прогрев (не считаем тишиной)
            std::thread::sleep(std::time::Duration::from_millis(300));
            while !stop2.load(Ordering::Relaxed) {
                let level = f32::from_bits(rms2.load(Ordering::Relaxed));
                if level >= SILENCE_RMS {
                    streak_ms = 0;
                } else {
                    streak_ms += 100;
                }
                if streak_ms >= silence_ms {
                    stop2.store(true, Ordering::Relaxed);
                    // GUI: «тишина — запись сама завершилась», можно звать mic_stop
                    crate::events::emit(
                        "mic_auto_stopped",
                        serde_json::json!({ "silence_ms": silence_ms }),
                    );
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
    }
    Ok(rec)
}

/// Остановить и вернуть WAV. Поток уничтожается вместе сrecorder'ом.
pub fn stop(rec: &mut MicRecorder) -> Recording {
    rec.stop.store(true, Ordering::Relaxed);
    let raw: Vec<f32> = match rec.samples.lock() {
        Ok(mut guard) => std::mem::take(&mut *guard),
        Err(_) => Vec::new(),
    };
    let ms = rec.started.elapsed().as_millis() as u64;
    let pcm = to_pcm16_mono(&raw, rec.channels);
    let wav = wav_bytes(&pcm, rec.sample_rate);
    Recording {
        wav_b64: B64.encode(&wav),
        ms,
        sample_rate: rec.sample_rate,
    }
}

/// Смешать каналы в один и сжать в PCM16.
fn to_pcm16_mono(samples: &[f32], channels: u16) -> Vec<i16> {
    let ch = channels.max(1) as usize;
    let frames = samples.len() / ch;
    let mut out = Vec::with_capacity(frames.max(1));
    for f in 0..frames {
        let mut sum = 0.0f32;
        for c in 0..ch {
            sum += samples[f * ch + c];
        }
        let m = sum / ch as f32;
        let clamped = m.clamp(-1.0, 1.0);
        out.push((clamped * 32767.0) as i16);
    }
    out
}

/// PCM16 → WAV (RIFF/WAVE, mono).
fn wav_bytes(pcm: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    fn put(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
    }
    fn u32le(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn u16le(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    put(&mut out, "RIFF");
    u32le(&mut out, 36 + data_len as u32);
    put(&mut out, "WAVE");
    put(&mut out, "fmt ");
    u32le(&mut out, 16);
    u16le(&mut out, 1); // PCM
    u16le(&mut out, 1); // mono
    u32le(&mut out, sample_rate);
    u32le(&mut out, sample_rate * 2);
    u16le(&mut out, 2);
    u16le(&mut out, 16);
    put(&mut out, "data");
    u32le(&mut out, data_len as u32);
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm16_mono_downmixes_channels() {
        let stereo = vec![0.0, 1.0, -1.0, 0.0];
        let mono = to_pcm16_mono(&stereo, 2);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 16383).abs() <= 2);
        assert!((mono[1] + 16383).abs() <= 2);
    }

    #[test]
    fn wav_header_is_valid() {
        let w = wav_bytes(&[0, 16384, -16384], 16000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert_eq!(&w[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 6);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
        assert_eq!(w.len(), 44 + 6);
    }
}
