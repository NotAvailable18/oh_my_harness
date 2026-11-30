import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import App from "./App";

describe("App mount", () => {
  it("shows projects, then turns the list into sessions of the chosen project", async () => {
    render(<App />);
    await waitFor(
      () => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0),
      { timeout: 4000 },
    );
    expect(screen.getAllByText(/Метрики/i).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0);

    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);

    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    expect(screen.getAllByText(/Собрать GUI по UI_Plan/i).length).toBeGreaterThan(0);
  }, 15000);

  it("⋯ на карточке проекта открывает своё окно архивации (не браузерный confirm)", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const chev = screen.getAllByTitle("Архивировать проект")[0];
    fireEvent.click(chev);
    await waitFor(() => expect(screen.getAllByText("Архивировать проект?").length).toBeGreaterThan(0));
    expect(screen.getAllByText("В архив").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Отмена").length).toBeGreaterThan(0);
  }, 15000);
});
