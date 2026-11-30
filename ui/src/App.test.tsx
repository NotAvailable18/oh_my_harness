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
    // чат не открывается сам: вместо него панель проекта
    expect(screen.getAllByText(/Карта проекта/).length).toBeGreaterThan(0);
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
    expect(screen.getAllByText(/ток\/с/).length).toBeGreaterThan(0);

    // клик по плитке «контекст» — своя панель с разбивкой запроса
    fireEvent.click(screen.getByTitle("занятый контекст — клик для разбивки"));
    await waitFor(() => expect(screen.getAllByText("Tool definitions").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText("System prompt").length).toBeGreaterThan(0);
    expect(screen.getAllByText("сжать сейчас (/compact)").length).toBeGreaterThan(0);

    // плитка «сессия» — отдельная панель со временем модели и TTFT
    fireEvent.click(screen.getByTitle("статистика сессии — клик для подробностей"));
    await waitFor(() => expect(screen.getAllByText("Статистика сессии").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText("Время модели").length).toBeGreaterThan(0);
    // разбивка контекста при этом закрылась: каждая плитка — своё меню
    expect(screen.queryAllByText("Tool definitions")).toHaveLength(0);
  }, 30000);

  it("открытие старой сессии восстанавливает ходы и токены из её метрик", async () => {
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

    // назад к списку проектов и снова открываем ту же сессию: метрики берутся из сессии,
    // а не из событий живого хода (ноду проекта берём заново — список перерисовался)
    fireEvent.click(screen.getByText("← проекты"));
    await waitFor(() => expect(screen.getAllByText(/oh_my_harness/).length).toBeGreaterThan(0));
    const card2 = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card2) throw new Error("карточка проекта не найдена");
    fireEvent.click(card2);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    const rows = [...document.querySelectorAll(".card")];
    const row = rows.find((r) => /Собрать GUI/.test(r.textContent ?? ""));
    if (!row) throw new Error("строка длинной сессии не найдена");
    fireEvent.click(row);
    // метрики берутся из сохранённой сессии, а не из событий живого хода
    await waitFor(() => expect(screen.getAllByText(/ход\./).length).toBeGreaterThan(0), { timeout: 4000 });
    expect(screen.getAllByText(/шагов/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/токены/i).length).toBeGreaterThan(0);

    // `/compact` в поле ввода — ручное сжатие: сначала «сжимаю…», потом «сжат: N сообщений»
    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "/compact" },
    });
    fireEvent.click(screen.getByTitle("отправить"));
    await waitFor(() => expect(screen.getAllByText(/контекст сжат: \d+ сообщений/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    expect(screen.getAllByText(/чат полный/).length).toBeGreaterThan(0);
  }, 30000);

  it("пикер раздумий в чате берёт уровни из таблицы модели и пишет выбор в модель", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByText("начать чат"));
    await waitFor(() => expect(screen.getAllByText(/О чём поговорим\?/).length).toBeGreaterThan(0), { timeout: 4000 });

    const pill = screen.getByTitle(/Уровень раздумий этой модели/);
    fireEvent.click(pill);
    // список уровней — из таблицы модели, плюс нормальный пункт «выключить»
    await waitFor(() => expect(screen.getAllByText("в API: medium").length).toBeGreaterThan(0), { timeout: 4000 });
    expect(screen.getAllByText("выключить раздумья").length).toBeGreaterThan(0);
    expect(screen.queryAllByText("в API: off")).toHaveLength(0);

    fireEvent.click(screen.getAllByText("low")[0]);
    await waitFor(() => expect(screen.getAllByText(/⚡ low/).length).toBeGreaterThan(0), { timeout: 4000 });

    fireEvent.click(screen.getByTitle(/Уровень раздумий этой модели/));
    fireEvent.click(screen.getAllByText("выключить раздумья")[0]);
    await waitFor(() => expect(screen.getAllByText(/⚡ выкл/).length).toBeGreaterThan(0), { timeout: 4000 });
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
    fireEvent.click(screen.getByText("начать чат"));
    await waitFor(() => expect(screen.getAllByPlaceholderText("Написать сообщение… — Enter").length).toBeGreaterThan(0), {
      timeout: 4000,
    });

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    await waitFor(() => expect(screen.getAllByText(/ход\./).length).toBeGreaterThan(0), { timeout: 12000 });
    expect(screen.getAllByText(/шагов/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/токены|tok/i).length).toBeGreaterThan(0);
  }, 25000);

  it("панель проекта: README, стек, карта и сборка Project_Docs выбранной моделью", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/npm run tauri dev/).length).toBeGreaterThan(0), { timeout: 6000 });
    expect(screen.getAllByText(/Карта проекта/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Tauri/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/папки `Project_Docs\/` нет/).length).toBeGreaterThan(0);

    fireEvent.click(screen.getByText("собрать информацию о проекте"));
    await waitFor(() => expect(screen.getAllByText(/Project_Docs\/01_obzor\.md/).length).toBeGreaterThan(0), {
      timeout: 12000,
    });

    // назад к проектам и снова в проект: панель показывает собранные документы
    fireEvent.click(screen.getAllByText(/← проекты/)[0]);
    await waitFor(() => expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0));
    const card2 = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card2) throw new Error("карточка проекта не найдена повторно");
    fireEvent.click(card2);
    await waitFor(() => expect(screen.getAllByText("01_obzor.md").length).toBeGreaterThan(0), { timeout: 6000 });
  }, 30000);
});
