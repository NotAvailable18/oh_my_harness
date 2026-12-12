import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import TodoPanel from "./TodoPanel";
import { mockBackend } from "../lib/bridge";
import type { AppCfg, Task } from "../types";

// jsdom не знает PointerEvent (и setPointerCapture), поэтому pointer-события
// диспатчим как MouseEvent с нужными типами и координатами — React их поймает
function pointerDown(el: Element, x: number, y: number) {
  act(() => {
    el.dispatchEvent(
      new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0 }),
    );
  });
}
function pointerMove(x: number, y: number) {
  act(() => {
    window.dispatchEvent(
      new MouseEvent("pointermove", { bubbles: true, cancelable: true, clientX: x, clientY: y }),
    );
  });
}
function pointerUp(x: number, y: number) {
  act(() => {
    window.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, cancelable: true, clientX: x, clientY: y }));
  });
}

const base = (over: Partial<Task>): Task => ({
  id: 1,
  title: "Задача",
  description: null,
  prompt: null,
  workspace_path: "D:/proj",
  task_type_id: null,
  task_type_name: null,
  model_id: null,
  status: "todo",
  priority: "normal",
  session_id: null,
  queued_at: null,
  queue_position: null,
  current_stage: null,
  plan_progress: null,
  created_at: "2026-12-09T00:00:00Z",
  updated_at: "2026-12-09T00:00:00Z",
  started_at: null,
  finished_at: null,
  ...over,
});

const cfg0: AppCfg = {
  max_concurrent_tasks: 1,
  tts_enabled: true,
  tts_muted: false,
  stt_auto_stop_ms: 700,
  tts_base_url: "http://127.0.0.1:8080",
  tts_model: null,
  tts_voice: null,
  secretary_model: null,
  secretary_stt_mode: "auto",
  secretary_auto_send_voice: false,
  auto_run_tasks: false,
};

const rect = (l: number, t: number, w: number, h: number) =>
  ({ left: l, top: t, right: l + w, bottom: t + h, width: w, height: h, x: l, y: t, toJSON: () => ({}) }) as DOMRect;

/** jsdom не знает раскладку: задаём колонкам и карточкам rect'ы для hit-теста */
function mockLayout(container: HTMLElement) {
  const cols = container.querySelectorAll(".kan-col");
  cols[0].getBoundingClientRect = () => rect(0, 0, 300, 800);
  cols[1].getBoundingClientRect = () => rect(310, 0, 300, 800);
  cols[2].getBoundingClientRect = () => rect(620, 0, 300, 800);
}

/** заголовки карточек первой колонки («Задачи») сверху вниз */
function todoTitles(container: HTMLElement): (string | null)[] {
  const col = container.querySelectorAll(".kan-col")[0];
  return Array.from(col.querySelectorAll(".task-title")).map((el) => el.textContent);
}

function spyPin(backend: ReturnType<typeof mockBackend>, calls: Array<[number, boolean]>) {
  const orig = backend.todoPin;
  backend.todoPin = async (id, pinned) => {
    calls.push([id, pinned]);
    return orig.call(backend, id, pinned);
  };
}

describe("TodoPanel: сортировка, «вне очереди», автовыполнение", () => {
  it("список сортируется по приоритету, затем по времени создания", () => {
    const tasks = [
      base({ id: 1, title: "A high", priority: "high", created_at: "2026-12-09T00:00:01Z" }),
      base({ id: 2, title: "B low", priority: "low", created_at: "2026-12-09T00:00:02Z" }),
      base({ id: 3, title: "C normal", priority: "normal", created_at: "2026-12-09T00:00:03Z" }),
    ];
    const { container } = render(
      <TodoPanel
        backend={mockBackend()}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={tasks}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    expect(todoTitles(container)).toEqual(["A high", "C normal", "B low"]);
  });

  it("«вне очереди» стоит выше приоритетов; свежий pin первым", () => {
    const tasks = [
      base({ id: 1, title: "A high", priority: "high" }),
      base({ id: 2, title: "B pinned", priority: "low", pinned: true, pinned_at: "2026-12-09T01:00:00Z" }),
      base({ id: 3, title: "C pinned свежий", priority: "normal", pinned: true, pinned_at: "2026-12-09T02:00:00Z" }),
    ];
    const { container } = render(
      <TodoPanel
        backend={mockBackend()}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={tasks}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    expect(todoTitles(container)).toEqual(["C pinned свежий", "B pinned", "A high"]);
  });

  it("перетаскивание в верх карточки ставит «вне очереди»; призрак рисуется", async () => {
    const backend = mockBackend();
    const calls: Array<[number, boolean]> = [];
    spyPin(backend, calls);
    const a = base({ id: 1, title: "A high", priority: "high" });
    const b = base({ id: 2, title: "B low", priority: "low" });
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[a, b]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    mockLayout(container);
    const [cardA, cardB] = Array.from(container.querySelectorAll(".task-card"));
    cardA.getBoundingClientRect = () => rect(10, 20, 200, 60);
    // B: top=100, height=60 → верхняя половина 100–130
    cardB.getBoundingClientRect = () => rect(10, 100, 200, 60);

    pointerDown(cardA, 100, 50);
    // движение больше порога — перетаскивание активировано
    pointerMove(110, 60);
    expect(cardA.className).toContain("dragging");
    expect(container.querySelector(".drag-ghost")).toBeTruthy();
    // курсор в верхней половине карточки B → подсказка «вне очереди»
    pointerMove(100, 120);
    expect(container.querySelector(".pin-hint")?.textContent).toContain("вне очереди");
    pointerUp(100, 120);
    await waitFor(() => expect(calls).toEqual([[a.id, true]]));
    // призрак исчез
    expect(container.querySelector(".drag-ghost")).toBeFalsy();
  });

  it("бросок верхней задачи в пустую зону над первой карточкой закрепляет её вне очереди", async () => {
    const backend = mockBackend();
    const calls: Array<[number, boolean]> = [];
    spyPin(backend, calls);
    const a = base({ id: 1, title: "A high", priority: "high" });
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[a]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    mockLayout(container);
    const cardA = container.querySelector(".task-card")!;
    cardA.getBoundingClientRect = () => rect(10, 20, 200, 60);
    pointerDown(cardA, 100, 50);
    pointerMove(110, 60);
    // пустая зона над первой карточкой (y=10 < top+height/2=50) — «отпусти сюда»
    pointerMove(150, 10);
    expect(container.querySelector(".pin-hint")).toBeTruthy();
    pointerUp(150, 10);
    await waitFor(() => expect(calls).toEqual([[a.id, true]]));
  });

  it("перетаскивание в другую колонку меняет статус", async () => {
    const backend = mockBackend();
    const started: number[] = [];
    const origStart = backend.todoStart;
    backend.todoStart = async (id) => {
      started.push(id);
      return origStart.call(backend, id);
    };
    const a = base({ id: 1, title: "A high", priority: "high" });
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[a]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    mockLayout(container);
    const cardA = container.querySelector(".task-card")!;
    cardA.getBoundingClientRect = () => rect(10, 20, 200, 60);
    pointerDown(cardA, 100, 50);
    pointerMove(150, 80);
    // колонка «В работе» — x=400
    pointerMove(400, 200);
    pointerUp(400, 200);
    await waitFor(() => expect(started).toEqual([a.id]));
  });

  it("короткое движение и кнопка не начинают перетаскивание", async () => {
    const backend = mockBackend();
    const calls: Array<[number, boolean]> = [];
    spyPin(backend, calls);
    const a = base({ id: 1, title: "A high", priority: "high" });
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[a]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    mockLayout(container);
    const cardA = container.querySelector(".task-card")!;
    cardA.getBoundingClientRect = () => rect(10, 20, 200, 60);
    // движение меньше порога (6 px) — это клик
    pointerDown(cardA, 100, 50);
    pointerMove(102, 52);
    expect(container.querySelector(".drag-ghost")).toBeFalsy();
    pointerUp(102, 52);
    // нажатие на кнопку не начинает перетаскивание
    const btn = cardA.querySelector("button")!;
    pointerDown(btn, 20, 70);
    pointerMove(100, 200);
    expect(container.querySelector(".drag-ghost")).toBeFalsy();
    pointerUp(100, 200);
    expect(calls).toEqual([]);
  });

  it("метка «вне очереди» на карточке и кнопка «📌 снять»", async () => {
    const backend = mockBackend();
    const calls: Array<[number, boolean]> = [];
    spyPin(backend, calls);
    const pinned = base({ id: 7, title: "Закреплённая", pinned: true, pinned_at: "2026-12-09T01:00:00Z" });
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[pinned]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    expect(container.textContent).toContain("вне очереди");
    const btn = Array.from(container.querySelectorAll(".task-actions button")).find((b) =>
      b.textContent?.includes("снять"),
    )!;
    expect(btn).toBeTruthy();
    fireEvent.click(btn);
    await waitFor(() => expect(calls).toEqual([[7, false]]));
  });

  it("галочка «автовыполнение» пишет config и сразу берёт следующую задачу", async () => {
    const backend = mockBackend();
    const setCalls: AppCfg[] = [];
    const origSet = backend.appCfgSet;
    backend.appCfgSet = async (cfg) => {
      setCalls.push(cfg);
      return origSet.call(backend, cfg);
    };
    let startNextCalled = false;
    backend.todoStartNext = async () => {
      startNextCalled = true;
      return { queued: false };
    };
    const onAppCfg = vi.fn();
    const { container } = render(
      <TodoPanel
        backend={backend}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={onAppCfg}
      />,
    );
    const box = container.querySelector(".auto-run input") as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    await waitFor(() => expect(setCalls.length).toBe(1));
    expect(setCalls[0].auto_run_tasks).toBe(true);
    expect(startNextCalled).toBe(true);
    expect(onAppCfg).toHaveBeenCalled();
  });

  it("завершённая задача: бейдж «готова», полоска прогресса и кнопка «отчёт»", () => {
    const done = base({
      id: 9,
      title: "Готово",
      status: "done",
      session_id: "s9",
      plan_progress: "2/2",
    });
    const opened: Task[] = [];
    const { container } = render(
      <TodoPanel
        backend={mockBackend()}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[done]}
        onChanged={() => {}}
        onOpenSession={(t) => opened.push(t)}
        onAppCfg={() => {}}
      />,
    );
    // статус «готова» и полоска плана видны на карточке
    expect(container.textContent).toContain("✔ готова");
    expect(container.querySelector(".task-prog")).toBeTruthy();
    const col = container.querySelectorAll(".kan-col")[2];
    const btn = Array.from(col.querySelectorAll("button")).find((b) => b.textContent?.includes("отчёт"))!;
    expect(btn).toBeTruthy();
    fireEvent.click(btn);
    expect(opened.map((t) => t.id)).toEqual([9]);
  });

  it("карточка задачи в работе показывает живую фазу хода", () => {
    const doing = base({ id: 5, title: "В работе", status: "doing", session_id: "s5" });
    const { container } = render(
      <TodoPanel
        backend={mockBackend()}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[doing]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
        activity={{ s5: { phase: "думает", at: Date.now() } }}
      />,
    );
    expect(container.textContent).toContain("думает");
    expect(container.querySelector(".badge.live")).toBeTruthy();
  });

  it("бейдж модели: явная модель или «по умолчанию»/«не выбрана»", () => {
    const t1 = base({ id: 5, title: "С моделью", model_id: "deepseek-chat" });
    const t2 = base({ id: 6, title: "Без модели" });
    const { container } = render(
      <TodoPanel
        backend={mockBackend()}
        workspaces={[]}
        settings={null}
        appCfg={cfg0}
        tasks={[t1, t2]}
        onChanged={() => {}}
        onOpenSession={() => {}}
        onAppCfg={() => {}}
      />,
    );
    expect(container.textContent).toContain("deepseek-chat");
    expect(container.textContent).toContain("модель не выбрана");
  });
});