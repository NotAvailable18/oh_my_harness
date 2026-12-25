//! Анонс ПК в LAN через mDNS (раздел 2.8 плана).
//!
//! Сервис `_moh._tcp.local.` публикуется, пока работает LAN-слушатель. Телефон находит ПК по типу
//! сервиса и сопоставляет запись по `fp` (отпечаток сертификата, раздел 2.2), поэтому адрес
//! обновляется сам, даже если IP ПК сменился.
//!
//! TXT — ровно три свойства в этом порядке: `fp` (lowercase hex SHA-256 от DER сертификата),
//! `name` (имя ПК), `v` (версия протокола, `1`). Имя экземпляра: `Moh-<COMPUTERNAME>`, только
//! `[A-Za-z0-9-]`, не длиннее 63 байт.
//!
//! Адреса: LAN IPv4 (без loopback, link-local, unspecified). Режим `addr_auto` демона сам
//! добавляет и убирает адреса при смене сети, поэтому повторный анонс при смене IP не нужен.
//!
//! Сбои (нет сети, занят порт 5353) пишутся в stderr и не останавливают HTTPS-слушатель.

use anyhow::{anyhow, Result};
use mdns_sd::{IfKind, IfPredicate, ServiceDaemon, ServiceInfo};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::Duration;

/// Тип сервиса (раздел 2.8 плана).
pub const SERVICE_TYPE: &str = "_moh._tcp.local.";
/// Значение TXT `v`.
pub const PROTO_VERSION: &str = "1";
/// Предел значения `name` в байтах: с ключом и `=` строка TXT остаётся заметно меньше 255.
const NAME_VALUE_MAX: usize = 200;
/// Предел метки экземпляра DNS.
const LABEL_MAX: usize = 63;
/// Сколько ждём ответа демона на снятие записи и остановку: goodbye-пакеты успевают уйти до выхода.
const STOP_WAIT: Duration = Duration::from_millis(500);

/// Текущий анонс. Один на процесс: LAN-слушатель один.
struct Advertiser {
    daemon: ServiceDaemon,
    fullname: String,
    port: u16,
    computer_name: String,
}

static ADVERTISER: Mutex<Option<Advertiser>> = Mutex::new(None);

/// Метка из имени ПК: только ASCII-буквы, цифры и дефис, без дефисов по краям. Пустой результат
/// (например, имя из одной кириллицы) заменяется на `PC`.
pub fn dns_label(computer_name: &str) -> String {
    let mut out = String::new();
    for c in computer_name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "PC".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Имя экземпляра: `Moh-<метка>`, не длиннее 63 байт (метка ASCII, поэтому байты = символы).
pub fn instance_name(computer_name: &str) -> String {
    let full = format!("Moh-{}", dns_label(computer_name));
    let cut: String = full.chars().take(LABEL_MAX).collect();
    cut.trim_end_matches('-').to_string()
}

/// Имя хоста для A-записей: имя экземпляра в нижнем регистре и суффикс `.local.`.
fn host_name(instance: &str) -> String {
    format!("{}.local.", instance.to_ascii_lowercase())
}

/// Свойства TXT в фиксированном порядке: `fp`, `name`, `v`.
pub fn txt_properties(fingerprint: &str, computer_name: &str) -> Vec<(&'static str, String)> {
    vec![
        ("fp", fingerprint.to_string()),
        (
            "name",
            truncate_utf8(computer_name, NAME_VALUE_MAX).to_string(),
        ),
        ("v", PROTO_VERSION.to_string()),
    ]
}

/// Обрезка строки по байтам, но не внутри символа UTF-8.
fn truncate_utf8(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Годится ли адрес для анонса: IPv4, не loopback, не link-local, не unspecified.
fn is_lan_v4(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified())
}

/// Запись сервиса: TXT, порт, адреса на старте и `addr_auto` с тем же фильтром интерфейсов.
fn build_info(
    fingerprint: &str,
    port: u16,
    computer_name: &str,
    addrs: &[IpAddr],
) -> Result<ServiceInfo> {
    let instance = instance_name(computer_name);
    let host = host_name(&instance);
    let txt = txt_properties(fingerprint, computer_name);
    let mut info = ServiceInfo::new(SERVICE_TYPE, &instance, &host, addrs, port, txt.as_slice())
        .map_err(|e| anyhow!("запись сервиса mDNS: {e}"))?
        .enable_addr_auto();
    // addr_auto без фильтра взял бы и 127.0.0.1, и 169.254.x.x: ограничиваем тем же набором, что у QR
    info.set_interfaces(vec![IfKind::Predicate(IfPredicate::new(|intf| {
        is_lan_v4(intf.ip())
    }))]);
    Ok(info)
}

/// LAN IPv4 адреса в виде `IpAddr` для записи сервиса.
fn lan_addrs() -> Vec<IpAddr> {
    crate::api::lan_ipv4_addresses()
        .into_iter()
        .map(IpAddr::V4)
        .collect()
}

/// Старт анонса после старта LAN-слушателя. Любая ошибка — в stderr, без паники.
pub fn start(fingerprint: &str, port: u16, computer_name: &str) {
    let mut slot = ADVERTISER.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    let addrs = lan_addrs();
    let info = match build_info(fingerprint, port, computer_name, &addrs) {
        Ok(info) => info,
        Err(e) => {
            eprintln!("mDNS: анонс не запущен — {e:#}");
            return;
        }
    };
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("mDNS: демон не поднялся — {e}");
            return;
        }
    };
    let fullname = info.get_fullname().to_string();
    if let Err(e) = daemon.register(info) {
        eprintln!("mDNS: регистрация {fullname} не прошла — {e}");
        let _ = daemon.shutdown();
        return;
    }
    if addrs.is_empty() {
        eprintln!("mDNS: LAN IPv4 не найден, адрес появится, когда сеть поднимется ({fullname})");
    } else {
        let list: Vec<String> = addrs.iter().map(|a| a.to_string()).collect();
        eprintln!(
            "mDNS: {fullname} на порту {port}, адреса {}",
            list.join(", ")
        );
    }
    *slot = Some(Advertiser {
        daemon,
        fullname,
        port,
        computer_name: computer_name.to_string(),
    });
}

/// Перевыпуск сертификата: новый `fp` в TXT. Запись с тем же именем заменяется на месте.
/// Без запущенного анонса — ничего не делает.
pub fn republish(fingerprint: &str) {
    let mut slot = ADVERTISER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(adv) = slot.as_mut() else {
        return;
    };
    let mut info = match build_info(fingerprint, adv.port, &adv.computer_name, &lan_addrs()) {
        Ok(info) => info,
        Err(e) => {
            eprintln!("mDNS: перевыпуск не удался — {e:#}");
            return;
        }
    };
    // имя уже подтверждено при старте. Снова пробировать его нельзя: демон увидит собственную
    // прежнюю запись и переименует экземпляр в «Moh-<имя> (2)». Без пробы TXT уходит сразу,
    // с cache-flush, и заменяет старый
    info.set_requires_probe(false);
    if let Err(e) = adv.daemon.register(info) {
        eprintln!("mDNS: повторная регистрация не прошла — {e}");
    }
}

/// Остановка при выходе: снимаем запись (goodbye-пакет) и гасим демон. Ожидание ограничено
/// `STOP_WAIT` на каждый шаг. Повторный вызов ничего не делает.
pub fn shutdown() {
    let taken = ADVERTISER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(adv) = taken else {
        return;
    };
    if let Ok(rx) = adv.daemon.unregister(&adv.fullname) {
        let _ = rx.recv_timeout(STOP_WAIT);
    }
    if let Ok(rx) = adv.daemon.shutdown() {
        let _ = rx.recv_timeout(STOP_WAIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn txt_has_exactly_fp_name_v_in_order() {
        let txt = txt_properties(&"ab".repeat(32), "DESKTOP-ABC");
        let keys: Vec<&str> = txt.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["fp", "name", "v"]);
        assert_eq!(txt[1].1, "DESKTOP-ABC");
        assert_eq!(txt[2].1, "1");
    }

    #[test]
    fn fp_in_txt_equals_tls_fingerprint() {
        let dir = tls::test_scratch_dir("mdns-fp");
        let ident = tls::regenerate(&dir).unwrap();
        let txt = txt_properties(&ident.fingerprint, "DESKTOP-ABC");
        assert_eq!(txt[0].1, ident.fingerprint);
        assert_eq!(txt[0].1, tls::fingerprint_of_pem(&ident.cert_pem).unwrap());
        // и в записи, которую получит демон, а не только в промежуточном списке
        let info = build_info(&ident.fingerprint, 8787, "DESKTOP-ABC", &[]).unwrap();
        assert_eq!(
            info.get_property_val_str("fp"),
            Some(ident.fingerprint.as_str())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instance_name_is_dns_safe() {
        let long = "x".repeat(200);
        let inputs = [
            "DESKTOP-ABC",
            "my pc.local",
            "ПК Офис",
            "..--",
            "",
            "a\\b\"c",
            long.as_str(),
        ];
        for raw in inputs {
            let name = instance_name(raw);
            assert!(
                !name.is_empty() && name.len() <= LABEL_MAX,
                "{raw:?} -> {name:?}"
            );
            assert!(
                name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                "{raw:?} -> {name:?}"
            );
            assert!(!name.starts_with('-') && !name.ends_with('-'), "{name:?}");
            assert!(name.starts_with("Moh-"), "{name:?}");
        }
        assert_eq!(instance_name("DESKTOP-ABC"), "Moh-DESKTOP-ABC");
        assert_eq!(instance_name("my pc.local"), "Moh-my-pc-local");
        assert_eq!(instance_name("ПК Офис"), "Moh-PC");
    }

    #[test]
    fn txt_values_fit_255_bytes() {
        // кириллица: два байта на символ, значение заведомо длиннее предела
        let long = "я".repeat(300);
        let fp = "f".repeat(64);
        let txt = txt_properties(&fp, &long);
        for (k, v) in &txt {
            assert!(k.len() + 1 + v.len() <= 255, "{k} слишком длинный");
        }
        let name = txt[1].1.as_str();
        assert!(name.len() <= NAME_VALUE_MAX);
        assert!(long.starts_with(name), "обрезка не по символу");
        // демон отклоняет запись с ключом длиннее 255 байт — здесь она должна собраться
        let info = build_info(&fp, 8787, &long, &[ip("192.168.1.10")]).expect("запись собирается");
        assert_eq!(info.get_property_val_str("name"), Some(name));
        assert_eq!(info.get_property_val_str("fp"), Some(fp.as_str()));
    }

    #[test]
    fn service_info_has_type_port_and_txt() {
        let info = build_info("ab12", 8787, "DESKTOP-ABC", &[ip("192.168.1.10")]).unwrap();
        assert_eq!(info.get_type(), SERVICE_TYPE);
        assert_eq!(info.get_port(), 8787);
        assert_eq!(info.get_fullname(), "Moh-DESKTOP-ABC._moh._tcp.local.");
        assert_eq!(info.get_property_val_str("fp"), Some("ab12"));
        assert_eq!(info.get_property_val_str("name"), Some("DESKTOP-ABC"));
        assert_eq!(info.get_property_val_str("v"), Some("1"));
        assert!(info.is_addr_auto());
    }

    #[test]
    fn lan_filter_skips_loopback_link_local_and_ipv6() {
        assert!(is_lan_v4(ip("192.168.1.5")));
        assert!(is_lan_v4(ip("10.0.0.7")));
        assert!(!is_lan_v4(ip("127.0.0.1")));
        assert!(!is_lan_v4(ip("169.254.10.20")));
        assert!(!is_lan_v4(ip("0.0.0.0")));
        assert!(!is_lan_v4(ip("fe80::1")));
    }

    /// Живой прогон: публикует запись и ищет её тем же крейтом (нужна multicast-петля на хосте).
    /// Запуск: `cargo test mdns::tests::live_publish_and_browse -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_publish_and_browse() {
        use mdns_sd::{ResolvedService, ServiceEvent};
        use std::time::Instant;

        // ждёт запись нашего экземпляра с заданным fp (до 10 с)
        fn wait_fp(rx: &mdns_sd::Receiver<ServiceEvent>, fp: &str) -> Option<ResolvedService> {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if let Ok(ServiceEvent::ServiceResolved(info)) =
                    rx.recv_timeout(Duration::from_millis(500))
                {
                    if info.get_fullname().starts_with("Moh-PC-LIVE-TEST.")
                        && info.get_property_val_str("fp") == Some(fp)
                    {
                        return Some(*info);
                    }
                }
            }
            None
        }

        let fp1 = "cd".repeat(32);
        let fp2 = "ef".repeat(32);
        start(&fp1, 8787, "PC-LIVE-TEST");
        let browser = ServiceDaemon::new().expect("демон браузера");
        let rx = browser.browse(SERVICE_TYPE).expect("browse");
        let first = wait_fp(&rx, &fp1);
        // перевыпуск сертификата: в эфире должен смениться TXT fp
        republish(&fp2);
        let second = wait_fp(&rx, &fp2);
        shutdown();
        // после shutdown браузер должен получить goodbye: ServiceRemoved для нашего экземпляра
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut removed = false;
        while Instant::now() < deadline && !removed {
            if let Ok(ServiceEvent::ServiceRemoved(_, full)) =
                rx.recv_timeout(Duration::from_millis(300))
            {
                removed = full.starts_with("Moh-PC-LIVE-TEST.");
            }
        }
        assert!(removed, "goodbye после shutdown не пришёл за 5 с");

        let info = first.expect("запись с первым fp не найдена за 10 с");
        assert_eq!(info.get_property_val_str("name"), Some("PC-LIVE-TEST"));
        assert_eq!(info.get_property_val_str("v"), Some("1"));
        assert_eq!(info.get_port(), 8787);
        assert!(info
            .get_addresses_v4()
            .iter()
            .all(|a| is_lan_v4(IpAddr::V4(*a))));
        assert!(second.is_some(), "после перевыпуска fp в TXT не обновился");
        let _ = browser.shutdown();
    }
}
