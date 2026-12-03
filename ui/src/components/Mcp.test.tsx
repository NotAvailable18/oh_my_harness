import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import Mcp from "./Mcp";
import Profiles from "./Profiles";
import { mockBackend } from "../lib/bridge";

describe("MCP: реестр серверов", () => {
  it("показывает серверы и их инструменты", async () => {
    const backend = mockBackend();
    const { container } = render(<Mcp backend={backend} busy={false} setBusy={() => {}} />);
    await waitFor(() => expect(container.textContent).toContain("Файлы"));
    expect(container.textContent).toContain("mcp__filesystem__read_file");
    // сервер без инструментов говорит, что список надо запросить
    expect(container.textContent).toContain("список пуст — нажми");
  });

  it("добавление сервера попадает в реестр", async () => {
    const backend = mockBackend();
    const { container } = render(<Mcp backend={backend} busy={false} setBusy={() => {}} />);
    const id = screen.getByPlaceholderText("filesystem");
    const command = screen.getByPlaceholderText("команда: node, npx, uvx");
    fireEvent.change(id, { target: { value: "weather" } });
    fireEvent.change(command, { target: { value: "node" } });
    fireEvent.click(screen.getByText("Добавить сервер"));
    await waitFor(() => expect(container.textContent).toContain("weather"));
    const list = await backend.listMcp();
    expect(list.map((s) => s.id)).toContain("weather");
  });

  it("плохой id не проходит", async () => {
    const backend = mockBackend();
    const { container } = render(<Mcp backend={backend} busy={false} setBusy={() => {}} />);
    await waitFor(() => expect(container.textContent).toContain("Файлы"));
    fireEvent.change(screen.getByPlaceholderText("filesystem"), { target: { value: "Bad-Id" } });
    fireEvent.change(screen.getByPlaceholderText("команда: node, npx, uvx"), { target: { value: "node" } });
    fireEvent.click(screen.getByText("Добавить сервер"));
    await waitFor(() => expect(container.textContent).toContain("строчные буквы"));
    expect((await backend.listMcp()).length).toBe(2);
  });

  it("удаление убирает сервер из реестра", async () => {
    const backend = mockBackend();
    const { container } = render(<Mcp backend={backend} busy={false} setBusy={() => {}} />);
    await waitFor(() => expect(container.textContent).toContain("Память"));
    const row = Array.from(container.querySelectorAll(".mcp-row")).find((r) => r.textContent?.includes("Память"))!;
    fireEvent.click(row.querySelector("button.danger")!);
    await waitFor(() => expect(container.textContent).not.toContain("Память"));
    const left = await backend.listMcp();
    expect(left.map((s) => s.id)).toEqual(["filesystem"]);
  });
});

describe("Профиль: MCP включается точечно", () => {
  it("галочка сервера сохраняется в профиле, без галочки MCP выключен", async () => {
    const backend = mockBackend();
    const { container } = render(<Profiles backend={backend} defaultId="codex" onDefault={async () => {}} busy={false} setBusy={() => {}} />);
    await waitFor(() => expect(container.textContent).toContain("Кодер"));
    // в списке видно, что MCP выключен
    expect(container.textContent).toContain("MCP: выключен");

    fireEvent.click(screen.getByText("＋ Новый профиль"));
    fireEvent.change(screen.getByPlaceholderText("gui-tester"), { target: { value: "ops" } });
    fireEvent.change(screen.getByPlaceholderText("Тестировщик UI"), { target: { value: "Оператор" } });
    const box = Array.from(container.querySelectorAll(".checks.tools label")).find((l) => l.textContent?.includes("filesystem"))!;
    fireEvent.click(box.querySelector("input")!);
    await waitFor(() => expect(container.textContent).toContain("1 из 2"));
    fireEvent.click(screen.getByText("Сохранить профиль"));
    await waitFor(async () => {
      const saved = (await backend.listProfiles()).find((p) => p.id === "ops");
      expect(saved?.mcp).toEqual(["filesystem"]);
    });
  });
});
