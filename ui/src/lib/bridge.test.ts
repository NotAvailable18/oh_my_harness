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

  it("loadSession отдаёт таймлайн с завершённым инструментом", async () => {
    const raw = await b.loadSession("ws-demo1", "s-1001");
    expect(raw.length).toBeGreaterThanOrEqual(3);
    expect(raw[0].kind).toBe("user");
    const tool = raw.find((x) => x.kind === "tool");
    expect(tool?.meta?.done).toBe(true);
    expect(typeof tool?.meta?.output).toBe("string");
  });

  it("нативный микрофон (mock) отдаёт WAV в base64", async () => {
    await b.micStart();
    const rec = await b.micStop();
    expect(rec.wav_b64.startsWith("UklGR")).toBe(true); // «RIFF» в base64
    expect(rec.sample_rate).toBeGreaterThan(0);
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

  it("архив не теряет проект: вернуть = снова в списке с сессиями", async () => {
    const ws = await b.listWorkspaces();
    const target = ws[0];
    const before = await b.listSessions(target.id);
    const rec = await b.archiveWorkspace(target.id);
    expect(rec.sessions).toBe(before.length);
    expect((await b.listWorkspaces()).some((w) => w.id === target.id)).toBe(false);
    expect((await b.listArchives()).length).toBe(1);
    const back = await b.restoreWorkspace(target.id);
    expect(back.id).toBe(target.id);
    expect((await b.listSessions(target.id)).length).toBe(before.length);
    expect((await b.listArchives()).length).toBe(0);
  });

  it("readImage отдаёт data: URL для temp/ и shots/, null для исходников", async () => {
    expect(await b.readImage("ws-demo1", "temp/20261130-183031_monitor.png")).toMatch(/^data:image\/png;base64,/);
    expect(await b.readImage("ws-demo1", "shots/20261130-183031_monitor.png")).toMatch(/^data:image\/png;base64,/);
    expect(await b.readImage("ws-demo1", "src/tools.rs")).toBeNull();
  });

  it("runs a full scripted turn: reasoning → tools (ls + pwsh exec) → answer → stats", async () => {
    await b.runTurn("ws-demo1", "s-1001", "покажи структуру");
    const types = events.map((e) => e.type);
    expect(types.filter((t) => t === "round")).toHaveLength(3);
    expect(types.filter((t) => t === "reasoning").length).toBe(7);
    expect(types.filter((t) => t === "delta")).toHaveLength(3);
    expect(types[types.length - 1]).toBe("done");

    const starts = events.filter((e) => e.type === "tool_start").map((e) => ("name" in e ? e.name : ""));
    expect(starts).toEqual(["list_dir", "exec"]);
    const ends = events.filter((e) => e.type === "tool_end");
    expect(ends.every((e) => "ok" in e && e.ok)).toBe(true);
    const execCall = events.find((e) => e.type === "tool_start" && "name" in e && e.name === "exec");
    const args = execCall && "arguments" in execCall ? execCall.arguments : "";
    expect(args).toContain("cargo test");
    expect(args).toContain("powershell");
    // вывод exec приходит целиком — UI показывает его сворачиваемым блоком
    const execOut = ends.find((e) => "name" in e && e.name === "exec");
    const out = execOut && "output" in execOut ? execOut.output : "";
    expect(out).toContain("test result: ok");
    expect(out.length).toBeGreaterThan(400);

    const turnEnd = events.find((e) => e.type === "turn_end");
    expect(turnEnd && "stats" in turnEnd ? turnEnd.stats.rounds : 0).toBe(3);
    expect(turnEnd && "stats" in turnEnd ? turnEnd.stats.provider_tok_per_sec : 0).toBeCloseTo(32.6);
    // живой учёт: каждый раунд отдаёт partial-снимок, turn_end закрывает тот же ход
    const roundEnds = events.filter((e) => e.type === "round_end");
    expect(roundEnds).toHaveLength(3);
    expect(roundEnds.every((e) => "stats" in e && e.stats.partial === true)).toBe(true);
    expect(turnEnd && "stats" in turnEnd ? turnEnd.stats.partial : true).toBe(false);
    expect((events.at(-1) as { error: string | null }).error).toBeNull();
  });

  it("вложения: ход с картинкой и голосом даёт notice и растит счётчик сообщений", async () => {
    const before = (await b.listSessions("ws-demo1")).find((s) => s.id === "s-1001")!.messages;
    await b.runTurn("ws-demo1", "s-1001", "глянь картинку", [
      { kind: "image", name: "shot.png", mime: "image/png", size: 1234, data: "AAA" },
      { kind: "audio", name: "voice.webm", mime: "audio/webm", size: 2048, data: "BBB" },
    ]);
    const notice = events.find((e) => e.type === "notice");
    expect(notice && "text" in notice ? notice.text : "").toContain("shot.png");
    expect(notice && "text" in notice ? notice.text : "").toContain("voice.webm");
    const after = (await b.listSessions("ws-demo1")).find((s) => s.id === "s-1001")!.messages;
    expect(after).toBeGreaterThan(before);
  });

  it("profiles: list, edit prompt/tools, delete only custom, session lock", async () => {
    const list = await b.listProfiles();
    expect(list.length).toBeGreaterThanOrEqual(3);
    expect(list.find((x) => x.id === "review")?.tools).toEqual(["read_file", "list_dir"]);

    await b.saveProfile({
      id: "gui-tester",
      name: "Тестировщик UI",
      description: "собирает GUI и снимает окно",
      prompt: "Проверяй интерфейс скриншотами.",
      tools: ["exec", "screenshot", "read_file"],
      builtin: false,
    });
    const after = await b.listProfiles();
    expect(after.find((x) => x.id === "gui-tester")?.prompt).toBe("Проверяй интерфейс скриншотами.");

    await expect(b.deleteProfile("codex")).rejects.toThrow();
    expect(await b.deleteProfile("gui-tester")).toBe(true);

    await b.setSessionProfile("ws-demo1", "s-1003", "review");
    const sess = await b.listSessions("ws-demo1");
    expect(sess.find((x) => x.id === "s-1003")?.profile).toBe("review");
    await expect(b.setSessionProfile("ws-demo1", "s-1001", "review")).rejects.toThrow();
  });

  it("unsubscribes cleanly", async () => {
    const off = b.onEvent(() => events.push({ type: "notice", text: "extra" }));
    off();
    await b.runTurn("ws-demo1", "s-1001", "x");
    expect(events.some((e) => e.type === "notice")).toBe(false);
  });
});
