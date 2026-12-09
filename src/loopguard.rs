//! Защита от зацикливания. Лимит раундов — это потолок затрат, а не защита:
//! он обрывает ход, даже когда модель работает. Здесь ловится именно топтание
//! на месте — один и тот же вызов с тем же результатом, или повторяющийся блок
//! из 1–3 вызовов.
//!
//! Подпись вызова: имя + канонические аргументы + вывод. Если вывод изменился
//! (файл поменялся, команда дала другой ответ) — это работа, а не цикл.

use serde_json::{Map, Value};

/// самый длинный цикл, который распознаём
const MAX_CYCLE: usize = 3;

/// сколько повторов блока вызовов считается циклом
pub const DEFAULT_LOOP_REPEATS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    First,
    /// блок вызовов повторился `n` раз — предупреждение, вызов исполняем
    Repeat(usize),
    /// блок повторился `loop_at` раз — это цикл, ход останавливается
    Loop,
}

#[derive(Debug, Clone)]
pub struct LoopGuard {
    calls: Vec<u64>,
    loop_at: usize,
    warn_at: usize,
}

impl Default for LoopGuard {
    fn default() -> Self {
        Self::new(DEFAULT_LOOP_REPEATS)
    }
}

impl LoopGuard {
    /// `loop_at` — настройка «сколько повторов — цикл». Предупреждаем со второго
    /// повтора, чтобы модель успела свернуть сама; при пороге 2 предупреждать негде.
    pub fn new(loop_at: usize) -> Self {
        let loop_at = loop_at.max(2);
        Self {
            calls: Vec::new(),
            loop_at,
            warn_at: if loop_at > 2 { 2 } else { 0 },
        }
    }

    pub fn loop_at(&self) -> usize {
        self.loop_at
    }

    /// Записывает выполненный вызов и говорит, похож ли он на цикл.
    pub fn see(&mut self, name: &str, args: &Value, output: &str) -> Verdict {
        self.calls
            .push(signature(name, &canonical(args).to_string(), output));
        while self.calls.len() > MAX_CYCLE * self.loop_at {
            self.calls.remove(0);
        }

        for c in 1..=MAX_CYCLE {
            let n = self.calls.len();
            if n < c {
                continue;
            }
            let block = &self.calls[n - c..n];
            let mut repeats = 1usize;
            let mut i = n - c;
            while i >= c && &self.calls[i - c..i] == block {
                repeats += 1;
                i -= c;
            }
            if repeats >= self.loop_at {
                return Verdict::Loop;
            }
            if self.warn_at > 0 && repeats >= self.warn_at {
                return Verdict::Repeat(repeats);
            }
        }
        Verdict::First
    }

    /// сколько вызовов разглядел (для строки остановки)
    pub fn seen(&self) -> usize {
        self.calls.len()
    }
}

/// аргументы приводим к порядку ключей: тот же вызов с переставленными ключами
/// остаётся тем же вызовом
fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), canonical(&map[k]));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// FNV-1a — детерминированная подпись, чтобы тесты были предсказуемы
fn signature(name: &str, args: &str, output: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for bytes in [name.as_bytes(), args.as_bytes(), output.as_bytes()] {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seen(g: &mut LoopGuard, name: &str, args: Value, out: &str) -> Verdict {
        g.see(name, &args, out)
    }

    #[test]
    fn different_calls_are_not_a_loop() {
        let mut g = LoopGuard::default();
        assert_eq!(
            seen(&mut g, "read_file", json!({"path": "a.rs"}), "1"),
            Verdict::First
        );
        assert_eq!(
            seen(&mut g, "read_file", json!({"path": "b.rs"}), "2"),
            Verdict::First
        );
        assert_eq!(
            seen(&mut g, "grep", json!({"pattern": "x"}), "3"),
            Verdict::First
        );
    }

    #[test]
    fn same_call_warns_then_loops() {
        let mut g = LoopGuard::default();
        let args = json!({"path": "src/main.rs"});
        assert_eq!(
            seen(&mut g, "read_file", args.clone(), "same"),
            Verdict::First
        );
        assert_eq!(
            seen(&mut g, "read_file", args.clone(), "same"),
            Verdict::Repeat(2)
        );
        assert_eq!(
            seen(&mut g, "read_file", args.clone(), "same"),
            Verdict::Loop
        );
    }

    #[test]
    fn same_call_with_different_output_is_work_not_loop() {
        let mut g = LoopGuard::default();
        let args = json!({"path": "a.rs"});
        for out in ["first", "second", "third", "fourth"] {
            assert_eq!(seen(&mut g, "read_file", args.clone(), out), Verdict::First);
        }
    }

    #[test]
    fn two_call_cycle_warns_on_second_block_and_loops_on_third() {
        let mut g = LoopGuard::new(3);
        let a = json!({"command": "build"});
        let b = json!({"path": "src/app.rs"});
        let mut v = Vec::new();
        for _ in 0..3 {
            v.push(seen(&mut g, "bash", a.clone(), "ok"));
            v.push(seen(&mut g, "read_file", b.clone(), "same"));
        }
        assert_eq!(
            v,
            vec![
                Verdict::First,
                Verdict::First,
                Verdict::First,
                Verdict::Repeat(2),
                Verdict::Repeat(2),
                Verdict::Loop
            ]
        );
    }

    #[test]
    fn three_call_cycle_is_caught() {
        let mut g = LoopGuard::new(3);
        let args = [json!({"p": 1}), json!({"p": 2}), json!({"p": 3})];
        let mut saw_warn = false;
        let mut last = Verdict::First;
        for _ in 0..3 {
            for a in &args {
                last = seen(&mut g, "grep", a.clone(), "same");
                if matches!(last, Verdict::Repeat(_)) {
                    saw_warn = true;
                }
            }
        }
        assert!(saw_warn, "предупреждение до остановки");
        assert_eq!(last, Verdict::Loop, "три блока — цикл");
    }

    #[test]
    fn threshold_is_configurable() {
        let args = json!({"path": "a.rs"});
        // порог 2: второе одинаковое обращение — уже цикл, предупреждать негде
        let mut g = LoopGuard::new(2);
        assert_eq!(
            seen(&mut g, "read_file", args.clone(), "same"),
            Verdict::First
        );
        assert_eq!(
            seen(&mut g, "read_file", args.clone(), "same"),
            Verdict::Loop
        );

        // порог 5: предупреждаем с второго повтора, останавливаем на пятом
        let mut g5 = LoopGuard::new(5);
        for i in 1..=5 {
            let want = match i {
                1 => Verdict::First,
                5 => Verdict::Loop,
                n => Verdict::Repeat(n),
            };
            assert_eq!(
                seen(&mut g5, "read_file", args.clone(), "same"),
                want,
                "повтор {i}"
            );
        }
    }

    #[test]
    fn key_order_does_not_change_the_call() {
        let mut g = LoopGuard::default();
        assert_eq!(
            seen(
                &mut g,
                "write_file",
                json!({"path": "a.rs", "content": "x"}),
                "ok"
            ),
            Verdict::First
        );
        assert_eq!(
            seen(
                &mut g,
                "write_file",
                json!({"content": "x", "path": "a.rs"}),
                "ok"
            ),
            Verdict::Repeat(2)
        );
    }

    #[test]
    fn repeated_errors_are_a_loop_too() {
        let mut g = LoopGuard::default();
        let args = json!({"pattern": "nope"});
        assert_eq!(
            seen(&mut g, "grep", args.clone(), "ERROR: no matches"),
            Verdict::First
        );
        assert_eq!(
            seen(&mut g, "grep", args.clone(), "ERROR: no matches"),
            Verdict::Repeat(2)
        );
        assert_eq!(
            seen(&mut g, "grep", args.clone(), "ERROR: no matches"),
            Verdict::Loop
        );
    }
}
