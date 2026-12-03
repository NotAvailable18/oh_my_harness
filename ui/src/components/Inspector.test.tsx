import { describe, expect, it } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import Inspector from "./Inspector";
import type { Block, BrowserPage, BrowserTab, ConsoleEntry, FileEntry, SlotRect, TurnStats } from "../types";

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

describe("Inspector: панель вкладками", () => {
  it("полоса вкладок: Файлы, Сессия, Браузер; клик переключает содержимое", () => {
    const { container } = render(<Inspector {...base} />);
    expect(titles(container)).toEqual(["Файлы", "Сессия", "Браузер"]);
    const filesTab = Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Файлы"))!;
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
    const r = row(container, "agent.rs")!;
    fireEvent.click(r);
    expect(titles(container)).toContain("agent.rs");
    await waitFor(() => expect(container.querySelector(".fileview")?.textContent).toContain("// src/agent.rs"));
    expect(titles(container)).toEqual(["Файлы", "Сессия", "Браузер", "agent.rs"]);
  });

  it("повторный клик по тому же файлу показывает уже открытую вкладку, а не дублирует", async () => {
    const { container } = render(<Inspector {...base} />);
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

  it("дерево: файл висит под своей папкой; на каждом уровне папки раньше файлов", () => {
    const { container } = render(<Inspector {...base} />);
    const rows = Array.from(container.querySelectorAll(".trow")) as HTMLElement[];
    expect(rows.map((r) => r.querySelector("b")?.textContent)).toEqual([
      "src",
      "agent.rs",
      "stt.rs",
      "ui",
      "src",
      "styles.css",
      "README.md",
      "demo.png",
      "run.bat",
    ]);
    // отступ = уровень вложенности
    expect(rows[0].style.paddingLeft).toBe("0.4rem");
    expect(rows[1].style.paddingLeft).toBe("1rem");
    expect(rows[5].style.paddingLeft).toBe("1.6rem");
    // сворачивание папки скрывает только её детей, соседние ветки не трогает
    fireEvent.click(rows[0]);
    const after = Array.from(container.querySelectorAll(".trow")).map((r) => r.querySelector("b")?.textContent);
    expect(after).not.toContain("agent.rs");
    expect(after).toContain("styles.css");
  });

  it("поиск и фильтр по типу", () => {
    const { container } = render(<Inspector {...base} />);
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

  it("браузер: адресная строка, вкладки CDP и рендер разметки страницы в iframe", async () => {
    const tabs: BrowserTab[] = [{ id: "T1", title: "Страница теста", url: "https://example.com", ty: "page" }];
    const page: BrowserPage = {
      id: "T1",
      title: "Страница теста",
      url: "https://example.com",
      text: "текст страницы по CDP",
      links: [{ text: "дальше", href: "https://example.com/a" }],
      html: "<html><head><title>Страница теста</title></head><body><p>текст страницы по CDP</p></body></html>",
      srcdoc:
        '<html><head><base href="https://example.com"><title>Страница теста</title></head><body><p>текст страницы по CDP</p></body></html>',
    };
    const read = async (id: string): Promise<BrowserPage | null> => (id === "T1" ? page : null);
    const navigate = async (id: string, url: string) => {
      if (id === "T1") {
        tabs[0].url = url;
        page.url = url;
      }
      return true;
    };
    const { container } = render(
      <Inspector
        {...base}
        browserTabs={async () => tabs.slice()}
        browserRead={read}
        browserNavigate={navigate}
        browserEval={async () => "ok"}
      />,
    );
    fireEvent.click(Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Браузер"))!);
    await waitFor(() => expect(container.querySelector(".pageview")?.textContent).toContain("Страница теста"));
    expect(container.querySelector(".browsernav")).toBeTruthy();
    const frame = container.querySelector(".pageframe") as HTMLIFrameElement | null;
    expect(frame).toBeTruthy();
    expect(frame!.getAttribute("srcdoc")).toContain('<base href="https://example.com">');
    expect(container.querySelector(".purl")?.textContent).toContain("https://example.com");

    // переход по ссылке из списка ведёт реальную вкладку
    fireEvent.click(container.querySelector(".plink")!);
    await waitFor(() => expect(container.querySelector(".purl")?.textContent).toContain("https://example.com/a"));
  });

  it("webview-окно: слот пристёгивается, история идёт в окно, console попадает в панель", async () => {
    const calls: string[] = [];
    const lastSlot: { current: SlotRect | null } = { current: null };
    const open = async (url: string) => {
      calls.push(`open:${url}`);
      return { label: "browser", profile: "mock/browser-profile", url };
    };
    const history = async (dir: "back" | "forward") => {
      calls.push(`history:${dir}`);
      return true;
    };
    const slot = async (rect: SlotRect, doDock: boolean) => {
      lastSlot.current = rect;
      return doDock;
    };
    const onConsole = (cb: (e: ConsoleEntry) => void) => {
      cb({ level: "warn", text: "mok: мока-предупреждение", at: 1 });
      return () => {};
    };
    const { container } = render(
      <Inspector {...base} browserWinOpen={open} browserWinHistory={history} browserWinSlot={slot} onConsole={onConsole} />,
    );
    fireEvent.click(Array.from(container.querySelectorAll(".tab")).find((t) => t.textContent?.includes("Браузер"))!);

    fireEvent.click(Array.from(container.querySelectorAll(".winrow button")).find((b) => b.textContent === "в окне")!);
    await waitFor(() => expect(container.querySelector(".slot")).toBeTruthy());
    expect(calls[0]).toBe("open:https://example.com");
    // слот измерен в CSS px + dpr: по нему Rust приставляет окно к панели
    expect(lastSlot.current).toBeTruthy();
    expect(lastSlot.current!.dpr).toBeGreaterThan(0);

    // история идёт в webview-окно, а не в CDP-вкладку
    fireEvent.click(Array.from(container.querySelectorAll(".browsernav button")).find((b) => b.textContent === "←")!);
    await waitFor(() => expect(calls).toContain("history:back"));

    // console.* из окна
    await waitFor(() => expect(container.querySelector(".console")?.textContent).toContain("mok: мока-предупреждение"));
    expect(container.querySelector(".cline.warn span")?.textContent).toBe("warn");
  });
});
