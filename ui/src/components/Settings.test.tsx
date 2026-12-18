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
