import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import Sidebar, { rowModel, rowTitle } from "./Sidebar";
import type { ArchivedWorkspace, SessionMeta, Subagent, Workspace } from "../types";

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
    liveSessionId: null,
    globalModel: "llama-global",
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

  it("строка: только модель (без ярлыка «живой»), точка live на отвечающей сессии, меню по точкам", () => {
    // открыта «текстовая», но ход идёт в «зрительной» — точка остаётся на отвечающей
    const { container } = render(<Sidebar {...props({ activeSessionId: "s2", liveSessionId: "s1" })} />);
    const rowOf = (title: string) =>
      [...container.querySelectorAll(".card")].find((r) => r.textContent?.includes(title))!;
    const running = rowOf("зрительная сессия");
    const open = rowOf("текстовая сессия");

    expect(running.querySelector(".live")).not.toBeNull();
    expect(open.querySelector(".live")).toBeNull();

    // в строке одна модель, по левому краю, без ярлыка живости
    expect(running.querySelector(".meta span")?.textContent).toBe("vl-model");
    expect(open.querySelector(".meta span")?.textContent).toBe("llama-global");
    expect(container.textContent).not.toContain("живой");

    // меню открывается по точкам и содержит оба действия
    fireEvent.click(open.querySelector(".row-act")!);
    expect([...container.querySelectorAll(".row-mi")].map((x) => x.textContent)).toEqual(["В архив", "Удалить"]);
  });
});

describe("индикатор внизу: статус-карточка Moh Core", () => {
  it("карточка: подпись режима, класс точки и подсказка STT на карточке", () => {
    const { container } = render(<Sidebar {...props({ stt: "off", sttTitle: "STT выключен" })} />);
    const card = container.querySelector(".core-card")!;
    expect(card.querySelector(".cc-body b")?.textContent).toBe("Moh Core");
    // mock-режим: точка жёлтая
    expect(card.querySelector(".cc-dot")?.getAttribute("class")).toContain("warn");
    expect(card.getAttribute("title")).toBe("STT выключен");

    // живой ipc: точка зелёная, подсказка STT с причиной
    const { container: c2 } = render(
      <Sidebar {...props({ tauri: true, stt: "warn", sttTitle: "STT: connection refused" })} />
    );
    const card2 = c2.querySelector(".core-card")!;
    expect(card2.querySelector(".cc-dot")?.getAttribute("class")?.trim()).toBe("cc-dot");
    expect(card2.getAttribute("title")).toBe("STT: connection refused");
  });
});

describe("заголовок списка проектов", () => {
  const archived: ArchivedWorkspace = {
    id: "a1",
    name: "TG_bots",
    path: "P:\\tg",
    archive_dir: "P:\\tg\\moh",
    archived_at: "2026-11-29T06:00:00Z",
    sessions: 1,
  };

  it("кнопка добавления проекта — в правой части строки заголовка, отдельного ряда нет", () => {
    let clicked = 0;
    const { container } = render(
      <Sidebar {...props({ activeId: null, archives: [archived], onAdd: () => (clicked += 1) })} />
    );
    const head = container.querySelector(".side-label.side-head")!;
    expect(head.textContent).toContain("Проекты");
    const add = head.querySelector("button")!;
    expect(add.getAttribute("title")).toBe("Добавить проект");
    expect(add.querySelector(".sico.add")).not.toBeNull();
    fireEvent.click(add);
    expect(clicked).toBe(1);

    // прежний ряд «Добавить проект» исчез: текст кнопки — только svg
    expect([...container.querySelectorAll(".nav-row")].some((r) => r.textContent?.includes("Добавить проект"))).toBe(false);
  });

  it("Проекты и Архив — в одном контейнере, значит отступ один", () => {
    const { container } = render(<Sidebar {...props({ activeId: null, archives: [archived] })} />);
    const labels = [...container.querySelectorAll(".side-label")];
    expect(labels.map((l) => l.textContent?.trim())).toEqual(["Проекты", "Архив"]);
    expect(labels.every((l) => l.parentElement?.className === "sessions")).toBe(true);
  });

  it("шапка «Сессии» — кнопка создания сессии иконкой, отдельного ряда с текстом нет", () => {
    let clicked = 0;
    const { container } = render(<Sidebar {...props({ onNewSession: () => (clicked += 1) })} />);
    const head = container.querySelector(".side-label.side-head")!;
    expect(head.textContent).toContain("Сессии");
    const add = head.querySelector("button")!;
    expect(add.getAttribute("title")).toBe("Создать сессию");
    expect(add.querySelector(".sico.session")).not.toBeNull();
    fireEvent.click(add);
    expect(clicked).toBe(1);
    expect(
      [...container.querySelectorAll(".nav-row")].some((r) => r.textContent?.includes("Создать сессию"))
    ).toBe(false);
  });
});

describe("дерево суб-агентов активной сессии", () => {
  const base: Subagent = {
    id: "x",
    name: "—",
    task: "—",
    status: "done",
    chat_file: "x.jsonl",
    created_at: new Date(Date.now() - 60_000).toISOString(),
    finished_at: new Date(Date.now() - 30_000).toISOString(),
    result: null,
    error: null,
    rounds: 1,
    prompt_tokens: 0,
    completion_tokens: 0,
    messages: 0,
    parent_session: null,
  };
  const subRun: Subagent = {
    ...base,
    id: "sub-run",
    name: "Проверить зависимости",
    task: "проверь Cargo.toml",
    status: "running",
    finished_at: null,
    parent_session: "s1",
  };
  const subDone: Subagent = {
    ...base,
    id: "sub-done",
    name: "Собрать сведения о проекте",
    task: "прочитай README",
    status: "done",
    created_at: new Date(Date.now() - 600_000).toISOString(),
    finished_at: new Date(Date.now() - 540_000).toISOString(),
    parent_session: null,
  };
  const subOld: Subagent = {
    ...base,
    id: "sub-old",
    name: "Старый детектив",
    status: "failed",
    error: "упал",
    parent_session: "s1",
  };
  const subOther: Subagent = {
    ...base,
    id: "sub-other",
    name: "Чужой суб-агент",
    status: "running",
    finished_at: null,
    parent_session: "s2",
  };

  it("живой суб-агент виден сразу: индикатор, имя, кнопка остановки; клик открывает чат", () => {
    const opened: string[] = [];
    const stopped: string[] = [];
    const { container } = render(
      <Sidebar
        {...props({
          activeSessionId: "s1",
          subagents: [subRun],
          onOpenSubagent: (id: string) => opened.push(id),
          onStopSubagent: (id: string) => stopped.push(id),
        })}
      />,
    );
    const row = container.querySelector(".subtree .subrow.live")!;
    expect(row.textContent).toContain("Проверить зависимости");
    expect(row.querySelector(".subdot.live")).not.toBeNull();
    // клик по строке — открыть чат суб-агента
    fireEvent.click(row);
    expect(opened).toEqual(["sub-run"]);
    // кнопка остановки не открывает чат, а останавливает
    fireEvent.click(row.querySelector(".subrow-stop")!);
    expect(stopped).toEqual(["sub-run"]);
    expect(opened).toEqual(["sub-run"]);
  });

  it("архив свёрнут по умолчанию и показывает количество; после разворачивания — статус, время и родитель", () => {
    const opened: string[] = [];
    const { container } = render(
      <Sidebar
        {...props({
          activeSessionId: "s1",
          subagents: [subRun, subDone, subOld],
          onOpenSubagent: (id: string) => opened.push(id),
        })}
      />,
    );
    const arch = container.querySelector(".subarch")!;
    expect(arch.textContent).toContain("Архив субагентов");
    expect(arch.querySelector(".subarch-count")?.textContent).toBe("2");
    // свёрнут: строк архива нет
    expect(container.querySelectorAll(".subrow.arch")).toHaveLength(0);

    fireEvent.click(arch);
    const rows = [...container.querySelectorAll(".subrow.arch")];
    expect(rows).toHaveLength(2);
    const oldRow = rows.find((r) => r.textContent?.includes("Старый детектив"))!;
    expect(oldRow.querySelector(".sub-badge")?.textContent).toBe("ошибка");
    expect(oldRow.querySelector(".subrow-time")?.textContent).not.toBe("");
    // родительская сессия видна, когда известна
    expect(oldRow.querySelector(".subrow-parent")?.textContent).toBe("род.: s1");
    // клик по строке архива тоже открывает чат
    fireEvent.click(oldRow);
    expect(opened).toEqual(["sub-old"]);
  });

  it("суб-агент другой сессии не лезет в дерево, чужой parent не мешает архиву", () => {
    const { container } = render(
      <Sidebar {...props({ activeSessionId: "s1", subagents: [subOther, subDone] })} />,
    );
    // running с родителем s2 — не в дереве активной сессии
    const live = container.querySelectorAll(".subtree .subrow.live");
    expect(live).toHaveLength(0);
    // в архиве только запись без родителя (s2 — известная сессия, running, чужая)
    const arch = container.querySelector(".subarch")!;
    expect(arch.querySelector(".subarch-count")?.textContent).toBe("1");
  });

  it("без суб-агентов дерево не рисуется", () => {
    const { container } = render(
      <Sidebar {...props({ activeSessionId: "s1", subagents: [] })} />,
    );
    expect(container.querySelector(".subtree")).toBeNull();
  });
});
