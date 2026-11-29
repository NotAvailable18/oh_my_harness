import { describe, expect, it } from "vitest";
import { answerRate, answerTokens, fmtBytes, fmtMs, fmtRate, group, oneLine, rateOf, reasoningRate, shortTime } from "./format";

describe("format helpers (parity with src/render.rs)", () => {
  it("groups thousands", () => {
    expect(group(1234567)).toBe("1 234 567");
    expect(group(999)).toBe("999");
  });

  it("renders durations", () => {
    expect(fmtMs(42)).toBe("42 мс");
    expect(fmtMs(1500)).toBe("1.5 с");
    expect(fmtMs(95_000)).toBe("1 мин 35 с");
    expect(fmtMs(0)).toBe("0 мс");
  });

  it("renders rates and dashes", () => {
    expect(fmtRate(32.6)).toBe("32.6 ток/с");
    expect(fmtRate(0)).toBe("—");
  });

  it("renders sizes", () => {
    expect(fmtBytes(512)).toBe("512 Б");
    expect(fmtBytes(2048)).toBe("2.0 КБ");
    expect(fmtBytes(3 * 1024 * 1024)).toBe("3.0 МБ");
  });

  it("flattens tool args", () => {
    expect(oneLine('{"a":\n 1}')).toBe('{"a": 1}');
    expect(oneLine("x".repeat(400), 150).length).toBe(151);
  });

  it("relative times", () => {
    expect(shortTime(new Date().toISOString())).toBe("только что");
    expect(shortTime("не дата")).toBe("");
  });

  it("derives rates from plain JSON stats (mirrors src/metrics.rs)", () => {
    const s = { completion_tokens: 320, reasoning_tokens: 120, answer_ms: 5000, reasoning_ms: 3000 };
    expect(answerTokens(s)).toBe(200);
    expect(answerRate(s)).toBeCloseTo(40);
    expect(reasoningRate(s)).toBeCloseTo(40);
    expect(rateOf(0, 1000)).toBe(0);
    expect(rateOf(10, 0)).toBe(0);
    expect(answerTokens({ completion_tokens: 100, reasoning_tokens: 300 })).toBe(0);
  });
});
