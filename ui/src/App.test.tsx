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
    expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0);
    // панель инспектора по умолчанию свёрнута (остаётся в DOM, но closed)
    expect(document.querySelectorAll(".insp.closed").length).toBe(1);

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

  it("проект открывает список сессий, но саму сессию не раскрывает", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    // чат остаётся пустым: сессия не выбрана сама
    expect(screen.getAllByText(/О чём поговорим\?/).length).toBe(1);
    expect(document.querySelectorAll(".card.active")).toHaveLength(0);
  }, 15000);

  it("клик по сессии грузит историю, повторный клик по открытой — не перезагружает", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const row = document.querySelectorAll(".card")[1];
    if (!row) throw new Error("строка сессии не найдена");
    fireEvent.click(row);
    await waitFor(
      () => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0),
      { timeout: 6000 },
    );
    expect(screen.getAllByText(/В src\/ лежит ядро/).length).toBeGreaterThan(0);

    // повторный клик по уже открытой сессии: история не моргает и не перечитывается
    fireEvent.click(row);
    expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0);

    // назад к проектам и снова клик по той же сессии — история должна вернуться
    fireEvent.click(screen.getAllByText(/← проекты/)[0]);
    await waitFor(() => expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0));
    const card2 = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card2) throw new Error("карточка проекта не найдена повторно");
    fireEvent.click(card2);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    const again = document.querySelectorAll(".card")[1];
    if (!again) throw new Error("строка сессии снова не найдена");
    fireEvent.click(again);
    await waitFor(
      () => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0),
      { timeout: 6000 },
    );
  }, 30000);

  it("после хода появляется строка метрик ответа и панель с разбивкой контекста", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByText("Создать сессию"));
    await waitFor(() => expect(screen.getAllByText(/О чём поговорим\?/).length).toBe(1));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    await waitFor(() => expect(screen.getAllByText(/токенов/).length).toBeGreaterThan(0), { timeout: 12000 });
    expect(screen.getAllByText(/остановка: EOS \/ stop/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/tok\/s/).length).toBeGreaterThan(0);

    // клик по нижней панели — подробное меню с разбивкой контекста
    fireEvent.click(screen.getByTitle("метрики сессии — клик для подробностей"));
    await waitFor(() => expect(screen.getAllByText("Tool definitions").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText("System prompt").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Время инструментов").length).toBeGreaterThan(0);
  }, 30000);

  it("панель открывается по кнопке, а после хода под композером появляется строка метрик", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    fireEvent.click(screen.getByText("⧈ панель"));
    await waitFor(() => expect(document.querySelectorAll(".insp:not(.closed)").length).toBe(1));
    fireEvent.click(screen.getByText("⧈ панель"));
    await waitFor(() => expect(document.querySelectorAll(".insp.closed").length).toBe(1));

    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    await waitFor(() => expect(screen.getAllByText(/ход\./).length).toBeGreaterThan(0), { timeout: 12000 });
    expect(screen.getAllByText(/шагов/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/токены|tok/i).length).toBeGreaterThan(0);
  }, 25000);
});
