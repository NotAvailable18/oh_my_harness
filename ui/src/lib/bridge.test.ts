import { beforeEach, describe, expect, it } from "vitest";
import { mockBackend } from "./bridge";
import type { MohEvent } from "../types";

describe("mock backend (screenshots/tests without live requests)", () => {
  let b: ReturnType<typeof mockBackend>;
  let events: MohEvent[];

  beforeEach(() => {
    b = mockBackend();
    events = [];
    b.onEvent((e) => events.push(e));
  });

  it("lists workspaces and sessions", async () => {
    const ws = await b.listWorkspaces();
    expect(ws.length).toBeGreaterThanOrEqual(2);
    const sessions = await b.listSessions(ws[0].id);
    expect(sessions.length).toBeGreaterThan(0);
    expect(sessions[0].title).toBeTruthy();
  });

  it("creates a session at the top of the list", async () => {
    const created = await b.createSession("ws-demo1", "тестовая");
    const list = await b.listSessions("ws-demo1");
    expect(list[0].id).toBe(created.id);
    expect(list[0].title).toBe("тестовая");
  });

  it("fetches models and marks vision", async () => {
    const models = await b.fetchModels("local");
    expect(models.length).toBe(3);
    expect(models.some((m) => m.images === true)).toBe(true);
    const s = await b.getSettings();
    expect(s.providers.find((p) => p.id === "local")?.selected_model).toBe(models[0].id);
  });

  it("runs a full scripted turn: reasoning → tool → answer → stats", async () => {
    await b.runTurn("ws-demo1", "s-1001", "покажи структуру");
    const types = events.map((e) => e.type);
    expect(types.filter((t) => t === "round")).toHaveLength(2);
    expect(types.filter((t) => t === "reasoning").length).toBe(7);
    expect(types.filter((t) => t === "delta")).toHaveLength(3);
    expect(types[types.length - 1]).toBe("done");

    const toolStart = events.find((e) => e.type === "tool_start");
    expect(toolStart && "name" in toolStart ? toolStart.name : "").toBe("list_dir");
    const toolEnd = events.find((e) => e.type === "tool_end");
    expect(toolEnd && "ok" in toolEnd ? toolEnd.ok : false).toBe(true);

    const turnEnd = events.find((e) => e.type === "turn_end");
    expect(turnEnd && "stats" in turnEnd ? turnEnd.stats.rounds : 0).toBe(2);
    expect(turnEnd && "stats" in turnEnd ? turnEnd.stats.provider_tok_per_sec : 0).toBeCloseTo(32.6);
    expect((events.at(-1) as { error: string | null }).error).toBeNull();
  });

  it("unsubscribes cleanly", async () => {
    const off = b.onEvent(() => events.push({ type: "notice", text: "extra" }));
    off();
    await b.runTurn("ws-demo1", "s-1001", "x");
    expect(events.some((e) => e.type === "notice")).toBe(false);
  });
});
