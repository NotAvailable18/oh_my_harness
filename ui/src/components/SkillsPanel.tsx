// Менеджер скилов: список (глобальные + проектные), редактор SKILL.md с
// предпросмотром, валидация, создание/удаление. Вся логика реестра — в Rust;
// здесь только вызовы bridge-команд и минимальный рендер Markdown.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import { parseSkillFrontmatter } from "../lib/skills";
import type { SkillEntry, ValidationIssue } from "../types";
import { SkillIcon } from "./SkillIcon";

interface Props {
  backend: Backend;
  workspaceId: string | null;
  workspaceName: string | null;
  onClose: () => void;
}

type Scope = "global" | "project";

/** ключ выбора в списке: область + имя скила */
interface Sel {
  scope: Scope;
  name: string;
}

function sameScope(a: SkillEntry["scope"], b: Scope, workspaceId: string | null): boolean {
  return a === "global" === (b === "global") && (b === "global" || a === workspaceId || a !== "global");
}

/** минимальный Markdown: заголовки, код-блоки, списки, жирный/код в строке */
function MdPreview({ text }: { text: string }) {
  const blocks: React.ReactNode[] = [];
  const lines = text.split(/\r?\n/);
  let i = 0;
  let key = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (/^```/.test(line)) {
      const buf: string[] = [];
      i++;
      while (i < lines.length && !/^```/.test(lines[i])) buf.push(lines[i++]);
      i++;
      blocks.push(
        <pre key={key++}>
          <code>{buf.join("\n")}</code>
        </pre>,
      );
      continue;
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      const level = Math.min(h[1].length, 6) as 1 | 2 | 3 | 4 | 5 | 6;
      const Tag = `h${level}` as "h1" | "h2" | "h3" | "h4" | "h5" | "h6";
      blocks.push(<Tag key={key++}>{inl(h[2])}</Tag>);
      i++;
      continue;
    }
    if (/^\s*[-*]\s+/.test(line)) {
      const buf: string[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) buf.push(lines[i++].replace(/^\s*[-*]\s+/, ""));
      blocks.push(
        <ul key={key++}>
          {buf.map((li, j) => (
            <li key={j}>{inl(li)}</li>
          ))}
        </ul>,
      );
      continue;
    }
    if (!line.trim()) {
      i++;
      continue;
    }
    const buf: string[] = [line];
    i++;
    while (i < lines.length && lines[i].trim() && !/^(#{1,6}\s|```|\s*[-*]\s)/.test(lines[i])) buf.push(lines[i++]);
    blocks.push(<p key={key++}>{inl(buf.join(" "))}</p>);
  }
  return <div className="sk-md">{blocks}</div>;
}

function inl(s: string): React.ReactNode[] {
  return s.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).filter(Boolean).map((part, i) => {
    if (part.startsWith("**") && part.endsWith("**")) return <b key={i}>{part.slice(2, -2)}</b>;
    if (part.startsWith("`") && part.endsWith("`")) return <code key={i}>{part.slice(1, -1)}</code>;
    return <span key={i}>{part}</span>;
  });
}

export default function SkillsPanel({ backend, workspaceId, workspaceName, onClose }: Props) {
  const [items, setItems] = useState<SkillEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [err, setErr] = useState<string | null>(null);
  const [sel, setSel] = useState<Sel | null>(null);
  const [content, setContent] = useState("");
  const [issues, setIssues] = useState<ValidationIssue[] | null>(null);
  const [unknownTools, setUnknownTools] = useState<string[] | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDel, setConfirmDel] = useState(false);
  const [preview, setPreview] = useState(false);
  const [filter, setFilter] = useState("");
  const [newName, setNewName] = useState<string | null>(null);
  const [newScope, setNewScope] = useState<Scope>("global");
  const [newErr, setNewErr] = useState<string | null>(null);
  const toolsCache = useRef<string[] | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const list = await backend.skillsList(workspaceId);
      setItems(list);
      setErr(null);
      setSel((s) => {
        if (!s) return s;
        const hit = list.find((x) => x.name === s.name && sameScope(x.scope, s.scope, workspaceId));
        return hit ? s : null;
      });
    } catch (e) {
      setErr(String(e));
    } finally {
      setLoading(false);
    }
  }, [backend, workspaceId]);

  useEffect(() => {
    void load();
  }, [load]);

  // watcher ядра: файлы скилов изменились — пересканировать список
  useEffect(() => {
    const off = backend.onEvent((e) => {
      if (e.type === "skills_changed") void load();
    });
    return off;
  }, [backend, load]);

  // Esc — закрыть менеджер
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const open = useCallback(
    async (s: Sel) => {
      setSel(s);
      setIssues(null);
      setUnknownTools(null);
      setConfirmDel(false);
      setPreview(false);
      try {
        setContent(await backend.skillRead(s.name, s.scope, workspaceId));
      } catch (e) {
        setContent("");
        setErr(String(e));
      }
    },
    [backend, workspaceId],
  );

  const cur = sel ? items.find((x) => x.name === sel.name && sameScope(x.scope, sel.scope, workspaceId)) ?? null : null;

  const visible = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return items;
    return items.filter((s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q));
  }, [items, filter]);

  /** замечания валидатора + неизвестные requires_tools (список инструментов кэшируем) */
  async function checkAll(): Promise<{ issues: ValidationIssue[]; unknown: string[] }> {
    let iss: ValidationIssue[] = [];
    try {
      iss = await backend.skillValidate(content);
    } catch (e) {
      iss = [{ field: "validate", message: String(e) }];
    }
    const known = toolsCache.current ?? (await backend.listTools().catch(() => [] as string[]));
    toolsCache.current = known;
    const fm = parseSkillFrontmatter(content);
    // пустой список инструментов (mock без listTools) — не проверяем
    const unknown = known.length === 0 ? [] : (fm.requires_tools ?? []).filter((t) => !known.includes(t));
    setIssues(iss);
    setUnknownTools(unknown.length ? unknown : null);
    return { issues: iss, unknown };
  }

  const hardErrors = (issues ?? []).filter((i) => i.field !== "requires_tools");

  async function save() {
    if (!sel || saving) return;
    setSaving(true);
    try {
      const { issues: iss, unknown } = await checkAll();
      const fatal = iss.filter((i) => !/неизвестн/i.test(i.message));
      if (fatal.length) return; // замечания показаны — правим и сохраняем снова
      if (unknown.length) return; // предупреждение показано — кнопка повторит «всё равно»
      await backend.skillSave(sel.name, sel.scope, workspaceId, content);
      await load();
      setUnknownTools(null);
    } catch (e) {
      setErr(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function create() {
    const name = (newName ?? "").trim();
    if (!name) return;
    setNewErr(null);
    try {
      await backend.skillCreate(name, newScope, workspaceId);
      setNewName(null);
      await load();
      await open({ scope: newScope, name });
    } catch (e) {
      setNewErr(String(e));
    }
  }

  async function remove() {
    if (!sel) return;
    try {
      await backend.skillDelete(sel.name, sel.scope, workspaceId);
      setSel(null);
      setContent("");
      setConfirmDel(false);
      await load();
    } catch (e) {
      setErr(String(e));
    }
  }

  return (
    <div className="sk-overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="sk-panel" role="dialog" aria-label="менеджер скилов">
        <div className="sk-head">
          <b>
            <SkillIcon size={14} /> Скилы
          </b>
          <span className="sub">
            глобальные — доверенные; проектные — недоверенные, перекрывают глобальные по имени
          </span>
          <button className="ghost" onClick={onClose} title="закрыть (Esc)">
            ✕
          </button>
        </div>

        <div className="sk-body">
          <div className="sk-left">
            <div className="sk-tools">
              <input
                placeholder="поиск…"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                aria-label="поиск скилов"
              />
              <button className="ghost" onClick={() => void load()} title="пересканировать папки скилов">
                ⟳
              </button>
              <button className="ghost" onClick={() => { setNewName(""); setNewScope("global"); }} title="создать скил">
                ＋
              </button>
            </div>
            {newName !== null && (
              <div className="sk-new">
                <input
                  autoFocus
                  placeholder="имя (a-z, 0-9, -, _, .)"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value.toLowerCase())}
                  onKeyDown={(e) => e.key === "Enter" && void create()}
                  aria-label="имя нового скила"
                />
                <select value={newScope} onChange={(e) => setNewScope(e.target.value as Scope)} disabled={!workspaceId && newScope === "project"} aria-label="область нового скила">
                  <option value="global">глобальный</option>
                  <option value="project" disabled={!workspaceId}>
                    проект{workspaceName ? ` «${workspaceName}»` : ""}
                  </option>
                </select>
                <button onClick={() => void create()}>создать</button>
                <button className="ghost" onClick={() => setNewName(null)}>отмена</button>
                {newErr && <div className="sk-err">{newErr}</div>}
              </div>
            )}
            <div className="sk-list">
              {loading && <div className="sk-note">сканирую папки скилов…</div>}
              {!loading && visible.length === 0 && <div className="sk-note">скилов нет — создай «＋» или `/skill`</div>}
              {visible.map((s) => {
                const active = sel?.name === s.name && sameScope(s.scope, sel?.scope ?? "global", workspaceId);
                return (
                  <button key={`${s.scope}|${s.name}`} className={`sk-item${active ? " active" : ""}`} onClick={() => void open({ scope: s.scope === "global" ? "global" : "project", name: s.name })}>
                    <span className="sk-name">{s.name}</span>
                    <span className="sk-badges">
                      {s.error && <span className="sk-badge err" title={s.error}>битый</span>}
                      {s.superseded && <span className="sk-badge sup" title="этот скил перекрыт одноимённым проектным">перекрыт</span>}
                      <span className={`sk-badge ${s.trusted ? "trust" : "untrust"}`} title={s.trusted ? "глобальный: доверенный" : "проектный: недоверенный"}>
                        {s.trusted ? "доверенный" : "недоверенный"}
                      </span>
                      <span className="sk-scope" title={s.path}>{s.scope === "global" ? "глобальный" : `проект`}</span>
                    </span>
                    <span className="sk-desc">{s.description || <i>без описания</i>}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="sk-right">
            {!sel && <div className="sk-note">выбери скил слева или создай новый</div>}
            {sel && (
              <>
                <div className="sk-edit-head">
                  <b>/{sel.name}</b>
                  {cur && (
                    <span className="sk-badges">
                      <span className={`sk-badge ${cur.trusted ? "trust" : "untrust"}`}>{cur.trusted ? "доверенный" : "недоверенный"}</span>
                      <span className="sk-scope">{cur.scopeLabel}</span>
                    </span>
                  )}
                  <span className="grow" />
                  <button className="ghost" onClick={() => setPreview((v) => !v)} title="предпросмотр Markdown">
                    {preview ? "✎ правка" : "👁 просмотр"}
                  </button>
                  {confirmDel ? (
                    <>
                      <button className="danger" onClick={() => void remove()}>точно удалить</button>
                      <button className="ghost" onClick={() => setConfirmDel(false)}>отмена</button>
                    </>
                  ) : (
                    <button className="ghost danger-text" onClick={() => setConfirmDel(true)} title="удалить SKILL.md и папку">
                      🗑
                    </button>
                  )}
                </div>
                {preview ? (
                  <div className="sk-preview">
                    <MdPreview text={content} />
                  </div>
                ) : (
                  <textarea
                    className="sk-editor"
                    value={content}
                    onChange={(e) => {
                      setContent(e.target.value);
                      setIssues(null);
                      setUnknownTools(null);
                    }}
                    spellCheck={false}
                    aria-label="тело SKILL.md"
                  />
                )}
                {(issues?.length ?? 0) > 0 && (
                  <div className="sk-issues">
                    {issues!.map((i, k) => (
                      <div key={k} className="sk-issue">
                        <b>{i.field}</b>: {i.message}
                      </div>
                    ))}
                  </div>
                )}
                {unknownTools && (
                  <div className="sk-warn">
                    ⚠ requires_tools ссылается на неизвестные инструменты: {unknownTools.join(", ")} — скил не
                    расширит права профиля, они только фильтруют видимость.{" "}
                    <button className="ghost" onClick={() => { setUnknownTools(null); void save(); }}>
                      сохранить всё равно
                    </button>
                  </div>
                )}
                <div className="sk-edit-foot">
                  {err && <span className="sk-err">{err}</span>}
                  <span className="grow" />
                  <button className="ghost" onClick={() => void checkAll()} title="проверить frontmatter и имя">
                    Валидировать
                  </button>
                  <button onClick={() => void save()} disabled={saving || hardErrors.length > 0}>
                    {saving ? "сохраняю…" : "Сохранить"}
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
