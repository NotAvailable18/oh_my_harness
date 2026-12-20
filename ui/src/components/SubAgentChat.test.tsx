import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SubAgentChat from "./SubAgentChat";
import { mockBackend } from "../lib/bridge";

// внимание: мок-суб-агенты в bridge.ts — модульное состояние, общее для тестов
// файла; отправка «возобновляет» не-исполняющегося агента (статус → running).
// Тесты написаны в порядке, где мутации одних не ломают другие.

describe("чат суб-агента как обычный", () => {
  it("открывает таймлайн и композер; завершившемуся сообщение возобновляет цикл", async () => {
    const backend = mockBackend();
    render(<SubAgentChat backend={backend} workspaceId="ws-demo1" id="sub-mock-done" onBack={() => {}} />);
    // заголовок: имя и статус
    await waitFor(() => expect(screen.getByText("Собрать сведения о проекте")).toBeTruthy());
    expect(screen.getByText("готово")).toBeTruthy();
    // у завершившегося суб-агента нет кнопки остановки
    expect(screen.queryByText("■ стоп")).toBeNull();
    // краткая задача в подзаголовке
    expect(screen.getAllByText(/Прочитай README/).length).toBeGreaterThan(0);
    // таймлайн: user-блок с задачей и карандаш правки
    const edit = document.querySelector(".suba-edit");
    expect(edit).not.toBeNull();
    // композер: отправка завершившемуся суб-агенту — цикл возобновлён
    const ta = screen.getByPlaceholderText(/сообщение суб-агенту/) as HTMLTextAreaElement;
    fireEvent.change(ta, { target: { value: "продолжай, осталось немного" } });
    fireEvent.click(screen.getByText("➤"));
    await waitFor(() => expect(screen.getByText("субагент возобновлён")).toBeTruthy());
    // поле очищено после отправки
    expect(ta.value).toBe("");
  });

  it("исполняющемуся сообщение уходит в очередь", async () => {
    const backend = mockBackend();
    render(<SubAgentChat backend={backend} workspaceId="ws-demo1" id="sub-mock-run" onBack={() => {}} />);
    await waitFor(() => expect(screen.getByText("выполняется")).toBeTruthy());
    const ta = screen.getByPlaceholderText(/сообщение суб-агенту/) as HTMLTextAreaElement;
    fireEvent.change(ta, { target: { value: "подсказка" } });
    fireEvent.click(screen.getByText("➤"));
    await waitFor(() => expect(screen.getByText("сообщение доставлено в очередь")).toBeTruthy());
  });

  it("карандаш на user-блоке возвращает текст в композер", async () => {
    const backend = mockBackend();
    render(<SubAgentChat backend={backend} workspaceId="ws-demo1" id="sub-mock-run" onBack={() => {}} />);
    await waitFor(() => expect(screen.getAllByText(/Проверь Cargo/).length).toBeGreaterThan(0));
    fireEvent.click(document.querySelector(".suba-edit")!);
    const ta = screen.getByPlaceholderText(/сообщение суб-агенту/) as HTMLTextAreaElement;
    expect(ta.value).toContain("Проверь Cargo.toml");
  });

  it("«■ стоп» останавливает исполняющегося суб-агента", async () => {
    const backend = mockBackend();
    render(<SubAgentChat backend={backend} workspaceId="ws-demo1" id="sub-mock-run" onBack={() => {}} />);
    await waitFor(() => expect(screen.getByText("■ стоп")).toBeTruthy());
    fireEvent.click(screen.getByText("■ стоп"));
    await waitFor(() => expect(screen.getByText("остановлен")).toBeTruthy());
    expect(screen.queryByText("■ стоп")).toBeNull();
  });

  it("«← назад» зовёт onBack", async () => {
    const backend = mockBackend();
    let back = 0;
    render(<SubAgentChat backend={backend} workspaceId="ws-demo1" id="sub-mock-done" onBack={() => (back += 1)} />);
    await waitFor(() => expect(screen.getByText("← назад")).toBeTruthy());
    fireEvent.click(screen.getByText("← назад"));
    expect(back).toBe(1);
  });
});