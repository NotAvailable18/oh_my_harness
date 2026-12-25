import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Attachment, Block, FileEntry, FileText, GuiSettings, Profile, SessionMeta, SlotRect, Task, TurnStats, Workspace } from "../types";
import { answerRate, fmtBytes, fmtMs, fmtRate, group } from "../lib/format";
import { activeModel } from "../lib/attachments";
import { contextBudget, contextSource } from "../lib/context";
import { highlight, tooBig } from "../lib/highlight";
import { STATE_LABEL, fmtSource, srcTitle, useBgJobs, type BgApi } from "./BgJobs";

interface Props {
  stats: TurnStats | null;
  running: boolean;
  liveRate: number;
  blocks: Block[];
  settings: GuiSettings | null;
  workspace: Workspace | null;
  session: SessionMeta | null;
  profiles: Profile[];
  /** мокап: карточки «Активные процессы» и «Последние события» в обзоре */
  tasks?: Task[];
  sessions?: SessionMeta[];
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
  /** встроенный браузер: child webview главного окна */
  browserNavigate?: ((url: string) => Promise<void>) | null;
  browserBack?: (() => Promise<void>) | null;
  browserForward?: (() => Promise<void>) | null;
  browserReload?: (() => Promise<void>) | null;
  browserCurrentUrl?: (() => Promise<string>) | null;
  /** панель сообщает rect слота: child webview приставляется к нему; visible=false — спрятать */
  browserSlot?: ((slot: SlotRect, visible: boolean) => Promise<void>) | null;
  /** скрыть панель (кнопка в правом верхнем углу) */
  onHide?: (() => void) | null;
  /** текстовое вложение из чата: открывается вкладка «Вложение» с превью */
  attPreview?: Attachment | null;
  /** API фоновых задач для вкладки «Процессы» (завершившиеся bg-задачи) */
  bg?: BgApi | null;
}

/** вкладка панели: как в DSH — несколько открытых, файл читается своей вкладкой */
export type PanelKind = "start" | "session" | "metrics" | "tools" | "files" | "browser" | "file" | "overview" | "att" | "proc";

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
  overview: "Обзор",
  att: "Вложение",
  proc: "Процессы",
};

/** чем панель может стать: список стартового экрана */
const START_ROWS: { kind: PanelKind; glyph: string; label: string }[] = [
  { kind: "files", glyph: "🗂", label: "Файлы проекта" },
  { kind: "session", glyph: "◔", label: "Сессия" },
  { kind: "metrics", glyph: "▤", label: "Метрики" },
  { kind: "tools", glyph: "⚙", label: "Инструменты" },
  { kind: "browser", glyph: "🌐", label: "Браузер" },
  { kind: "proc", glyph: "⏵", label: "Процессы" },
];

let tabSeq = 1;
const nextTabId = () => tabSeq++;

function baseName(rel: string): string {
  return rel.split("/").pop() || rel;
}

function glyphFor(t: PanelTab): string {
  if (t.kind === "start") return "🧭";
  if (t.kind === "overview") return "📈";
  if (t.kind === "files") return "🗂";
  if (t.kind === "browser") return "🌐";
  if (t.kind === "session") return "◔";
  if (t.kind === "metrics") return "▤";
  if (t.kind === "tools") return "⚙";
  if (t.kind === "att") return "📎";
  if (t.kind === "proc") return "⏵";
  const ext = (t.rel ?? "").split(".").pop() ?? "";
  if (ext === "md") return "📘";
  if (ext === "css") return "🎨";
  if (ext === "json") return "🧩";
  return "📄";
}

/** Вкладка «Процессы»: завершившиеся фоновые задачи (done/failed/stopped),
 *  свежие сверху. Исполняющиеся живут в кнопке «Фон» в чате.
 *  Клик по строке раскрывает лог задачи. */
function ProcFolder({ bg }: { bg: BgApi | null }) {
  const { jobs } = useBgJobs(bg);
  const [openId, setOpenId] = useState<string | null>(null);
  const [log, setLog] = useState<string | null>(null);

  useEffect(() => {
    if (!bg || !openId) {
      setLog(null);
      return;
    }
    let alive = true;
    bg
      .output(openId, 300)
      .then((t) => {
        if (alive) setLog(t);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [bg, openId]);

  if (!bg) return <div className="sec"><div className="empty">API фоновых задач недоступен</div></div>;
  const finished = jobs
    .filter((j) => j.status !== "running")
    .sort((a, b) => (b.finished_at ?? "").localeCompare(a.finished_at ?? ""));
  return (
    <div className="sec">
      <h3>Процессы</h3>
      {finished.length === 0 && <div className="empty">завершившихся задач нет</div>}
      {finished.map((j) => (
        <div className={`procrow ${j.status}`} key={j.id}>
          <button
            className="procrow-main"
            title={`${j.command}${srcTitle(j.source) ? `\nисточник: ${srcTitle(j.source)}` : ""}\nлог: ${j.log_path}`}
            onClick={() => setOpenId(openId === j.id ? null : j.id)}
          >
            <span className={`procdot ${j.status}`} aria-hidden="true" />
            <span className="bgcmd">{j.command}</span>
            {fmtSource(j.source) && <span className="bgsrc">{fmtSource(j.source)}</span>}
            <span className="bgestate">
              {STATE_LABEL[j.status] ?? j.status}
              {j.exit_code != null ? ` (${j.exit_code})` : ""}
            </span>
          </button>
          {openId === j.id && <pre className="bglog">{log ?? "загрузка…"}</pre>}
        </div>
      ))}
    </div>
  );
}

export default function Inspector(p: Props) {
  const [tabs, setTabs] = useState<PanelTab[]>(() => [
    // мокап: правая колонка начинается с обзора-карточек, как на картинке
    { id: nextTabId(), kind: "overview", title: "Обзор" },
    { id: nextTabId(), kind: "files", title: "Файлы" },
    { id: nextTabId(), kind: "proc", title: "Процессы" },
    { id: nextTabId(), kind: "session", title: "Сессия" },
    { id: nextTabId(), kind: "browser", title: "Браузер" },
  ]);
  const [active, setActive] = useState<number>(0);

  const [q, setQ] = useState("");
  const [kindFilter, setKindFilter] = useState("all");
  /** раскрытые папки дерева: по умолчанию пусто — все папки свёрнуты */
  const [expanded, setExpanded] = useState<Set<string>>(new Set());

  /** встроенный браузер: адресная строка и rect слота */
  const [addr, setAddr] = useState("");
  const slotRef = useRef<HTMLDivElement | null>(null);
  const lastRect = useRef<SlotRect>({ x: 0, y: 0, w: 1, h: 1 });

  // в новом диалоге метрик нет: вкладка «Метрики» доступна, когда придут данные
  const hasMetrics = Boolean(p.stats) || p.running;
  const activeTab = tabs.find((t) => t.id === active) ?? tabs[0];
  const doingTasks = (p.tasks ?? []).filter((t) => t.status === "doing");
  const queuedTasks = (p.tasks ?? []).filter((t) => t.status === "todo");

  // адресная строка показывает, что сейчас открыто в child webview
  useEffect(() => {
    if (activeTab?.kind !== "browser" || !p.browserCurrentUrl) return;
    void p.browserCurrentUrl().then((u) => setAddr(u)).catch(() => null);
  }, [activeTab?.kind, p.browserCurrentUrl]);

  // rect слота: child webview приставляется к слоту; при уходе с вкладки прячем его
  useEffect(() => {
    const report = (visible: boolean) => {
      if (!p.browserSlot) return;
      const r = slotRef.current?.getBoundingClientRect();
      const rect = r ? { x: r.left, y: r.top, w: r.width, h: r.height } : lastRect.current;
      lastRect.current = rect;
      void p.browserSlot(rect, visible && rect.w > 2 && rect.h > 2).catch(() => null);
    };
    if (!p.open || activeTab?.kind !== "browser") {
      report(false);
      return;
    }
    report(true);
    const el = slotRef.current;
    const ro = new ResizeObserver(() => report(true));
    if (el) ro.observe(el);
    const onWinResize = () => report(true);
    window.addEventListener("resize", onWinResize);
    // панель разворачивается анимацией, а тело панели держит ширину --inspector
    // (слот при этом не меняет размер) — после разворота перепередать слот ещё раз,
    // иначе child webview остаётся скрытым/чёрным
    const t = window.setTimeout(() => report(true), 320);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", onWinResize);
      window.clearTimeout(t);
    };
  }, [activeTab?.kind, p.browserSlot, p.open]);

  // Превью вложения из чата: своя вкладка «Вложение», переиспользует вид файла.
  // Повторный клик по тому же вложению — просто показываем вкладку.
  useEffect(() => {
    const a = p.attPreview;
    if (!a) return;
    setTabs((prev) => {
      const existing = prev.find((t) => t.kind === "att");
      if (existing) {
        setActive(existing.id);
        return prev.map((t) =>
          t.id === existing.id
            ? {
                ...t,
                title: a.name,
                rel: a.name,
                text: a.text ?? null,
                truncated: false,
                note: a.text ? null : "содержимого нет — файл не читается",
              }
            : t,
        );
      }
      const tab: PanelTab = {
        id: nextTabId(),
        kind: "att",
        title: a.name,
        rel: a.name,
        text: a.text ?? null,
        truncated: false,
        note: a.text ? null : "содержимого нет — файл не читается",
      };
      setActive(tab.id);
      return [...prev, tab];
    });
  }, [p.attPreview]);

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
    // закрыли вкладку браузера — выгружаем страницу, чтобы при следующем открытии не висел старый сайт
    const closing = tabs.find((t) => t.id === id);
    if (closing?.kind === "browser") void p.browserNavigate?.("about:blank").catch(() => null);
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
          <span>{f.kind === "dir" ? (!expanded.has(f.rel) && !searching ? "▸" : "▾") : f.kind === "image" ? "🖼" : f.kind === "text" ? "📄" : "·"}</span>
          <b>{baseName(f.rel)}</b>
          <em>{f.kind === "dir" ? "" : fmtBytes(f.size)}</em>
        </button>,
      );
      if (f.kind === "dir" && (searching || expanded.has(f.rel))) {
        out.push(...treeRows(tree, f.rel, depth + 1));
      }
    }
    return out;
  }

  function toggleDir(rel: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(rel)) next.delete(rel);
      else next.add(rel);
      return next;
    });
  }

  /* ── встроенный браузер ── */

  /** переход по адресной строке: без схемы считаем https:// */
  function go() {
    const u = addr.trim();
    if (!u || !p.browserNavigate) return;
    const url = /^(https?:|about:|data:)/i.test(u) ? u : `https://${u}`;
    setAddr(url);
    void p.browserNavigate(url).catch(() => null);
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
        <button
          className="panelhide"
          title="скрыть панель"
          onClick={() => p.onHide?.()}
        >
          ×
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
          </div>
        )}
        {/* мокап: обзор-карточки правой колонки — процессы, проект, события */}
        {activeTab?.kind === "overview" && (
          <div className="io-over">
            <section className="io-card">
              <div className="dash-h">
                <span className="nico" aria-hidden="true">
                  📈
                </span>
                Активные процессы
                <span className="dash-count">
                  {doingTasks.length} / {doingTasks.length + queuedTasks.length}
                </span>
              </div>
              {doingTasks.length === 0 && <div className="dash-empty">Нет запущенных процессов</div>}
              {doingTasks.map((t) => (
                <div className="dash-row" key={t.id}>
                  <span className="dash-tile" aria-hidden="true">
                    🧩
                  </span>
                  <span className="dash-body">
                    <b>{t.title}</b>
                    <span>{t.task_type_name ?? "задача"}</span>
                  </span>
                  <span className="dash-pill">▶ идёт</span>
                </div>
              ))}
            </section>
            <section className="io-card">
              <div className="dash-h">
                <span className="nico" aria-hidden="true">
                  🗂
                </span>
                Текущий проект
              </div>
              {p.workspace ? (
                <div className="dash-row">
                  <span className="dash-tile big" aria-hidden="true">
                    {p.workspace.icon ?? "⧉"}
                  </span>
                  <span className="dash-body">
                    <b>{p.workspace.name}</b>
                    <span>{p.workspace.path}</span>
                  </span>
                  <span className="dash-pill">активен</span>
                </div>
              ) : (
                <div className="dash-empty">проект не выбран</div>
              )}
            </section>
            <section className="io-card">
              <div className="dash-h">
                <span className="nico" aria-hidden="true">
                  🕒
                </span>
                Последние события
              </div>
              {(p.sessions ?? []).length === 0 && <div className="dash-empty">пока тихо</div>}
              {(p.sessions ?? []).slice(0, 5).map((s) => (
                <div className="dash-row" key={s.id}>
                  <span className="dash-dot" aria-hidden="true" />
                  <span className="dash-body">
                    <b>{s.title}</b>
                    <span>{s.messages} сообщ.</span>
                  </span>
                </div>
              ))}
            </section>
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

        {(activeTab?.kind === "file" || activeTab?.kind === "att") && (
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

        {activeTab?.kind === "proc" && <ProcFolder bg={p.bg ?? null} />}

        {activeTab?.kind === "browser" && (
          <div className="browserpanel">
            <div className="browsernav">
              <button className="ghost" title="назад" onClick={() => void p.browserBack?.().catch(() => null)}>
                ←
              </button>
              <button className="ghost" title="вперёд" onClick={() => void p.browserForward?.().catch(() => null)}>
                →
              </button>
              <button className="ghost" title="перезагрузить" onClick={() => void p.browserReload?.().catch(() => null)}>
                ⟳
              </button>
              <input
                type="text"
                value={addr}
                placeholder="адрес страницы…"
                onChange={(e) => setAddr(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") go();
                }}
              />
            </div>
            <div className="slot" ref={slotRef} />
          </div>
        )}
      </div>
    </aside>
  );
}
