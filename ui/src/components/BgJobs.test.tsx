import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import BgJobs, { fmtElapsed } from "./BgJobs";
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

describe("полоска фоновых задач (BgJobs)", () => {
  it("пустой список не рисует ничего", async () => {
    const { api } = fakeApi([]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => {
      expect(container.textContent).toBe("");
    });
  });

  it("bg=null не рисует ничего", () => {
    const { container } = render(<BgJobs bg={null} />);
    expect(container.textContent).toBe("");
  });

  it("чипы с командами и состояниями", async () => {
    const { api } = fakeApi([running, done]);
    const { container } = render(<BgJobs bg={api} />);
    // ждём загруженный список, а не первый кадр
    await waitFor(() => {
      expect(container.textContent).toContain("ping 127.0.0.1 -t");
    });
    expect(container.textContent).toContain("cargo build --release");
    // у исполняющейся вместо слова — живое время «м:сс» (тут 1:05 при started 65s назад)
    expect(container.textContent).toMatch(/\d+:\d\d/);
    expect(container.textContent).toContain("готово (0)");
    // у исполняющейся есть кнопка стопа, у готовой — нет
    expect(screen.getAllByTitle("остановить задачу")).toHaveLength(1);
  });

  it("клик по чипу открывает drawer с логом", async () => {
    const { api } = fakeApi([running]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.textContent).toContain("ping 127.0.0.1 -t"));
    fireEvent.click(screen.getByText("ping 127.0.0.1 -t"));
    await waitFor(() => {
      expect(container.textContent).toContain("лог задачи bg-1: привет из мира bg");
    });
    // повторный клик — drawer закрывается
    fireEvent.click(screen.getByText("ping 127.0.0.1 -t"));
    await waitFor(() => {
      expect(container.textContent).not.toContain("привет из мира bg");
    });
  });

  it("кнопка ✕ останавливает задачу", async () => {
    const { api, stopped } = fakeApi([running]);
    const { container } = render(<BgJobs bg={api} />);
    await waitFor(() => expect(container.textContent).toContain("ping 127.0.0.1 -t"));
    fireEvent.click(screen.getByTitle("остановить задачу"));
    await waitFor(() => {
      expect(stopped).toEqual(["bg-1"]);
      expect(container.textContent).toContain("остановлена");
    });
    // после остановки кнопки стопа больше нет
    expect(screen.queryAllByTitle("остановить задачу")).toHaveLength(0);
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