//! Сопряжение телефонов и токены устройств (раздел 2.3 плана).
//!
//! - Offer: один активный 6-значный код, создаёт только admin. TTL 120 с. Пять неверных
//!   попыток сжигают offer, новый offer заменяет старый. Код живёт в памяти процесса.
//!   Успешное сопряжение расходует код.
//! - Токен: 32 байта из CSPRNG, base64url без паддинга. Наружу уходит один раз при сопряжении.
//!   На диске и в памяти хранится только lowercase hex SHA-256 от токена.
//! - `devices.json` пишется атомарно (tmp → fsync → rename).
//! - Секреты сравниваются через `ConstantTimeEq`.
//! - Время передаётся аргументом `now` (мс от UNIX-эпохи): тесты подставляют свои часы.

use anyhow::{Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use tokio::sync::broadcast;

use crate::tls::hex_lower;

/// Неверных попыток до сгорания offer.
pub const MAX_ATTEMPTS: u8 = 5;
/// `last_seen_at` записывается не чаще раза в минуту.
pub const TOUCH_INTERVAL_MS: u64 = 60_000;

const CODE_SPACE: u32 = 1_000_000;
/// Наибольшая граница, кратная 10^6, в диапазоне u32. Значения от неё и выше отбрасываются
/// (rejection sampling), поэтому остаток по модулю 10^6 распределён равномерно.
const CODE_LIMIT: u32 = (u32::MAX / CODE_SPACE) * CODE_SPACE;

/// Текущее время в мс от UNIX-эпохи.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Байты из CSPRNG (getrandom).
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).map_err(|e| anyhow::anyhow!("CSPRNG недоступен: {e}"))?;
    Ok(buf)
}

/// Равномерный код из источника u32: значения, не меньшие `CODE_LIMIT`, пропускаются.
pub fn pick_code(mut next: impl FnMut() -> Result<u32>) -> Result<u32> {
    loop {
        let x = next()?;
        if x < CODE_LIMIT {
            return Ok(x % CODE_SPACE);
        }
    }
}

/// Новый 6-значный код 000000–999999 из CSPRNG.
pub fn new_code() -> Result<String> {
    let n = pick_code(|| Ok(u32::from_le_bytes(random_bytes::<4>()?)))?;
    Ok(format!("{n:06}"))
}

/// Новый токен устройства: 32 случайных байта в base64url без паддинга.
pub fn new_token() -> Result<String> {
    let bytes = random_bytes::<32>()?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// Хэш токена для хранения: lowercase hex SHA-256.
pub fn token_hash(token: &str) -> String {
    hex_lower(&Sha256::digest(token.as_bytes()))
}

/// Выданный admin-у код: сам код; момент истечения — `u64::MAX`, код живёт,
/// пока не погашен сопряжением, отзывом или закрытием настроек.
#[derive(Clone, Debug, PartialEq)]
pub struct OfferView {
    pub code: String,
    pub expires_at: u64,
}

/// Результат успешного сопряжения. Токен показывается один раз.
#[derive(Debug, PartialEq)]
pub struct Paired {
    pub device_id: String,
    pub token: String,
}

/// Причины отказа сопряжения (401 / 410 / 429 / 500 на HTTP-слое).
#[derive(Debug, PartialEq)]
pub enum PairError {
    BadCode { attempts_left: u8 },
    Expired,
    Locked,
    Storage(String),
}

/// Сообщение об отзыве для WS-сессий.
#[derive(Clone, Debug, PartialEq)]
pub enum Revoke {
    Device(String),
    All,
}

/// Запись устройства в `devices.json`. Открытого токена здесь нет.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub token_sha256: String,
    pub created_at: u64,
    pub last_seen_at: u64,
}

/// Устройство для списка admin-страницы (без хэша).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub last_seen_at: u64,
}

struct Offer {
    code: String,
    attempts_left: u8,
}

/// Устройства: записи по id и индекс хэш → id. Все изменения сначала пишутся на диск.
struct DeviceStore {
    path: PathBuf,
    by_id: HashMap<String, DeviceRecord>,
    by_hash: HashMap<String, String>,
}

impl DeviceStore {
    fn open(path: PathBuf) -> Result<Self> {
        let records: Vec<DeviceRecord> = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("разбор {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).with_context(|| format!("чтение {}", path.display())),
        };
        let mut store = DeviceStore {
            path,
            by_id: HashMap::new(),
            by_hash: HashMap::new(),
        };
        store.index(records);
        Ok(store)
    }

    fn index(&mut self, records: Vec<DeviceRecord>) {
        self.by_id.clear();
        self.by_hash.clear();
        for r in records {
            self.by_hash.insert(r.token_sha256.clone(), r.id.clone());
            self.by_id.insert(r.id.clone(), r);
        }
    }

    /// Стабильный порядок для файла и списков: по времени создания, затем по id.
    fn snapshot(&self) -> Vec<DeviceRecord> {
        let mut v: Vec<DeviceRecord> = self.by_id.values().cloned().collect();
        v.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        v
    }

    /// Записать набор на диск, и только после этого заменить им память.
    fn commit(&mut self, records: Vec<DeviceRecord>) -> Result<()> {
        save_atomic(&self.path, &records)?;
        self.index(records);
        Ok(())
    }

    /// Сопряжение: новая запись или ротация токена у существующей. Возвращает (токен, ротация?).
    fn pair(&mut self, device_id: &str, name: &str, now: u64) -> Result<(String, bool)> {
        let token = new_token()?;
        let hash = token_hash(&token);
        let mut records = self.snapshot();
        let rotated = if let Some(i) = records.iter().position(|r| r.id == device_id) {
            let r = &mut records[i];
            r.token_sha256 = hash;
            r.name = name.to_string();
            r.last_seen_at = now;
            true
        } else {
            records.push(DeviceRecord {
                id: device_id.to_string(),
                name: name.to_string(),
                token_sha256: hash,
                created_at: now,
                last_seen_at: now,
            });
            false
        };
        self.commit(records)?;
        Ok((token, rotated))
    }

    /// Проверка токена. Обновляет `last_seen_at` не чаще `TOUCH_INTERVAL_MS`.
    fn authenticate(&mut self, token: &str, now: u64) -> Option<String> {
        let hash = token_hash(token);
        let id = self.by_hash.get(&hash)?.clone();
        let (stored_hash, last_seen) = {
            let rec = self.by_id.get(&id)?;
            (rec.token_sha256.clone(), rec.last_seen_at)
        };
        if !bool::from(stored_hash.as_bytes().ct_eq(hash.as_bytes())) {
            return None;
        }
        if now.saturating_sub(last_seen) >= TOUCH_INTERVAL_MS {
            let mut records = self.snapshot();
            if let Some(r) = records.iter_mut().find(|r| r.id == id) {
                r.last_seen_at = now;
            }
            if let Err(e) = self.commit(records) {
                eprintln!("devices.json: не записан last_seen_at: {e:#}");
            }
        }
        Some(id)
    }

    /// Удалить устройство (отзыв или forget). `false`, если такого нет.
    fn remove(&mut self, device_id: &str) -> Result<bool> {
        if !self.by_id.contains_key(device_id) {
            return Ok(false);
        }
        let records: Vec<DeviceRecord> = self
            .snapshot()
            .into_iter()
            .filter(|r| r.id != device_id)
            .collect();
        self.commit(records)?;
        Ok(true)
    }

    fn clear(&mut self) -> Result<()> {
        self.commit(Vec::new())
    }

    fn list(&self) -> Vec<DeviceView> {
        self.snapshot()
            .into_iter()
            .map(|r| DeviceView {
                id: r.id,
                name: r.name,
                created_at: r.created_at,
                last_seen_at: r.last_seen_at,
            })
            .collect()
    }
}

/// Запись в `path` через tmp-файл, fsync и rename.
fn save_atomic(path: &Path, records: &[DeviceRecord]) -> Result<()> {
    use std::io::Write;
    let json = serde_json::to_vec_pretty(records).context("сериализация устройств")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f =
            std::fs::File::create(&tmp).with_context(|| format!("создание {}", tmp.display()))?;
        f.write_all(&json)
            .with_context(|| format!("запись {}", tmp.display()))?;
        f.sync_all().context("fsync devices.json")?;
    }
    std::fs::rename(&tmp, path).with_context(|| format!("замена {}", path.display()))?;
    Ok(())
}

struct Inner {
    offer: Option<Offer>,
    devices: DeviceStore,
}

/// Всё состояние сопряжения: активный offer, устройства и канал отзывов.
pub struct Pairing {
    inner: Mutex<Inner>,
    revoke_tx: broadcast::Sender<Revoke>,
}

impl Pairing {
    /// Открыть хранилище устройств (отсутствующий файл — пустой список).
    pub fn open(devices_path: PathBuf) -> Result<Self> {
        let devices = DeviceStore::open(devices_path)?;
        let (revoke_tx, _) = broadcast::channel(64);
        Ok(Pairing {
            inner: Mutex::new(Inner {
                offer: None,
                devices,
            }),
            revoke_tx,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Подписка на отзывы: каждая WS-сессия слушает канал и закрывается при совпадении.
    pub fn subscribe(&self) -> broadcast::Receiver<Revoke> {
        self.revoke_tx.subscribe()
    }

    /// Новый offer (admin). Предыдущий, если был, перестаёт действовать.
    pub fn new_offer(&self, _now: u64) -> Result<OfferView> {
        let code = new_code()?;
        self.lock().offer = Some(Offer {
            code: code.clone(),
            attempts_left: MAX_ATTEMPTS,
        });
        Ok(OfferView {
            code,
            expires_at: u64::MAX,
        })
    }

    /// Отозвать текущий код: телефон по нему больше не сопряжётся.
    pub fn revoke_offer(&self) -> bool {
        self.lock().offer.take().is_some()
    }

    /// Сопряжение по коду (`POST /api/pair/complete`).
    pub fn complete(
        &self,
        code: &str,
        device_id: &str,
        device_name: &str,
        now: u64,
    ) -> Result<Paired, PairError> {
        let mut inner = self.lock();
        let (attempts_left, expected) = match &inner.offer {
            Some(o) => (o.attempts_left, o.code.clone()),
            None => return Err(PairError::Expired),
        };
        if attempts_left == 0 {
            return Err(PairError::Locked);
        }
        if !bool::from(expected.as_bytes().ct_eq(code.as_bytes())) {
            let left = attempts_left - 1;
            if let Some(o) = inner.offer.as_mut() {
                o.attempts_left = left;
            }
            return Err(PairError::BadCode {
                attempts_left: left,
            });
        }
        // код одноразовый: после успеха offer погашен
        inner.offer = None;
        let (token, rotated) = inner
            .devices
            .pair(device_id, device_name, now)
            .map_err(|e| PairError::Storage(format!("{e:#}")))?;
        if rotated {
            // старые токены этого устройства больше не действуют: его открытые сокеты закрываем
            let _ = self.revoke_tx.send(Revoke::Device(device_id.to_string()));
        }
        Ok(Paired {
            device_id: device_id.to_string(),
            token,
        })
    }

    /// Токен → id устройства, если токен действителен.
    pub fn authenticate(&self, token: &str, now: u64) -> Option<String> {
        self.lock().devices.authenticate(token, now)
    }

    /// Отзыв одного устройства (admin и `POST /api/pair/forget`). Закрывает его сокеты.
    pub fn revoke(&self, device_id: &str) -> Result<bool> {
        let removed = self.lock().devices.remove(device_id)?;
        if removed {
            let _ = self.revoke_tx.send(Revoke::Device(device_id.to_string()));
        }
        Ok(removed)
    }

    /// Отзыв всех устройств (перевыпуск сертификата). Закрывает все сокеты.
    pub fn revoke_all(&self) -> Result<()> {
        self.lock().devices.clear()?;
        let _ = self.revoke_tx.send(Revoke::All);
        Ok(())
    }

    pub fn list(&self) -> Vec<DeviceView> {
        self.lock().devices.list()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(tag: &str) -> PathBuf {
        crate::tls::test_scratch_dir(tag).join("devices.json")
    }

    fn wrong_code_for(code: &str) -> &'static str {
        if code == "000000" {
            "000001"
        } else {
            "000000"
        }
    }

    #[test]
    fn code_is_six_digits() {
        for _ in 0..2000 {
            let c = new_code().unwrap();
            assert_eq!(c.len(), 6);
            assert!(c.bytes().all(|b| b.is_ascii_digit()), "код {c}");
        }
    }

    #[test]
    fn rejection_limit_is_multiple_of_code_space() {
        assert_eq!(CODE_LIMIT % CODE_SPACE, 0);
        // инварианты от констант: const-блок — если константы правят, тест не соберётся
        const {
            assert!(u32::MAX - CODE_LIMIT < CODE_SPACE);
        };
    }

    #[test]
    fn rejection_sampling_skips_biased_values() {
        // источник: два значения из «хвоста» (отбрасываются), затем 1_234_567 → 234_567
        let mut src = vec![u32::MAX, CODE_LIMIT]
            .into_iter()
            .chain(std::iter::once(1_234_567));
        let mut calls = 0;
        let code = pick_code(|| {
            calls += 1;
            Ok(src.next().unwrap())
        })
        .unwrap();
        assert_eq!(code, 234_567);
        assert_eq!(calls, 3);
    }

    #[test]
    fn code_distribution_is_roughly_uniform() {
        // 60 000 кодов из CSPRNG: по первой цифре ожидается 6000 на корзину (sd ≈ 77)
        let mut buckets = [0u32; 10];
        for _ in 0..60_000 {
            let c = new_code().unwrap();
            buckets[(c.as_bytes()[0] - b'0') as usize] += 1;
        }
        for (d, n) in buckets.iter().enumerate() {
            assert!(
                (5600..=6400).contains(n),
                "первая цифра {d}: {n} вне 6000±400"
            );
        }
    }

    #[test]
    fn offer_burns_after_five_wrong_attempts() {
        let p = Pairing::open(tmp_path("burn")).unwrap();
        let o = p.new_offer(0).unwrap();
        let wrong = wrong_code_for(&o.code);
        for left in (0..MAX_ATTEMPTS).rev() {
            assert_eq!(
                p.complete(wrong, "dev-1", "Phone", 10),
                Err(PairError::BadCode {
                    attempts_left: left
                })
            );
        }
        // offer сгорел: даже верный код отклоняется
        assert_eq!(
            p.complete(&o.code, "dev-1", "Phone", 10),
            Err(PairError::Locked)
        );
    }

    #[test]
    fn offer_survives_until_revoked_or_consumed() {
        let p = Pairing::open(tmp_path("expire")).unwrap();
        let o = p.new_offer(1_000).unwrap();
        // таймаута больше нет: код живёт, пока не погашен
        assert_eq!(o.expires_at, u64::MAX);
        let ok = p.complete(&o.code, "dev-1", "Phone", u64::MAX - 1);
        assert!(ok.is_ok());
        // после успеха offer погашен
        assert_eq!(
            p.complete(&o.code, "dev-2", "Phone", 10),
            Err(PairError::Expired)
        );

        let o2 = p.new_offer(1_000).unwrap();
        assert!(p.revoke_offer());
        assert!(!p.revoke_offer());
        assert_eq!(
            p.complete(&o2.code, "dev-2", "Phone", 10),
            Err(PairError::Expired)
        );
    }

    #[test]
    fn no_offer_is_expired() {
        let p = Pairing::open(tmp_path("none")).unwrap();
        assert_eq!(
            p.complete("123456", "dev-1", "Phone", 0),
            Err(PairError::Expired)
        );
    }

    #[test]
    fn new_offer_replaces_previous() {
        let p = Pairing::open(tmp_path("replace")).unwrap();
        let first = p.new_offer(0).unwrap();
        let mut second = p.new_offer(10).unwrap();
        // на случай совпадения кодов (1 из 10^6) пересоздаём второй
        while second.code == first.code {
            second = p.new_offer(10).unwrap();
        }
        // старый код больше не принимается и тратит попытку нового offer
        assert_eq!(
            p.complete(&first.code, "dev-1", "Phone", 20),
            Err(PairError::BadCode {
                attempts_left: MAX_ATTEMPTS - 1
            })
        );
        assert!(p.complete(&second.code, "dev-1", "Phone", 20).is_ok());
    }

    #[test]
    fn successful_pairing_consumes_offer() {
        let p = Pairing::open(tmp_path("consume")).unwrap();
        let o = p.new_offer(0).unwrap();
        let paired = p.complete(&o.code, "dev-1", "Phone", 5).unwrap();
        assert_eq!(paired.device_id, "dev-1");
        assert_eq!(
            p.complete(&o.code, "dev-2", "Phone", 6),
            Err(PairError::Expired)
        );
    }

    #[test]
    fn token_is_32_bytes_base64url_without_padding() {
        let t = new_token().unwrap();
        assert!(!t.contains('='));
        assert!(!t.contains('+') && !t.contains('/'));
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&t)
            .unwrap();
        assert_eq!(raw.len(), 32);
        assert_ne!(new_token().unwrap(), t);
    }

    #[test]
    fn token_hash_known_vector() {
        assert_eq!(
            token_hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rotation_invalidates_old_token() {
        let p = Pairing::open(tmp_path("rotate")).unwrap();
        let mut rx = p.subscribe();
        let o1 = p.new_offer(0).unwrap();
        let t1 = p.complete(&o1.code, "dev-1", "Phone", 1).unwrap().token;
        assert_eq!(p.authenticate(&t1, 2).as_deref(), Some("dev-1"));

        let o2 = p.new_offer(3).unwrap();
        let t2 = p.complete(&o2.code, "dev-1", "Phone", 4).unwrap().token;
        assert_ne!(t1, t2);
        assert_eq!(
            p.authenticate(&t1, 5),
            None,
            "старый токен отозван ротацией"
        );
        assert_eq!(p.authenticate(&t2, 5).as_deref(), Some("dev-1"));
        // ротация закрывает прежние сокеты устройства
        assert_eq!(rx.try_recv().unwrap(), Revoke::Device("dev-1".into()));
        assert_eq!(p.list().len(), 1, "одна запись на устройство");
    }

    #[test]
    fn forget_revokes_token_and_broadcasts() {
        let p = Pairing::open(tmp_path("forget")).unwrap();
        let mut rx = p.subscribe();
        let o = p.new_offer(0).unwrap();
        let t = p.complete(&o.code, "dev-1", "Phone", 1).unwrap().token;
        assert!(p.authenticate(&t, 2).is_some());
        assert!(p.revoke("dev-1").unwrap());
        assert_eq!(p.authenticate(&t, 3), None);
        assert!(!p.revoke("dev-1").unwrap(), "повторный отзыв — не найдено");
        assert_eq!(rx.try_recv().unwrap(), Revoke::Device("dev-1".into()));
    }

    #[test]
    fn revoke_all_clears_devices_and_broadcasts_all() {
        let p = Pairing::open(tmp_path("revoke-all")).unwrap();
        let mut rx = p.subscribe();
        for (i, id) in ["dev-a", "dev-b"].iter().enumerate() {
            let o = p.new_offer(i as u64 * 10).unwrap();
            p.complete(&o.code, id, "Phone", i as u64 * 10 + 1).unwrap();
        }
        assert_eq!(p.list().len(), 2);
        // два сообщения о ротациях ещё в канале, не важно: проверим последнее сообщение
        p.revoke_all().unwrap();
        assert!(p.list().is_empty());
        let mut last = None;
        while let Ok(m) = rx.try_recv() {
            last = Some(m);
        }
        assert_eq!(last, Some(Revoke::All));
    }

    #[test]
    fn devices_json_round_trip_is_atomic() {
        let path = tmp_path("roundtrip");
        let (t1, t2) = {
            let p = Pairing::open(path.clone()).unwrap();
            let o1 = p.new_offer(0).unwrap();
            let t1 = p
                .complete(&o1.code, "dev-1", "Телефон А", 100)
                .unwrap()
                .token;
            let o2 = p.new_offer(200).unwrap();
            let t2 = p.complete(&o2.code, "dev-2", "Phone B", 300).unwrap().token;
            (t1, t2)
        };
        // временного файла не остаётся
        assert!(!path.with_extension("json.tmp").exists());
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains(&token_hash(&t1)));
        assert!(raw.contains(&token_hash(&t2)));
        assert!(!raw.contains(&t1), "открытый токен не хранится");
        assert!(!raw.contains(&t2), "открытый токен не хранится");

        let reopened = Pairing::open(path.clone()).unwrap();
        let views = reopened.list();
        assert_eq!(views.len(), 2);
        assert_eq!(views[0].id, "dev-1");
        assert_eq!(views[0].name, "Телефон А");
        assert_eq!(views[1].id, "dev-2");
        assert_eq!(reopened.authenticate(&t1, 400).as_deref(), Some("dev-1"));
        assert_eq!(reopened.authenticate(&t2, 400).as_deref(), Some("dev-2"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_devices_file_is_an_error_not_an_empty_list() {
        let path = tmp_path("corrupt");
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(Pairing::open(path.clone()).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn last_seen_is_throttled_to_once_a_minute() {
        let p = Pairing::open(tmp_path("touch")).unwrap();
        let o = p.new_offer(0).unwrap();
        let t = p.complete(&o.code, "dev-1", "Phone", 1_000).unwrap().token;
        assert_eq!(p.list()[0].last_seen_at, 1_000);
        // 30 с — не записываем
        p.authenticate(&t, 31_000);
        assert_eq!(p.list()[0].last_seen_at, 1_000);
        // ровно минута — записываем
        p.authenticate(&t, 61_000);
        assert_eq!(p.list()[0].last_seen_at, 61_000);
    }

    #[test]
    fn unknown_token_is_rejected() {
        let p = Pairing::open(tmp_path("unknown")).unwrap();
        assert_eq!(p.authenticate("nope", 0), None);
        assert_eq!(p.authenticate("", 0), None);
    }
}
