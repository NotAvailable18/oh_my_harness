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
    // правая панель при запуске закрыта: открывается кнопкой «панель» в шапке чата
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

  it("клик по сессии грузит историю; повторный клик — выход к панели проекта", async () => {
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

    // повторный клик по открытой сессии — выход на главную проекта
    fireEvent.click(row);
    await waitFor(() => expect(screen.getAllByText(/Карта проекта/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.queryAllByText(/покажи структуру проекта/)).toHaveLength(0);

    // и повторное открытие — история возвращается
    const again = document.querySelectorAll(".card")[1];
    if (!again) throw new Error("строка сессии снова не найдена");
    fireEvent.click(again);
    await waitFor(
      () => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0),
      { timeout: 6000 },
    );
  }, 30000);

  it("клик по закреплённому проекту — выход из открытой сессии к панели", async () => {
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

    const pinned = document.querySelector(".pinned-card.clickable");
    if (!pinned) throw new Error("закреплённая карточка проекта не найдена");
    fireEvent.click(pinned);
    await waitFor(() => expect(screen.getAllByText(/Карта проекта/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.queryAllByText(/покажи структуру проекта/)).toHaveLength(0);
  }, 30000);

  it("сессия в архив и обратно; удаление через своё окно подтверждения", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const guiRow = () =>
      [...document.querySelectorAll(".card")].find((r) => /Собрать GUI/.test(r.textContent ?? ""));
    const row = guiRow();
    if (!row) throw new Error("строка сессии не найдена");

    // архив: точки → пункт меню, сессия уходит из списка в «Архив сессий»
    const dots = row.querySelector(".row-act");
    if (!dots) throw new Error("точки сессии не найдены");
    fireEvent.click(dots);
    const archBtn = [...document.querySelectorAll(".row-mi")].find((x) => /архив/i.test(x.textContent ?? ""));
    if (!archBtn) throw new Error("пункт «в архив» в меню не найден");
    fireEvent.click(archBtn);
    await waitFor(() => expect(screen.getAllByText("Архив сессий").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(guiRow()).toBeUndefined();
    // вернуть
    fireEvent.click(screen.getByText("Вернуть"));
    await waitFor(() => expect(guiRow()).toBeTruthy(), { timeout: 4000 });

    // удаление: точки → пункт «удалить сессию» — своё окно подтверждения, потом строка исчезает
    const dots2 = guiRow()?.querySelector(".row-act");
    if (!dots2) throw new Error("точки сессии не найдены");
    fireEvent.click(dots2);
    const delBtn = [...document.querySelectorAll(".row-mi")].find((x) => /удалить/i.test(x.textContent ?? ""));
    if (!delBtn) throw new Error("пункт «удалить» в меню не найден");
    fireEvent.click(delBtn);
    await waitFor(() => expect(screen.getAllByText("Удалить сессию?").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    fireEvent.click(screen.getByText("Удалить"));
    await waitFor(() => expect(guiRow()).toBeUndefined(), { timeout: 4000 });
  }, 30000);

  it("строки сессий: открытая сессия не перекрашивает модель чужих строк", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const rowOf = (title: string) =>
      [...document.querySelectorAll(".card")].find((r) => r.textContent?.includes(title))!;
    const modelText = (title: string) => rowOf(title).querySelector(".meta span")?.textContent;

    // у «новая сессия» своя привязка, у «Парсер размышлений» — нет, значит глобальная
    expect(modelText("новая сессия")).toBe("inking-2-mini-gsq-rco-iq3_s");
    expect(modelText("Парсер размышлений")).toBe("llama-3.3-70b");

    // переключение активной сессии меняет только точку «открыта сейчас», модель строки остаётся
    fireEvent.click(rowOf("Парсер размышлений"));
    await waitFor(() => expect(modelText("Парсер размышлений")).toBe("llama-3.3-70b"), {
      timeout: 4000,
    });
    expect(modelText("новая сессия")).toBe("inking-2-mini-gsq-rco-iq3_s");

    fireEvent.click(rowOf("новая сессия"));
    await waitFor(() => expect(modelText("новая сессия")).toBe("inking-2-mini-gsq-rco-iq3_s"), {
      timeout: 4000,
    });
    expect(modelText("Парсер размышлений")).toBe("llama-3.3-70b");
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
    fireEvent.click(screen.getByTitle("Создать сессию"));
    // экран «новый чат»: выбор проекта и профиля над полем ввода
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    // ждём конца хода (partial-строка появляется раньше — на ней EOS ещё нет)
    await waitFor(() => expect(screen.getAllByText(/остановка: EOS \/ stop/).length).toBeGreaterThan(0), {
      timeout: 12000,
    });
    expect(screen.getAllByText(/ток\/с/).length).toBeGreaterThan(0);

    // клик по плитке «контекст» — своя панель с разбивкой запроса
    fireEvent.click(screen.getByTitle("занятый контекст — клик для разбивки"));
    await waitFor(() => expect(screen.getAllByText("Tool definitions").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText("System prompt").length).toBeGreaterThan(0);
    expect(screen.getAllByText("сжать сейчас (/compact)").length).toBeGreaterThan(0);
    expect(screen.getAllByText(/из окна модели|из настройки/).length).toBeGreaterThan(0);

    // плитка «сессия» — отдельная панель со временем модели и TTFT
    fireEvent.click(screen.getByTitle("статистика сессии — клик для подробностей"));
    await waitFor(() => expect(screen.getAllByText("Статистика сессии").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText("Время модели").length).toBeGreaterThan(0);
    // разбивка контекста при этом закрылась: каждая плитка — своё меню
    expect(screen.queryAllByText("Tool definitions")).toHaveLength(0);
  }, 30000);

  it("в новом диалоге метрики скрыты, пока данных нет; попап закрывается кнопкой", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByTitle("Создать сессию"));
    // экран «новый чат»: выбор проекта и профиля над полем ввода
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0));

    // хода ещё не было: ни строки метрик, ни строки «Метрики» на Start
    expect(document.querySelectorAll(".statbar")).toHaveLength(0);
    const add = document.querySelector(".tab.add")!;
    fireEvent.click(add);
    expect(Array.from(document.querySelectorAll(".startrow")).some((x) => x.textContent?.includes("Метрики"))).toBe(false);

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));
    await waitFor(() => expect(screen.getAllByText(/остановка: EOS \/ stop/).length).toBeGreaterThan(0), {
      timeout: 12000,
    });

    // данные пришли — строка и возможность открыть «Метрики» появились
    await waitFor(() => expect(document.querySelectorAll(".statbar")).toHaveLength(1));
    fireEvent.click(add);
    const rows = Array.from(document.querySelectorAll(".startrow"));
    const metricRow = rows.find((x) => x.textContent?.includes("Метрики"));
    expect(metricRow).toBeTruthy();
    fireEvent.click(metricRow!);
    expect(screen.queryAllByText("средняя скорость ответа").length).toBeGreaterThan(0);

    // разбивка — плавающее окно над строкой, закрывается своей кнопкой
    fireEvent.click(screen.getByTitle("занятый контекст — клик для разбивки"));
    await waitFor(() => expect(document.querySelectorAll(".sb-pop")).toHaveLength(1), { timeout: 4000 });
    const pop = document.querySelector(".sb-pop");
    fireEvent.click(pop!.querySelector(".sb-x")!);
    expect(document.querySelectorAll(".sb-pop")).toHaveLength(0);
  }, 30000);

  it("живой счёт: токены и строка метрик обновляются до конца хода", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByTitle("Создать сессию"));
    // экран «новый чат»: выбор проекта и профиля над полем ввода
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    // partial-строка появляется после первого раунда — ещё до turn_end
    await waitFor(() => expect(screen.getAllByText(/счёт идёт…/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    // плитка «токены» при этом уже не нулевая
    const tokTile = screen.getByTitle("токены за сессию — клик для разбивки");
    expect(tokTile.textContent).toMatch(/токены\d/);
    expect(tokTile.textContent).not.toMatch(/токены0/);

    // конец хода: partial-метка уходит, остаётся закрытая строка
    await waitFor(() => expect(screen.queryAllByText(/счёт идёт…/)).toHaveLength(0), { timeout: 12000 });
    expect(screen.getAllByText(/остановка: EOS \/ stop/).length).toBeGreaterThan(0);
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
    fireEvent.click(screen.getByTitle("Создать сессию"));
    // экран «новый чат»: выбор проекта и профиля над полем ввода
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "привет" },
    });
    fireEvent.click(screen.getByTitle("отправить"));
    await waitFor(() => expect(screen.getAllByText(/остановка: EOS \/ stop/).length).toBeGreaterThan(0), {
      timeout: 12000,
    });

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

  it("пикер размышлений в чате берёт уровни из таблицы модели и пишет выбор в модель", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByText("начать чат"));
    // экран «новый чат»: названия чата нет, выбор проекта и профиля над полем ввода
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0), { timeout: 4000 });

    // радио раздумий: молния — выкл, мозг — вкл; повторный клик по активному
    // мозгу открывает панель уровней; буква на мозге — уровень
    const brain = screen.getByRole("radio", { name: "Раздумья" });
    const bolt = screen.getByRole("radio", { name: "Без раздумий" });
    expect(brain.getAttribute("aria-checked")).toBe("true");
    fireEvent.click(brain);
    // список уровней — из таблицы модели
    await waitFor(() => expect(screen.getAllByText("в API: medium").length).toBeGreaterThan(0), { timeout: 4000 });
    expect(screen.queryAllByText("в API: off")).toHaveLength(0);

    fireEvent.click(screen.getAllByText("low")[0]);
    await waitFor(() => expect(screen.getAllByText("L").length).toBeGreaterThan(0), { timeout: 4000 });

    // выключение — молния; с выключенного мозг возвращает прошлый уровень
    fireEvent.click(bolt);
    await waitFor(() => expect(bolt.getAttribute("aria-checked")).toBe("true"), { timeout: 4000 });
    fireEvent.click(brain);
    await waitFor(() => expect(brain.getAttribute("aria-checked")).toBe("true"), { timeout: 4000 });
    expect(screen.getAllByText("L").length).toBeGreaterThan(0);
  }, 30000);

  it("панель открывается по кнопке, а после хода под композером появляется строка метрик", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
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

    // экран «новый чат»: шапки нет (это ещё не чат) — кнопки панели ещё нет
    expect(screen.queryAllByTitle("панель")).toHaveLength(0);

    // кнопка — только svg-иконка, доступна по title (живёт в шапке чата);
    // панель закрыта по умолчанию: клик открывает, второй закрывает, третий открывает снова
    await waitFor(() => expect(screen.getAllByTitle("панель").length).toBeGreaterThan(0), { timeout: 4000 });
    fireEvent.click(screen.getByTitle("панель"));
    await waitFor(() => expect(document.querySelectorAll(".insp:not(.closed)").length).toBe(1));
    fireEvent.click(screen.getByTitle("панель"));
    await waitFor(() => expect(document.querySelectorAll(".insp.closed").length).toBe(1));
    fireEvent.click(screen.getByTitle("панель"));
    await waitFor(() => expect(document.querySelectorAll(".insp:not(.closed)").length).toBe(1));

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
    // авто-сообщение сборки видно сразу, без перезахода в сессию
    await waitFor(() => expect(screen.getAllByText(/Собери информацию о проекте/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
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

  it("загруженные модели видны после закрытия и повторного открытия настроек", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    // «Настройки» есть и в сайдбаре, и на дашборде — клик по пункту сайдбара
    const navSettings = () =>
      [...document.querySelectorAll(".side-nav .nav-row")].find((r) =>
        r.textContent?.includes("Настройки"),
      ) as HTMLElement;
    fireEvent.click(navSettings());
    await waitFor(() => expect(screen.getAllByText("Настроить").length).toBeGreaterThan(0), { timeout: 4000 });
    fireEvent.click(screen.getAllByText("Настроить")[0]);
    fireEvent.click(screen.getByText("Загрузить доступные"));
    await waitFor(() => expect(screen.getAllByText(/загружено моделей: \d/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });

    // закрыть настройки и открыть заново: скачанная модель должна остаться
    fireEvent.click(screen.getByTitle("Закрыть"));
    await waitFor(() => expect(screen.queryAllByText("Настроить")).toHaveLength(0), { timeout: 4000 });
    fireEvent.click(navSettings());
    await waitFor(() => expect(screen.getAllByText("Настроить").length).toBeGreaterThan(0), { timeout: 4000 });
    fireEvent.click(screen.getAllByText("Настроить")[0]);
    // id модели живёт в input — искали по display value
    await waitFor(() => expect(screen.getAllByDisplayValue(/llama-3\.3-70b-instruct/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
  }, 30000);

  it("модель привязывается к сессии: выбор в чате не трогает другие сессии", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const rowOf = (re: RegExp) =>
      [...document.querySelectorAll(".card")].find((r) => re.test(r.textContent ?? ""));
    const pill = () => screen.getByTitle("Модель: поиск по всем провайдерам");

    // первая сессия: пилла показывает глобальную модель по умолчанию
    fireEvent.click(rowOf(/Собрать GUI/)!);
    await waitFor(() => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    expect(pill().textContent).toContain("llama-3.3-70b");

    // выбор deepseek — привязка к ЭТОЙ сессии
    fireEvent.click(pill());
    fireEvent.click(screen.getByText("deepseek-chat"));
    await waitFor(() => expect(pill().textContent).toContain("deepseek-chat"), { timeout: 4000 });

    // вторая сессия осталась с дефолтной моделью — выбор не расползся
    fireEvent.click(rowOf(/Парсер размышлений/)!);
    await waitFor(() => expect(pill().textContent).toContain("llama-3.3-70b"), { timeout: 4000 });

    // возврат в первую — привязка сохранилась
    fireEvent.click(rowOf(/Собрать GUI/)!);
    await waitFor(() => expect(pill().textContent).toContain("deepseek-chat"), { timeout: 4000 });
  }, 30000);

  it("ход в одной сессии не льётся в другую; во время ответа можно переключаться и выйти", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByTitle("Создать сессию"));
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0));

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "секрет хода альфа" },
    });
    fireEvent.click(screen.getByTitle("отправить"));
    await waitFor(() => expect(screen.getAllByText(/секрет хода альфа/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });

    const liveRowText = () =>
      [...document.querySelectorAll(".card")].find((r) => r.querySelector(".live"))?.textContent;
    // точка live — на сессии, где прямо сейчас идёт ход
    const runningRow = liveRowText();
    expect(runningRow).toBeTruthy();

    // прямо во время хода — переход к другой сессии: только её собственная история
    const rowB = [...document.querySelectorAll(".card")].find((r) => /Парсер размышлений/.test(r.textContent ?? ""));
    if (!rowB) throw new Error("строка сессии не найдена");
    fireEvent.click(rowB);
    await waitFor(() => expect(screen.getAllByText(/смотрю src/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    // точка не переезжает на открытую строку: ход идёт в другой сессии
    expect(liveRowText()).toBe(runningRow);
    // выждать: события чужого хода (тексты, метрики) не должны появиться здесь
    await new Promise((r) => setTimeout(r, 900));
    expect(screen.queryAllByText(/секрет хода альфа/)).toHaveLength(0);

    // и выход к панели проекта во время хода возможен
    const pinned = document.querySelector(".pinned-card.clickable");
    if (!pinned) throw new Error("закреплённая карточка проекта не найдена");
    fireEvent.click(pinned);
    await waitFor(() => expect(screen.getAllByText(/Карта проекта/).length).toBeGreaterThan(0), {
      timeout: 4000,
    });
  }, 30000);

  it("черновик «Новый чат»: модель переключается и достаётся созданной сессии", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const pill = () => screen.getByTitle("Модель: поиск по всем провайдерам");
    fireEvent.click(screen.getByTitle("Создать сессию"));
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0), { timeout: 4000 });

    // черновик: пилла показывает глобальную модель и ЕЁ МОЖНО переключить
    expect(pill().textContent).toContain("llama-3.3-70b");
    fireEvent.click(pill());
    fireEvent.click(screen.getByText("deepseek-chat"));
    await waitFor(() => expect(pill().textContent).toContain("deepseek-chat"), { timeout: 4000 });

    // первое сообщение создаёт сессию — она получает выбранную в черновике модель
    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "первое сообщение" },
    });
    fireEvent.click(screen.getByTitle("отправить"));
    await waitFor(() => expect(screen.queryByText("Новый чат")).toBeNull(), { timeout: 12000 });
    await waitFor(() => expect(pill().textContent).toContain("deepseek-chat"), { timeout: 4000 });
  }, 30000);

  it("иконка в шапке «Сессии» — только черновик: сессия появляется после первого сообщения", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const card = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!card) throw new Error("карточка проекта не найдена");
    fireEvent.click(card);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0));

    const rows = () => document.querySelectorAll(".sessions .card").length;
    const before = rows();
    fireEvent.click(screen.getByTitle("Создать сессию"));
    await waitFor(() => expect(screen.getAllByTitle("выбор проекта").length).toBeGreaterThan(0), { timeout: 4000 });

    // черновик: список не изменился, названия чата нет (это ещё не чат)
    expect(rows()).toBe(before);
    expect(screen.queryByText("Новый чат")).toBeNull();

    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "первое сообщение" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    // первое сообщение создаёт сессию — она появляется в списке и закрепляется в шапке
    await waitFor(() => expect(rows()).toBe(before + 1), { timeout: 12000 });
    await waitFor(() => expect(screen.queryByText("Новый чат")).toBeNull(), { timeout: 12000 });
  }, 30000);

  it("два вопроса сразу: карточка ждёт ответов, оба выбора уходят в ядро", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const proj = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!proj) throw new Error("карточка проекта не найдена");
    fireEvent.click(proj);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0), { timeout: 4000 });

    fireEvent.click(screen.getByTitle("Создать сессию"));
    fireEvent.change(screen.getByPlaceholderText("Написать сообщение… — Enter"), {
      target: { value: "спроси вариант" },
    });
    fireEvent.click(screen.getByTitle("отправить"));

    await waitFor(() => expect(document.querySelector(".qcard")).toBeTruthy(), { timeout: 15000 });
    const card = document.querySelector(".qcard") as HTMLElement;
    // mock спрашивает сразу два уточнения: в каждом — варианты модели и всегда
    // последний «свой вариант» (переключатель и поле) — итого восемь полей
    expect(card.querySelectorAll(".qgroup").length).toBe(2);
    expect(card.querySelectorAll("input").length).toBe(8);
    const send = card.querySelector("button") as HTMLButtonElement;
    expect(send.disabled).toBe(true);

    fireEvent.click(screen.getByLabelText("второй"));
    fireEvent.click(screen.getByLabelText("карточку"));
    expect(send.disabled).toBe(false);
    fireEvent.click(send);

    await waitFor(() => expect(card.querySelectorAll(".qans").length).toBe(2), { timeout: 15000 });
    expect(card.textContent).toContain("второй");
    expect(card.textContent).toContain("карточку");
  }, 40000);

  it("суб-агенты: дерево под активной сессией, архив и чат суб-агента из сайдбара", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    const proj = screen.getAllByText("oh_my_harness")[0].closest("button");
    if (!proj) throw new Error("карточка проекта не найдена");
    fireEvent.click(proj);
    await waitFor(() => expect(screen.getAllByText(/Сессии/i).length).toBeGreaterThan(0), {
      timeout: 4000,
    });

    // открываем сессию s-1001: у неё в моке есть исполняющийся суб-агент
    const row = screen.getAllByText("Собрать GUI по UI_Plan")[0].closest("button");
    if (!row) throw new Error("строка сессии не найдена");
    fireEvent.click(row);
    await waitFor(() => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });

    // под активной сессией — живой суб-агент с индикатором и кнопкой остановки
    await waitFor(() => expect(screen.getAllByText("Проверить зависимости").length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    const live = document.querySelector(".subtree .subrow.live");
    expect(live).not.toBeNull();
    expect(live?.querySelector(".subdot.live")).not.toBeNull();
    expect(live?.querySelector(".subrow-stop")).not.toBeNull();
    // в чате — полоска чипов этой сессии
    expect(document.querySelector(".subbar")?.textContent).toContain("Проверить зависимости");
    // архив: запись без родителя (свёрнут по умолчанию, показываем количество)
    expect(screen.getAllByText("Архив субагентов").length).toBeGreaterThan(0);
    expect(document.querySelectorAll(".subrow.arch")).toHaveLength(0);

    // клик по суб-агенту открывает его чат вместо чата
    fireEvent.click(live!);
    await waitFor(() => expect(screen.getAllByText(/Проверь Cargo/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    expect(screen.getByPlaceholderText(/сообщение суб-агенту/)).toBeTruthy();
    expect(screen.queryAllByText(/покажи структуру проекта/)).toHaveLength(0);

    // «← назад» возвращает обычный чат
    fireEvent.click(screen.getByText("← назад"));
    await waitFor(() => expect(screen.getAllByText(/покажи структуру проекта/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
  }, 40000);
});
