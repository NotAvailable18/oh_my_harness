//! Самоподписанный TLS-сертификат LAN-слушателя (раздел 2.2 плана).
//!
//! ECDSA P-256, срок около 10 лет. Создаётся при первом запуске и хранится в
//! `<data>/tls/{cert.pem,key.pem}`. Отпечаток — lowercase hex SHA-256 от DER сертификата:
//! он попадает в QR-код и на страницу `/pair`, по нему телефон закрепляет сертификат.

use anyhow::{anyhow, Context, Result};
use base64::Engine;
use rcgen::{
    CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
    PKCS_ECDSA_P256_SHA256,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

pub const CERT_FILE: &str = "cert.pem";
pub const KEY_FILE: &str = "key.pem";
/// Срок действия: 3652 дня (10 лет с учётом високосных лет).
pub const VALID_DAYS: i64 = 3652;

/// Идентичность LAN-слушателя: PEM-файлы и отпечаток текущего сертификата.
#[derive(Clone, Debug)]
pub struct TlsIdentity {
    pub cert_pem: String,
    pub key_pem: String,
    pub fingerprint: String,
}

/// Загрузить сертификат из `dir`; если файлов нет или пара не сходится — создать заново.
pub fn load_or_create(dir: &Path) -> Result<TlsIdentity> {
    let cert_path = dir.join(CERT_FILE);
    let key_path = dir.join(KEY_FILE);
    if cert_path.is_file() && key_path.is_file() {
        let cert_pem = std::fs::read_to_string(&cert_path)
            .with_context(|| format!("чтение {}", cert_path.display()))?;
        let key_pem = std::fs::read_to_string(&key_path)
            .with_context(|| format!("чтение {}", key_path.display()))?;
        let fingerprint = fingerprint_of_pem(&cert_pem)?;
        let ident = TlsIdentity {
            cert_pem,
            key_pem,
            fingerprint,
        };
        // пара должна собираться в конфиг TLS (проверка совпадения ключа и сертификата);
        // иначе — битая пара после сбоя записи, перевыпускаем
        if server_config(&ident).is_ok() {
            return Ok(ident);
        }
        eprintln!(
            "TLS: пара cert/key в {} не сходится, сертификат перевыпущен",
            dir.display()
        );
    }
    regenerate(dir)
}

/// Новый самоподписанный сертификат (старт без файлов, либо admin «перевыпустить»).
pub fn regenerate(dir: &Path) -> Result<TlsIdentity> {
    std::fs::create_dir_all(dir).with_context(|| format!("каталог {}", dir.display()))?;
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).context("генерация ключа")?;
    let params = build_params(OffsetDateTime::now_utc())?;
    let cert = params.self_signed(&key).context("подпись сертификата")?;
    let cert_pem = cert.pem();
    let key_pem = key.serialize_pem();
    let fingerprint = fingerprint_of_der(cert.der().as_ref());
    write_atomic(&dir.join(CERT_FILE), cert_pem.as_bytes())?;
    write_atomic(&dir.join(KEY_FILE), key_pem.as_bytes())?;
    Ok(TlsIdentity {
        cert_pem,
        key_pem,
        fingerprint,
    })
}

/// Параметры сертификата: CN «Moh», серверный EKU, срок `VALID_DAYS` от `now`.
fn build_params(now: OffsetDateTime) -> Result<CertificateParams> {
    let mut params = CertificateParams::new(vec!["localhost".to_string(), "moh.local".to_string()])
        .context("SAN сертификата")?;
    params.distinguished_name.push(DnType::CommonName, "Moh");
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    // небольшой запас назад на расхождение часов телефона
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(VALID_DAYS);
    Ok(params)
}

/// Конфиг rustls для LAN-слушателя. ALPN — только `http/1.1`: WebSocket-апгрейд идёт по HTTP/1.1,
/// а axum-server по умолчанию предлагает ещё и `h2`.
pub fn server_config(ident: &TlsIdentity) -> Result<Arc<rustls::ServerConfig>> {
    let cert = CertificateDer::from(pem_to_der(&ident.cert_pem, "CERTIFICATE")?);
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(pem_to_der(
        &ident.key_pem,
        "PRIVATE KEY",
    )?));
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .context("протоколы TLS")?
    .with_no_client_auth()
    .with_single_cert(vec![cert], key)
    .context("пара cert/key")?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Отпечаток сертификата: lowercase hex SHA-256 от DER.
pub fn fingerprint_of_der(der: &[u8]) -> String {
    hex_lower(&Sha256::digest(der))
}

/// Отпечаток из PEM-текста сертификата.
pub fn fingerprint_of_pem(cert_pem: &str) -> Result<String> {
    Ok(fingerprint_of_der(&pem_to_der(cert_pem, "CERTIFICATE")?))
}

/// DER из PEM-блока с меткой (`CERTIFICATE`, `PRIVATE KEY`).
pub fn pem_to_der(pem: &str, label: &str) -> Result<Vec<u8>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = pem
        .find(&begin)
        .ok_or_else(|| anyhow!("в PEM нет блока {label}"))?
        + begin.len();
    let stop = pem[start..]
        .find(&end)
        .ok_or_else(|| anyhow!("блок {label} не закрыт"))?
        + start;
    let body: String = pem[start..stop]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(body)
        .context("base64 внутри PEM")
}

/// Байты в hex нижнего регистра.
pub fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Запись через tmp-файл и rename: при сбое старый файл не портится.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("pem.tmp");
    {
        let mut f =
            std::fs::File::create(&tmp).with_context(|| format!("создание {}", tmp.display()))?;
        f.write_all(data)
            .with_context(|| format!("запись {}", tmp.display()))?;
        f.sync_all().ok();
    }
    std::fs::rename(&tmp, path).with_context(|| format!("замена {}", path.display()))?;
    Ok(())
}

/// Каталог для временных файлов тестов. Системный Temp процесса тестов недоступен (отказ в доступе),
/// поэтому каталоги создаются внутри `target/` репозитория.
#[cfg(test)]
pub(crate) fn test_scratch_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/moh-tests")
        .join(format!("{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("каталог тестов");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        test_scratch_dir(tag)
    }

    #[test]
    fn fingerprint_is_lowercase_sha256_of_der() {
        // SHA-256("abc") — известный вектор
        assert_eq!(
            fingerprint_of_der(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(fingerprint_of_der(b"abc").len(), 64);
    }

    #[test]
    fn fingerprint_is_stable_across_reload() {
        let dir = tmp_dir("stable");
        let first = load_or_create(&dir).expect("создание сертификата");
        let second = load_or_create(&dir).expect("повторная загрузка");
        assert_eq!(first.fingerprint, second.fingerprint);
        assert_eq!(first.cert_pem, second.cert_pem);
        // отпечаток, записанный в файле, совпадает с DER внутри PEM
        assert_eq!(
            fingerprint_of_pem(&second.cert_pem).unwrap(),
            second.fingerprint
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn regenerate_changes_fingerprint() {
        let dir = tmp_dir("regen");
        let a = regenerate(&dir).unwrap();
        let b = regenerate(&dir).unwrap();
        assert_ne!(a.fingerprint, b.fingerprint);
        // после перевыпуска на диске лежит именно новая пара
        let reloaded = load_or_create(&dir).unwrap();
        assert_eq!(reloaded.fingerprint, b.fingerprint);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pem_decodes_to_der_sequence() {
        let dir = tmp_dir("pem");
        let ident = regenerate(&dir).unwrap();
        let der = pem_to_der(&ident.cert_pem, "CERTIFICATE").unwrap();
        assert_eq!(der[0], 0x30, "DER-сертификат начинается с SEQUENCE");
        assert_eq!(fingerprint_of_der(&der), ident.fingerprint);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validity_is_ten_years() {
        let now = OffsetDateTime::now_utc();
        let params = build_params(now).unwrap();
        assert_eq!(
            params.not_after - params.not_before,
            Duration::days(VALID_DAYS + 1)
        );
        assert!((3652..=3653).contains(&VALID_DAYS));
    }

    #[test]
    fn server_config_pins_http11() {
        let dir = tmp_dir("alpn");
        let ident = regenerate(&dir).unwrap();
        let cfg = server_config(&ident).expect("конфиг rustls");
        assert_eq!(cfg.alpn_protocols, vec![b"http/1.1".to_vec()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mismatched_pair_is_regenerated() {
        let dir = tmp_dir("mismatch");
        let a = regenerate(&dir).unwrap();
        let other_dir = tmp_dir("mismatch-other");
        let b = regenerate(&other_dir).unwrap();
        // кладём сертификат от A и ключ от B: пара не сходится
        std::fs::write(dir.join(CERT_FILE), &a.cert_pem).unwrap();
        std::fs::write(dir.join(KEY_FILE), &b.key_pem).unwrap();
        let fixed = load_or_create(&dir).unwrap();
        assert_ne!(fixed.fingerprint, a.fingerprint);
        assert!(server_config(&fixed).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other_dir);
    }
}
