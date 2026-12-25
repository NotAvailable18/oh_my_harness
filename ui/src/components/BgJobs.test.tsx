import { describe, expect, it } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import BgJobs, { fmtElapsed, fmtSource, srcTitle } from "./BgJobs";
import type { BgApi } from "./BgJobs";
import type { BgJob } from "../types";

/** задача на момент «сейчас»: startedAt距今 secsAgo секунд */
function job(p: Partial<BgJob> & { id: string; command: string; status: BgJob["status"] }): BgJob {
  return {
    pid: 4242,
    started_at: new Date(Date.now() - 65_000).toISOString(),
    finished_at: null,
    exit_code: null,
    log_path: `D:/proj/logs/bg/${p.id}.log`,
    source: { session_id: null, task_id: null },
    ...p,
  };
}

/** фейковый BgApi поверх изменяемого массива задач */
function fakeApi(initial: BgJob[]) {
  let jobs = [...initial];
  const stopped: string[] = [];
  const api: BgApi = {
    list: async () => jobs,
    stop: async (id) => {
      stopped.push(id);
      jobs = jobs.map((j) => (j.id === id ? { ...j, status: "stopped" as const } : j));
      return true;
    },
    output: async (id) => `лог задачи ${id}: привет из мира bg`,
  };
  return { api, stopped, setJobs: (next: BgJob[]) => (jobs = next) };
}

const running = job({ id: "bg-1", command: "ping 127.0.0.1 -t", status: "running" });
const done = job({
  id: "bg-2",
  command: "cargo build --release",
  status: "done",
  finished_at: new Date().toISOString(),
  exit_code: 0,
});

describe("кнопка «Фон» и флоат-список (BgJobs)", () => {
  it("пустой список: кнопка «Фон» видна без счётчика и подсветки", async () => {
    const { api } = fakeApi([]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    expect(container.querySelector(".bgbtn-count")).toBeNull();
    expect(container.querySelector(".bgbtn")!.classList.contains("active")).toBe(false);
  });

  it("bg=null не рисует ничего", () => {
    const { container } = render(<BgJobs bg={null} />);
    expect(container.textContent).toBe("");
  });

  it("одна кнопка со счётчиком; завершившиеся из флоат-списка спрятаны", async () => {
    const { api } = fakeApi([running, done]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    const btn = container.querySelector(".bgbtn")!;
    // есть исполняющаяся — кнопка подсвечена и несёт счётчик
    expect(btn.classList.contains("active")).toBe(true);
    expect(btn.textContent).toContain("1");
    // пока список закрыт — команд не видно
    expect(container.textContent).not.toContain("ping 127.0.0.1 -t");
    expect(container.textContent).not.toContain("cargo build --release");
    // открываем флоат-список: видна только исполняющаяся
    fireEvent.click(btn);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeTruthy());
    expect(container.textContent).toContain("ping 127.0.0.1 -t");
    // у исполняющейся вместо слова — живое время «м:сс» (1:05 при started 65s назад)
    expect(container.textContent).toMatch(/\d+:\d\d/);
    // завершившаяся спрятана
    expect(container.textContent).not.toContain("cargo build --release");
  });

  it("клик по исполняющейся строке открывает лог; повторный — прячет", async () => {
    const { api } = fakeApi([running]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgbtn")!);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgpop-main")!);
    await waitFor(() => {
      expect(container.textContent).toContain("лог задачи bg-1: привет из мира bg");
    });
    // повторный клик — лог закрывается
    fireEvent.click(container.querySelector(".bgpop-main")!);
    await waitFor(() => {
      expect(container.textContent).not.toContain("привет из мира bg");
    });
  });

  it("кнопка ✕ останавливает задачу: она уходит из списка, счётчик гаснет", async () => {
    const { api, stopped } = fakeApi([running]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgbtn")!);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgchip-stop")!);
    await waitFor(() => {
      expect(stopped).toEqual(["bg-1"]);
      expect(container.querySelector(".bgbtn")!.classList.contains("active")).toBe(false);
      expect(container.querySelector(".bgpop")!.textContent).toContain("Ничего не исполняется");
    });
  });

  it("клик мимо списка закрывает флоат-список", async () => {
    const { api } = fakeApi([running]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgbtn")!);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeTruthy());
    fireEvent.mouseDown(document.body);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeNull());
  });

  it("показывает источник задачи: чат или номер GUI-задачи (этап 10)", async () => {
    const fromChat = job({
      id: "bg-src",
      command: "ping 127.0.0.1 -t",
      status: "running",
      source: { session_id: "abcd1234ef56", task_id: null },
    });
    const fromTask = job({
      id: "bg-task",
      command: "npm run dev",
      status: "running",
      source: { session_id: null, task_id: 42 },
    });
    const { api } = fakeApi([fromChat, fromTask]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.querySelector(".bgbtn")).toBeTruthy());
    fireEvent.click(container.querySelector(".bgbtn")!);
    await waitFor(() => expect(container.querySelector(".bgpop")).toBeTruthy());
    // источник виден в строке; у полной сессии — в подсказке
    expect(container.querySelector(".bgpop")!.textContent).toContain("чат abcd");
    expect(container.querySelector(".bgpop")!.textContent).toContain("задача #42");
    // полная подсказка — на строке: там весь id сессии
    const row = Array.from(container.querySelectorAll(".bgpop-main")).find((r) =>
      r.textContent?.includes("abcd"),
    )!;
    expect(row.getAttribute("title")).toContain("abcd1234ef56");
  });
});

describe("fmtElapsed", () => {
  it("форматирует минуты:секунды и часы", () => {
    const now = Date.now();
    const ago = (sec: number) => new Date(now - sec * 1000).toISOString();
    expect(fmtElapsed(ago(83), now)).toBe("1:23");
    expect(fmtElapsed(ago(5 * 3600 + 2 * 60 + 3), now)).toBe("5:02:03");
    expect(fmtElapsed("мусор", now)).toBe("");
  });
});

describe("fmtSource / srcTitle (этап 10)", () => {
  it("номер GUI-задачи, короткий id чата и пустой источник", () => {
    expect(fmtSource({ session_id: null, task_id: 7 })).toBe("задача #7");
    expect(fmtSource({ session_id: "abcd1234", task_id: null })).toBe("чат abcd");
    expect(fmtSource({ session_id: null, task_id: null })).toBe("");
    expect(fmtSource(undefined)).toBe("");
    // номер задачи важнее сессии: он конкретнее
    expect(fmtSource({ session_id: "abcd1234", task_id: 7 })).toBe("задача #7");
    expect(srcTitle({ session_id: "abcd1234ef56", task_id: null })).toBe("чат abcd1234ef56");
    expect(srcTitle({ session_id: null, task_id: 7 })).toBe("GUI-задача #7");
    expect(srcTitle(undefined)).toBe("");
  });
});
