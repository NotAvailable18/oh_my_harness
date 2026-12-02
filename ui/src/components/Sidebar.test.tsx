import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import Sidebar, { rowModel, rowTitle } from "./Sidebar";
import type { SessionMeta, Workspace } from "../types";

const ws: Workspace = {
  id: "w1",
  name: "проект",
  path: "P:\\proj",
  icon: "⧉",
  added_at: "2026-11-29T05:20:00Z",
};

const bound: SessionMeta = {
  id: "s1",
  path: "p1",
  title: "зрительная сессия",
  messages: 1,
  est_tokens: 10,
  updated_at: "2026-11-29T05:35:00Z",
  model: "vl-model",
};

const plain: SessionMeta = {
  id: "s2",
  path: "p2",
  title: "текстовая сессия",
  messages: 1,
  est_tokens: 10,
  updated_at: "2026-11-29T05:36:00Z",
};

const noop = () => {};

function props(overrides: Record<string, unknown> = {}) {
  return {
    workspaces: [ws],
    activeId: "w1",
    sessions: [bound, plain],
    activeSessionId: null,
    model: "llama-global",
    onSelect: noop,
    onAdd: noop,
    onArchive: noop,
    archives: [],
    onRestoreArchive: noop,
    onSelectSession: noop,
    onNewSession: noop,
    onBackToProjects: noop,
    onExitSession: noop,
    sessionArchives: [],
    onArchiveSession: noop,
    onDeleteSession: noop,
    onRestoreSession: noop,
    onOpenSettings: noop,
    fake: false,
    tauri: false,
    ...overrides,
  };
}

describe("модель в строке сессии", () => {
  it("своя привязка важнее глобальной, без привязки — глобальная", () => {
    expect(rowModel(bound, "llama-global")).toBe("vl-model");
    expect(rowModel(plain, "llama-global")).toBe("llama-global");
    expect(rowTitle(bound, "llama-global")).toBe("модель привязана к этой сессии");
    expect(rowTitle(plain, "llama-global")).toBe("глобальная модель: llama-global");
  });

  it("две строки показывают две разные модели, а не одну общую", () => {
    render(<Sidebar {...props()} />);
    const texts = Array.from(document.querySelectorAll(".card .meta span")).map((x) => x.textContent);
    expect(texts).toContain("vl-model");
    expect(texts).toContain("llama-global");
    // строка с привязкой подписана, что модель именно её
    expect(document.querySelector('[title="модель привязана к этой сессии"]')?.textContent).toBe("vl-model");
    expect(document.querySelector('[title="глобальная модель: llama-global"]')?.textContent).toBe("llama-global");
  });

  it("строка: только модель (без ярлыка «живой»), точка на открытой сессии, меню по точкам", () => {
    const { container } = render(<Sidebar {...props({ activeSessionId: "s1" })} />);
    const rowOf = (title: string) =>
      [...container.querySelectorAll(".card")].find((r) => r.textContent?.includes(title))!;
    const open = rowOf("зрительная сессия");
    const other = rowOf("текстовая сессия");

    // точка только у открытой сейчас, а не на каждой строке
    expect(open.querySelector(".live")).not.toBeNull();
    expect(other.querySelector(".live")).toBeNull();

    // в строке одна модель, по левому краю, без ярлыка живости
    expect(open.querySelector(".meta span")?.textContent).toBe("vl-model");
    expect(container.textContent).not.toContain("живой");

    // меню открывается по точкам и содержит оба действия
    fireEvent.click(other.querySelector(".row-act")!);
    expect([...container.querySelectorAll(".row-mi")].map((x) => x.textContent)).toEqual([
      "в архив (вернуть можно там же)",
      "удалить сессию",
    ]);
  });
});
