import { describe, expect, it } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { GenuiCard } from "./Genui";
import type { UiSpec } from "../lib/genui";
import type { GenUISettings } from "../types";

const ST: GenUISettings = {
  cards: true,
  charts: true,
  media: true,
  interactive: true,
  actions: false,
  mermaid: false,
  scene3d: false,
};

const spec = (items: unknown[]): UiSpec => ({ items: items as UiSpec["items"] });

describe("рендер карточек GenUI", () => {
  it("таблица: заголовки и строки на месте", () => {
    render(
      <GenuiCard
        spec={spec([
          {
            type: "table",
            columns: ["имя", "значение"],
            rows: [
              ["а", "1"],
              ["б", "2"],
            ],
          },
        ])}
        settings={ST}
        onAction={null}
      />,
    );
    expect(screen.getByText("имя")).toBeTruthy();
    expect(screen.getAllByText("б").length).toBeGreaterThan(0);
  });

  it("callout: tone и content", () => {
    const { container } = render(
      <GenuiCard
        spec={spec([{ type: "callout", tone: "warning", content: "риск один" }])}
        settings={ST}
        onAction={null}
      />,
    );
    expect(container.textContent).toContain("риск один");
    expect(container.querySelector(".g-callout.tone-warning")).toBeTruthy();
  });

  it("chart bars рисует svg с подписями", () => {
    const { container } = render(
      <GenuiCard
        spec={spec([
          {
            type: "chart",
            kind: "bars",
            data: [
              { label: "январь", value: 3 },
              { label: "февраль", value: 5 },
            ],
          },
        ])}
        settings={ST}
        onAction={null}
      />,
    );
    expect(container.querySelector("svg")).toBeTruthy();
    expect(container.textContent).toContain("январь");
  });

  it("выключенные графики — заглушка с причиной, а не тишина", () => {
    const { container } = render(
      <GenuiCard
        spec={spec([
          {
            type: "chart",
            kind: "bars",
            data: [{ label: "а", value: 1 }],
          },
        ])}
        settings={{ ...ST, charts: false }}
        onAction={null}
      />,
    );
    expect(container.textContent).toContain("выключены");
    expect(container.querySelector("svg")).toBeFalsy();
  });

  it("кнопка без action и без onAction — выключена", () => {
    render(
      <GenuiCard
        spec={spec([{ type: "button", label: "нажми", action: "go" }])}
        settings={ST}
        onAction={null}
      />,
    );
    const btn = screen.getByText("нажми").closest("button");
    expect(btn?.disabled).toBe(true);
  });

  it("кнопка с action и колбэком — клик шлёт действие", () => {
    const sent: [string, Record<string, unknown>][] = [];
    render(
      <GenuiCard
        spec={spec([{ type: "button", label: "нажми", action: "go" }])}
        settings={ST}
        onAction={(name, data) => sent.push([name, data])}
      />,
    );
    fireEvent.click(screen.getByText("нажми"));
    expect(sent).toEqual([["go", { label: "нажми" }]]);
  });

  it("квиз: выбор помечает верный вариант локально", () => {
    render(
      <GenuiCard
        spec={spec([
          {
            type: "quiz",
            question: "2+2?",
            options: [
              { label: "4", correct: true },
              { label: "5" },
            ],
          },
        ])}
        settings={ST}
        onAction={null}
      />,
    );
    fireEvent.click(screen.getByText("5"));
    expect(screen.getByText("Неверно; правильный: 4")).toBeTruthy();
    expect(screen.getByText("5").closest("button")?.className).toContain("bad");
  });

  it("inline-разметка: код и ссылка в тексте", () => {
    const { container } = render(
      <GenuiCard
        spec={spec([
          { type: "text", content: "вот `код` и [ссылка](https://example.com)" },
        ])}
        settings={ST}
        onAction={null}
      />,
    );
    expect(container.querySelector("code")?.textContent).toBe("код");
    expect(container.querySelector("a")?.getAttribute("href")).toBe("https://example.com");
  });
});