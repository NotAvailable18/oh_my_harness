use crate::agent::StreamEvent;
use crate::metrics::TurnStats;

/// What the renderer is currently printing, so section switches stay clean.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Section {
    None,
    Reasoning,
    Answer,
}

const DIM: &str = "\x1b[2m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const RESET: &str = "\x1b[0m";

/// Turn the streaming events into terminal text. Colour is optional (auto-detected,
/// togglable with /pretty); with colour off the layout markers still carry meaning.
pub struct Renderer {
    color: bool,
    show_reasoning: bool,
    section: Section,
    line_open: bool,
    reasoning_open: bool,
    at_gutter_start: bool,
}

impl Renderer {
    pub fn new(color: bool, show_reasoning: bool) -> Self {
        Self {
            color,
            show_reasoning,
            section: Section::None,
            line_open: false,
            reasoning_open: false,
            at_gutter_start: true,
        }
    }

    pub fn show_reasoning(&self) -> bool {
        self.show_reasoning
    }

    pub fn color_enabled(&self) -> bool {
        self.color
    }

    pub fn toggle_reasoning(&mut self) -> bool {
        self.show_reasoning = !self.show_reasoning;
        self.show_reasoning
    }

    pub fn toggle_color(&mut self) -> bool {
        self.color = !self.color;
        self.color
    }

    /// Text to print for this event (possibly empty — hidden reasoning, no tokens).
    pub fn text(&mut self, ev: StreamEvent<'_>) -> String {
        let mut out = String::new();
        match ev {
            StreamEvent::RoundStart {
                round,
                max_rounds,
                last,
            } => {
                out.push_str(&self.close_line());
                self.section = Section::None;
                let head = if last {
                    format!("── финальный раунд {round} (без инструментов) ──\n")
                } else {
                    format!("── раунд {round} из {max_rounds} ──\n")
                };
                out.push_str(&self.paint(&head, DIM));
            }
            StreamEvent::RoundEnd { round, stats } => {
                out.push_str(&self.close_line());
                out.push_str(&self.paint(
                    &format!(
                        "│ раунд {}: ход · {} раунд. · {} ток. в / {} из · контекст {}\n",
                        round,
                        stats.rounds,
                        stats.prompt_tokens,
                        stats.completion_tokens,
                        stats.context_tokens
                    ),
                    DIM,
                ));
            }
            StreamEvent::Reasoning(s) => {
                if !self.show_reasoning {
                    return String::new();
                }
                if !self.reasoning_open {
                    out.push_str(&self.close_line());
                    out.push_str(&self.paint("◆ раздумье\n", DIM));
                    self.reasoning_open = true;
                    self.section = Section::Reasoning;
                    self.at_gutter_start = true;
                }
                let mut first = true;
                for piece in s.split('\n') {
                    if !first {
                        out.push('\n');
                        self.at_gutter_start = true;
                    }
                    first = false;
                    if piece.is_empty() {
                        continue;
                    }
                    if self.at_gutter_start {
                        out.push_str(&self.paint("│ ", DIM));
                        self.at_gutter_start = false;
                    }
                    out.push_str(&self.paint(piece, DIM));
                }
                self.line_open = !s.ends_with('\n');
            }
            StreamEvent::ReasoningEnd { chars, ms } => {
                if !self.show_reasoning {
                    self.reasoning_open = false;
                    self.section = Section::None;
                    return String::new();
                }
                out.push_str(&self.close_line());
                self.reasoning_open = false;
                self.section = Section::None;
                let summary = if ms > 0 {
                    format!(
                        "◇ раздумье · {} симв. · ≈{}\n",
                        fmt_chars(chars),
                        fmt_ms(ms)
                    )
                } else {
                    format!("◇ раздумье · {} симв.\n", fmt_chars(chars))
                };
                out.push_str(&self.paint(&summary, DIM));
            }
            StreamEvent::Delta(s) => {
                if s.is_empty() {
                    return String::new();
                }
                if self.section != Section::Answer {
                    out.push_str(&self.close_line());
                    self.reasoning_open = false;
                    out.push_str(&self.paint("▸ ", CYAN));
                    self.section = Section::Answer;
                }
                out.push_str(s);
                self.line_open = !s.ends_with('\n');
            }
            StreamEvent::ToolStart { name, arguments } => {
                out.push_str(&self.close_line());
                self.reasoning_open = false;
                self.section = Section::None;
                out.push_str(&self.paint("┌─ 🔧 ", CYAN));
                out.push_str(&self.paint(name, CYAN));
                let args = one_line(arguments, 150);
                if !args.is_empty() {
                    out.push_str(&self.paint(&format!(" · {args}"), DIM));
                }
                out.push('\n');
            }
            StreamEvent::ToolEnd {
                name,
                ok,
                ms,
                output,
            } => {
                let mark = if ok { "✓" } else { "✗" };
                let tone = if ok { GREEN } else { RED };
                out.push_str(&self.paint(&format!("└─ {mark} {name} · "), tone));
                out.push_str(&self.paint(
                    &format!("{} · {}\n", fmt_ms(ms), fmt_bytes(output.len())),
                    DIM,
                ));
                let p = preview_block(output, 6, 160);
                for line in &p.lines {
                    out.push_str(&self.paint("   │ ", DIM));
                    out.push_str(&self.paint(line, DIM));
                    out.push('\n');
                }
                if p.hidden_lines > 0 {
                    out.push_str(
                        &self.paint(&format!("   └ … ещё {} строк\n", p.hidden_lines), DIM),
                    );
                }
            }
            StreamEvent::Notice(s) => {
                out.push_str(&self.close_line());
                out.push_str(&self.paint(&format!("⚠ {s}\n"), YELLOW));
            }
            StreamEvent::Question { .. } => {
                // в REPL сам вопрос и варианты печатает ask::await_answer — там же читается stdin
                out.push_str(&self.close_line());
            }
            StreamEvent::Approval { tool, reason, .. } => {
                // карточку с точными аргументами рисует GUI; в REPL подтверждение
                // печатает и читает stdin approval::confirm_stdin
                out.push_str(&self.close_line());
                out.push_str(&self.paint(&format!("? подтверждение: {tool} ({reason})\n"), YELLOW));
            }
            StreamEvent::CompactStart { messages } => {
                out.push_str(&self.close_line());
                out.push_str(&self.paint(
                    &format!("› сжимаю контекст: {} сообщений…\n", messages),
                    CYAN,
                ));
            }
            StreamEvent::CompactEnd {
                messages,
                freed_tokens,
                summary_tokens,
                ms,
            } => {
                out.push_str(&self.close_line());
                out.push_str(&self.paint(
                    &format!(
                        "✓ контекст сжат: {} сообщений → конспект ~{} ток., освобождено ~{} ток. · {:.1} с\n",
                        messages,
                        summary_tokens,
                        freed_tokens.saturating_sub(summary_tokens),
                        ms as f64 / 1000.0
                    ),
                    GREEN,
                ));
            }
            StreamEvent::TurnEnd { stats } => {
                out.push_str(&self.close_line());
                out.push_str(&metrics_block(stats));
            }
            StreamEvent::AgentMedia { .. } => {
                // REPL: медиа уже видно в выводе attach_file; GUI рисует вложение
                // под ответом по этому событию — в терминале дублировать нечего
            }
        }
        out
    }

    /// End-of-turn: make sure the prompt starts on a fresh line.
    pub fn finalize(&mut self) -> String {
        let out = self.close_line();
        self.reasoning_open = false;
        self.section = Section::None;
        out
    }

    /// Newline if the last chunk left a line dangling.
    fn close_line(&mut self) -> String {
        if self.line_open {
            self.line_open = false;
            return String::from("\n");
        }
        String::new()
    }

    fn paint(&self, s: &str, code: &str) -> String {
        if !self.color || s.is_empty() {
            return s.to_string();
        }
        format!("{code}{s}{RESET}")
    }
}

/// Terminal supports ANSI colour: a TTY, no NO_COLOR, and (on Windows) a VT-capable host.
pub fn color_supported() -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if !std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        return false;
    }
    if cfg!(windows) {
        [
            "WT_SESSION",
            "TERM_PROGRAM",
            "TERM",
            "ConEmuANSI",
            "TERMINAL_EMULATOR",
        ]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    } else {
        true
    }
}

fn group_thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

pub fn fmt_chars(n: usize) -> String {
    group_thousands(n)
}

pub fn fmt_bytes(n: usize) -> String {
    if n < 1024 {
        format!("{n} Б")
    } else if n < 1024 * 1024 {
        format!("{:.1} КБ", n as f64 / 1024.0)
    } else {
        format!("{:.1} МБ", n as f64 / (1024.0 * 1024.0))
    }
}

pub fn fmt_ms(ms: u128) -> String {
    if ms < 1000 {
        format!("{ms} мс")
    } else {
        format!("{:.1} с", ms as f64 / 1000.0)
    }
}

/// Tokens per second, or a dash when the phase was unmeasurable.
pub fn fmt_rate(tok_per_sec: f64) -> String {
    if tok_per_sec <= 0.0 {
        "—".to_string()
    } else {
        format!("{:.1} ток/с", tok_per_sec)
    }
}

/// The turn accounting block: time per phase, tokens, speeds.
pub fn metrics_block(s: &TurnStats) -> String {
    let server = if s.provider_tok_per_sec > 0.0 {
        let mut line = format!(" · сервер {}", fmt_rate(s.provider_tok_per_sec));
        if s.provider_prompt_tok_per_sec > 0.0 {
            line.push_str(&format!(
                " (промпт {})",
                fmt_rate(s.provider_prompt_tok_per_sec)
            ));
        }
        line
    } else {
        String::new()
    };
    let errors = if s.tool_errors > 0 {
        format!(" · {} ошиб.", s.tool_errors)
    } else {
        String::new()
    };
    format!(
        "╭ ход · {} раунд. · {}\n\
         │ раздумье {:>7} · {:>5} ток. · {}\n\
         │ ответ    {:>7} · {:>5} ток. · {}{}\n\
         │ тулы     {:>7} · {} вызов.{}\n\
         │ токены   {} в / {} из · первый симв. {}\n\
         ╰──────────\n",
        s.rounds,
        fmt_ms(s.total_ms),
        fmt_ms(s.reasoning_ms),
        fmt_chars(s.reasoning_tokens),
        fmt_rate(s.reasoning_tok_per_sec()),
        fmt_ms(s.answer_ms),
        fmt_chars(s.answer_tokens()),
        fmt_rate(s.answer_tok_per_sec()),
        server,
        fmt_ms(s.tools_ms),
        s.tool_calls,
        errors,
        fmt_chars(s.prompt_tokens),
        fmt_chars(s.completion_tokens),
        fmt_ms(s.ttft_ms),
    )
}

/// Collapse a tool argument blob onto one line, cut at `max` chars.
pub fn one_line(s: &str, max: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = flat.trim();
    if flat.chars().count() <= max {
        flat.to_string()
    } else {
        let head: String = flat.chars().take(max).collect();
        format!("{head}…")
    }
}

pub struct Preview {
    pub lines: Vec<String>,
    pub hidden_lines: usize,
}

/// First `max_lines` lines of a tool result, each cut at `max_chars`.
pub fn preview_block(output: &str, max_lines: usize, max_chars: usize) -> Preview {
    let mut lines = Vec::new();
    let mut total = 0usize;
    for line in output.split('\n') {
        total += 1;
        if lines.len() < max_lines {
            let l = line.trim_end();
            lines.push(if l.chars().count() <= max_chars {
                l.to_string()
            } else {
                let head: String = l.chars().take(max_chars).collect();
                format!("{head}…")
            });
        }
    }
    Preview {
        hidden_lines: total.saturating_sub(lines.len()),
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_and_sizes() {
        assert_eq!(fmt_chars(1234567), "1 234 567");
        assert_eq!(fmt_bytes(512), "512 Б");
        assert_eq!(fmt_bytes(2048), "2.0 КБ");
        assert_eq!(fmt_ms(1500), "1.5 с");
        assert_eq!(fmt_ms(42), "42 мс");
    }

    #[test]
    fn one_line_flattens_and_cuts() {
        assert_eq!(one_line("{\"a\": 1}", 150), "{\"a\": 1}");
        assert_eq!(one_line("a\n b\n c", 10), "a b c");
        let long = one_line(&"x".repeat(400), 150);
        assert_eq!(long.chars().count(), 151); // 150 + ellipsis
        assert!(long.ends_with('…'));
    }

    #[test]
    fn preview_reports_hidden_lines() {
        let p = preview_block("1\n2\n3\n4\n5\n6\n7\n8", 3, 80);
        assert_eq!(p.lines, vec!["1", "2", "3"]);
        assert_eq!(p.hidden_lines, 5);
    }

    #[test]
    fn reasoning_block_has_gutter_and_summary() {
        let mut r = Renderer::new(false, true);
        let mut out = String::new();
        out.push_str(&r.text(StreamEvent::Reasoning("думал\nещё")));
        out.push_str(&r.text(StreamEvent::ReasoningEnd { chars: 9, ms: 120 }));
        assert!(out.contains("◆ раздумье"));
        assert!(out.contains("│ думал"));
        assert!(out.contains("│ ещё"));
        assert!(out.contains("◇ раздумье · 9 симв. · ≈120 мс"));
    }

    #[test]
    fn hidden_reasoning_produces_nothing() {
        let mut r = Renderer::new(false, false);
        assert_eq!(r.text(StreamEvent::Reasoning("секрет")), "");
        assert_eq!(r.text(StreamEvent::ReasoningEnd { chars: 6, ms: 5 }), "");
    }

    #[test]
    fn answer_starts_after_reasoning_closes() {
        let mut r = Renderer::new(false, true);
        let mut out = String::new();
        out.push_str(&r.text(StreamEvent::Reasoning("думаю")));
        out.push_str(&r.text(StreamEvent::Delta("готово")));
        assert!(out.contains("◆ раздумье"));
        assert!(out.contains("▸ готово"));
    }

    #[test]
    fn tool_frames_are_bordered_and_error_marked() {
        let mut r = Renderer::new(false, true);
        let out: String = r.text(StreamEvent::ToolStart {
            name: "exec",
            arguments: "{\"command\":\"cargo build\"}",
        }) + &r.text(StreamEvent::ToolEnd {
            name: "exec",
            ok: false,
            ms: 30,
            output: "ERROR: nope",
        });
        assert!(out.contains("┌─ 🔧 exec · {\"command\":\"cargo build\"}"));
        assert!(out.contains("└─ ✗ exec · 30 мс · 11 Б"));
        assert!(out.contains("   │ ERROR: nope"));
    }

    #[test]
    fn dangling_answer_line_is_closed_by_the_next_block() {
        let mut r = Renderer::new(false, true);
        let mut out = String::new();
        out.push_str(&r.text(StreamEvent::Delta("текст без перевода")));
        out.push_str(&r.text(StreamEvent::ToolStart {
            name: "exec",
            arguments: "{}",
        }));
        assert!(out.contains("текст без перевода\n┌─ 🔧 exec"));
    }

    #[test]
    fn metrics_block_shares_speeds() {
        let s = TurnStats {
            rounds: 3,
            reasoning_ms: 12_000,
            reasoning_tokens: 240,
            answer_ms: 3_000,
            completion_tokens: 540,
            prompt_tokens: 18_840,
            tools_ms: 400,
            tool_calls: 5,
            tool_errors: 1,
            total_ms: 16_000,
            ttft_ms: 300,
            provider_tok_per_sec: 32.6,
            ..Default::default()
        };
        let b = metrics_block(&s);
        assert!(b.contains("3 раунд. · 16.0 с"));
        assert!(b.contains("20.0 ток/с"), "240 tok / 12 s");
        assert!(b.contains("сервер 32.6 ток/с"));
        assert!(b.contains("5 вызов. · 1 ошиб."));
        assert!(b.contains("18 840 в / 540 из"));
    }

    #[test]
    fn rate_dash_when_unmeasurable() {
        assert_eq!(fmt_rate(0.0), "—");
        assert_eq!(fmt_rate(12.34), "12.3 ток/с");
    }

    #[test]
    fn colour_wraps_only_when_enabled() {
        let mut plain = Renderer::new(false, true);
        assert!(!plain.text(StreamEvent::Notice("x")).contains("\x1b["));
        let mut pretty = Renderer::new(true, true);
        assert!(pretty.text(StreamEvent::Notice("x")).contains("\x1b[33m"));
    }
}
