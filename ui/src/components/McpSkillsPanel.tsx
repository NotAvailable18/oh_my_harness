// Панель «MCP & скилы»: глобальная вкладка сайдбара (нормальная панель, не попап).
// Внутри — две вкладки: «MCP-серверы» и «Скилы». Установленные серверы и скилы —
// карточками: имя, бейджи, краткое описание. Список инструментов раскрывается
// ВНУТРИ карточки сервера (кнопка «инструменты»), построчно: имя тула + описание
// в одну строку с многоточием (полный текст — в тултипе).
import { useCallback, useEffect, useMemo, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { McpServer, SkillEntry } from "../types";
import { SkillIcon } from "./SkillIcon";
import { TrashIcon } from "./NavIcons";

interface Props {
  backend: Backend;
  workspaceId: string | null;
  /** открыть менеджер скилов (редактор SKILL.md) — остаётся модалкой */
  onOpenSkills: () => void;
}

const ID_RE = /^[a-z][a-z0-9_-]*$/;

function split(line: string): string[] {
  return line.split(/\s+/).map((x) => x.trim()).filter(Boolean);
}

/** обрезать строку: длинные описания тулз не должны растягивать карточку */
function trunc(s: string, n: number): string {
  return s.length > n ? `${s.slice(0, n - 1)}…` : s;
}

export default function McpSkillsPanel({ backend, workspaceId, onOpenSkills }: Props) {
  const [servers, setServers] = useState<McpServer[]>([]);
  const [skills, setSkills] = useState<SkillEntry[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [filter, setFilter] = useState("");
  const [openTools, setOpenTools] = useState<Record<string, boolean>>({});
  const [delServer, setDelServer] = useState<string | null>(null);
  const [delSkill, setDelSkill] = useState<string | null>(null);
  /** секция панели: серверы MCP или скилы — переключаются вкладками */
  const [tab, setTab] = useState<"mcp" | "skills">("mcp");
  const [showAdd, setShowAdd] = useState(false);
  const [form, setForm] = useState({ id: "", name: "", command: "", args: "", env: "" });

  const load = useCallback(async () => {
    try {
      setServers([...(await backend.listMcp())]);
    } catch (e) {
      setErr(String(e));
    }
    try {
      setSkills(await backend.skillsList(workspaceId));
    } catch {
      // скилы могут не ответиться без проекта — не роняем панель
    }
  }, [backend, workspaceId]);

  useEffect(() => {
    void load();
  }, [load]);

  // watcher ядра: файлы скилов изменились — пересканировать
  useEffect(() => {
    const off = backend.onEvent((e) => {
      if (e.type === "skills_changed") void load();
    });
    return off;
  }, [backend, load]);

  const q = filter.trim().toLowerCase();
  const visServers = useMemo(
    () => (q ? servers.filter((s) => s.name.toLowerCase().includes(q) || s.id.includes(q)) : servers),
    [servers, q],
  );
  const visSkills = useMemo(
    () =>
      q
        ? skills.filter((s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q))
        : skills,
    [skills, q],
  );

  async function refreshTools(s: McpServer) {
    setBusy(true);
    setErr(null);
    try {
      const tools = await backend.mcpTools(s.id);
      setServers((prev) => prev.map((x) => (x.id === s.id ? { ...x, tools } : x)));
      setOpenTools((o) => ({ ...o, [s.id]: true }));
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  /** кнопка «инструменты»: раскрыть карточку; если список пуст — подтянуть tools/list */
  function toggleTools(s: McpServer) {
    const open = !openTools[s.id];
    setOpenTools((o) => ({ ...o, [s.id]: open }));
    if (open && s.tools.length === 0) void refreshTools(s);
  }

  async function removeServer(s: McpServer) {
    setBusy(true);
    try {
      await backend.deleteMcp(s.id);
      setDelServer(null);
      await load();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function addServer() {
    if (!ID_RE.test(form.id)) {
      setErr("id сервера: строчные буквы/цифры/-/_, начинать с буквы");
      return;
    }
    if (!form.command.trim()) {
      setErr("нужна команда запуска (node, npx, uvx …)");
      return;
    }
    setBusy(true);
    try {
      await backend.saveMcp({
        id: form.id,
        name: form.name.trim() || form.id,
        command: form.command.trim(),
        args: split(form.args),
        env: split(form.env),
        tools: [],
      });
      setForm({ id: "", name: "", command: "", args: "", env: "" });
      setShowAdd(false);
      setErr(null);
      await load();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function removeSkill(s: SkillEntry) {
    setBusy(true);
    try {
      await backend.skillDelete(s.name, s.scope === "global" ? "global" : "project", workspaceId);
      setDelSkill(null);
      await load();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="main msp-panel">
      <header className="head">
        <h1>MCP &amp; скилы</h1>
        <div className="right">
          <input
            className="msp-search"
            value={filter}
            placeholder="поиск по имени и описанию…"
            onChange={(e) => setFilter(e.target.value)}
            aria-label="поиск"
          />
          <button className="pill on" onClick={() => setShowAdd((v) => !v)}>
            ＋ MCP-сервер
          </button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}

      <div className="msp-body">
        <div className="msp-tabs" role="tablist" aria-label="разделы панели">
          <button
            role="tab"
            aria-selected={tab === "mcp"}
            className={tab === "mcp" ? "on" : ""}
            onClick={() => setTab("mcp")}
          >
            MCP-серверы
            <span className="msp-count">{servers.length}</span>
          </button>
          <button
            role="tab"
            aria-selected={tab === "skills"}
            className={tab === "skills" ? "on" : ""}
            onClick={() => setTab("skills")}
          >
            Скилы
            <span className="msp-count">{skills.length}</span>
          </button>
        </div>

        {showAdd && (
          <div className="msp-add">
            <div className="grid2">
              <input
                value={form.id}
                placeholder="id: filesystem"
                onChange={(e) => setForm({ ...form, id: e.target.value })}
                aria-label="id сервера"
              />
              <input
                value={form.name}
                placeholder="название"
                onChange={(e) => setForm({ ...form, name: e.target.value })}
                aria-label="название сервера"
              />
            </div>
            <div className="grid2">
              <input
                value={form.command}
                placeholder="команда: node, npx, uvx"
                onChange={(e) => setForm({ ...form, command: e.target.value })}
                aria-label="команда запуска"
              />
              <input
                value={form.args}
                placeholder="аргументы через пробел"
                onChange={(e) => setForm({ ...form, args: e.target.value })}
                aria-label="аргументы"
              />
            </div>
            <div className="grid2">
              <input
                value={form.env}
                placeholder="переменные: TOKEN=xxx (через пробел)"
                onChange={(e) => setForm({ ...form, env: e.target.value })}
                aria-label="переменные окружения"
              />
              <button className="btn primary" disabled={busy} onClick={() => void addServer()}>
                Добавить сервер
              </button>
            </div>
          </div>
        )}

        {tab === "mcp" &&
          (visServers.length === 0 ? (
            <p className="msp-empty">серверов нет — «＋ MCP-сервер» сверху</p>
          ) : (
            visServers.map((s) => {
              const open = !!openTools[s.id];
              return (
                <div className="msp-card" key={s.id}>
                  <div className="msp-card-head">
                    <b>{s.name}</b>
                    <span className="msp-badge">{s.id}</span>
                    <span className="msp-badge dim">stdio</span>
                    <span className={`msp-badge ${s.tools.length ? "ok" : ""}`}>
                      {s.tools.length ? `${s.tools.length} инстр.` : "инструменты не запрошены"}
                    </span>
                  </div>
                  <div className="msp-line">
                    <code>
                      {s.command}
                      {s.args.length > 0 ? ` ${s.args.join(" ")}` : ""}
                    </code>
                  </div>
                  {s.env.length > 0 && <div className="msp-line dim">{s.env.join(" · ")}</div>}
                  <div className="msp-acts">
                    <button
                      className="btn"
                      onClick={() => toggleTools(s)}
                      aria-expanded={open}
                      aria-label={`инструменты сервера ${s.name}`}
                      title={`показать инструменты сервера ${s.name}`}
                    >
                      {open ? "▾" : "▸"} инструменты
                    </button>
                    <button
                      className="btn"
                      disabled={busy}
                      onClick={() => void refreshTools(s)}
                      aria-label={`обновить инструменты сервера ${s.name}`}
                      title={`поднять сервер ${s.name} и спросить tools/list`}
                    >
                      ↺
                    </button>
                    {delServer === s.id ? (
                      <>
                        <button className="btn danger" disabled={busy} onClick={() => void removeServer(s)}>
                          точно удалить
                        </button>
                        <button className="btn" onClick={() => setDelServer(null)}>
                          отмена
                        </button>
                      </>
                    ) : (
                      <button
                        className="btn danger trash"
                        disabled={busy}
                        onClick={() => setDelServer(s.id)}
                        aria-label={`удалить сервер ${s.name}`}
                        title={`удалить сервер ${s.name} из реестра`}
                      >
                        <TrashIcon size={14} />
                      </button>
                    )}
                  </div>
                  {open &&
                    (s.tools.length === 0 ? (
                      <p className="msp-empty">
                        список пуст — нажми «↺», ядро поднимет сервер и спросит tools/list
                      </p>
                    ) : (
                      <ul className="msp-tools">
                        {s.tools.map((t) => (
                          <li key={t.name} title={t.description || "без описания"}>
                            <code>{t.name}</code>
                            <span className="tdesc">
                              {trunc(t.description || "без описания", 120)}
                            </span>
                          </li>
                        ))}
                      </ul>
                    ))}
                </div>
              );
            })
          ))}

        {tab === "skills" &&
          (visSkills.length === 0 ? (
            <p className="msp-empty">скилов нет — создай в менеджере скилов</p>
          ) : (
            visSkills.map((s) => {
              const key = `${s.scope}|${s.name}`;
              return (
                <div className="msp-card" key={key}>
                  <div className="msp-card-head">
                    <SkillIcon size={14} />
                    <b>/{s.name}</b>
                    <span
                      className={`msp-badge ${s.trusted ? "ok" : "warn-b"}`}
                      title={s.trusted ? "глобальный: доверенный" : "проектный: недоверенный"}
                    >
                      {s.trusted ? "доверенный" : "недоверенный"}
                    </span>
                    <span className="msp-badge dim" title={s.path}>
                      {s.scopeLabel}
                    </span>
                    {s.error && (
                      <span className="msp-badge bad" title={s.error}>
                        битый
                      </span>
                    )}
                    {s.superseded && <span className="msp-badge bad">перекрыт</span>}
                  </div>
                  <div className="msp-line">{s.description || <i>без описания</i>}</div>
                  {s.requiresTools.length > 0 && (
                    <div className="msp-line dim">инструменты: {s.requiresTools.join(", ")}</div>
                  )}
                  {s.requiresMcp.length > 0 && (
                    <div className="msp-line dim">mcp: {s.requiresMcp.join(", ")}</div>
                  )}
                  <div className="msp-acts">
                    <button
                      className="btn"
                      onClick={onOpenSkills}
                      aria-label={`править скил ${s.name}`}
                      title="открыть менеджер скилов и править SKILL.md"
                    >
                      править
                    </button>
                    {delSkill === key ? (
                      <>
                        <button className="btn danger" disabled={busy} onClick={() => void removeSkill(s)}>
                          точно удалить
                        </button>
                        <button className="btn" onClick={() => setDelSkill(null)}>
                          отмена
                        </button>
                      </>
                    ) : (
                      <button
                        className="btn danger trash"
                        disabled={busy}
                        onClick={() => setDelSkill(key)}
                        aria-label={`удалить скил ${s.name}`}
                        title={`удалить скил ${s.name}: SKILL.md и папку`}
                      >
                        <TrashIcon size={14} />
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          ))}
      </div>
    </section>
  );
}
