import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { UiNode, UiSpec } from "../lib/genui";
import { compileExpr } from "../lib/genui";
import type { GenUISettings } from "../types";

/** Рендер карточек GenUI в ответе модели. Все состояние — локальное:
 *  табы, аккордеон,判卷, фильтры и сортировки не дёргают модель. */
export interface GenuiProps {
  spec: UiSpec;
  settings: GenUISettings;
  /** отправка действия агенту; null — действия выключены в настройках */
  onAction: ((name: string, data: Record<string, unknown>) => void) | null;
  /** чтение относительных картинок из проекта (shots/…): rel → data-url */
  readImage?: ((rel: string) => Promise<string | null>) | null;
}

export function GenuiCard({ spec, settings, onAction, readImage }: GenuiProps) {
  const gap = typeof spec.gap === "number" ? Math.max(0, Math.min(48, spec.gap)) : 12;
  return (
    <div className="g-card" style={{ gap: `${gap}px` }}>
      {spec.title && <div className="g-title">{spec.title}</div>}
      {spec.items.map((n, i) => (
        <NodeView key={i} n={n} depth={0} settings={settings} onAction={onAction} readImage={readImage} />
      ))}
    </div>
  );
}

interface Ctx {
  settings: GenUISettings;
  onAction: ((name: string, data: Record<string, unknown>) => void) | null;
  readImage?: ((rel: string) => Promise<string | null>) | null;
}

function NodeView({ n, depth, ...ctx }: { n: UiNode; depth: number } & Ctx) {
  const { settings, onAction, readImage } = ctx;
  const s = (k: string, d = "") => (typeof n[k] === "string" ? (n[k] as string) : d);
  const num = (k: string, d = 0) => (typeof n[k] === "number" && Number.isFinite(n[k]) ? (n[k] as number) : d);
  const arr = (k: string) => (Array.isArray(n[k]) ? (n[k] as UiNode[]) : []);
  const sub = (key: string) =>
    arr(key).map((c, i) => <NodeView key={i} n={c} depth={depth + 1} {...ctx} />);

  // выключенные в настройках группы — честная заглушка, а не тихий пропуск
  const gated = gateOf(n.type, settings);
  if (gated) return <div className="g-off">{gated}</div>;

  switch (n.type) {
    case "text":
      return <TextLine n={n} />;
    case "row":
      return (
        <div className="g-row" style={{ gap: `${num("gap", 8)}px` }}>
          {sub("items")}
        </div>
      );
    case "col":
      return (
        <div className="g-col" style={{ gap: `${num("gap", 8)}px`, width: num("width") ? `${num("width")}%` : undefined }}>
          {sub("items")}
        </div>
      );
    case "grid":
      return (
        <div className="g-grid" style={{ gridTemplateColumns: `repeat(${Math.max(1, Math.min(6, num("cols", 2)))}, 1fr)` }}>
          {arr("items").map((c, i) => (
            <div key={i} style={typeof c.span === "number" ? { gridColumn: `span ${Math.min(6, c.span)}` } : undefined}>
              <NodeView n={c} depth={depth + 1} {...ctx} />
            </div>
          ))}
        </div>
      );
    case "card":
      return (
        <div className={`g-panel${n.tone ? ` tone-${n.tone}` : ""}${n.flat ? " flat" : ""}`}>
          {s("eyebrow") && <div className="g-eyebrow">{s("eyebrow")}</div>}
          {s("title") && <div className="g-ptitle">{s("title")}</div>}
          <div className="g-stack">{sub("items")}</div>
        </div>
      );
    case "hero":
      return (
        <div className={`g-hero tone-${s("tone", "accent")}`}>
          {s("label") && <div className="g-eyebrow">{s("label")}</div>}
          <div className="g-hero-value">{s("value")}</div>
          {s("title") && <div className="g-ptitle">{s("title")}</div>}
          {s("subtitle") && <div className="g-muted">{s("subtitle")}</div>}
          {s("delta") && <div className={`g-delta ${String(n.delta).startsWith("-") ? "down" : "up"}`}>{s("delta")}</div>}
        </div>
      );
    case "carousel":
      return (
        <div className="g-carousel">
          {s("title") && <div className="g-ptitle">{s("title")}</div>}
          <div className="g-carousel-track">
            {arr("items").map((c, i) => (
              <div key={i} className="g-carousel-item" style={{ width: `${Math.min(640, Math.max(80, num("itemWidth", 240)))}px` }}>
                <NodeView n={c} depth={depth + 1} {...ctx} />
              </div>
            ))}
          </div>
        </div>
      );
    case "divider":
      return (
        <div className="g-divider">
          <span />
          {s("label") && <em>{s("label")}</em>}
          <span />
        </div>
      );
    case "spacer":
      return <div style={{ height: `${num("height", 12)}px` }} />;
    case "arrow":
      return (
        <div className={`g-arrow ${n.dir === "right" ? "right" : "down"}`}>
          <span />
          {s("label") && <em>{s("label")}</em>}
        </div>
      );
    case "stat": {
      const spark = Array.isArray(n.spark) ? (n.spark as number[]) : null;
      return (
        <div className={`g-stat${n.size === "hero" ? " hero" : ""}`}>
          <div className="g-stat-label">{s("label")}</div>
          <div className="g-stat-value">{s("value")}</div>
          {s("delta") && <div className={`g-delta ${String(n.delta).startsWith("-") ? "down" : "up"}`}>{s("delta")}</div>}
          {spark && spark.length >= 2 && <Spark values={spark} />}
        </div>
      );
    }
    case "badge":
      return <span className={`g-badge tone-${s("tone", "accent")}`}>{s("label") || s("text")}</span>;
    case "progress": {
      const v = Math.max(0, Math.min(100, num("value")));
      if (n.variant === "ring")
        return (
          <div className="g-ring-wrap">
            <svg viewBox="0 0 42 42" className="g-ring">
              <circle cx="21" cy="21" r="15.9" className="g-ring-bg" />
              <circle cx="21" cy="21" r="15.9" className="g-ring-fg" strokeDasharray={`${v} ${100 - v}`} />
            </svg>
            <span className="g-ring-label">{s("valueLabel") || `${v}%`}</span>
          </div>
        );
      return (
        <div className="g-progress">
          <div className="g-progress-head">
            <span>{s("label")}</span>
            <span>{s("valueLabel") || `${v}%`}</span>
          </div>
          <div className="g-track">
            <i style={{ width: `${v}%` }} />
          </div>
        </div>
      );
    }
    case "list":
      return (
        <ul className="g-list">
          {arr("items").map((it, i) => (
            <li key={i}>
              {typeof it === "object" && it !== null && typeof it.type === "string" ? (
                <NodeView n={it} depth={depth + 1} {...ctx} />
              ) : (
                <ListItem it={it} />
              )}
            </li>
          ))}
        </ul>
      );
    case "table":
      return <TableView n={n} ctx={ctx} />;
    case "keyvalue":
      return (
        <div className="g-kv">
          {(Array.isArray(n.pairs) ? (n.pairs as { key: string; value: string }[]) : []).map((p, i) => (
            <div key={i} className="g-kv-row">
              <span className="g-kv-key">{p?.key}</span>
              <span>{p?.value}</span>
            </div>
          ))}
        </div>
      );
    case "avatar":
      return (
        <span className="g-avatar" style={s("color") ? { background: s("color") } : undefined}>
          {initials(s("name"))}
        </span>
      );
    case "image":
      return <ImageView src={s("src")} alt={s("alt")} caption={s("caption")} ctx={ctx} />;
    case "image-group":
      return (
        <div className="g-img-group">
          {s("title") && <div className="g-ptitle">{s("title")}</div>}
          <div className="g-img-grid">
            {(Array.isArray(n.items) ? (n.items as { src: string; alt?: string; caption?: string }[]) : []).map((im, i) => (
              <ImageView key={i} src={im.src} alt={im.alt ?? ""} caption={im.caption} ctx={ctx} />
            ))}
          </div>
        </div>
      );
    case "audio":
    case "video": {
      const src = s("src");
      if (!/^https?:\/\//.test(src)) return <div className="g-off">медиа по локальным путям недоступно — только http(s)</div>;
      return n.type === "audio" ? (
        <audio controls src={src} preload="metadata" />
      ) : (
        <video controls src={src} preload="metadata" className="g-video" />
      );
    }
    case "timeline":
      return (
        <ul className="g-timeline">
          {(Array.isArray(n.items) ? (n.items as { title: string; desc?: string; time?: string }[]) : []).map((it, i) => (
            <li key={i}>
              <span className="g-tl-dot" />
              <div>
                {it.time && <div className="g-muted g-time">{it.time}</div>}
                <div className="g-li-title">{it.title}</div>
                {it.desc && <div className="g-muted">{it.desc}</div>}
              </div>
            </li>
          ))}
        </ul>
      );
    case "file-tree":
      return <FileTree items={arr("items")} />;
    case "breadcrumb":
      return (
        <div className="g-crumb">
          {(Array.isArray(n.items) ? (n.items as string[]) : []).map((c, i, all) => (
            <span key={i}>
              {c}
              {i < all.length - 1 && <em> / </em>}
            </span>
          ))}
        </div>
      );
    case "diff":
      return <DiffView diffs={(Array.isArray(n.diffs) ? n.diffs : []) as { path?: string; oldText?: string | null; newText?: string }[]} />;
    case "json":
      return <pre className="g-code">{JSON.stringify(n.value ?? n.content, null, 2)}</pre>;
    case "code":
      return (
        <div className="g-code-wrap">
          {s("lang") && <span className="g-code-lang">{s("lang")}</span>}
          <pre className="g-code">{s("code")}</pre>
        </div>
      );
    case "callout":
      return (
        <div className={`g-callout tone-${s("tone", "info")}`}>
          {s("title") && <div className="g-callout-title">{s("title")}</div>}
          <div>{s("content")}</div>
        </div>
      );
    case "steps":
      return (
        <ol className="g-steps">
          {(Array.isArray(n.steps) ? (n.steps as { title: string; desc?: string }[]) : []).map((st, i) => (
            <li key={i} className={i < num("current") ? "done" : i === num("current") ? "now" : ""}>
              <div className="g-li-title">{st.title}</div>
              {st.desc && <div className="g-muted">{st.desc}</div>}
            </li>
          ))}
        </ol>
      );
    case "blocks":
      return <BlocksView n={n} />;
    case "chart":
      return <ChartView n={n} />;
    case "plot":
      return <PlotView n={n} />;
    case "svg": {
      const code = s("code");
      if (!/<svg[\s>]/.test(code)) return <div className="g-off">svg: код не начинается с &lt;svg</div>;
      return <SvgView code={code} title={s("title")} height={num("height", 300)} />;
    }
    case "mermaid":
      return <MermaidView code={s("code")} />;
    case "scene3d":
      return <Scene3dView n={n} />;
    case "quiz":
      return <QuizView n={n} onAction={onAction} />;
    case "button": {
      const action = typeof n.action === "string" ? (n.action as string) : null;
      return (
        <ActionBtn
          label={s("label")}
          tone={s("tone", "ghost")}
          icon={s("icon")}
          small={Boolean(n.small)}
          full={Boolean(n.full)}
          action={action}
          onAction={onAction}
        />
      );
    }
    case "input":
    case "textarea":
    case "select":
    case "radio":
    case "checkbox":
    case "switch":
    case "slider":
    case "submit":
      return <FieldView n={n} ctx={ctx} />;
    case "tabs": {
      const tabs = (Array.isArray(n.tabs) ? n.tabs : []) as { label: string; items: UiNode[] }[];
      return <TabsView tabs={tabs} ctx={ctx} />;
    }
    case "accordion": {
      const items = (Array.isArray(n.items) ? n.items : []) as { title: string; items: UiNode[] }[];
      return <AccordionView items={items} ctx={ctx} />;
    }
    case "copy":
      return <CopyView n={n} />;
    case "link": {
      const href = s("href");
      const ok = /^(https?:|mailto:)/.test(href);
      return ok ? (
        <a className="g-link" href={href} target="_blank" rel="noopener noreferrer">
          {s("label")}
        </a>
      ) : (
        <span className="g-muted">{s("label")}</span>
      );
    }
    default:
      return null;
  }
}

/** Заглушка для типов, выключенных в настройках «Карточки». */
function gateOf(type: string, st: GenUISettings): string | null {
  if (!st.charts && (type === "chart" || type === "plot")) return `${type}: графики выключены в настройках «Карточки»`;
  if (!st.media && ["image", "image-group", "audio", "video"].includes(type)) return `${type}: медиа выключены в настройках`;
  if (!st.interactive && ["button", "input", "textarea", "select", "radio", "checkbox", "switch", "slider", "submit", "quiz"].includes(type))
    return `${type}: интерактив выключен в настройках`;
  if (!st.mermaid && type === "mermaid") return "mermaid: выключен в настройках «Карточки»";
  if (!st.scene3d && type === "scene3d") return "scene3d: выключен в настройках «Карточки»";
  return null;
}

/* ---------- текст иinline-разметка ---------- */

const INLINE_RE = /(`[^`]+`|\*\*[^*]+\*\*|==[^=]+==|\[[^\]]+\]\([^)\s]+\))/g;

/** Инлайн-разметка полей: `code`, **bold**, ==highlight==, [text](url). Без HTML. */
export function inline(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  INLINE_RE.lastIndex = 0;
  while ((m = INLINE_RE.exec(text))) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const tok = m[0];
    const key = out.length;
    if (tok.startsWith("`")) out.push(<code key={key}>{tok.slice(1, -1)}</code>);
    else if (tok.startsWith("**")) out.push(<strong key={key}>{tok.slice(2, -2)}</strong>);
    else if (tok.startsWith("==")) out.push(<mark key={key}>{tok.slice(2, -2)}</mark>);
    else {
      const lm = /^\[([^\]]+)\]\(([^)\s]+)\)$/.exec(tok);
      if (lm && /^(https?:|mailto:)/.test(lm[2]))
        out.push(
          <a key={key} href={lm[2]} target="_blank" rel="noopener noreferrer">
            {lm[1]}
          </a>,
        );
      else out.push(tok);
    }
    last = m.index + tok.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function TextLine({ n }: { n: UiNode }) {
  const size = typeof n.size === "string" ? n.size : "body";
  const tone = typeof n.tone === "string" ? n.tone : null;
  const cls = ["g-text", `size-${size}`, tone ? `tone-${tone}` : "", n.mono ? "mono" : ""].filter(Boolean).join(" ");
  return (
    <div className={cls} style={n.align ? { textAlign: n.align as "left" | "center" | "right" } : undefined}>
      {inline(n.content as string)}
    </div>
  );
}

function ListItem({ it }: { it: unknown }) {
  if (typeof it === "string" || typeof it === "number") return <>{inline(String(it))}</>;
  const o = (it ?? {}) as Record<string, unknown>;
  const title = (o.title ?? o.label ?? o.name ?? o.text ?? o.content ?? o.description ?? o.body ?? o.detail ?? "") as string;
  const desc = (o.desc ?? o.description ?? o.content ?? o.text ?? o.body ?? o.detail ?? "") as string;
  return (
    <>
      <div className="g-li-title">{inline(String(title))}</div>
      {desc && desc !== title && <div className="g-muted">{inline(String(desc))}</div>}
    </>
  );
}

function initials(name: string): string {
  return name
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");
}

/* ---------- таблица ---------- */

function TableView({ n, ctx }: { n: UiNode; ctx: Ctx }) {
  const columns = (Array.isArray(n.columns) ? n.columns : []) as string[];
  const rows = (Array.isArray(n.rows) ? n.rows : []) as unknown[][];
  const types = (Array.isArray(n.types) ? n.types : []) as string[];
  const [sort, setSort] = useState<{ col: number; dir: 1 | -1 } | null>(null);
  const [filter, setFilter] = useState("");
  const filterId = typeof n.filter === "string" ? n.filter : null;

  const shown = useMemo(() => {
    let r = rows;
    if (filter.trim()) {
      const q = filter.trim().toLowerCase();
      r = r.filter((row) => row.some((c) => String(c ?? "").toLowerCase().includes(q)));
    }
    if (sort) {
      const col = sort.col;
      r = [...r].sort((a, b) => {
        const va = a[col];
        const vb = b[col];
        const na = numericOf(va);
        const nb = numericOf(vb);
        if (na !== null && nb !== null) return (na - nb) * sort.dir;
        return String(va ?? "").localeCompare(String(vb ?? "")) * sort.dir;
      });
    }
    return r;
  }, [rows, filter, sort]);

  return (
    <div className="g-table-wrap">
      {filterId && (
        <input
          className="g-filter"
          type="text"
          placeholder="фильтр…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          data-genui-id={filterId}
        />
      )}
      <table className="g-table">
        <thead>
          <tr>
            {columns.map((c, i) => (
              <th
                key={i}
                onClick={() => setSort((s) => (s?.col === i ? (s.dir === 1 ? { col: i, dir: -1 } : null) : { col: i, dir: 1 }))}
              >
                {c}
                {sort?.col === i && <em>{sort.dir === 1 ? " ▲" : " ▼"}</em>}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {shown.map((row, ri) => (
            <tr key={ri}>
              {row.map((cell, ci) => (
                <td key={ci} className={cellClass(types[ci], cell)}>
                  {cellCell(cell, ctx, ci)}
                </td>
              ))}
            </tr>
          ))}
          {!shown.length && (
            <tr>
              <td colSpan={Math.max(1, columns.length)} className="g-muted">
                нет строк
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

/** Число из строки для сортировки: 1,234 / 12k / 15% / −3 → число либо null. */
function numericOf(v: unknown): number | null {
  if (typeof v === "number") return v;
  const m = /^([+-]?[\d.,]+)\s*(k|m|b|%|$)/i.exec(String(v ?? "").trim());
  if (!m) return null;
  const mult = m[2] === "k" ? 1e3 : m[2] === "m" ? 1e6 : m[2] === "b" ? 1e9 : 1;
  const n = Number(m[1].replace(/,/g, ""));
  return Number.isFinite(n) ? n * mult : null;
}

function cellClass(type: string | undefined, cell: unknown): string {
  const cls: string[] = [];
  if (type === "num") cls.push("num");
  if (typeof cell === "string") {
    if (/^[+-]/.test(cell)) cls.push(cell.startsWith("-") ? "down" : "up");
  }
  return cls.join(" ");
}

function cellCell(cell: unknown, ctx: Ctx, _ci: number): ReactNode {
  if (Array.isArray(cell)) return cell.map((c, i) => <NodeView key={i} n={c as UiNode} depth={0} {...ctx} />);
  if (typeof cell === "object" && cell !== null) return JSON.stringify(cell);
  return inline(String(cell ?? ""));
}

/* ---------- графики (свой SVG, без зависимостей) ---------- */

function Spark({ values }: { values: number[] }) {
  const w = 120;
  const h = 28;
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = max - min || 1;
  const pts = values.map((v, i) => `${(i / (values.length - 1)) * w},${h - ((v - min) / span) * (h - 4) - 2}`).join(" ");
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="g-spark" preserveAspectRatio="none">
      <polyline points={pts} fill="none" stroke="currentColor" strokeWidth="1.5" />
    </svg>
  );
}

function niceMax(v: number): number {
  if (v <= 0) return 1;
  const pow = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 2, 5, 10]) if (m * pow >= v) return m * pow;
  return 10 * pow;
}

function ChartView({ n }: { n: UiNode }) {
  const kind = n.kind as "bars" | "line" | "donut";
  const data = (Array.isArray(n.data) ? n.data : []) as { label: string; value: number }[];
  const series = (Array.isArray(n.series) ? n.series : []) as { label: string; data: { label: string; value: number }[] }[];
  if (!data.length && !series.length) return <div className="g-off">chart: пусто</div>;
  const palette = ["var(--accent)", "var(--ok)", "var(--warn)", "#5aa7ff", "#e07ad0", "#6fd3c7"];
  const title = typeof n.title === "string" ? n.title : "";

  if (kind === "donut") {
    const items = data.length ? data : series[0]?.data ?? [];
    const total = items.reduce((a, b) => a + (b.value || 0), 0) || 1;
    let acc = 0;
    return (
      <div className="g-chart">
        {title && <div className="g-ptitle">{title}</div>}
        <div className="g-donut-row">
          <svg viewBox="0 0 42 42" className="g-donut">
            {items.map((it, i) => {
              const frac = (it.value || 0) / total;
              const dash = `${frac * 100} ${100 - frac * 100}`;
              const off = 25 - acc * 100;
              acc += frac;
              return (
                <circle
                  key={i}
                  cx="21"
                  cy="21"
                  r="15.9"
                  fill="none"
                  strokeWidth="6"
                  stroke={palette[i % palette.length]}
                  strokeDasharray={dash}
                  strokeDashoffset={off}
                />
              );
            })}
          </svg>
          <ul className="g-legend">
            {items.map((it, i) => (
              <li key={i}>
                <i style={{ background: palette[i % palette.length] }} />
                {it.label}: {it.value} ({Math.round(((it.value || 0) / total) * 100)}%)
              </li>
            ))}
          </ul>
        </div>
      </div>
    );
  }

  const W = 480;
  const H = 200;
  const padL = 36;
  const padB = 26;
  const padT = 10;
  const plotW = W - padL - 8;
  const plotH = H - padB - padT;

  if (kind === "line") {
    const lines = series.length
      ? series.map((s) => ({ label: s.label, pts: s.data }))
      : [{ label: "", pts: data }];
    const all = lines.flatMap((l) => l.pts.map((p) => p.value || 0));
    const min = Math.min(0, ...all);
    const max = niceMax(Math.max(...all, 1));
    const nPts = Math.max(...lines.map((l) => l.pts.length), 2);
    const X = (i: number) => padL + (i / (nPts - 1)) * plotW;
    const Y = (v: number) => padT + plotH - ((v - min) / (max - min || 1)) * plotH;
    return (
      <div className="g-chart">
        {title && <div className="g-ptitle">{title}</div>}
        <svg viewBox={`0 0 ${W} ${H}`} className="g-chart-svg">
          <line x1={padL} y1={Y(0)} x2={W - 8} y2={Y(0)} className="g-axis" />
          {[0, 0.5, 1].map((f) => (
            <g key={f}>
              <line x1={padL} y1={padT + plotH * f} x2={W - 8} y2={padT + plotH * f} className="g-chart-grid" />
              <text x={padL - 4} y={padT + plotH * f + 3} className="g-tick" textAnchor="end">
                {Math.round(max - (max - min) * f)}
              </text>
            </g>
          ))}
          {lines.map((l, li) => (
            <g key={li}>
              <polyline
                points={l.pts.map((p, i) => `${X(i)},${Y(p.value || 0)}`).join(" ")}
                fill="none"
                stroke={palette[li % palette.length]}
                strokeWidth="2"
              />
              {l.pts.map((p, i) => (
                <circle key={i} cx={X(i)} cy={Y(p.value || 0)} r="2.5" fill={palette[li % palette.length]} />
              ))}
            </g>
          ))}
          {(lines[0]?.pts ?? []).map((p, i) =>
            i % Math.ceil(lines[0].pts.length / 6) === 0 ? (
              <text key={i} x={X(i)} y={H - 8} className="g-tick" textAnchor="middle">
                {p.label}
              </text>
            ) : null,
          )}
        </svg>
        {lines.length > 1 && (
          <ul className="g-legend">
            {lines.map((l, li) => (
              <li key={li}>
                <i style={{ background: palette[li % palette.length] }} />
                {l.label}
              </li>
            ))}
          </ul>
        )}
      </div>
    );
  }

  // bars: группы = labels, серия или одна колонка
  const labels = data.length ? data.map((d) => d.label) : series[0]?.data.map((d) => d.label) ?? [];
  const groups = series.length
    ? labels.map((lab) => ({ label: lab, values: series.map((s) => s.data.find((d) => d.label === lab)?.value ?? 0) }))
    : data.map((d) => ({ label: d.label, values: [d.value || 0] }));
  const max = niceMax(Math.max(...groups.flatMap((g) => g.values), 1));
  const bw = plotW / groups.length;
  const inner = bw * 0.7 / Math.max(1, series.length || 1);
  return (
    <div className="g-chart">
      {title && <div className="g-ptitle">{title}</div>}
      <svg viewBox={`0 0 ${W} ${H}`} className="g-chart-svg">
        {[0, 0.5, 1].map((f) => (
          <g key={f}>
            <line x1={padL} y1={padT + plotH * f} x2={W - 8} y2={padT + plotH * f} className="g-chart-grid" />
            <text x={padL - 4} y={padT + plotH * f + 3} className="g-tick" textAnchor="end">
              {Math.round(max - max * f)}
            </text>
          </g>
        ))}
        {groups.map((g, gi) =>
          g.values.map((v, si) => {
            const h = ((v || 0) / max) * plotH;
            const x = padL + gi * bw + bw * 0.15 + si * inner;
            return (
              <g key={`${gi}-${si}`}>
                <rect x={x} y={padT + plotH - h} width={inner * 0.9} height={Math.max(1, h)} fill={palette[si % palette.length]} rx="2">
                  <title>{`${g.label} · ${series.length ? series[si].label + ": " : ""}${v}`}</title>
                </rect>
              </g>
            );
          }),
        )}
        {groups.map((g, gi) => (
          <text key={gi} x={padL + gi * bw + bw / 2} y={H - 8} className="g-tick" textAnchor="middle">
            {g.label.length > 10 ? g.label.slice(0, 9) + "…" : g.label}
          </text>
        ))}
      </svg>
      {series.length > 1 && (
        <ul className="g-legend">
          {series.map((s, si) => (
            <li key={si}>
              <i style={{ background: palette[si % palette.length] }} />
              {s.label}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/* ---------- plot: функция с параметрами-слайдерами ---------- */

function PlotView({ n }: { n: UiNode }) {
  const series = (Array.isArray(n.series) ? n.series : []) as {
    expr: string;
    label?: string;
    color?: string;
    kind?: string;
  }[];
  const xMin = typeof n.xMin === "number" ? n.xMin : -6.28;
  const xMax = typeof n.xMax === "number" ? n.xMax : 6.28;
  const compiled = useMemo(() => series.map((s) => compileExpr(s.expr)), [series]);
  // параметры = идентификаторы кроме x/констант/функций: слайдеры локальные
  const params = useMemo(() => {
    const names = new Set<string>();
    for (const s of series) {
      for (const m of s.expr.matchAll(/[a-zA-Z][a-zA-Z0-9]*/g)) {
        const name = m[0];
        if (["x", "pi", "e", "tau"].includes(name)) continue;
        if (["sin", "cos", "tan", "asin", "acos", "atan", "sqrt", "cbrt", "exp", "log", "ln", "abs", "floor", "ceil", "round", "min", "max", "pow"].includes(name))
          continue;
        names.add(name);
      }
    }
    return [...names];
  }, [series, compiled]);
  const [values, setValues] = useState<Record<string, number>>({});
  const val = (name: string) => values[name] ?? 1;

  const W = 480;
  const H = 220;
  const padL = 40;
  const padB = 24;
  const padT = 10;
  const plotW = W - padL - 8;
  const plotH = H - padB - padT;
  const N = 240;
  const pts: number[][] = [];
  let yMin = Infinity;
  let yMax = -Infinity;
  for (let i = 0; i <= N; i++) {
    const x = xMin + ((xMax - xMin) * i) / N;
    const row: number[] = [x];
    for (let si = 0; si < compiled.length; si++) {
      const v = compiled[si].error ? NaN : compiled[si].fn(x, Object.fromEntries(params.map((p) => [p, val(p)])));
      row.push(v);
      if (Number.isFinite(v)) {
        yMin = Math.min(yMin, v);
        yMax = Math.max(yMax, v);
      }
    }
    pts.push(row);
  }
  if (!Number.isFinite(yMin)) {
    yMin = -1;
    yMax = 1;
  }
  if (yMin === yMax) {
    yMin -= 1;
    yMax += 1;
  }
  const X = (x: number) => padL + ((x - xMin) / (xMax - xMin || 1)) * plotW;
  const Y = (y: number) => padT + plotH - ((y - yMin) / (yMax - yMin)) * plotH;
  const palette = ["var(--accent)", "var(--ok)", "var(--warn)", "#5aa7ff"];
  const err = compiled.find((c) => c.error)?.error;

  return (
    <div className="g-chart">
      {typeof n.title === "string" && <div className="g-ptitle">{n.title}</div>}
      {err && <div className="g-off">выражение: {err}</div>}
      <svg viewBox={`0 0 ${W} ${H}`} className="g-chart-svg">
        <line x1={padL} y1={Y(0)} x2={W - 8} y2={Y(0)} className="g-axis" />
        <line x1={X(0)} y1={padT} x2={X(0)} y2={padT + plotH} className="g-axis" />
        {pts.map((row, i) =>
          series.map((s, si) => {
            const v = row[si + 1];
            if (!Number.isFinite(v)) return null;
            const prev = pts[i - 1]?.[si + 1];
            if (!Number.isFinite(prev)) return null;
            const x1 = X(row[0]);
            const x2 = X(pts[i][0]);
            return s.kind === "scatter" ? (
              <circle key={`${i}-${si}`} cx={x2} cy={Y(v)} r="2" fill={s.color ?? palette[si % palette.length]} />
            ) : (
              <line key={`${i}-${si}`} x1={x1} y1={Y(prev)} x2={x2} y2={Y(v)} stroke={s.color ?? palette[si % palette.length]} strokeWidth="1.6" />
            );
          }),
        )}
        <text x={padL - 4} y={padT + 6} className="g-tick" textAnchor="end">
          {yMax.toFixed(1)}
        </text>
        <text x={padL - 4} y={padT + plotH} className="g-tick" textAnchor="end">
          {yMin.toFixed(1)}
        </text>
        <text x={W - 8} y={H - 8} className="g-tick" textAnchor="end">
          x={xMax}
        </text>
      </svg>
      {params.length > 0 && (
        <div className="g-params">
          {params.map((p) => (
            <label key={p}>
              {p}: {val(p).toFixed(2)}
              <input
                type="range"
                min={-10}
                max={10}
                step={0.1}
                value={val(p)}
                onChange={(e) => setValues((v) => ({ ...v, [p]: Number(e.target.value) }))}
              />
            </label>
          ))}
        </div>
      )}
    </div>
  );
}

/* ---------- svg / mermaid / 3d ---------- */

function SvgView({ code, title, height }: { code: string; title: string; height: number }) {
  const [broken, setBroken] = useState(false);
  const uri = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(code)}`;
  if (broken) return <pre className="g-code">{code}</pre>;
  return (
    <figure className="g-svg">
      {title && <figcaption>{title}</figcaption>}
      <img src={uri} alt={title || "svg"} style={{ maxHeight: height }} onError={() => setBroken(true)} />
    </figure>
  );
}

let mermaidId = 0;
function MermaidView({ code }: { code: string }) {
  const [err, setErr] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let alive = true;
    const id = `mmd-${++mermaidId}`;
    import("mermaid")
      .then((mermaid) => {
        mermaid.default.initialize({ startOnLoad: false, securityLevel: "strict", theme: "dark" });
        return mermaid.default.render(id, code);
      })
      .then((r) => {
        if (alive && ref.current) ref.current.innerHTML = r.svg;
      })
      .catch((e) => {
        if (alive) setErr(String(e));
      });
    return () => {
      alive = false;
    };
  }, [code]);
  if (err) return <div className="g-off">mermaid: {err}</div>;
  return <div className="g-mermaid" ref={ref}><span className="g-muted">диаграмма…</span></div>;
}

type Mesh = { shape?: string; color?: string; size?: number | number[]; position?: number[]; rotation?: number[]; scale?: number | number[] };
function Scene3dView({ n }: { n: UiNode }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [err, setErr] = useState<string | null>(null);
  // спецификация приезжает новым объектом на каждый рендер — зависимости поserialized-ключу
  const specKey = JSON.stringify(n);
  useEffect(() => {
    const spec = JSON.parse(specKey) as UiNode;
    const meshes = (Array.isArray(spec.meshes) ? spec.meshes : []) as Mesh[];
    let dispose: (() => void) | undefined;
    import("three").then((THREE) => {
      const canvas = ref.current;
      if (!canvas) return;
      const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
      const scene = new THREE.Scene();
      scene.background = new THREE.Color(typeof spec.background === "string" ? spec.background : "#1c1c20");
      const camera = new THREE.PerspectiveCamera(50, 16 / 9, 0.1, 100);
      camera.position.set(0, 2.2, 6);
      camera.lookAt(0, 0, 0);
      scene.add(new THREE.AmbientLight(0xffffff, typeof spec.ambient === "number" ? spec.ambient : 0.7));
      const dir = new THREE.DirectionalLight(0xffffff, 1.1);
      dir.position.set(3, 5, 4);
      scene.add(dir);
      const group = new THREE.Group();
      for (const m of meshes.slice(0, 5)) {
        const geo =
          m.shape === "sphere" ? new THREE.SphereGeometry(1, 32, 24)
          : m.shape === "cone" ? new THREE.ConeGeometry(1, 2, 24)
          : m.shape === "cylinder" ? new THREE.CylinderGeometry(1, 1, 2, 24)
          : m.shape === "torus" ? new THREE.TorusGeometry(1, 0.35, 16, 48)
          : Array.isArray(m.size) ? new THREE.BoxGeometry(m.size[0] ?? 1, m.size[1] ?? 1, m.size[2] ?? 1)
          : new THREE.BoxGeometry(1, 1, 1);
        const mat = new THREE.MeshStandardMaterial({ color: m.color ?? "#8b5cf6", roughness: 0.55 });
        const mesh = new THREE.Mesh(geo, mat);
        if (Array.isArray(m.position)) mesh.position.set(m.position[0] ?? 0, m.position[1] ?? 0, m.position[2] ?? 0);
        if (Array.isArray(m.rotation)) mesh.rotation.set(m.rotation[0] ?? 0, m.rotation[1] ?? 0, m.rotation[2] ?? 0);
        if (typeof m.scale === "number") mesh.scale.setScalar(m.scale);
        if (Array.isArray(m.scale)) mesh.scale.set(m.scale[0] ?? 1, m.scale[1] ?? 1, m.scale[2] ?? 1);
        group.add(mesh);
      }
      scene.add(group);
      let raf = 0;
      let dragging = false;
      let px = 0;
      let py = 0;
      const resize = () => {
        const w = canvas.clientWidth || 480;
        const h = canvas.clientHeight || 270;
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
      };
      const loop = () => {
        renderer.render(scene, camera);
        raf = requestAnimationFrame(loop);
      };
      const down = (e: PointerEvent) => { dragging = true; px = e.clientX; py = e.clientY; };
      const move = (e: PointerEvent) => {
        if (!dragging) return;
        group.rotation.y += (e.clientX - px) * 0.01;
        group.rotation.x += (e.clientY - py) * 0.01;
        px = e.clientX;
        py = e.clientY;
      };
      const up = () => { dragging = false; };
      const wheel = (e: WheelEvent) => {
        e.preventDefault();
        camera.position.multiplyScalar(e.deltaY > 0 ? 1.08 : 0.92);
      };
      canvas.addEventListener("pointerdown", down);
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      canvas.addEventListener("wheel", wheel, { passive: false });
      resize();
      loop();
      dispose = () => {
        cancelAnimationFrame(raf);
        canvas.removeEventListener("pointerdown", down);
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        canvas.removeEventListener("wheel", wheel);
        renderer.dispose();
      };
    }).catch((e) => setErr(String(e)));
    return () => dispose?.();
  }, [specKey]);
  if (err) return <div className="g-off">scene3d: {err}</div>;
  return <canvas ref={ref} className="g-3d" />;
}

/* ---------- интерактив (локальный + действия по настройке) ---------- */

function ActionBtn({
  label, tone, icon, small, full, action, onAction,
}: {
  label: string; tone: string; icon: string; small: boolean; full: boolean;
  action: string | null; onAction: Ctx["onAction"];
}) {
  const [fired, setFired] = useState(false);
  return (
    <button
      className={`g-btn tone-${tone}${small ? " small" : ""}${full ? " full" : ""}`}
      disabled={!action || !onAction}
      title={action ? undefined : "без action кнопка выключена"}
      onClick={() => {
        if (!action || !onAction) return;
        onAction(action, { label });
        setFired(true);
        setTimeout(() => setFired(false), 1200);
      }}
    >
      {icon && <span>{icon}</span>}
      {fired ? "✓ отправлено" : label}
    </button>
  );
}

/** Поля форм: локальное состояние; submit собирает answers/fields и шлёт действие. */
function FieldView({ n, ctx }: { n: UiNode; ctx: Ctx }) {
  const { onAction } = ctx;
  const id = typeof n.id === "string" ? n.id : "";
  const [val, setVal] = useState<string | number | boolean>(
    (n.value ?? n.checked ?? n.selected ?? (n.type === "slider" ? 50 : "")) as string | number | boolean,
  );
  const label = s(n, "label");
  const action = typeof n.action === "string" ? n.action : null;

  if (n.type === "submit") {
    return (
      <ActionBtn
        label={label || s(n, "action") || "отправить"}
        tone="primary"
        icon=""
        small={false}
        full={false}
        action={action ?? "__submit__"}
        onAction={onAction}
      />
    );
  }
  const send = () => {
    if (!action || !onAction) return;
    onAction(action, { id, label, value: val });
  };
  switch (n.type) {
    case "input":
      return (
        <label className="g-field">
          {label}
          <input
            type={s(n, "inputType", "text")}
            value={String(val)}
            placeholder={s(n, "placeholder")}
            data-genui-id={id}
            onChange={(e) => setVal(e.target.value)}
            onBlur={() => { if (String(val) !== String(n.value ?? "")) send(); }}
            onKeyDown={(e) => { if (e.key === "Enter") send(); }}
          />
        </label>
      );
    case "textarea":
      return (
        <label className="g-field">
          {label}
          <textarea
            rows={typeof n.rows === "number" ? n.rows : 3}
            value={String(val)}
            placeholder={s(n, "placeholder")}
            data-genui-id={id}
            onChange={(e) => setVal(e.target.value)}
          />
        </label>
      );
    case "select":
    case "radio": {
      const opts = (Array.isArray(n.options) ? n.options : []) as string[];
      const cur = typeof val === "number" ? val : -1;
      return (
        <div className="g-field">
          <span>{label}</span>
          <div className={n.type === "radio" ? "g-radio" : undefined}>
            {n.type === "select" ? (
              <select
                value={cur}
                data-genui-id={id}
                onChange={(e) => { setVal(Number(e.target.value)); send(); }}
              >
                <option value={-1}>выберите…</option>
                {opts.map((o, i) => (
                  <option key={i} value={i}>{o}</option>
                ))}
              </select>
            ) : (
              opts.map((o, i) => (
                <label key={i}>
                  <input
                    type="radio"
                    checked={cur === i}
                    data-genui-id={id}
                    onChange={() => { setVal(i); send(); }}
                  />
                  {o}
                </label>
              ))
            )}
          </div>
        </div>
      );
    }
    case "checkbox":
      return (
        <label className="g-check">
          <input
            type="checkbox"
            checked={Boolean(val)}
            data-genui-id={id}
            onChange={(e) => { setVal(e.target.checked); send(); }}
          />
          {label}
        </label>
      );
    case "switch":
      return (
        <label className="g-check">
          <input
            type="checkbox"
            checked={Boolean(val)}
            onChange={(e) => { setVal(e.target.checked); send(); }}
          />
          {label}
        </label>
      );
    case "slider":
      return (
        <label className="g-field">
          {label}: {typeof val === "number" ? val : 0}
          <input
            type="range"
            min={typeof n.min === "number" ? n.min : 0}
            max={typeof n.max === "number" ? n.max : 100}
            step={typeof n.step === "number" ? n.step : 1}
            value={typeof val === "number" ? val : 0}
            data-genui-id={id}
            onChange={(e) => setVal(Number(e.target.value))}
            onMouseUp={send}
          />
        </label>
      );
    default:
      return null;
  }
}

function s(n: UiNode, k: string, d = ""): string {
  return typeof n[k] === "string" ? (n[k] as string) : d;
}

function TabsView({ tabs, ctx }: { tabs: { label: string; items: UiNode[] }[]; ctx: Ctx }) {
  const [cur, setCur] = useState(0);
  return (
    <div className="g-tabs">
      <div className="g-tabs-head">
        {tabs.map((t, i) => (
          <button key={i} className={i === cur ? "on" : ""} onClick={() => setCur(i)}>
            {t.label}
          </button>
        ))}
      </div>
      <div className="g-tabs-body">
        {(tabs[cur]?.items ?? []).map((c, i) => (
          <NodeView key={i} n={c} depth={0} {...ctx} />
        ))}
      </div>
    </div>
  );
}

function AccordionView({ items, ctx }: { items: { title: string; items: UiNode[] }[]; ctx: Ctx }) {
  const [open, setOpen] = useState<Record<number, boolean>>({});
  return (
    <div className="g-accordion">
      {items.map((it, i) => (
        <details key={i} open={open[i]} onToggle={(e) => setOpen((o) => ({ ...o, [i]: (e.target as HTMLDetailsElement).open }))}>
          <summary>{it.title}</summary>
          <div className="g-stack">
            {(it.items ?? []).map((c, j) => (
              <NodeView key={j} n={c} depth={1} {...ctx} />
            ))}
          </div>
        </details>
      ))}
    </div>
  );
}

function CopyView({ n }: { n: UiNode }) {
  const [done, setDone] = useState(false);
  return (
    <button
      className="g-btn tone-ghost small"
      onClick={() => {
        navigator.clipboard?.writeText(String(n.text ?? "")).then(() => {
          setDone(true);
          setTimeout(() => setDone(false), 1200);
        });
      }}
    >
      {done ? "✓ скопировано" : s(n, "label") || "копировать"}
    </button>
  );
}

/** Квиз: локальная判卷 — выбор сразу помечает верно/неверно, без модели. */
function QuizView({ n, onAction }: { n: UiNode; onAction: Ctx["onAction"] }) {
  const opts = (Array.isArray(n.options) ? n.options : []) as { label: string; correct?: boolean; feedback?: string }[];
  const [pick, setPick] = useState<number | null>(null);
  const answered = pick !== null;
  const correct = answered && Boolean(opts[pick]?.correct);
  return (
    <div className="g-quiz">
      <div className="g-li-title">{s(n, "question")}</div>
      <div className="g-quiz-opts">
        {opts.map((o, i) => (
          <button
            key={i}
            className={`g-quiz-opt${answered ? (o.correct ? " good" : i === pick ? " bad" : "") : ""}`}
            onClick={() => setPick(i)}
          >
            {o.label}
          </button>
        ))}
      </div>
      {answered && (
        <div className={`g-callout tone-${correct ? "success" : "warning"}`}>
          {correct ? "Верно" : `Неверно; правильный: ${opts.find((o) => o.correct)?.label ?? "?"}`}
          {opts[pick]?.feedback && <div>{opts[pick].feedback}</div>}
          {s(n, "explanation") && <div>{s(n, "explanation")}</div>}
        </div>
      )}
      {typeof n.action === "string" && answered && onAction && (
        <button className="g-btn tone-ghost small" onClick={() => onAction(n.action as string, { question: s(n, "question"), answer: opts[pick]?.label, correct })}>
          сообщить агенту
        </button>
      )}
    </div>
  );
}

/* ---------- file-tree / diff / blocks / image ---------- */

function FileTree({ items }: { items: UiNode[] }) {
  return (
    <ul className="g-tree">
      {items.map((it, i) => {
        const name = s(it, "name");
        const kids = Array.isArray(it.children) ? (it.children as UiNode[]) : null;
        return kids ? (
          <li key={i}>
            <details open>
              <summary>📁 {name}</summary>
              <FileTree items={kids} />
            </details>
          </li>
        ) : (
          <li key={i}>{it.type === "dir" ? "📁" : "📄"} {name}</li>
        );
      })}
    </ul>
  );
}

function DiffView({ diffs }: { diffs: { path?: string; oldText?: string | null; newText?: string }[] }) {
  return (
    <div className="g-stack">
      {diffs.map((d, i) => {
        const lines: { t: "-" | "+"; text: string }[] = [];
        for (const l of (d.oldText ?? "").split("\n")) if (l) lines.push({ t: "-", text: l });
        for (const l of (d.newText ?? "").split("\n")) if (l) lines.push({ t: "+", text: l });
        return (
          <div key={i} className="g-diff">
            {d.path && <div className="g-diff-path">{d.path}</div>}
            <pre>
              {lines.map((l, j) => (
                <div key={j} className={l.t === "-" ? "del" : "add"}>
                  {l.t} {l.text}
                </div>
              ))}
            </pre>
          </div>
        );
      })}
    </div>
  );
}

function BlocksView({ n }: { n: UiNode }) {
  const rows = (Array.isArray(n.rows) ? n.rows : []) as { label?: string; cells?: unknown[]; color?: string; variant?: string }[];
  return (
    <div className="g-blocks">
      {rows.map((r, i) => (
        <div key={i} className="g-blocks-row">
          {r.label && <span className="g-muted">{r.label}</span>}
          <div className="g-blocks-cells" style={r.variant === "plain" ? { gap: "2px" } : undefined}>
            {(r.cells ?? []).map((c, j) => {
              const cell = typeof c === "object" && c !== null ? (c as { text?: string; tone?: string; sub?: string }) : { text: String(c ?? "") };
              return (
                <span key={j} className={`g-cell tone-${cell.tone ?? ""} ${r.variant ?? ""}`} style={r.color ? { background: r.color } : undefined}>
                  {cell.text}
                  {cell.sub && <em>{cell.sub}</em>}
                </span>
              );
            })}
          </div>
        </div>
      ))}
      {s(n, "caption") && <div className="g-muted g-caption">{s(n, "caption")}</div>}
    </div>
  );
}

function ImageView({ src, alt, caption, ctx }: { src: string; alt: string; caption?: string; ctx: Ctx }) {
  const [url, setUrl] = useState<string | null>(null);
  const rel = !/^https?:\/\//.test(src);
  useEffect(() => {
    let alive = true;
    if (!rel) { setUrl(src); return; }
    ctx.readImage?.(src).then((d) => alive && setUrl(d));
    return () => { alive = false; };
  }, [src, rel, ctx.readImage]);
  if (!url) return <div className="g-muted">картинка…</div>;
  return (
    <figure className="g-img">
      <img src={url} alt={alt} loading="lazy" />
      {alt && <figcaption className="g-alt">{alt}</figcaption>}
      {caption && <figcaption className="g-caption">{caption}</figcaption>}
    </figure>
  );
}