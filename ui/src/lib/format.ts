// Formatting helpers mirroring src/render.rs so console and UI agree.

export function fmtMs(ms: number): string {
  if (!ms || ms < 0) return "0 мс";
  if (ms < 1000) return `${Math.round(ms)} мс`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} с`;
  const m = Math.floor(ms / 60_000);
  const s = Math.round((ms % 60_000) / 1000);
  return `${m} мин ${s} с`;
}

export function group(n: number): string {
  return n.toString().replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

export function fmtRate(tokPerSec: number): string {
  if (!tokPerSec || tokPerSec <= 0) return "—";
  return `${tokPerSec.toFixed(1)} ток/с`;
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} Б`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} КБ`;
  return `${(n / 1024 / 1024).toFixed(1)} МБ`;
}

/** токены компактно: 840, 12k, 1.5M — как в строке метрик DSH */
export function fmtTok(n: number): string {
  if (!n || n <= 0) return "0";
  if (n < 1000) return `${n}`;
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 2 : 1)}M`;
}

export function shortTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = Date.now();
  const diff = now - d.getTime();
  if (diff < 60_000) return "только что";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} мин назад`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} ч назад`;
  return d.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" });
}

export function oneLine(s: string, max = 150): string {
  const flat = s.replace(/\s+/g, " ").trim();
  return flat.length <= max ? flat : `${flat.slice(0, max)}…`;
}

// TurnStats arrives as plain JSON from Rust — derive rates here, mirroring src/metrics.rs.
export function rateOf(tokens: number, ms: number): number {
  return ms > 0 && tokens > 0 ? (tokens * 1000) / ms : 0;
}

export function answerTokens(s: { completion_tokens: number; reasoning_tokens: number }): number {
  return Math.max(s.completion_tokens - s.reasoning_tokens, 0);
}

export function answerRate(s: { completion_tokens: number; reasoning_tokens: number; answer_ms: number }): number {
  return rateOf(answerTokens(s), s.answer_ms);
}

export function reasoningRate(s: { reasoning_tokens: number; reasoning_ms: number }): number {
  return rateOf(s.reasoning_tokens, s.reasoning_ms);
}
