import { describe, expect, it } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import Inspector from "./Inspector";
import type { Block, FileEntry, SlotRect, TurnStats } from "../types";

// в jsdom нет ResizeObserver — им пользуется вкладка «Браузер» панели
if (typeof (globalThis as any).ResizeObserver === "undefined") {
  (globalThis as any).ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

const blocks: Block[] = [
  {
    id: 1,
    kind: "tool",
    text: "",
    meta: { name: "read_file", done: true, ok: true, ms: 12, output: "ok" },
  },
];

const stats: TurnStats = {
  rounds: 1,
  reasoning_ms: 300,
  answer_ms: 700,
  tools_ms: 100,
  ttft_ms: 200,
  total_ms: 1200,
  prompt_tokens: 900,
  completion_tokens: 120,
  reasoning_tokens: 40,
  tool_calls: 1,
  tool_errors: 0,
  provider_tok_per_sec: 12,
  provider_prompt_tok_per_sec: 40,
};

// порядок как в ядре: обход в глубину — папка, затем её содержимое
const files: FileEntry[] = [
  { rel: "src", size: 0, kind: "dir" },
  { rel: "src/agent.rs", size: 21000, kind: "text" },
  { rel: "src/stt.rs", size: 11000, kind: "text" },
  { rel: "ui", size: 0, kind: "dir" },
  { rel: "ui/src", size: 0, kind: "dir" },
  { rel: "ui/src/styles.css", size: 62000, kind: "text" },
  { rel: "README.md", size: 900, kind: "text" },
  { rel: "shots/demo.png", size: 40000, kind: "image" },
  { rel: "run.bat", size: 120, kind: "other" },
];

const readFileText = async (rel: string) => ({
  rel,
  text: `fn main() {\n    // ${rel}\n}`,
  truncated: false,
  kind: "text",
});

const base = {
  stats: null,
  running: false,
  liveRate: 0,
  blocks,
  settings: null,
  workspace: { id: "ws1", name: "oh_my_harness", path: "D:\\AI\\Documents\\oh_my_harness", added_at: "2026-12-01T00:00:00Z" },
  session: null,
  profiles: [],
  open: true,
  files,
  readFileText,
};

function titles(container: HTMLElement): string[] {
  return Array.from(container.querySelectorAll(".tab .tt")).map((x) => x.textContent ?? "");
}

function row(container: HTMLElement, needle: string) {
  return Array.from(container.querySelectorAll(".trow")).find((r) => r.textContent?.includes(needle));
}

/** мокап-дефолт панели — вкладка «Обзор»; дерево живёт во вкладке «Файлы» */
function openFiles(container: HTMLElement) {
  const t = Array.from(container.querySelectorAll(".tab")).find((x) => x.textContent?.includes("Файлы"))!;
  fireEvent.click(t);
  return t;
}

/** раскрывает все папки дерева: по умолчанию они свёрнуты, тестам нужны файлы на виду */
function expandAll(container: HTMLElement) {
  for (let i = 0; i < 20; i++) {
    const closed = Array.from(container.querySelectorAll(".trow.dir")).find(
      (r) => r.firstElementChild?.textContent === "▸",
    ) as HTMLElement | undefined;
    if (!closed) return;
    fireEvent.click(closed);
  }
}

describe("Inspector: панель вкладками", () => {
  it("полоса вкладок: Файлы, Сессия, Браузер; клик переключает содержимое", () => {
    const { container } = render(<Inspector {...base} />);
    // мокап: первая вкладка — обзор-карточки, активна по умолчанию
    expect(titles(container)).toEqual(["Обзор", "Файлы", "Процессы", "Сессия", "Браузер"]);
    expect(container.querySelector(".tab.on")?.textContent).toContain("Обзор");
    expect(container.querySelector(".io-over")).toBeTruthy();
    const filesTab = openFiles(container);
    expect(filesTab.className).toContain("on");
    expect(container.querySelector(".phead")).toBeTruthy();
    const session = Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Сессия"))!;
    fireEvent.click(session);
    expect(session.className).toContain("on");
    expect(container.querySelector(".body")?.textContent).toContain("Контекст");
    // вкладка «Файлы» не пропала: её можно выбрать снова
    fireEvent.click(filesTab);
    expect(container.querySelector(".phead")).toBeTruthy();
  });

  it("файл читается своей вкладкой: клик по строке дерева добавляет вкладку", async () => {
    const { container } = render(<Inspector {...base} />);
    openFiles(container);
    expandAll(container);
    const r = row(container, "agent.rs")!;
    fireEvent.click(r);
    expect(titles(container)).toContain("agent.rs");
    await waitFor(() => expect(container.querySelector(".fileview")?.textContent).toContain("// src/agent.rs"));
    expect(titles(container)).toEqual(["Обзор", "Файлы", "Процессы", "Сессия", "Браузер", "agent.rs"]);
  });

  it("повторный клик по тому же файлу показывает уже открытую вкладку, а не дублирует", async () => {
    const { container } = render(<Inspector {...base} />);
    openFiles(container);
    expandAll(container);
    const r = row(container, "stt.rs")!;
    fireEvent.click(r);
    const before = titles(container).length;
    fireEvent.click(r);
    expect(titles(container).filter((t) => t === "stt.rs")).toHaveLength(1);
    expect(titles(container).length).toBe(before);
    await waitFor(() => expect(container.querySelector(".fileview")?.textContent).toContain("// src/stt.rs"));
  });

  it("крестик закрывает вкладку; когда вкладок нет — панель показывает Start", () => {
    const { container } = render(<Inspector {...base} />);
    openFiles(container);
    expandAll(container);
    fireEvent.click(row(container, "styles.css")!);
    expect(titles(container)).toContain("styles.css");
    const tab = Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("styles.css"))!;
    fireEvent.click(tab.querySelector(".tx")!);
    expect(titles(container)).not.toContain("styles.css");
    // закрываем всё: полоса пустеет, панель показывает Start
    while (container.querySelectorAll(".tab:not(.add)").length > 0) {
      fireEvent.click(container.querySelector(".tab:not(.add) .tx")!);
    }
    expect(container.querySelectorAll(".tab:not(.add)")).toHaveLength(0);
    expect(container.querySelector(".start")).toBeTruthy();
  });

  it("«+» открывает вкладку Start; строка Start открывает соответствующую вкладку", () => {
    const { container } = render(<Inspector {...base} />);
    fireEvent.click(container.querySelector(".tab.add")!);
    expect(titles(container)).toContain("Start");
    const rows = Array.from(container.querySelectorAll(".startrow")).map((r) => r.textContent ?? "");
    expect(rows.some((r) => r.includes("Инструменты"))).toBe(true);
    // «Метрики» появляются только когда есть данные
    expect(rows.some((r) => r.includes("Метрики"))).toBe(false);
    const tools = Array.from(container.querySelectorAll(".startrow")).find((r) => r.textContent?.includes("Инструменты"))!;
    fireEvent.click(tools);
    expect(titles(container)).toContain("Инструменты");
    expect(container.querySelector(".body")?.textContent).toContain("read_file");
  });

  it("дерево: папки свёрнуты по умолчанию; раскрытие показывает детей, сворачивание не трогает соседние ветки", () => {
    const { container } = render(<Inspector {...base} />);
    openFiles(container);
    const names = () => Array.from(container.querySelectorAll(".trow")).map((r) => r.querySelector("b")?.textContent);
    const rowsNow = () => Array.from(container.querySelectorAll(".trow")) as HTMLElement[];
    // по умолчанию видны только верхние папки и файлы; у папок стрелка «▸» (свернута)
    expect(names()).toEqual(["src", "ui", "README.md", "demo.png", "run.bat"]);
    expect(rowsNow().filter((r) => r.classList.contains("dir")).every((r) => r.firstElementChild?.textContent === "▸")).toBe(true);
    // раскрываем src: дети на уровне 1 (отступ 1rem), файлы — раньше вложенных папок
    fireEvent.click(rowsNow()[0]);
    expect(names()).toEqual(["src", "agent.rs", "stt.rs", "ui", "README.md", "demo.png", "run.bat"]);
    expect(rowsNow()[0].style.paddingLeft).toBe("0.4rem");
    expect(rowsNow()[1].style.paddingLeft).toBe("1rem");
    // раскрываем ui, затем вложенный ui/src: styles.css на уровне 2 (отступ 1.6rem)
    fireEvent.click(rowsNow()[3]);
    fireEvent.click(rowsNow()[4]);
    expect(rowsNow()[5].querySelector("b")?.textContent).toBe("styles.css");
    expect(rowsNow()[5].style.paddingLeft).toBe("1.6rem");
    // сворачивание src скрывает только её детей; ветка ui/src остаётся раскрытой
    fireEvent.click(rowsNow()[0]);
    expect(names()).not.toContain("agent.rs");
    expect(names()).toContain("styles.css");
  });

  it("поиск и фильтр по типу", () => {
    const { container } = render(<Inspector {...base} />);
    openFiles(container);
    fireEvent.change(container.querySelector(".tsearch")!, { target: { value: "stt" } });
    const rows = Array.from(container.querySelectorAll(".trow"));
    // найденный файл показан под своей папкой, а не «фиг пойми где»
    expect(rows.map((r) => r.querySelector("b")?.textContent)).toEqual(["src", "stt.rs"]);
    fireEvent.change(container.querySelector(".tsearch")!, { target: { value: "" } });
    const imageChip = Array.from(container.querySelectorAll(".chips .chip")).find((c) => c.textContent === "картинки")!;
    fireEvent.click(imageChip);
    const images = Array.from(container.querySelectorAll(".trow"));
    expect(images).toHaveLength(1);
    expect(images[0].textContent).toContain("demo.png");
  });

  it("встроенный браузер: адресная строка, навигация и скрытие слота при уходе с вкладки", async () => {
    const navs: string[] = [];
    const hist: string[] = [];
    const slots: { rect: SlotRect; visible: boolean }[] = [];
    const { container } = render(
      <Inspector
        {...base}
        browserCurrentUrl={async () => "about:blank"}
        browserNavigate={async (url) => {
          navs.push(url);
        }}
        browserBack={async () => {
          hist.push("back");
        }}
        browserForward={async () => {
          hist.push("forward");
        }}
        browserReload={async () => {
          hist.push("reload");
        }}
        browserSlot={async (rect, visible) => {
          slots.push({ rect, visible });
        }}
      />,
    );
    const browserTab = Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Браузер"))!;
    fireEvent.click(browserTab);

    // адресная строка показывает, что открыто в child webview
    await waitFor(() =>
      expect((container.querySelector(".browsernav input") as HTMLInputElement).value).toBe("about:blank"),
    );
    expect(container.querySelector(".slot")).toBeTruthy();

    // переход по адресной строке: без схемы считаем https://
    const input = container.querySelector(".browsernav input") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "example.com" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(navs).toEqual(["https://example.com"]));

    // история и перезагрузка идут в child webview
    const navBtns = Array.from(container.querySelectorAll(".browsernav button"));
    fireEvent.click(navBtns[0]);
    fireEvent.click(navBtns[2]);
    await waitFor(() => expect(hist).toEqual(["back", "reload"]));

    // уход с вкладки прячет слот; при возврате с непустым rect — снова показывает
    const slot = container.querySelector(".slot") as HTMLElement;
    const rect400 = () =>
      ({ left: 0, top: 0, width: 400, height: 300, right: 400, bottom: 300, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
    slot.getBoundingClientRect = rect400;
    fireEvent.click(Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Файлы"))!);
    await waitFor(() => expect(slots[slots.length - 1].visible).toBe(false));
    fireEvent.click(browserTab);
    // слот смонтирован заново (узел новый) — снова задаём ему rect; повторная
    // передача слота приходит по таймеру эффекта (~320 мс)
    const slot2 = container.querySelector(".slot") as HTMLElement;
    slot2.getBoundingClientRect = rect400;
    await waitFor(() => expect(slots[slots.length - 1].visible).toBe(true));
    expect(slots[slots.length - 1].rect.w).toBe(400);
  });

  it("вкладка «Процессы»: завершившиеся задачи видны, исполняющаяся спрятана, лог по клику", async () => {
    const bg = {
      list: async () => [
        {
          id: "bg-9",
          command: "python -m http.server 8712",
          status: "stopped",
          pid: 1,
          started_at: new Date().toISOString(),
          finished_at: new Date().toISOString(),
          exit_code: null,
          log_path: "D:/logs/bg-9.log",
          source: { session_id: null, task_id: 9 },
        },
        {
          id: "bg-8",
          command: "cargo build --release",
          status: "running",
          pid: 2,
          started_at: new Date().toISOString(),
          finished_at: null,
          exit_code: null,
          log_path: "D:/logs/bg-8.log",
          source: { session_id: null, task_id: null },
        },
      ],
      stop: async () => true,
      output: async (id: string) => `лог ${id}: привет из мира bg`,
    };
    const { container } = render(<Inspector {...base} bg={bg} />);
    const procTab = Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Процессы"))!;
    fireEvent.click(procTab);
    await waitFor(() => expect(container.textContent).toContain("python -m http.server 8712"));
    expect(container.textContent).toContain("остановлена");
    // этап 10: источник задачи виден и во вкладке «Процессы»
    expect(container.textContent).toContain("задача #9");
    // исполняющаяся задача в «Процессы» не показывается (она в кнопке «Фон»)
    expect(container.textContent).not.toContain("cargo build --release");
    // клик по строке раскрывает лог
    const row = Array.from(container.querySelectorAll(".procrow-main")).find((r) =>
      r.textContent?.includes("http.server"),
    )!;
    fireEvent.click(row);
    await waitFor(() => expect(container.textContent).toContain("лог bg-9: привет из мира bg"));
    // повторный клик прячет лог
    fireEvent.click(row);
    await waitFor(() => expect(container.textContent).not.toContain("привет из мира bg"));
  });
});
