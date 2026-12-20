import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SubAgentsPanel from "./SubAgents";
import { mockBackend } from "../lib/bridge";
import type { Workspace } from "../types";

const WS: Workspace[] = [{ id: "ws1", name: "Мой проект", path: "D:/proj", added_at: "2026-01-01T00:00:00Z" }];

async function mount(
  defaultWsId: string | null = "ws1",
  workspaces: Workspace[] = WS,
  onOpen?: (id: string) => void,
) {
  const backend = mockBackend();
  const utils = render(
    <SubAgentsPanel backend={backend} workspaces={workspaces} defaultWsId={defaultWsId} onOpen={onOpen} />,
  );
  // ждём именно загруженный реестр (или осознанное пустое состояние), а не
  // первый кадр с items=[] — иначе проверка гоняется с загрузкой мока
  await waitFor(() => {
    const t = document.body.textContent ?? "";
    expect(t.includes("Собрать сведения о проекте") || t.includes("выбери проект")).toBe(true);
  });
  return { backend, ...utils };
}

describe("панель «Суб-агенты»", () => {
  it("показывает реестр со статусами", async () => {
    const { container } = await mount();
    expect(container.textContent).toContain("Собрать сведения о проекте");
    expect(container.textContent).toContain("готово");
    expect(container.textContent).toContain("Проверить зависимости");
    expect(container.textContent).toContain("выполняется");
    // итог готового виден в карточке
    expect(container.textContent).toContain("Сводка записана в summary.md");
  });

  it("клик по карточке сразу открывает чат суб-агента (onOpen), предпоказа нет", async () => {
    const opened: string[] = [];
    const { container } = await mount("ws1", WS, (id) => opened.push(id));
    fireEvent.click(screen.getByText("Собрать сведения о проекте"));
    expect(opened).toHaveLength(1);
    // встроенного чата-превью в панели больше нет
    expect(container.querySelector(".sub-chat")).toBeNull();
    expect(container.textContent).not.toContain("← к списку");
  });

  it("стоп на исполняющемся суб-агенте гасит его", async () => {
    const { container } = await mount();
    fireEvent.click(screen.getByText("■ стоп"));
    await waitFor(() => {
      expect(container.textContent).toContain("остановлен");
    });
    // после остановки кнопка стопа исчезает
    expect(screen.queryByText("■ стоп")).toBeNull();
  });

  it("без проекта просит выбрать проект", async () => {
    const { container } = await mount(null, []);
    expect(container.textContent).toContain("выбери проект");
  });
});
