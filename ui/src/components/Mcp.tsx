import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { McpServer } from "../types";

interface Props {
  backend: Backend;
  busy: boolean;
  setBusy: (b: boolean) => void;
}

const ID_RE = /^[a-z][a-z0-9_-]*$/;

/** Реестр MCP-серверов: добавить, удалить, список инструментов.
    Включается сервер не здесь, а в профиле — иначе он всегда ест контекст. */
export default function Mcp(p: Props) {
  const [list, setList] = useState<McpServer[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [form, setForm] = useState({ id: "", name: "", command: "", args: "", env: "" });

  async function refresh() {
    try {
      // копируем: тот же массив по ссылке React не считает изменением и не перерисует
      setList([...(await p.backend.listMcp())]);
    } catch (e) {
      setMessage(String(e));
    }
  }

  useEffect(() => {
    void refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function split(line: string): string[] {
    return line.split(/\s+/).map((x) => x.trim()).filter(Boolean);
  }

  async function add() {
    if (!ID_RE.test(form.id)) {
      setMessage("id сервера: строчные буквы/цифры/-/_, начинать с буквы");
      return;
    }
    if (!form.command.trim()) {
      setMessage("нужна команда запуска (node, npx, uvx …)");
      return;
    }
    p.setBusy(true);
    try {
      await p.backend.saveMcp({
        id: form.id,
        name: form.name.trim() || form.id,
        command: form.command.trim(),
        args: split(form.args),
        env: split(form.env),
        tools: [],
      });
      await refresh();
      setMessage(null);
      setForm({ ...form, id: "", name: "", command: "", args: "", env: "" });
    } catch (e) {
      setMessage(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  async function remove(s: McpServer) {
    p.setBusy(true);
    try {
      await p.backend.deleteMcp(s.id);
      await refresh();
    } catch (e) {
      setMessage(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  /** tools/list по-настоящему: ядро поднимает сервер и спрашивает его */
  async function fetchTools(s: McpServer) {
    p.setBusy(true);
    setMessage(null);
    try {
      const tools = await p.backend.mcpTools(s.id);
      setList((prev) => prev.map((x) => (x.id === s.id ? { ...x, tools } : x)));
    } catch (e) {
      setMessage(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  return (
    <>
      <p className="set-sub">
        MCP-сервер — процесс на stdin/stdout, JSON-RPC. Здесь реестр и инструменты; в контекст
        сервер попадает только если он включён в профиль.
      </p>

      <div className="mcp-form">
        <label>Новый сервер</label>
        <div className="grid2">
          <input type="text" value={form.id} placeholder="filesystem" onChange={(e) => setForm({ ...form, id: e.target.value })} />
          <input type="text" value={form.name} placeholder="название" onChange={(e) => setForm({ ...form, name: e.target.value })} />
        </div>
        <div className="grid2">
          <input type="text" value={form.command} placeholder="команда: node, npx, uvx" onChange={(e) => setForm({ ...form, command: e.target.value })} />
          <input type="text" value={form.args} placeholder="аргументы через пробел" onChange={(e) => setForm({ ...form, args: e.target.value })} />
        </div>
        <div className="grid2">
          <input type="text" value={form.env} placeholder="переменные: TOKEN=xxx (через пробел)" onChange={(e) => setForm({ ...form, env: e.target.value })} />
          <button className="btn primary" disabled={p.busy} onClick={add}>
            Добавить сервер
          </button>
        </div>
      </div>

      {list.length === 0 && <p className="set-sub">Пока ни одного сервера.</p>}
      {list.map((s) => (
        <div className="mcp-row" key={s.id}>
          <div className="mcp-main">
            <div className="mcp-head">
              <b>{s.name}</b>
              <span className="pf-id">{s.id}</span>
              <span className="chip">{s.tools.length} инстр.</span>
            </div>
            <p className="mcp-cmd">
              <code>{s.command}</code>
              {s.args.length > 0 ? ` ${s.args.join(" ")}` : ""}
            </p>
            {s.env.length > 0 && <p className="mcp-env">{s.env.join(" · ")}</p>}
            {s.tools.length === 0 ? (
              <p className="mcp-empty">список пуст — нажми «↺ инструменты»</p>
            ) : (
              <ul className="mcp-tools">
                {s.tools.map((t) => (
                  <li key={t.name}>
                    <code>{`mcp__${s.id}__${t.name}`}</code>
                    <span>{t.description || "без описания"}</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <div className="mcp-acts">
            <button className="btn" disabled={p.busy} onClick={() => void fetchTools(s)} title="Поднять сервер и спросить tools/list">
              ↺ инструменты
            </button>
            <button className="btn danger" disabled={p.busy} onClick={() => void remove(s)} title="Удалить сервер из реестра">
              🗑
            </button>
          </div>
        </div>
      ))}

      {message && <div className="warn-note">⚠ {message}</div>}
      <p className="set-sub">
        Соединение одноразовое: процесс поднимается на время tools/list или вызова и закрывается.
        Протокол — официальный Rust SDK rmcp (client + child-process транспорт): initialize →
        tools/list → tools/call.
      </p>
    </>
  );
}
