import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Block, BrowserPage, BrowserShot, BrowserTab, BrowserWin, ConsoleEntry, FileEntry, FileText, GuiSettings, Profile, SessionMeta, SlotRect, TurnStats, Workspace } from "../types";
import { answerRate, fmtBytes, fmtMs, fmtRate, group } from "../lib/format";
import { activeModel } from "../lib/attachments";
import { contextBudget, contextSource } from "../lib/context";
import { highlight, tooBig } from "../lib/highlight";

interface Props {
  stats: TurnStats | null;
  running: boolean;
  liveRate: number;
  blocks: Block[];
  settings: GuiSettings | null;
  workspace: Workspace | null;
  session: SessionMeta | null;
  profiles: Profile[];
  /** панель свёрнута → ширина уезжает в 0 с анимацией */
  open: boolean;
  /** файлы проекта для обзора (папки + файлы) */
  files?: FileEntry[] | null;
  /** перечислить заново */
  onRefresh?: (() => void) | null;
  /** чтение текстового файла проекта (для подсветки) */
  readFileText?: ((rel: string) => Promise<FileText | null>) | null;
  /** картинка проекта как data: URL */
  readFileImage?: ((rel: string) => Promise<string | null>) | null;
  /** браузер через CDP: вкладки, url, страница, переход */
  browserTabs?: (() => Promise<BrowserTab[]>) | null;
  browserOpen?: ((url: string) => Promise<BrowserTab | null>) | null;
  browserRead?: ((id: string) => Promise<BrowserPage | null>) | null;
  browserNavigate?: ((id: string, url: string) => Promise<boolean>) | null;
  browserEval?: ((id: string, expr: string) => Promise<string>) | null;
  browserActivate?: ((id: string) => Promise<boolean>) | null;
  browserClose?: ((id: string) => Promise<boolean>) | null;
  browserShot?: (() => Promise<BrowserShot | null>) | null;
  /** настоящее webview-окно (wry): свой профиль, JS на странице выполняется */
  browserWinOpen?: ((url: string) => Promise<BrowserWin | null>) | null;
  browserWinNavigate?: ((url: string) => Promise<boolean>) | null;
  browserWinHistory?: ((dir: "back" | "forward") => Promise<boolean>) | null;
  browserWinReload?: (() => Promise<boolean>) | null;
  browserWinDevtools?: (() => Promise<boolean>) | null;
  /** панель сообщает rect слота: окно приставляется к ней */
  browserWinSlot?: ((slot: SlotRect, dock: boolean) => Promise<boolean>) | null;
  browserWinInfo?: (() => Promise<BrowserWin | null>) | null;
  browserWinClose?: (() => Promise<boolean>) | null;
  /** console.* из этого окна */
  onConsole?: ((cb: (e: ConsoleEntry) => void) => () => void) | null;
}

/** вкладка панели: как в DSH — несколько открытых, файл читается своей вкладкой */
export type PanelKind = "start" | "session" | "metrics" | "tools" | "files" | "browser" | "file";

export interface PanelTab {
  id: number;
  kind: PanelKind;
  title: string;
  /** для вкладки файла — относительный путь */
  rel?: string;
  text?: string | null;
  image?: string | null;
  truncated?: boolean;
  note?: string | null;
}

const LABEL: Record<PanelKind, string> = {
  start: "Start",
  session: "Сессия",
  metrics: "Метрики",
  tools: "Инструменты",
  files: "Файлы",
  browser: "Браузер",
  file: "Файл",
};

/** чем панель может стать: список стартового экрана */
const START_ROWS: { kind: PanelKind; glyph: string; label: string }[] = [
  { kind: "files", glyph: "🗂", label: "Файлы проекта" },
  { kind: "session", glyph: "◔", label: "Сессия" },
  { kind: "metrics", glyph: "▤", label: "Метрики" },
  { kind: "tools", glyph: "⚙", label: "Инструменты" },
  { kind: "browser", glyph: "🌐", label: "Браузер" },
];

let tabSeq = 1;
const nextTabId = () => tabSeq++;

function baseName(rel: string): string {
  return rel.split("/").pop() || rel;
}

function glyphFor(t: PanelTab): string {
  if (t.kind === "start") return "🧭";
  if (t.kind === "files") return "🗂";
  if (t.kind === "browser") return "🌐";
  if (t.kind === "session") return "◔";
  if (t.kind === "metrics") return "▤";
  if (t.kind === "tools") return "⚙";
  const ext = (t.rel ?? "").split(".").pop() ?? "";
  if (ext === "md") return "📘";
  if (ext === "css") return "🎨";
  if (ext === "json") return "🧩";
  return "📄";
}

export default function Inspector(p: Props) {
  const [tabs, setTabs] = useState<PanelTab[]>(() => [
    { id: nextTabId(), kind: "files", title: "Файлы" },
    { id: nextTabId(), kind: "session", title: "Сессия" },
    { id: nextTabId(), kind: "browser", title: "Браузер" },
  ]);
  const [active, setActive] = useState<number>(0);

  const [q, setQ] = useState("");
  const [kindFilter, setKindFilter] = useState("all");
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());

  const [btabs, setBtabs] = useState<BrowserTab[]>([]);
  const [bactive, setBactive] = useState<string | null>(null);
  const [bpage, setBpage] = useState<BrowserPage | null>(null);
  const [burl, setBurl] = useState("");
  const [bshot, setBshot] = useState<BrowserShot | null>(null);
  const [bbusy, setBbusy] = useState(false);
  const [bnote, setBnote] = useState<string | null>(null);
  /** webview-окно браузера: открыто ли, пристегнуто ли, что пишет в console */
  const [win, setWin] = useState<BrowserWin | null>(null);
  const [dock, setDock] = useState(true);
  const [consoleLines, setConsoleLines] = useState<ConsoleEntry[]>([]);
  const slotRef = useRef<HTMLDivElement | null>(null);

  // в новом диалоге метрик нет: вкладка «Метрики» доступна, когда придут данные
  const hasMetrics = Boolean(p.stats) || p.running;
  const activeTab = tabs.find((t) => t.id === active) ?? tabs[0];

  // вкладки браузера подтягиваем, когда открыта вкладка «Браузер»
  useEffect(() => {
    if (activeTab?.kind !== "browser" || !p.browserTabs) return;
    void p
      .browserTabs()
      .then((t) => {
        setBtabs(t);
        if (t.length && !bactive) void readFirst(t);
      })
      .catch(() => setBtabs([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab?.kind, p.browserTabs]);

  // console.* из webview-окна: подписываемся, когда backend появился
  useEffect(() => {
    if (!p.onConsole) return;
    const un = p.onConsole((e) => setConsoleLines((prev) => [...prev.slice(-199), e]));
    return un;
  }, [p.onConsole]);

  // пристёгиваем окно к слоту: rect меряем в CSS px, dpr берём с экрана
  useEffect(() => {
    if (!win || !dock || !p.browserWinSlot) return;
    const el = slotRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    void p
      .browserWinSlot({ x: r.left, y: r.top, w: r.width, h: r.height, dpr: window.devicePixelRatio || 1 }, true)
      .catch(() => null);
  }, [win, dock, p.browserWinSlot]);

  function patch(id: number, changes: Partial<PanelTab>) {
    setTabs((prev) => prev.map((t) => (t.id === id ? { ...t, ...changes } : t)));
  }

  /** открыть вкладку: уже открыта — просто показать; иначе добавить */
  function openTab(kind: PanelKind) {
    const existing = tabs.find((t) => t.kind === kind && kind !== "file");
    if (existing) {
      setActive(existing.id);
      return;
    }
    const tab: PanelTab = { id: nextTabId(), kind, title: LABEL[kind] };
    setTabs((prev) => [...prev, tab]);
    setActive(tab.id);
  }

  /** файл читается своей вкладкой, как в DSH */
  function openFile(f: FileEntry) {
    const existing = tabs.find((t) => t.kind === "file" && t.rel === f.rel);
    if (existing) {
      setActive(existing.id);
      return;
    }
    const tab: PanelTab = { id: nextTabId(), kind: "file", title: baseName(f.rel), rel: f.rel };
    setTabs((prev) => [...prev, tab]);
    setActive(tab.id);
    void loadInto(tab, f.kind);
  }

  async function loadInto(tab: PanelTab, kind: string) {
    if (!tab.rel) return;
    if (kind === "image") {
      const url = await p.readFileImage?.(tab.rel).catch(() => null);
      patch(tab.id, { image: url, note: url ? null : "картинка не читается" });
      return;
    }
    const t = await p.readFileText?.(tab.rel).catch(() => null);
    if (!t) {
      patch(tab.id, { note: "файл не читается (нет чтения или он не текстовый)" });
      return;
    }
    patch(tab.id, { text: t.text, truncated: t.truncated });
  }

  /** закрыть вкладку: последнюю тоже можно, панель тогда показывает Start */
  function closeTab(id: number) {
    setTabs((prev) => {
      const i = prev.findIndex((t) => t.id === id);
      if (i < 0) return prev;
      const next = prev.filter((t) => t.id !== id);
      if (activeTab?.id === id) setActive(next.length ? next[Math.max(0, i - 1)].id : 0);
      return next;
    });
  }

  /* ── дерево файлов ── */

  function rowMatches(f: FileEntry): boolean {
    if (kindFilter !== "all" && f.kind !== kindFilter) return false;
    if (!q.trim()) return true;
    const needle = q.trim().toLowerCase();
    return f.rel.toLowerCase().includes(needle);
  }

  /* плоский список от ядра превращаем в настоящее дерево: каждый файл висит на своей
     папке, независимо от того, в каком порядке пришли строки */
  const KIND_RANK: Record<string, number> = { dir: 0, text: 1, image: 2, other: 3 };

  function parentOf(rel: string): string {
    return rel.includes("/") ? rel.slice(0, rel.lastIndexOf("/")) : "";
  }

  function buildTree(list: FileEntry[]): Map<string, FileEntry[]> {
    const present = new Set(list.map((e) => e.rel));
    // если промежуточная папка не попала в список, цепляем к ближайшей присутствующей
    const anchor = (rel: string): string => {
      let parent = parentOf(rel);
      while (parent && !present.has(parent)) parent = parentOf(parent);
      return parent;
    };
    const byParent = new Map<string, FileEntry[]>();
    for (const e of list) {
      const key = anchor(e.rel);
      const bucket = byParent.get(key);
      if (bucket) bucket.push(e);
      else byParent.set(key, [e]);
    }
    for (const bucket of byParent.values()) {
      bucket.sort((a, b) => (KIND_RANK[a.kind] ?? 4) - (KIND_RANK[b.kind] ?? 4) || a.rel.localeCompare(b.rel));
    }
    return byParent;
  }

  function subtreeHasMatch(tree: Map<string, FileEntry[]>, f: FileEntry): boolean {
    if (rowMatches(f)) return true;
    return (tree.get(f.rel) ?? []).some((c) => subtreeHasMatch(tree, c));
  }

  function treeRows(tree: Map<string, FileEntry[]>, parent: string, depth: number): ReactNode[] {
    const out: ReactNode[] = [];
    const searching = q.trim() !== "";
    for (const f of tree.get(parent) ?? []) {
      if (!subtreeHasMatch(tree, f)) continue;
      out.push(
        <button
          key={f.rel}
          className={`frow trow ${f.kind === "dir" ? "dir" : ""} ${openRel.has(f.rel) ? "on" : ""}`}
          style={{ paddingLeft: `${0.4 + depth * 0.6}rem` }}
          onClick={() => (f.kind === "dir" ? toggleDir(f.rel) : openFile(f))}
          title={f.kind === "dir" ? "свернуть/развернуть" : `${f.rel} · ${fmtBytes(f.size)} · ${f.kind}`}
        >
          <span>{f.kind === "dir" ? (collapsed.has(f.rel) && !searching ? "▸" : "▾") : f.kind === "image" ? "🖼" : f.kind === "text" ? "📄" : "·"}</span>
          <b>{baseName(f.rel)}</b>
          <em>{f.kind === "dir" ? "" : fmtBytes(f.size)}</em>
        </button>,
      );
      if (f.kind === "dir" && (searching || !collapsed.has(f.rel))) {
        out.push(...treeRows(tree, f.rel, depth + 1));
      }
    }
    return out;
  }

  function toggleDir(rel: string) {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(rel)) next.delete(rel);
      else next.add(rel);
      return next;
    });
  }

  /* ── браузер ── */

  async function readFirst(list: BrowserTab[]) {
    const page = list.find((t) => t.ty === "page") ?? list[0];
    setBactive(page.id);
    await readPage(page.id);
  }

  async function readPage(id: string) {
    if (!p.browserRead) return;
    setBbusy(true);
    setBnote(null);
    try {
      const page = await p.browserRead(id);
      setBpage(page);
      if (page) setBurl(page.url);
      if (!page) setBnote("страница не читается: CDP ничего не вернул");
    } catch (e) {
      setBnote(`CDP не ответил: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  async function selectBrowserTab(t: BrowserTab) {
    setBactive(t.id);
    if (p.browserActivate) await p.browserActivate(t.id).catch(() => null);
    await readPage(t.id);
  }

  async function go(url: string) {
    if (!url.trim()) return;
    setBbusy(true);
    setBnote(null);
    try {
      if (win && p.browserWinNavigate) {
        await p.browserWinNavigate(url.trim());
        setWin((w) => (w ? { ...w, url: url.trim() } : w));
        return;
      }
      if (bactive && p.browserNavigate) {
        await p.browserNavigate(bactive, url.trim());
        await readPage(bactive);
      } else if (p.browserOpen) {
        const t = await p.browserOpen(url.trim());
        if (t) {
          setBtabs((x) => [...x, t]);
          setBactive(t.id);
          await readPage(t.id);
        }
      }
    } catch (e) {
      setBnote(`переход не получился: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  async function nav(expr: string) {
    setBbusy(true);
    setBnote(null);
    try {
      if (win) {
        // история и перезагрузка webview-окна, не CDP-вкладки
        if (expr === "history.back()" && p.browserWinHistory) await p.browserWinHistory("back");
        else if (expr === "history.forward()" && p.browserWinHistory) await p.browserWinHistory("forward");
        else if (expr === "location.reload()" && p.browserWinReload) await p.browserWinReload();
        const info = await p.browserWinInfo?.().catch(() => null);
        if (info?.url) setBurl(info.url);
        return;
      }
      if (!bactive || !p.browserEval) return;
      await p.browserEval(bactive, expr);
      await readPage(bactive);
    } catch (e) {
      setBnote(`CDP не ответил: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  /* ── webview-окно браузера (wry): JS выполняется, профиль отдельный ── */

  function toggleDock(next: boolean) {
    setDock(next);
    if (!win || !p.browserWinSlot) return;
    const r = slotRef.current?.getBoundingClientRect();
    if (!r) return;
    void p
      .browserWinSlot({ x: r.left, y: r.top, w: r.width, h: r.height, dpr: window.devicePixelRatio || 1 }, next)
      .catch(() => null);
  }

  async function openWin() {
    if (!p.browserWinOpen) return;
    try {
      const w = await p.browserWinOpen(burl.trim() || "https://example.com");
      if (w) setWin(w);
      else setBnote("окно не открылось");
    } catch (e) {
      setBnote(`окно не открылось: ${(e as Error).message}`);
    }
  }

  async function closeWin() {
    if (!p.browserWinClose) return;
    try {
      if (await p.browserWinClose()) setWin(null);
    } catch (e) {
      setBnote(`окно не закрылось: ${(e as Error).message}`);
    }
  }

  async function screenshot() {
    if (!p.browserShot) return;
    setBbusy(true);
    setBnote(null);
    try {
      const s = await p.browserShot();
      setBshot(s);
      if (!s) setBnote("окно браузера не найдено");
    } catch (e) {
      setBnote(`снимок не получился: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  const s = p.stats;
  const total = s ? Math.max(s.reasoning_ms + s.answer_ms + s.tools_ms, 1) : 1;
  const provider = p.settings?.providers.find((x) => x.id === p.settings?.active_provider);
  const entries = p.files ?? [];
  const openRel = new Set(tabs.filter((t) => t.kind === "file").map((t) => t.rel));
  const tree = buildTree(entries);
  const rows = activeTab?.kind === "files" ? treeRows(tree, "", 0) : [];

  return (
    <aside className={p.open ? "insp" : "insp closed"} aria-hidden={!p.open}>
      <div className="tabstrip">
        {tabs.map((t) => (
          <div
            key={t.id}
            className={`tab ${t.id === activeTab?.id ? "on" : ""}`}
            title={t.rel ?? t.title}
            onClick={() => setActive(t.id)}
          >
            <span className="tg">{glyphFor(t)}</span>
            <b className="tt">{t.title}</b>
            <button
              className="tx"
              title="закрыть вкладку"
              onClick={(e) => {
                e.stopPropagation();
                closeTab(t.id);
              }}
            >
              ×
            </button>
          </div>
        ))}
        <button className="tab add" title="новая вкладка" onClick={() => openTab("start")}>
          +
        </button>
      </div>

      <div className="body">
        {(tabs.length === 0 || activeTab?.kind === "start") && (
          <div className="start">
            <div className="startglyph">🧭</div>
            <div className="startlist">
              {START_ROWS.filter((r) => r.kind !== "metrics" || hasMetrics).map((r) => (
                <button key={r.kind} className="startrow" onClick={() => openTab(r.kind)}>
                  <span className="sicon">{r.glyph}</span>
                  <b>{r.label}</b>
                </button>
              ))}
            </div>
            <p className="hint-inline">
              Start — это вкладка: «+» в полосе открывает её, выбор строки открывает саму вкладку.
              Терминала и diff-вью в этой панели нет.
            </p>
          </div>
        )}
        {activeTab?.kind === "session" && (
          <>
            <div className="sec">
              <h3>Контекст</h3>
              <dl className="kv">
                <dt>Бюджет</dt>
                <dd>
                  {p.settings
                    ? `${group(contextBudget(activeModel(p.settings), p.settings.context_budget_tokens))} ток. · ${
                        contextSource(activeModel(p.settings)) === "model" ? "окно модели" : "настройка"
                      }`
                    : "—"}
                </dd>
                <dt>Сообщений</dt>
                <dd>{p.session ? p.session.messages : 0}</dd>
                <dt>Оценка окна</dt>
                <dd>{p.session ? `≈${group(p.session.est_tokens)} ток.` : "—"}</dd>
              </dl>
            </div>
            <div className="sec">
              <h3>Агент</h3>
              <dl className="kv">
                <dt>Провайдер</dt>
                <dd>{provider?.name ?? "—"}</dd>
                <dt>Модель</dt>
                <dd>{p.settings?.selected_model ?? provider?.selected_model ?? "—"}</dd>
                <dt>Профиль</dt>
                <dd>
                  {(() => {
                    const f = p.profiles.find((x) => x.id === (p.session?.profile ?? p.settings?.profile_id));
                    return f ? (
                      <>
                        {f.name}
                        <i className="hint-inline">{f.tools.length ? f.tools.join(" · ") : "все инструменты"}</i>
                      </>
                    ) : (
                      "—"
                    );
                  })()}
                </dd>
                <dt>Размышления</dt>
                <dd>
                  {(() => {
                    const m = activeModel(p.settings);
                    if (!m || m.reasoning_enabled === false) return "нет у модели";
                    const sel = m.reasoning_selected ?? null;
                    if (sel === "off") return "выключены";
                    if (sel) {
                      const api = (m.reasoning_levels ?? []).find((l) => l.level === sel)?.api_value;
                      return `${sel}${api ? ` → ${api}` : ""}`;
                    }
                    const g = p.settings?.reasoning_mode ?? null;
                    return g ? `общая: ${g}` : "авто";
                  })()}
                </dd>
                <dt>Раунды</dt>
                <dd>до {p.settings?.max_tool_rounds ?? 12}</dd>
                <dt>Поток</dt>
                <dd>{p.settings?.fake ? "fake (без сети)" : "live SSE"}</dd>
              </dl>
            </div>
            <div className="sec">
              <h3>Окружение</h3>
              <dl className="kv">
                <dt>Проект</dt>
                <dd>{p.workspace?.path ?? "—"}</dd>
                <dt>Сессия</dt>
                <dd>{p.session?.path ?? "—"}</dd>
                <dt>Обновлена</dt>
                <dd>{p.session ? new Date(p.session.updated_at).toLocaleString("ru-RU") : "—"}</dd>
              </dl>
            </div>
          </>
        )}

        {activeTab?.kind === "metrics" && (
          <>
            <div className="sec">
              <div className="speed">
                <span className="big">{fmtRate(p.running ? p.liveRate : s ? answerRate(s) : 0)}</span>
                <span className="cap">{p.running ? "в реальном времени" : "средняя скорость ответа"}</span>
              </div>
              <div className="bars" style={{ marginTop: 10 }}>
                <div className="brow">
                  <span>размышление</span>
                  <div className="bar">
                    <i style={{ width: `${Math.round(((s?.reasoning_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.reasoning_ms) : "—"}</span>
                </div>
                <div className="brow">
                  <span>ответ</span>
                  <div className="bar bar-a">
                    <i className="a" style={{ width: `${Math.round(((s?.answer_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.answer_ms) : "—"}</span>
                </div>
                <div className="brow">
                  <span>тулы</span>
                  <div className="bar">
                    <i style={{ width: `${Math.round(((s?.tools_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.tools_ms) : "—"}</span>
                </div>
              </div>
            </div>
            <div className="sec">
              <h3>Ход</h3>
              <div className="mini">
                <div>
                  <span className="k">всего</span>
                  <b>{s ? fmtMs(s.total_ms) : "—"}</b>
                </div>
                <div>
                  <span className="k">первый символ</span>
                  <b>{s ? fmtMs(s.ttft_ms) : "—"}</b>
                </div>
                <div>
                  <span className="k">токены в</span>
                  <b>{s ? group(s.prompt_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">токены из</span>
                  <b>{s ? group(s.completion_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">размышление, ток.</span>
                  <b>{s ? group(s.reasoning_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">тулов</span>
                  <b>{s ? `${s.tool_calls}${s.tool_errors ? ` · ${s.tool_errors} ошиб.` : ""}` : "—"}</b>
                </div>
              </div>
            </div>
            <div className="sec">
              <h3>Скорость провайдера</h3>
              <div className="mini">
                <div>
                  <span className="k">генерация</span>
                  <b>{s ? fmtRate(s.provider_tok_per_sec) : "—"}</b>
                </div>
                <div>
                  <span className="k">промпт</span>
                  <b>{s ? fmtRate(s.provider_prompt_tok_per_sec) : "—"}</b>
                </div>
              </div>
            </div>
          </>
        )}

        {activeTab?.kind === "tools" && (
          <div className="sec">
            <h3>Вызовы</h3>
            {p.blocks.filter((b) => b.kind === "tool").length === 0 && (
              <div className="empty">в этой сессии вызовов ещё не было</div>
            )}
            <dl className="kv">
              {p.blocks
                .filter((b) => b.kind === "tool")
                .map((b, i) => {
                  const done = Boolean(b.meta?.done);
                  const ok = b.meta?.ok as boolean | undefined;
                  return (
                    <div key={i} style={{ display: "contents" }}>
                      <dt>{done ? (ok ? "✓" : "✗") : "…"}</dt>
                      <dd>
                        {(b.meta?.name as string) ?? "tool"} ·{" "}
                        {done ? fmtMs((b.meta?.ms as number) ?? 0) : "выполняется"} ·{" "}
                        {done ? fmtBytes(((b.meta?.output as string) ?? "").length) : "—"}
                      </dd>
                    </div>
                  );
                })}
            </dl>
          </div>
        )}

        {activeTab?.kind === "files" && (
          <>
            <div className="sec phead">
              <div className="prow">
                <b title={p.workspace?.path ?? ""}>{p.workspace?.path ?? "проект не выбран"}</b>
                <button className="ghost" title="перечислить заново" onClick={() => p.onRefresh?.()}>
                  ⟳
                </button>
              </div>
              <input className="tsearch" value={q} placeholder="поиск по имени" onChange={(e) => setQ(e.target.value)} />
              <div className="chips">
                {[
                  ["all", "все"],
                  ["dir", "папки"],
                  ["text", "текст"],
                  ["image", "картинки"],
                  ["other", "прочее"],
                ].map(([k, label]) => (
                  <button key={k} className={`chip ${kindFilter === k ? "on" : ""}`} onClick={() => setKindFilter(k)}>
                    {label}
                  </button>
                ))}
              </div>
              <div className="mini">
                <div>
                  <span className="k">показано</span>
                  <b>{rows.length}</b>
                </div>
                <div>
                  <span className="k">папок</span>
                  <b>{entries.filter((f) => f.kind === "dir").length}</b>
                </div>
                <div>
                  <span className="k">текстовых</span>
                  <b>{entries.filter((f) => f.kind === "text").length}</b>
                </div>
              </div>
            </div>
            <div className="filelist tree">
              {rows.length === 0 && <div className="empty">файлов нет — выбери проект</div>}
              {rows}
            </div>
          </>
        )}

        {activeTab?.kind === "file" && (
          <div className="sec fileview">
            <h3>
              {activeTab.rel}
              {activeTab.truncated ? " · показано начало" : ""}
            </h3>
            {activeTab.note && <div className="warn-note">⚠ {activeTab.note}</div>}
            {activeTab.image && <img className="thumb" src={activeTab.image} alt={activeTab.rel} />}
            {activeTab.text != null && !tooBig(activeTab.text) && (
              <pre className="code" dangerouslySetInnerHTML={{ __html: highlight(activeTab.text) }} />
            )}
            {activeTab.text != null && tooBig(activeTab.text) && <pre className="code">{activeTab.text.slice(0, 4000)}</pre>}
          </div>
        )}

        {activeTab?.kind === "browser" && (
          <div className="browserpanel">
            <div className="browsernav">
              <button className="ghost" title="назад" disabled={bbusy || (!win && !bactive)} onClick={() => void nav("history.back()")}>
                ←
              </button>
              <button className="ghost" title="вперёд" disabled={bbusy || (!win && !bactive)} onClick={() => void nav("history.forward()")}>
                →
              </button>
              <button className="ghost" title="перезагрузить" disabled={bbusy || (!win && !bactive)} onClick={() => void nav("location.reload()")}>
                ⟳
              </button>
              <input
                type="text"
                value={burl}
                placeholder="адрес HTTP(S)"
                onChange={(e) => setBurl(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void go(burl);
                }}
              />
              <button className="btn" disabled={bbusy || !burl.trim()} onClick={() => void go(burl)}>
                ➤
              </button>
              <button className="ghost" title="снимок окна браузера" disabled={bbusy || !p.browserShot} onClick={() => void screenshot()}>
                снимок
              </button>
            </div>
            {p.browserWinOpen && (
              <div className="winrow">
                <button className="ghost" title="рендерить страницу в webview-окне: там выполняется JS" onClick={() => void openWin()}>
                  в окне
                </button>
                <button className="ghost" title="DevTools этого окна (F12)" onClick={() => void p.browserWinDevtools?.().catch(() => null)}>
                  F12
                </button>
                <label className="docklab" title="пришпионовать окно к слоту панели">
                  <input type="checkbox" checked={dock} onChange={(e) => toggleDock(e.target.checked)} />
                  пристегнуть
                </label>
                {win && (
                  <button className="ghost" title="закрыть webview-окно" onClick={() => void closeWin()}>
                    закрыть окно
                  </button>
                )}
                {win && <span className="hint-inline">{win.profile}</span>}
              </div>
            )}
            {bnote && <div className="warn-note">⚠ {bnote}</div>}
            {bbusy && <div className="empty">ждёт ответ CDP…</div>}
            <div className="filelist btabs">
              {btabs.length === 0 && (
                <div className="empty">
                  вкладок нет: браузер нужно запустить с --remote-debugging-port=9222
                </div>
              )}
              {btabs.map((t) => (
                <button
                  key={t.id}
                  className={`frow ${t.id === bactive ? "on" : ""}`}
                  title={`${t.url} · id ${t.id}`}
                  onClick={() => void selectBrowserTab(t)}
                >
                  <span>{t.ty === "page" ? "▸" : "·"}</span>
                  <b>{t.title}</b>
                  <em>{t.url}</em>
                </button>
              ))}
            </div>
            {win && dock ? (
              <div className="pageview">
                <div className="purl">{win.url || burl || "—"} · webview-окно</div>
                <div className="slot" ref={slotRef}>
                  <span className="hint-inline">
                    страница рендерится в webview-окне, пристёгнутом к этому месту: там выполняется её JS.
                  </span>
                </div>
              </div>
            ) : bpage ? (
              <div className="pageview">
                <div className="purl">{bpage.title || "(без заголовка)"} · {bpage.url}</div>
                {bpage.srcdoc ? (
                  <iframe
                    className="pageframe"
                    title={bpage.title || "страница"}
                    srcDoc={bpage.srcdoc}
                    sandbox="allow-same-origin"
                  />
                ) : (
                  <div className="ptext">{bpage.text || "страница пустая"}</div>
                )}
                {bpage.links.length > 0 && (
                  <div className="plinks">
                    {bpage.links.map((l, i) => (
                      <button key={i} className="plink" title={l.href} onClick={() => void go(l.href)}>
                        {l.text || l.href}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            ) : null}
            {bshot && !bpage?.srcdoc && <img className="thumb" src={bshot.data} alt={bshot.rel} />}
            {consoleLines.length > 0 && (
              <div className="sec console">
                <h3>console webview-окна</h3>
                {consoleLines.map((l, i) => (
                  <div key={i} className={`cline ${l.level}`}>
                    <span>{l.level}</span>
                    <b>{l.text}</b>
                  </div>
                ))}
              </div>
            )}
            <p className="hint-inline">
              «в окне» — настоящий webview (wry) с отдельным профилем `exe/browser-profile`: страница
              рендерится и выполняет свои скрипты, F12 открывает DevTools этого окна. Без окна панель
              показывает разметку, полученную по CDP, без выполнения скриптов: это превью документа,
              а не вкладка браузера. История, переход и перезагрузка идут в окно, если оно открыто,
              иначе — по CDP-WebSocket в реальную вкладку.
            </p>
          </div>
        )}
      </div>
    </aside>
  );
}
