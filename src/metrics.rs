//! Turn accounting: where the time and the tokens went.
//! Two sources are combined — local wall-clock timers (always available) and
//! the provider's own `usage.timings` block (llama.cpp and friends).

/// What the server reported about one completion.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProviderTimings {
    pub prompt_ms: f64,
    pub predicted_ms: f64,
    pub prompt_per_second: f64,
    pub predicted_per_second: f64,
}

impl ProviderTimings {
    /// Parse llama.cpp-style `usage.timings`. Missing keys stay 0.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        let t = v.get("timings")?;
        let f = |k: &str| t.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        let out = Self {
            prompt_ms: f("prompt_ms"),
            predicted_ms: f("predicted_ms"),
            prompt_per_second: f("prompt_per_second"),
            predicted_per_second: f("predicted_per_second"),
        };
        (out.predicted_ms > 0.0 || out.predicted_per_second > 0.0).then_some(out)
    }
}

/// One model round (request → streamed reasoning/content → done).
#[derive(Debug, Default, Clone, Copy)]
pub struct RoundMetrics {
    pub ttft_ms: u128,
    pub reasoning_ms: u128,
    pub answer_ms: u128,
    pub stream_ms: u128,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub reasoning_tokens: usize,
    /// Prompt-токены, которые сервер взял из кеша (0, если не сообщает).
    pub cached_tokens: usize,
    pub provider: Option<ProviderTimings>,
}

impl RoundMetrics {
    /// Answer tokens = completion minus thinking tokens (never negative).
    pub fn answer_tokens(&self) -> usize {
        self.completion_tokens.saturating_sub(self.reasoning_tokens)
    }
}

/// Whole user turn, accumulated over rounds and tool executions.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct TurnStats {
    pub rounds: usize,
    pub reasoning_ms: u128,
    pub answer_ms: u128,
    pub tools_ms: u128,
    /// Time from submit to the first visible character of the first round.
    pub ttft_ms: u128,
    pub total_ms: u128,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub reasoning_tokens: usize,
    /// Prompt-токены из кеша сервера за весь ход (0, если сервер не сообщает).
    pub cached_tokens: usize,
    pub tool_calls: usize,
    pub tool_errors: usize,
    /// Weighted by answer tokens over rounds; 0 when no provider reported.
    pub provider_tok_per_sec: f64,
    /// Prompt processing speed the server reported (cache/warm-up insight).
    pub provider_prompt_tok_per_sec: f64,
    /// `finish_reason` последнего раунда: stop / length / tool_calls / …
    pub finish: String,
    /// Prompt-токены последнего раунда = сколько контекста реально ушло модели.
    pub context_tokens: usize,
    /// В этом ходе контекст был сжат в конспект.
    pub compacted: bool,
    /// Ход оборвался на лимите раундов (итог пишется уже без инструментов).
    pub capped: bool,
    /// Ход остановила защита от цикла: один и тот же вызов подряд.
    pub looped: bool,
    /// Порядковый номер хода в сессии: частичные строки метрики принадлежат ему же.
    pub turn_id: usize,
    /// Метрики написаны посреди хода (панель показывает их живыми), ход ещё не закрыт.
    pub partial: bool,
    /// Скилов загружено в сессию (разрешимых текущим реестром на момент хода).
    #[serde(default)]
    pub skills_loaded: usize,
    /// Оценка токенов тел загруженных скилов (для строки «скилы: N загружено, X токенов»).
    #[serde(default)]
    pub skills_tokens: usize,
}

impl TurnStats {
    pub fn add_round(&mut self, r: &RoundMetrics) {
        self.rounds += 1;
        self.reasoning_ms += r.reasoning_ms;
        self.answer_ms += r.answer_ms;
        if self.ttft_ms == 0 {
            self.ttft_ms = r.ttft_ms;
        }
        self.prompt_tokens += r.prompt_tokens;
        self.completion_tokens += r.completion_tokens;
        self.reasoning_tokens += r.reasoning_tokens;
        self.cached_tokens += r.cached_tokens;
        if let Some(p) = r.provider {
            if p.predicted_per_second > 0.0 {
                let w = r.completion_tokens.max(1) as f64;
                self.provider_tok_per_sec = (self.provider_tok_per_sec
                    * (self.completion_tokens as f64 - w)
                    + p.predicted_per_second * w)
                    / self.completion_tokens.max(1) as f64;
            }
            if p.prompt_per_second > self.provider_prompt_tok_per_sec {
                self.provider_prompt_tok_per_sec = p.prompt_per_second;
            }
        }
    }

    pub fn answer_tokens(&self) -> usize {
        self.completion_tokens.saturating_sub(self.reasoning_tokens)
    }

    /// Доля prompt-токенов, взятых сервером из кеша (0..1; 0, если не сообщает).
    pub fn cache_hit(&self) -> f64 {
        if self.prompt_tokens == 0 {
            0.0
        } else {
            self.cached_tokens.min(self.prompt_tokens) as f64 / self.prompt_tokens as f64
        }
    }

    /// Tokens/s from local timers; 0 when the phase took no measurable time.
    pub fn rate(tokens: usize, ms: u128) -> f64 {
        if ms == 0 || tokens == 0 {
            0.0
        } else {
            tokens as f64 * 1000.0 / ms as f64
        }
    }

    pub fn reasoning_tok_per_sec(&self) -> f64 {
        Self::rate(self.reasoning_tokens, self.reasoning_ms)
    }

    pub fn answer_tok_per_sec(&self) -> f64 {
        Self::rate(self.answer_tokens(), self.answer_ms)
    }

    /// Ответы/сек для UI: серверные timings, иначе локальные таймеры.
    pub fn tok_per_sec(&self) -> f64 {
        if self.provider_tok_per_sec > 0.0 {
            self.provider_tok_per_sec
        } else {
            self.answer_tok_per_sec()
        }
    }

    /// Причина остановки ответа человеческим языком (для строки метрик хода).
    pub fn stop_reason(&self) -> &str {
        if self.looped {
            return "цикл: повторяющиеся вызовы";
        }
        if self.capped {
            return "лимит раундов";
        }
        match self.finish.as_str() {
            "" => "—",
            "stop" => "EOS / stop",
            "length" => "упёрся в max tokens",
            "tool_calls" => "вызвал инструменты",
            "content_filter" => "фильтр содержимого",
            other => other,
        }
    }

    /// Share of the turn's wall time per phase, for bar widgets (0..1).
    pub fn shares(&self) -> (f64, f64, f64) {
        let denom = (self.reasoning_ms + self.answer_ms + self.tools_ms).max(1) as f64;
        (
            self.reasoning_ms as f64 / denom,
            self.answer_ms as f64 / denom,
            self.tools_ms as f64 / denom,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_llama_timings_and_rejects_empty() {
        let p = ProviderTimings::from_json(
            &json!({"timings": {"prompt_ms": 272.9, "predicted_ms": 4350.3, "predicted_per_second": 32.6}}),
        )
        .unwrap();
        assert_eq!(p.predicted_per_second, 32.6);
        assert_eq!(p.prompt_ms, 272.9);
        assert!(ProviderTimings::from_json(&json!({"usage": {}})).is_none());
        assert!(ProviderTimings::from_json(&json!({"timings": {"prompt_ms": 1.0}})).is_none());
    }

    #[test]
    fn answer_tokens_never_negative() {
        let r = RoundMetrics {
            completion_tokens: 5,
            reasoning_tokens: 9,
            ..Default::default()
        };
        assert_eq!(r.answer_tokens(), 0);
    }

    #[test]
    fn rates_and_shares() {
        assert_eq!(TurnStats::rate(100, 1000), 100.0);
        assert_eq!(TurnStats::rate(0, 1000), 0.0);
        let s = TurnStats {
            reasoning_ms: 1000,
            answer_ms: 500,
            tools_ms: 500,
            ..Default::default()
        };
        let (r, a, t) = s.shares();
        assert_eq!((r, a, t), (0.5, 0.25, 0.25));
    }

    #[test]
    fn cache_hit_share_from_rounds() {
        let mut s = TurnStats::default();
        s.add_round(&RoundMetrics {
            prompt_tokens: 1000,
            cached_tokens: 900,
            ..Default::default()
        });
        s.add_round(&RoundMetrics {
            prompt_tokens: 500,
            cached_tokens: 500,
            ..Default::default()
        });
        assert_eq!(s.prompt_tokens, 1500);
        assert_eq!(s.cached_tokens, 1400);
        assert!((s.cache_hit() - 0.9333).abs() < 0.001);
        assert_eq!(TurnStats::default().cache_hit(), 0.0);
    }

    #[test]
    fn stop_reason_and_fallback_rate() {
        let s = TurnStats {
            finish: "length".to_string(),
            provider_tok_per_sec: 0.0,
            answer_ms: 500,
            completion_tokens: 60,
            ..Default::default()
        };
        assert_eq!(s.stop_reason(), "упёрся в max tokens");
        assert_eq!(s.tok_per_sec(), 120.0, "без серверных timings — локальные");
        let p = TurnStats {
            finish: "stop".to_string(),
            provider_tok_per_sec: 33.0,
            answer_ms: 500,
            completion_tokens: 60,
            ..Default::default()
        };
        assert_eq!(p.tok_per_sec(), 33.0);
        assert_eq!(p.stop_reason(), "EOS / stop");
    }

    #[test]
    fn capped_turn_reports_the_round_limit() {
        let s = TurnStats {
            capped: true,
            finish: "stop".to_string(),
            ..Default::default()
        };
        assert_eq!(
            s.stop_reason(),
            "лимит раундов",
            "лимит важнее finish последнего запроса"
        );
        let live = TurnStats {
            turn_id: 3,
            partial: true,
            ..Default::default()
        };
        assert_eq!(live.turn_id, 3);
        assert!(live.partial, "строка метрик написана посреди хода");
    }

    #[test]
    fn accumulates_rounds() {
        let mut s = TurnStats::default();
        s.add_round(&RoundMetrics {
            ttft_ms: 200,
            reasoning_ms: 1000,
            answer_ms: 300,
            completion_tokens: 100,
            reasoning_tokens: 80,
            ..Default::default()
        });
        s.add_round(&RoundMetrics {
            ttft_ms: 50,
            reasoning_ms: 200,
            answer_ms: 200,
            completion_tokens: 50,
            reasoning_tokens: 0,
            ..Default::default()
        });
        assert_eq!(s.rounds, 2);
        assert_eq!(s.ttft_ms, 200, "first round's ttft wins");
        assert_eq!(s.reasoning_ms, 1200);
        assert_eq!(s.answer_tokens(), 70);
        assert!((s.reasoning_tok_per_sec() - 66.6666).abs() < 0.01);
    }
}
