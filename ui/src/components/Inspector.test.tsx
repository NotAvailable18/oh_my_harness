import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import Inspector from "./Inspector";
import type { Block, TurnStats } from "../types";

const blocks: Block[] = [
  {
    id: 1,
    kind: "tool",
    text: "",
    meta: { name: "read_file", done: true, ok: true, ms: 12, output: "ok" },
  },
];

const stats: TurnStats = {
  rounds: 1,
  reasoning_ms: 300,
  answer_ms: 700,
  tools_ms: 100,
  ttft_ms: 200,
  total_ms: 1200,
  prompt_tokens: 900,
  completion_tokens: 120,
  reasoning_tokens: 40,
  tool_calls: 1,
  tool_errors: 0,
  provider_tok_per_sec: 12,
  provider_prompt_tok_per_sec: 40,
};

const base = {
  stats: null,
  running: false,
  liveRate: 0,
  blocks,
  settings: null,
  workspace: null,
  session: null,
  profiles: [],
  open: true,
};

describe("Inspector", () => {
  it("«Инструменты» открываются и без метрик: клик по вкладке не возвращается к «Сессии»", () => {
    const { container } = render(<Inspector {...base} />);
    const tools = Array.from(container.querySelectorAll(".pill")).find((x) => x.textContent === "Инструменты");
    fireEvent.click(tools!);
    expect(tools!.className).toContain("on");
    const body = container.querySelector(".body")?.textContent ?? "";
    expect(body).toContain("Вызовы");
    expect(body).toContain("read_file");
  });

  it("«Метрики» показываются только когда есть данные", () => {
    const { container } = render(<Inspector {...base} />);
    expect(Array.from(container.querySelectorAll(".pill")).map((x) => x.textContent)).toEqual([
      "Сессия",
      "Инструменты",
      "Файлы",
      "Браузер",
    ]);

    const withStats = render(<Inspector {...base} stats={stats} />);
    const pills = Array.from(withStats.container.querySelectorAll(".pill"));
    expect(pills.map((x) => x.textContent)).toEqual(["Сессия", "Метрики", "Инструменты", "Файлы", "Браузер"]);
    fireEvent.click(pills[1]!);
    expect(withStats.container.querySelector(".body")?.textContent).toContain("средняя скорость ответа");
  });
});
