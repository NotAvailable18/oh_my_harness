//! Маскировка секретов (этап 2, `GPT_Audit/11_security_foundation.md`).
//!
//! Единая эвристика `redact` для трёх точек: session.jsonl (аргументы и результаты),
//! eprintln-логи и представление секретов в UI (`mcp_list`, `list_mcp`).
//!
//! Правило: модель не видит значения секретов. Значения ключевых слов
//! (`token|key|secret|password|api_key|authorization`) в формах `KEY=*** `--key ***`,
//! `key: *** `Bearer …` заменяются на `***N симв.`; настоящие значения передаются
//! только в момент использования (spawn процесса с env), в историю не попадают.
//!
//! Эвристика намеренно консервативна: ключ считается секретным, если любая его часть,
//! отделённая `_`/`-`/`.`/пробелом, совпадает с секретным словом (регистронезависимо).
//! Ложные срабатывания допустимы (лучше замаскировать лишнее, чем утечь).

use serde_json::{Map, Value};

/// Секретные слова в именах ключей.
const SECRET_WORDS: [&str; 14] = [
    "token",
    "tokens",
    "key",
    "keys",
    "secret",
    "secrets",
    "password",
    "passwd",
    "pwd",
    "apikey",
    "authorization",
    "auth",
    "credential",
    "credentials",
];

fn secret_word_hit(word: &str) -> bool {
    SECRET_WORDS.contains(&word)
}

/// Ключ (имя переменной окружения, поле JSON, CLI-флаг) считается секретным, если
/// хотя бы одна часть имени совпадает с секретным словом.
pub fn is_secret_key(key: &str) -> bool {
    key.split(['_', '-', '.', ' '])
        .any(|p| secret_word_hit(&p.trim().to_ascii_lowercase()))
}

fn mask(n: usize) -> String {
    format!("***{n} симв.")
}

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Разделитель значения: конец «семантического» токена.
fn is_value_delim(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '&' | '|' | ')' | ']' | '}')
}

/// Попытка сматчить «секретное присваивание», начинающееся на позиции `i`.
/// Возвращает (заменяющая подстрока = исходный span + маска, конец span) или None.
fn try_secret(chars: &[char], i: usize) -> Option<(String, usize)> {
    // Имя должно начинаться на границе токена: иначе в «monkey» сматчится
    // внутреннее «key» (ложное срабатывание на любом слове с секретным суффиксом).
    if i > 0 && is_key_char(chars[i - 1]) {
        return None;
    }
    // --- CLI-флаг: --key *** / --key ***
    let mut j = i;
    let flag = chars.get(j) == Some(&'-') && chars.get(j + 1) == Some(&'-');
    if flag {
        j += 2;
    }
    // --- голое имя (допустима кавычка вокруг имени: "TOKEN"=***
    let mut quoted = false;
    if chars.get(j) == Some(&'"') {
        quoted = true;
        j += 1;
    }
    let ks = j;
    while chars.get(j).is_some() && is_key_char(chars[j]) {
        j += 1;
    }
    if j == ks {
        return None;
    }
    let key: String = chars[ks..j].iter().collect();
    let lower = key.to_ascii_lowercase();
    let bearer = lower == "bearer";
    if !bearer && !secret_word_hit_in_key(&lower) {
        return None;
    }
    // закрывающая кавычка имени (если открывали)
    let mut after = j;
    if quoted && chars.get(after) == Some(&'"') {
        after += 1;
    }

    // --- разделитель '=' или ':' (допускаются пробелы до разделителя)
    let mut k = after;
    while chars.get(k) == Some(&' ') {
        k += 1;
    }
    let sep = match chars.get(k) {
        Some('=') | Some(':') => Some((chars[k], k + 1)),
        _ => None,
    };

    if let Some((sep_ch, mut vstart)) = sep {
        // пробелы после разделителя
        while chars.get(vstart) == Some(&' ') {
            vstart += 1;
        }
        if vstart >= chars.len() {
            return None; // `TOKEN=` в конце — маскировать нечего
        }
        let mut vend = vstart;
        let quote = match chars[vstart] {
            '"' | '\'' => Some(chars[vstart]),
            _ => None,
        };
        if let Some(q) = quote {
            // значение в кавычках: до закрывающей кавычки включительно
            vend += 1;
            while vend < chars.len() && chars[vend] != q {
                vend += 1;
            }
            if vend < chars.len() {
                vend += 1;
            }
        } else if sep_ch == ':' {
            // `key: ***` — значение до конца строки (заголовки, YAML)
            while vend < chars.len() && chars[vend] != '\n' && chars[vend] != '\r' {
                vend += 1;
            }
            while vend > vstart && chars[vend - 1].is_whitespace() {
                vend -= 1;
            }
        } else {
            // `KEY=***` / `--key=***` — значение до разделителя
            while vend < chars.len() && !is_value_delim(chars[vend]) {
                vend += 1;
            }
        }
        if vend == vstart {
            return None; // пустое значение — не трогаем
        }
        let n = if quote.is_some() {
            // длина без enclosing-кавычек
            vend - vstart - 2
        } else {
            vend - vstart
        };
        // префикс (имя + разделитель) остаётся, значение ЗАМЕНЯЕТСЯ маской
        let prefix: String = chars[i..vstart].iter().collect();
        return Some((format!("{prefix}{}", mask(n)), vend));
    }

    // --- без разделителя: только `--token ***` (CLI-флаг) и `Bearer …`.
    // Голое секретное слово без разделителя («the key to success») не трогаем.
    if !flag && !bearer {
        return None;
    }
    let mut vstart = after;
    while chars.get(vstart) == Some(&' ') {
        vstart += 1;
    }
    if vstart >= chars.len() {
        return None;
    }
    // следующий токен, начинающийся с '-', — это флаг, а не значение
    if chars[vstart] == '-' {
        return None;
    }
    let mut vend = vstart;
    while vend < chars.len() && !is_value_delim(chars[vend]) {
        vend += 1;
    }
    let n = vend - vstart;
    // `Bearer of the sign` не маскируем: короткий токен — скорее всего обычный текст
    if !bearer && n < 1 {
        return None;
    }
    if bearer && n < 8 {
        return None;
    }
    // префикс (имя флага / `Bearer `) остаётся, значение ЗАМЕНЯЕТСЯ маской
    let prefix: String = chars[i..vstart].iter().collect();
    Some((format!("{prefix}{}", mask(n)), vend))
}

fn secret_word_hit_in_key(lower: &str) -> bool {
    lower
        .split(['_', '-', '.', ' '])
        .any(|p| secret_word_hit(p.trim()))
}

/// Маскировать значения секретных ключей в строке: `KEY=*** `--key ***`,
/// `key: *** `Bearer …`. Всё остальное — без изменений.
pub fn redact(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        match try_secret(&chars, i) {
            Some((replacement, end)) => {
                out.push_str(&replacement);
                i = end;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

/// Рекурсивная маскировка JSON: строковые листья проходят `redact`, у полей с
/// секретным именем значение целиком заменяется маской (с исходной длиной).
pub fn redact_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(redact(s)),
        Value::Array(a) => Value::Array(a.iter().map(redact_value).collect()),
        Value::Object(m) => {
            let mut out = Map::with_capacity(m.len());
            for (k, val) in m {
                if is_secret_key(k) {
                    let n = match val {
                        Value::String(s) => s.chars().count(),
                        other => serde_json::to_string(other)
                            .map(|s| s.chars().count())
                            .unwrap_or(0),
                    };
                    out.insert(k.clone(), Value::String(mask(n)));
                } else {
                    out.insert(k.clone(), redact_value(val));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Маскировать CLI-аргументы: каждое значение отдельно и пары `--secret-флаг ***`,
/// где значение лежит в следующем элементе массива (argv MCP-сервера).
pub fn redact_args(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = args.iter().map(|a| redact(a)).collect();
    for (i, arg) in args.iter().enumerate() {
        let a = arg.trim_start_matches('-');
        if arg.starts_with('-') && is_secret_key(a) {
            if let Some(next) = out.get_mut(i + 1) {
                let n = next.chars().count();
                if n > 0 && !next.starts_with('-') && !next.starts_with("***") {
                    *next = mask(n);
                }
            }
        }
    }
    out
}

/// Маскировать значения в записях вида `ИМЯ=значение` (env MCP-серверов:
/// `mcp_list` для модели и `list_mcp` для UI). Имена остаются видимыми.
pub fn mask_env(env: &[String]) -> Vec<String> {
    env.iter()
        .map(|e| match e.split_once('=') {
            Some((k, v)) if is_secret_key(k) && !v.is_empty() => {
                format!("{k}={}", mask(v.chars().count()))
            }
            _ => e.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn env_style_assignment_is_masked() {
        let r = redact("TOKEN=supersecret123");
        assert!(r.contains("TOKEN=***"), "{r}");
        assert!(!r.contains("supersecret123"), "{r}");
        // имя и длина сохранены для диагностики («supersecret123» — 14 симв.)
        assert!(r.contains("14 симв."), "{r}");
    }

    #[test]
    fn compound_secret_names_are_masked() {
        let r = redact("GITHUB_TOKEN=abc123gh PATH=/usr/bin");
        assert!(r.contains("GITHUB_TOKEN=***"), "{r}");
        assert!(!r.contains("abc123gh"), "{r}");
        // не-секретный ключ не трогаем
        assert!(r.contains("PATH=/usr/bin"), "{r}");
    }

    #[test]
    fn cli_flag_forms_are_masked() {
        let r = redact("gh api --token abc123 repo");
        assert!(r.contains("--token ***"), "{r}");
        assert!(!r.contains("abc123"), "{r}");
        let r2 = redact("curl --api_key=***");
        assert!(r2.contains("--api_key=***"), "{r2}");
        assert!(!r2.contains("xyz789"), "{r2}");
    }

    #[test]
    fn header_and_bearer_forms_are_masked() {
        let r = redact("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9");
        assert!(!r.contains("eyJhbGciOiJIUzI1NiJ9"), "{r}");
        let r2 = redact("Bearer abcdefghijklmnop");
        assert!(r2.contains("***"), "{r2}");
        assert!(!r2.contains("abcdefghijklmnop"), "{r2}");
    }

    #[test]
    fn quoted_values_are_masked() {
        let r = redact("TOKEN=\"abc def\"");
        assert!(!r.contains("abc def"), "{r}");
        assert!(r.contains("TOKEN=***7 симв."), "{r}");
    }

    #[test]
    fn ordinary_text_is_not_touched() {
        for s in [
            "ключ: значение",
            "tokenize the words",
            "monkey=1",
            "the key to success",
            "key",
            "TOKEN=",
            "--token --verbose",
            "Bearer of the sign",
        ] {
            assert_eq!(redact(s), s, "ложное срабатывание: {s}");
        }
    }

    #[test]
    fn json_secret_fields_are_masked_by_key() {
        let v = redact_value(&json!({"apiKey": "xyz", "name": "demo", "n": 5}));
        assert_eq!(v["apiKey"], json!("***3 симв."));
        assert_eq!(v["name"], json!("demo"));
        assert_eq!(v["n"], json!(5));
    }

    #[test]
    fn json_strings_and_arrays_are_redacted_in_place() {
        // форма mcp_add_server: env как массив строк, command со флагом
        let v = redact_value(&json!({
            "command": "gh api --token abc123 repo",
            "env": ["TOKEN=supersecret123", "NODE_ENV=prod"]
        }));
        let s = serde_json::to_string(&v).unwrap();
        assert!(!s.contains("supersecret123"), "{s}");
        assert!(!s.contains("abc123"), "{s}");
        assert!(s.contains("TOKEN=***14 симв."), "{s}");
        // не-секретное значение env не тронуто
        assert!(s.contains("NODE_ENV=prod"), "{s}");
    }

    #[test]
    fn mask_env_keeps_names_and_masks_values() {
        let masked = mask_env(&[
            "TOKEN=123".to_string(),
            "PATH=/usr/bin".to_string(),
            "GITHUB_TOKEN=***".to_string(),
            "MALFORMED".to_string(),
        ]);
        assert_eq!(masked[0], "TOKEN=***3 симв.");
        assert_eq!(masked[1], "PATH=/usr/bin");
        assert_eq!(masked[2], "GITHUB_TOKEN=***3 симв.");
        assert_eq!(masked[3], "MALFORMED");
    }

    #[test]
    fn redact_args_masks_flag_value_pairs() {
        let args = vec![
            "--token".to_string(),
            "supersecret123".to_string(),
            "repo".to_string(),
            "--verbose".to_string(),
        ];
        let out = redact_args(&args);
        assert_eq!(out[0], "--token");
        assert_eq!(out[1], "***14 симв.");
        assert_eq!(out[2], "repo");
        assert_eq!(out[3], "--verbose");
    }

    #[test]
    fn is_secret_key_detects_compound_names() {
        assert!(is_secret_key("GITHUB_TOKEN"));
        assert!(is_secret_key("api-key"));
        assert!(is_secret_key("MY.PASSWORD"));
        assert!(is_secret_key("Authorization"));
        assert!(is_secret_key("aws_secret_access_key"));
        assert!(!is_secret_key("PATH"));
        assert!(!is_secret_key("NODE_ENV"));
        assert!(!is_secret_key("monkey"));
    }
}
