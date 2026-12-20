import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import Settings from "./Settings";
import { mockBackend } from "../lib/bridge";

async function mountSettings() {
  const backend = mockBackend();
  const settings = await backend.getSettings();
  const appCfg = await backend.appCfgGet();
  const { container } = render(
    <Settings
      settings={settings}
      backend={backend}
      onClose={() => {}}
      onSaved={() => {}}
      appCfg={appCfg}
      onAppCfgSaved={() => {}}
    />,
  );
  return { backend, container };
}

describe("Settings: инструменты ассистента", () => {
  it("дефолтный набор отмечен, снятие галочки уходит в сохранённый config", async () => {
    const { backend } = await mountSettings();
    fireEvent.click(screen.getByText("Ассистент", { selector: ".set-nav button" }));
    await waitFor(() => expect(screen.getByText("Инструменты ассистента")).toBeTruthy());
    const box = (name: string) =>
      screen.getByText(name).closest("label")!.querySelector("input") as HTMLInputElement;
    // дефолтный набор: todo_start и transcribe отмечены, exec — нет
    await waitFor(() => expect(box("todo_start").checked).toBe(true));
    expect(box("transcribe").checked).toBe(true);
    expect(box("exec").checked).toBe(false);
    // снимаем todo_start
    fireEvent.click(box("todo_start"));
    await waitFor(() => expect(box("todo_start").checked).toBe(false));
    // сохраняем: config.json получает явный список без todo_start
    fireEvent.click(screen.getByText("Сохранить"));
    await waitFor(async () => {
      const cfg = await backend.appCfgGet();
      expect(cfg.secretary_tools).not.toBeNull();
      expect(cfg.secretary_tools).not.toContain("todo_start");
      expect(cfg.secretary_tools).toContain("transcribe");
    });
  });

  it("список с поиском: фильтр по имени и по описанию", async () => {
    await mountSettings();
    fireEvent.click(screen.getByText("Ассистент", { selector: ".set-nav button" }));
    await waitFor(() => expect(screen.getByText("Инструменты ассистента")).toBeTruthy());
    const search = screen.getByPlaceholderText(/поиск/i);
    // по описанию: «заметк» оставляет только note_*
    fireEvent.change(search, { target: { value: "заметк" } });
    await waitFor(() => expect(screen.queryByText("todo_start")).toBeNull());
    const row = screen.getByText("note_create").closest("label")!;
    expect(row.querySelector(".tool-desc")!.textContent).toContain("заметку");
    // по имени: префикс todo_ оставляет только todo_*
    fireEvent.change(search, { target: { value: "todo_" } });
    await waitFor(() => expect(screen.getByText("todo_start")).toBeTruthy());
    expect(screen.queryByText("note_list")).toBeNull();
    // пустой результат не роняет список
    fireEvent.change(search, { target: { value: "zzzz" } });
    await waitFor(() => expect(screen.getByText(/ничего не найдено/i)).toBeTruthy());
  });
});

describe("Settings: вкладка «Суб-агенты»", () => {
  it("лимит, рассуждения и своя модель уходят в config.json", async () => {
    const { backend } = await mountSettings();
    fireEvent.click(screen.getByText("Суб-агенты", { selector: ".set-nav button" }));
    await waitFor(() => expect(screen.getByText("Максимум одновременных суб-агентов")).toBeTruthy());
    const field = (title: string) => screen.getByText(title).parentElement!;

    // дефолты: 3 simultaneous, reasoning is same as main model, model is same as chat
    const num = field("Максимум одновременных суб-агентов").querySelector("input") as HTMLInputElement;
    expect(num.value).toBe("3");
    const rsel = field("Уровень рассуждений суб-агентов").querySelector("select") as HTMLSelectElement;
    expect(rsel.value).toBe("");
    const msel = field("Модель суб-агентов").querySelector("select") as HTMLSelectElement;
    expect(msel.value).toBe("");

    // ставим лимит 5, reasoning high, выбираем первую попавшуюся модель
    fireEvent.change(num, { target: { value: "5" } });
    fireEvent.change(rsel, { target: { value: "high" } });
    const opt = Array.from(msel.options).find((o) => o.value !== "");
    expect(opt, "у мок-провайдера должна быть хотя бы одна модель").toBeTruthy();
    fireEvent.change(msel, { target: { value: opt!.value } });

    fireEvent.click(screen.getByText("Сохранить"));
    await waitFor(async () => {
      const cfg = await backend.appCfgGet();
      expect(cfg.subagents?.max_concurrent).toBe(5);
      expect(cfg.subagents?.reasoning_effort).toBe("high");
      const [pid, mid] = opt!.value.split("::");
      expect(cfg.subagents?.model).toEqual({ provider_id: pid, model_id: mid });
    });
  });

  it("нулевой лимит сохраняется как 0 (delegation prohibited)", async () => {
    const { backend } = await mountSettings();
    fireEvent.click(screen.getByText("Суб-агенты", { selector: ".set-nav button" }));
    await waitFor(() => expect(screen.getByText("Максимум одновременных суб-агентов")).toBeTruthy());
    const num = screen.getByText("Максимум одновременных суб-агентов").parentElement!.querySelector("input") as HTMLInputElement;
    fireEvent.change(num, { target: { value: "0" } });
    fireEvent.click(screen.getByText("Сохранить"));
    await waitFor(async () => {
      const cfg = await backend.appCfgGet();
      expect(cfg.subagents?.max_concurrent).toBe(0);
    });
  });
});
