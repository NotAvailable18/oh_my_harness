import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { BlockView, ApprovalCard, ContentPreview, EditDiff, OutputView, QuestionCard, QueueList, stopText, toolIcon } from "./Chat";
import Chat from "./Chat";
import type { Attachment, Block, GuiSettings } from "../types";

describe("вывод инструмента в карточке", () => {
  it("короткий вывод показан целиком без кнопки", () => {
    render(<OutputView text={"одна\nдве\nтри"} />);
    expect(screen.getAllByText(/одна/).length).toBe(1);
    expect(screen.queryByText(/ещё .* строк/)).toBeNull();
  });

  it("длинный вывод — начало, кнопка «ещё N строк», конец; по кнопке — всё", () => {
    const lines = Array.from({ length: 40 }, (_, i) => `строка ${i + 1}`);
    const { container } = render(<OutputView text={lines.join("\n")} />);
    const pres = Array.from(container.querySelectorAll("pre"));
    expect(pres[0].textContent).toBe("строка 1\nстрока 2\nстрока 3");
    expect(pres[1].textContent).toBe("строка 39\nстрока 40");
    expect(container.textContent).not.toContain("строка 20");
    fireEvent.click(screen.getByText(/ещё 35 строк/));
    expect(container.textContent).toContain("строка 20");
    expect(screen.queryByText(/ещё 35 строк/)).toBeNull();
  });
});

describe("превью правки и записи в тулкарточке", () => {
  const args = (o: Record<string, unknown>) => JSON.stringify(o);

  it("EditDiff показывает удалённую и добавленную строки (− / +)", () => {
    const { container } = render(
      <EditDiff args={args({ path: "a.ts", old_text: "const a = 1;", new_text: "const a = 2;" })} />,
    );
    expect(container.querySelector(".dl-del")?.textContent).toContain("const a = 1;");
    expect(container.querySelector(".dl-add")?.textContent).toContain("const a = 2;");
    expect(container.textContent).toContain("−1 +1 строк");
  });

  it("EditDiff при обрезанных на полслове аргументах не падает", () => {
    const { container } = render(<EditDiff args={`{"path":"a","old_text":"x","new_te`} />);
    expect(container.textContent).toBe("");
  });

  it("ContentPreview показывает записанное содержимое, а не только размер", () => {
    const { container } = render(<ContentPreview args={args({ path: "b.txt", content: "раз\nдва\nтри" })} />);
    expect(container.textContent).toContain("раз");
    expect(container.textContent).toContain("три");
    expect(container.querySelector(".dl-add")?.textContent).toContain("+");
  });

  it("ContentPreview длинное сворачивает и разворачивает по кнопке", () => {
    const content = Array.from({ length: 40 }, (_, i) => `строка ${i + 1}`).join("\n");
    const { container } = render(<ContentPreview args={args({ path: "c.txt", content })} />);
    expect(container.textContent).not.toContain("строка 30");
    fireEvent.click(screen.getByText(/ещё 16 строк/));
    expect(container.textContent).toContain("строка 30");
  });
});

describe("причина остановки в метриках", () => {
  it("цикл показывается отдельно от лимита раундов", () => {
    expect(stopText("tool_calls", false, true)).toBe("цикл: повторяющиеся вызовы");
    expect(stopText("stop", true, false)).toBe("лимит раундов");
    expect(stopText("length")).toBe("упёрся в max tokens");
    expect(stopText("stop")).toBe("EOS / stop");
  });
});

describe("строка инструмента: значок в начале, галочка в конце", () => {
  const block: Block = {
    kind: "tool",
    id: 1,
    text: "вывод",
    meta: {
      name: "read_file",
      arguments: "{\"path\":\"a.ts\"}",
      done: true,
      ok: true,
      ms: 12,
      output: "вывод",
    },
  };

  it("порядок в summary: значок, текст, статус", () => {
    const { container } = render(
      <BlockView block={block} running={false} showReasoning readImage={null} wsPath={null} />,
    );
    const summary = container.querySelector("summary");
    const parts = Array.from(summary?.querySelectorAll("*") ?? []).map((el) => el.getAttribute("class"));
    expect(parts).toEqual(["ticon", "ti", "st ok"]);
    expect(container.querySelector('.ticon[data-tool="read_file"]')).not.toBeNull();
  });

  it("неизвестный инструмент получает общий значок", () => {
    expect(toolIcon("exec")).toBe("exec");
    expect(toolIcon("screenshot")).toBe("screenshot");
    expect(toolIcon("чего-то-нет")).toBe("other");
  });
});

describe("карточка подтверждения (policy-движок, этап 6)", () => {
  const card = (meta: Record<string, unknown>): Block => ({ kind: "approval", id: 1, meta });

  it("показывает ТОЧНЫЕ аргументы (команда exec) и шлёт решение по id", () => {
    const sent: [string, boolean, (string | undefined)?][] = [];
    const { container } = render(
      <ApprovalCard
        block={card({ id: "ap1", tool: "exec", args: { command: "echo hi" }, reason: "exec вне always-allow" })}
        onAnswerApproval={(id, allow, scope) => sent.push([id, allow, scope])}
      />,
    );
    expect(container.textContent).toContain("Подтверждение: exec");
    expect(container.textContent).toContain("exec вне always-allow");
    expect(container.querySelector(".approval-args")?.textContent).toBe("$ echo hi");
    const buttons = Array.from(container.querySelectorAll(".qfoot button")) as HTMLButtonElement[];
    expect(buttons.map((b) => b.textContent)).toEqual([
      "разрешить",
      "на сессию",
      "на ход",
      "отклонить",
    ]);
    fireEvent.click(buttons[0]);
    fireEvent.click(buttons[2]);
    fireEvent.click(buttons[3]);
    expect(sent).toEqual([
      ["ap1", true, undefined],
      ["ap1", true, "turn"],
      ["ap1", false, undefined],
    ]);
  });

  it("write_file показывает путь, web_fetch — URL", () => {
    const { container: c1 } = render(
      <ApprovalCard block={card({ id: "a", tool: "write_file", args: { path: "src/a.ts", content: "x" } })} />,
    );
    expect(c1.querySelector(".approval-args")?.textContent).toBe("src/a.ts");
    const { container: c2 } = render(
      <ApprovalCard block={card({ id: "b", tool: "web_fetch", args: { url: "https://example.com" } })} />,
    );
    expect(c2.querySelector(".approval-args")?.textContent).toBe("https://example.com");
  });

  it("после решения карточка гаснет: «разрешено ✓» или «отклонено ✗»", () => {
    const ok = render(
      <ApprovalCard block={card({ id: "a", tool: "exec", args: { command: "x" }, decided: true })} />,
    );
    expect(ok.container.textContent).toContain("разрешено ✓");
    expect(ok.container.querySelectorAll(".qfoot button").length).toBe(0);
    const denied = render(
      <ApprovalCard block={card({ id: "b", tool: "exec", args: { command: "x" }, decided: false })} />,
    );
    expect(denied.container.textContent).toContain("отклонено ✗");
  });
});

describe("карточка вопроса (ask_user)", () => {
  const card = (meta: Record<string, unknown>): Block => ({ kind: "question", id: 1, meta });
  const item = (id: string, question: string, options: string[], multi = false) => ({ id, question, options, multi });

  it("единичный выбор: вариант плюс всегда последний «свой» — и ответ", () => {
    const sent: Record<string, string>[] = [];
    const { container } = render(
      <QuestionCard
        block={card({ id: "a1", items: [item("q1", "Какой вариант?", ["первый", "второй"])], answers: {} })}
        onAnswer={(_id, a) => sent.push(a)}
      />,
    );
    // два варианта + «свой вариант»
    expect(container.querySelectorAll('input[type="radio"]').length).toBe(3);
    const send = container.querySelector("button") as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText("второй"));
    expect(send.disabled).toBe(false);
    fireEvent.click(send);
    expect(sent[0]).toEqual({ q1: "второй" });
  });

  it("мультивыбор: несколько вариантов и свой текст вместе", () => {
    const sent: Record<string, string>[] = [];
    const { container } = render(
      <QuestionCard
        block={card({ id: "a2", items: [item("q2", "Что включить?", ["а", "б"], true)], answers: {} })}
        onAnswer={(_id, a) => sent.push(a)}
      />,
    );
    expect(container.querySelectorAll('input[type="checkbox"]').length).toBe(3);
    fireEvent.click(screen.getByLabelText("а"));
    fireEvent.change(screen.getByPlaceholderText("свой вариант"), { target: { value: "в" } });
    fireEvent.click(container.querySelector("button") as HTMLButtonElement);
    expect(sent[0]).toEqual({ q2: "а, в" });
  });

  it("несколько вопросов сразу: ответ по каждому своим полем", () => {
    const sent: Record<string, string>[] = [];
    const { container } = render(
      <QuestionCard
        block={card({
          id: "a3",
          items: [item("q3", "Что доработать?", ["карточку", "сайдбар"], true), item("q4", "Сроки?", [])],
          answers: {},
        })}
        onAnswer={(_id, a) => sent.push(a)}
      />,
    );
    expect(container.querySelectorAll(".qgroup").length).toBe(2);
    fireEvent.click(screen.getByLabelText("карточку"));
    fireEvent.change(screen.getByPlaceholderText("твой ответ"), { target: { value: "завтра" } });
    const send = container.querySelector("button") as HTMLButtonElement;
    expect(container.querySelector(".qhint")?.textContent).toBe("2 из 2");
    fireEvent.click(send);
    expect(sent[0]).toEqual({ q3: "карточку", q4: "завтра" });
  });

  it("пропущенный вопрос закрывается пустым ответом, чтобы ход не висел", () => {
    const sent: Record<string, string>[] = [];
    const { container } = render(
      <QuestionCard
        block={card({ id: "a4", items: [item("q5", "A?", ["x"]), item("q6", "B?", ["y"])], answers: {} })}
        onAnswer={(_id, a) => sent.push(a)}
      />,
    );
    fireEvent.click(screen.getByLabelText("x"));
    expect(container.querySelector(".qhint")?.textContent).toBe("1 из 2");
    fireEvent.click(container.querySelector("button") as HTMLButtonElement);
    expect(sent[0]).toEqual({ q5: "x", q6: "" });
  });

  it("клик по полю «свой вариант» не отмечает выбор и не пишет плейсхолдер в поле", () => {
    const { container } = render(
      <QuestionCard block={card({ id: "a5", items: [item("q7", "v", ["a"])], answers: {} })} onAnswer={() => {}} />,
    );
    const field = container.querySelector(".qopt.custom .qinput") as HTMLInputElement;
    const box = container.querySelector(".qopt.custom input[type=\"radio\"]") as HTMLInputElement;
    fireEvent.click(field);
    expect(field.value).toBe("");
    expect(box.checked).toBe(false);
    fireEvent.change(field, { target: { value: "мой текст" } });
    expect(field.value).toBe("мой текст");
    expect(box.checked).toBe(true);
  });

  it("отвеченные вопросы показывают ответы и не дают ответить дважды", () => {
    const { container } = render(
      <QuestionCard
        block={card({
          id: "a6",
          items: [item("q8", "v", ["a"]), item("q9", "w", ["b"])],
          answers: { q8: "a", q9: "" },
        })}
        onAnswer={() => {
          throw new Error("повторный ответ не нужен");
        }}
      />,
    );
    const answers = [...container.querySelectorAll(".qans")];
    expect(answers[0]?.textContent).toContain("a");
    expect(answers[1]?.textContent).toContain("пропущено");
    expect(container.querySelector("button")).toBeNull();
  });
});

describe("QueueList", () => {
  const msg = (id: string, text: string) => ({ id, text, attachments: [], sessionId: "s1" });

  it("пустая очередь ничего не рендерит", () => {
    const { container } = render(<QueueList queue={[]} onRemove={() => {}} onForce={() => {}} />);
    expect(container.firstChild).toBeNull();
  });

  it("показывает сообщения по порядку с номерами", () => {
    const { container } = render(
      <QueueList queue={[msg("a", "первое"), msg("b", "второе")]} onRemove={() => {}} onForce={() => {}} />,
    );
    const items = [...container.querySelectorAll(".queue-item .qt")];
    expect(items.map((x) => x.textContent)).toEqual(["первое", "второе"]);
  });

  it("➤ зовёт onForce, ✕ — onRemove с id сообщения", () => {
    const forced: string[] = [];
    const removed: string[] = [];
    const { container } = render(
      <QueueList queue={[msg("a", "текст"), msg("b", "ещё")]} onRemove={(id) => removed.push(id)} onForce={(id) => forced.push(id)} />,
    );
    fireEvent.click(container.querySelectorAll(".qf")[1] as HTMLButtonElement);
    fireEvent.click(container.querySelectorAll(".qx")[0] as HTMLButtonElement);
    expect(forced).toEqual(["b"]);
    expect(removed).toEqual(["a"]);
  });
});

describe("командная работа (суб-агенты) у композера", () => {
  /** минимальный набор пропсов Чата: лента пуста, колбэки игнорируем */
  const base = {
    blocks: [] as Block[],
    running: false,
    settings: null,
    error: null,
    workspaceName: "Проект",
    workspacePath: null,
    workspaceIcon: null,
    sessionTitle: null,
    panelOpen: false,
    workspaces: [],
    activeWorkspaceId: null,
    profiles: [],
    profileId: null,
    profileLocked: false,
    onSend: () => {},
    queue: [],
    onEnqueue: () => {},
    onQueueRemove: () => {},
    onQueueForce: () => {},
    onAbort: () => {},
    onOpenSettings: () => {},
    onTogglePanel: () => {},
    onReasoningMode: () => {},
    onReasoningLevel: () => {},
    onReasoningEnabled: () => {},
    onToggleShowReasoning: () => {},
    onPickWorkspace: () => {},
    onPickProfile: () => {},
    onPickModel: () => {},
    mic: null,
    readImage: null,
    metrics: null,
    report: null,
    onReport: () => {},
    onCompact: () => {},
  };

  it("кнопка «командная работа»: клик переключает, состояние видно по классу и подсказке", () => {
    const toggled: boolean[] = [];
    const onToggle = (v: boolean) => toggled.push(v);
    const { rerender } = render(
      <Chat
        {...base}
        subagentsOn={false}
        subagentModelLabel="Облако · llama-3.3"
        onToggleSubagents={onToggle}
      />,
    );
    const btn = screen.getByRole("button", { name: /командная работа/i });
    expect(btn.getAttribute("aria-pressed")).toBe("false");
    expect(btn.className).not.toContain("on");
    // модель суб-агентов — в подсказке кнопки
    expect(btn.getAttribute("title")).toContain("llama-3.3");
    fireEvent.click(btn);
    expect(toggled).toEqual([true]);
    // перерисовка с включённым флагом и моделью «как в чате»
    rerender(<Chat {...base} subagentsOn={true} subagentModelLabel={null} onToggleSubagents={onToggle} />);
    const on = screen.getByRole("button", { name: /командная работа/i });
    expect(on.getAttribute("aria-pressed")).toBe("true");
    expect(on.className).toContain("on");
    expect(on.getAttribute("title")).toContain("та же, что в чате");
    // повторный клик выключает
    fireEvent.click(on);
    expect(toggled).toEqual([true, false]);
  });

  it("без onToggleSubagents кнопка не рисуется", () => {
    render(<Chat {...base} subagentsOn={false} />);
    expect(screen.queryByRole("button", { name: /командная работа/i })).toBeNull();
  });

  it("радио раздумий: молния выключает, мозг возвращает уровень, второй клик открывает панель", () => {
    const calls: (string | null)[] = [];
    const mk = (selected: string | null) => ({
      ...base,
      settings: {
        providers: [
          {
            id: "p",
            name: "P",
            base_url: "http://x",
            api_key: null,
            api_key_env: null,
            models: [
              {
                id: "m",
                display: null,
                context: null,
                max_output: null,
                images: false,
                audio: false,
                reasoning_enabled: true,
                reasoning_levels: [
                  { level: "low", api_value: "low" },
                  { level: "medium", api_value: "medium" },
                  { level: "high", api_value: "high" },
                ],
                reasoning_selected: selected,
                missing: false,
              },
            ],
            selected_model: "m",
          },
        ],
        active_provider: "p",
        selected_model: "m",
        reasoning_mode: null,
      } as unknown as GuiSettings,
      onReasoningLevel: (l: string | null) => calls.push(l),
    });
    const { rerender } = render(<Chat {...mk("high")} />);
    // мозг активен, буква уровня H видна сразу
    expect(screen.getByRole("radio", { name: "Раздумья" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText("H")).toBeTruthy();
    // молния — выключить
    fireEvent.click(screen.getByRole("radio", { name: "Без раздумий" }));
    expect(calls).toEqual(["off"]);
    rerender(<Chat {...mk("off")} />);
    expect(screen.getByRole("radio", { name: "Без раздумий" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("radio", { name: "Раздумья" }).getAttribute("aria-checked")).toBe("false");
    // клик по мозгу с выключенного возвращает прошлый уровень
    fireEvent.click(screen.getByRole("radio", { name: "Раздумья" }));
    expect(calls).toEqual(["off", "high"]);
    // повторный клик по активному мозгу — панель выбора уровня
    rerender(<Chat {...mk(null)} />);
    expect(screen.getByRole("radio", { name: "Раздумья" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText("D")).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Раздумья" }));
    expect(screen.getByText("авто")).toBeTruthy();
    expect(screen.getByText("medium")).toBeTruthy();
  });
});

describe("полоска суб-агентов в шапке чата (subagentBar)", () => {
  /** минимальный набор пропсов Чата: лента пуста, колбэки игнорируем */
  const base = {
    blocks: [] as Block[],
    running: false,
    settings: null,
    error: null,
    workspaceName: "Проект",
    workspacePath: null,
    workspaceIcon: null,
    sessionTitle: null,
    panelOpen: false,
    workspaces: [],
    activeWorkspaceId: null,
    profiles: [],
    profileId: null,
    profileLocked: false,
    onSend: () => {},
    queue: [],
    onEnqueue: () => {},
    onQueueRemove: () => {},
    onQueueForce: () => {},
    onAbort: () => {},
    onOpenSettings: () => {},
    onTogglePanel: () => {},
    onReasoningMode: () => {},
    onReasoningLevel: () => {},
    onReasoningEnabled: () => {},
    onToggleShowReasoning: () => {},
    onPickWorkspace: () => {},
    onPickProfile: () => {},
    onPickModel: () => {},
    mic: null,
    readImage: null,
    metrics: null,
    report: null,
    onReport: () => {},
    onCompact: () => {},
  };

  it("чипы рисуются только когда у сессии есть суб-агенты", () => {
    const { container, rerender } = render(<Chat {...base} subagentBar={null} />);
    expect(container.querySelector(".subbar")).toBeNull();
    rerender(
      <Chat
        {...base}
        subagentBar={{ items: [], onOpen: () => {}, onStop: () => {} }}
      />,
    );
    expect(container.querySelector(".subbar")).toBeNull();
    rerender(
      <Chat
        {...base}
        subagentBar={{
          items: [{ id: "a", name: "Проверить зависимости", status: "running" }],
          onOpen: () => {},
          onStop: () => {},
        }}
      />,
    );
    expect(container.querySelector(".subbar")?.textContent).toContain("Проверить зависимости");
  });

  it("клик по чипу открывает чат суб-агента, ✕ у исполняющегося останавливает", () => {
    const opened: string[] = [];
    const stopped: string[] = [];
    const { container } = render(
      <Chat
        {...base}
        subagentBar={{
          items: [
            { id: "a", name: "Живой", status: "running" },
            { id: "b", name: "Готовый", status: "done" },
          ],
          onOpen: (id) => opened.push(id),
          onStop: (id) => stopped.push(id),
        }}
      />,
    );
    const chips = [...container.querySelectorAll(".subchip")];
    expect(chips).toHaveLength(2);
    fireEvent.click(chips[0].querySelector(".subchip-main")!);
    fireEvent.click(chips[1].querySelector(".subchip-main")!);
    expect(opened).toEqual(["a", "b"]);
    // стоп-кнопка есть только у исполняющегося
    expect(chips[0].querySelector(".subchip-stop")).not.toBeNull();
    expect(chips[1].querySelector(".subchip-stop")).toBeNull();
    fireEvent.click(chips[0].querySelector(".subchip-stop")!);
    expect(stopped).toEqual(["a"]);
  });
});

describe("вложения: @путь в композере и ПКМ-меню", () => {
  /** минимальный набор пропсов Чата: лента пуста, колбэки игнорируем */
  const base = {
    blocks: [] as Block[],
    running: false,
    settings: null,
    error: null,
    workspaceName: "Проект",
    workspacePath: null,
    workspaceIcon: null,
    sessionTitle: null,
    panelOpen: false,
    workspaces: [],
    activeWorkspaceId: null,
    profiles: [],
    profileId: null,
    profileLocked: false,
    onSend: () => {},
    queue: [],
    onEnqueue: () => {},
    onQueueRemove: () => {},
    onQueueForce: () => {},
    onAbort: () => {},
    onOpenSettings: () => {},
    onTogglePanel: () => {},
    onReasoningMode: () => {},
    onReasoningLevel: () => {},
    onReasoningEnabled: () => {},
    onToggleShowReasoning: () => {},
    onPickWorkspace: () => {},
    onPickProfile: () => {},
    onPickModel: () => {},
    mic: null,
    readImage: null,
    metrics: null,
    report: null,
    onReport: () => {},
    onCompact: () => {},
  };

  it("@путь: Enter прикрепляет файл, токен убирается, текст открывается в панель", async () => {
    const previews: string[] = [];
    render(
      <Chat
        {...base}
        readAttachment={async (path) => ({
          kind: "text",
          name: "notes.txt",
          mime: "text/plain",
          size: 5,
          text: "привет",
          path,
        })}
        onPreviewText={(a) => previews.push(a.name)}
      />,
    );
    const ta = screen.getByPlaceholderText(/написать/i) as HTMLTextAreaElement;
    fireEvent.change(ta, { target: { value: "посмотри @notes.txt" } });
    fireEvent.keyDown(ta, { key: "Enter" });
    // чип вложения появился
    await screen.findByText("notes.txt");
    // @-токен убран из черновика
    expect(ta.value).toBe("посмотри");
    // текстовое вложение автоматически открылось в панели
    expect(previews).toEqual(["notes.txt"]);
  });

  it("@путь без подходящего файла: понятная подсказка, черновик очищен", async () => {
    render(<Chat {...base} readAttachment={async () => null} />);
    const ta = screen.getByPlaceholderText(/написать/i) as HTMLTextAreaElement;
    fireEvent.change(ta, { target: { value: "@bin.exe" } });
    fireEvent.keyDown(ta, { key: "Enter" });
    await screen.findByText(/не прикреплён/);
    expect(ta.value).toBe("");
  });

  it("ПКМ по вложению таймлайна: «Открыть в проводнике» зовёт onReveal", () => {
    const revealed: string[] = [];
    const att: Attachment = {
      kind: "audio",
      name: "v.wav",
      mime: "audio/wav",
      size: 4,
      data: "AAA",
      path: "C:\\v.wav",
    };
    const { container } = render(
      <Chat
        {...base}
        blocks={[{ kind: "user", id: 1, text: "голосовое", meta: { attachments: [att] } }]}
        onReveal={(p) => revealed.push(p)}
      />,
    );
    fireEvent.contextMenu(container.querySelector(".att-media") as Element);
    fireEvent.click(screen.getByText("Открыть в проводнике"));
    expect(revealed).toEqual(["C:\\v.wav"]);
  });

  it("ПКМ по чипу композера: «Удалить» убирает вложение", async () => {
    render(
      <Chat
        {...base}
        readAttachment={async (p) => ({
          kind: "text",
          name: p,
          mime: "text/plain",
          size: 1,
          text: "x",
          path: p,
        })}
      />,
    );
    const ta = screen.getByPlaceholderText(/написать/i) as HTMLTextAreaElement;
    fireEvent.change(ta, { target: { value: "@a.txt" } });
    fireEvent.keyDown(ta, { key: "Enter" });
    const chip = (await screen.findByText("a.txt")).closest(".att") as Element;
    fireEvent.contextMenu(chip);
    fireEvent.click(screen.getByText("Удалить"));
    await waitFor(() => expect(screen.queryByText("a.txt")).toBeNull());
  });
});

describe("пикеры экрана «новый чат»: стрелка профиля и взаимное закрытие", () => {
  /** минимальный набор пропсов Чата: лента пуста, один проект и один профиль */
  const base = {
    blocks: [] as Block[],
    running: false,
    settings: null,
    error: null,
    workspaceName: "Проект",
    workspacePath: null,
    workspaceIcon: null,
    sessionTitle: null,
    panelOpen: false,
    workspaces: [{ id: "w1", name: "Проект", path: "D:\\x", added_at: "2026-12-21" }],
    activeWorkspaceId: "w1",
    profiles: [
      { id: "pr1", name: "Профиль 1", description: "описание", prompt: null, tools: ["read_file"], builtin: false },
    ],
    profileId: "pr1",
    profileLocked: false,
    onSend: () => {},
    queue: [],
    onEnqueue: () => {},
    onQueueRemove: () => {},
    onQueueForce: () => {},
    onAbort: () => {},
    onOpenSettings: () => {},
    onTogglePanel: () => {},
    onReasoningMode: () => {},
    onReasoningLevel: () => {},
    onReasoningEnabled: () => {},
    onToggleShowReasoning: () => {},
    onPickWorkspace: () => {},
    onPickProfile: () => {},
    onPickModel: () => {},
    mic: null,
    readImage: null,
    metrics: null,
    report: null,
    onReport: () => {},
    onCompact: () => {},
  };

  it("пилюля профиля получает класс open при раскрытии меню (стрелка разворачивается)", () => {
    const { container } = render(<Chat {...base} newChat />);
    const prPill = screen.getByTitle(/выбор профиля/);
    fireEvent.click(prPill);
    expect(prPill.className).toContain("open");
    expect(container.querySelectorAll(".pickwrap.profile .menu").length).toBe(1);
    fireEvent.click(prPill);
    expect(prPill.className).not.toContain("open");
    expect(container.querySelectorAll(".pickwrap.profile .menu").length).toBe(0);
  });

  it("открытие одного пикера закрывает другой — меню не висят друг на друге", () => {
    const { container } = render(<Chat {...base} newChat />);
    const wsPill = screen.getByTitle("выбор проекта");
    const prPill = screen.getByTitle(/выбор профиля/);
    const wsMenus = () => container.querySelectorAll(".newchat-pick .pickwrap:not(.profile) .menu").length;
    const prMenus = () => container.querySelectorAll(".pickwrap.profile .menu").length;

    fireEvent.click(prPill);
    expect(prMenus()).toBe(1);
    // открытие проекта закрывает профиль
    fireEvent.click(wsPill);
    expect(prMenus()).toBe(0);
    expect(wsMenus()).toBe(1);
    expect(wsPill.className).toContain("open");
    expect(prPill.className).not.toContain("open");
    // и обратно: профиль открывается и гасит проект
    fireEvent.click(prPill);
    expect(prMenus()).toBe(1);
    expect(wsMenus()).toBe(0);
  });
});

describe("оконный рендеринг длинной ленты", () => {
  /** минимальный набор пропсов Чата: лента длинная, колбэки игнорируем */
  const base = {
    blocks: [] as Block[],
    running: false,
    settings: null,
    error: null,
    workspaceName: "Проект",
    workspacePath: null,
    workspaceIcon: null,
    sessionTitle: "тестовый чат",
    panelOpen: false,
    workspaces: [],
    activeWorkspaceId: null,
    profiles: [],
    profileId: null,
    profileLocked: false,
    onSend: () => {},
    queue: [],
    onEnqueue: () => {},
    onQueueRemove: () => {},
    onQueueForce: () => {},
    onAbort: () => {},
    onOpenSettings: () => {},
    onTogglePanel: () => {},
    onReasoningMode: () => {},
    onReasoningLevel: () => {},
    onReasoningEnabled: () => {},
    onToggleShowReasoning: () => {},
    onPickWorkspace: () => {},
    onPickProfile: () => {},
    onPickModel: () => {},
    mic: null,
    readImage: null,
    metrics: null,
    report: null,
    onReport: () => {},
    onCompact: () => {},
  };

  /** n сообщений, чередующихся user/answer — все годятся для навигатора */
  const mkBlocks = (n: number): Block[] =>
    Array.from({ length: n }, (_, i) => ({
      kind: i % 2 === 0 ? ("user" as const) : ("answer" as const),
      id: i + 1,
      text: `сообщение ${i + 1}`,
    }));

  it("первоначальный рендер: в DOM только хвост, старые блоки выгружены", () => {
    const { container } = render(<Chat {...base} blocks={mkBlocks(200)} />);
    const inner = container.querySelector(".tl-inner")!;
    // хвост (последние 80 блоков) на месте, самое начало — уже нет
    expect(inner.textContent).toContain("сообщение 200");
    expect(inner.textContent).toContain("сообщение 121");
    expect(inner.textContent).not.toContain("сообщение 120");
    expect(inner.textContent).not.toContain("сообщение 100");
    // сентинель подгрузку старых блоков есть
    expect(inner.querySelector(".tl-sentinel")).not.toBeNull();
  });

  it("прокрутка к верху подгружает старые блоки порциями", () => {
    const { container } = render(<Chat {...base} blocks={mkBlocks(200)} />);
    const inner = container.querySelector(".tl-inner")!;
    const tl = container.querySelector(".tl")!;
    expect(inner.textContent).not.toContain("сообщение 40");
    // jsdom без IntersectionObserver: подгрузку запускает порог scrollTop
    fireEvent.scroll(tl);
    expect(inner.textContent).toContain("сообщение 41");
    expect(inner.textContent).not.toContain("сообщение 40");
    // ещё две порции — и лента целиком, сентинель исчез
    fireEvent.scroll(tl);
    fireEvent.scroll(tl);
    expect(inner.textContent).toContain("сообщение 1");
    expect(inner.querySelector(".tl-sentinel")).toBeNull();
  });

  it("MessageNav: переход к блоку вне окна расширляет окно и рендерит цель", () => {
    const { container } = render(<Chat {...base} blocks={mkBlocks(200)} />);
    const inner = container.querySelector(".tl-inner")!;
    expect(inner.textContent).not.toContain("сообщение 5");
    const dots = container.querySelectorAll(".mnav-dot");
    expect(dots.length).toBe(200); // точка на каждое сообщение сессии
    fireEvent.click(dots[4]); // сообщение 5 — далеко вне окна
    expect(inner.textContent).toContain("сообщение 5");
    expect(container.querySelector("#nav-a-5")).not.toBeNull();
  });

  it("смена сессии сбрасывает окно на хвост", () => {
    const { container, rerender } = render(<Chat {...base} blocks={mkBlocks(200)} />);
    const tl = container.querySelector(".tl")!;
    fireEvent.scroll(tl);
    expect(container.querySelector(".tl-inner")!.textContent).toContain("сообщение 41");
    // открыли другую сессию: окно снова только с хвостом
    rerender(<Chat {...base} sessionTitle="другой чат" blocks={mkBlocks(200)} />);
    const inner = container.querySelector(".tl-inner")!;
    expect(inner.textContent).toContain("сообщение 121");
    expect(inner.textContent).not.toContain("сообщение 41");
  });

  it("короткая лента рендерится целиком, без сентинеля", () => {
    const { container } = render(<Chat {...base} blocks={mkBlocks(10)} />);
    const inner = container.querySelector(".tl-inner")!;
    expect(inner.textContent).toContain("сообщение 1");
    expect(inner.textContent).toContain("сообщение 10");
    expect(inner.querySelector(".tl-sentinel")).toBeNull();
  });
});
