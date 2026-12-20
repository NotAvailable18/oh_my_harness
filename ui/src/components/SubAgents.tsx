import { useCallback, useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { Subagent, SubagentLine, Workspace } from "../types";

/** Статусы реестра: подпись + тон бейджа. */
const STATUS: Record<string, { label: string; tone: string }> = {
  running: { label: "выполняется", tone: "run" },
  done: { label: "готово", tone: "ok" },
  failed: { label: "ошибка", tone: "err" },
  stopped: { label: "остановлен", tone: "stop" },
};

function statusOf(s: string) {
  return STATUS[s] ?? { label: s, tone: "stop" };
}

/** Глобальная панель «Саб-агенты»: реестр проектов, чаты делегатов, остановка.
 *  Живые обновления — из событий `moh://event` типа `subagent` плюс опрос,
 *  пока в списке есть исполняющиеся (событие могло прийти раньше подписки). */
export default function SubAgentsPanel({
  backend,
  workspaces,
  defaultWsId,
}: {
  backend: Backend;
  workspaces: Workspace[];
  defaultWsId?: string | null;
}) {
  const [wsId, setWsId] = useState<string | null>(defaultWsId ?? workspaces[0]?.id ?? null);
  const [items, setItems] = useState<Subagent[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [chat, setChat] = useState<SubagentLine[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const wsRef = useRef(wsId);
  wsRef.current = wsId;

  const reload = useCallback(() => {
    const w = wsRef.current;
    if (!w) {
      setItems([]);
      return;
    }
    backend
      .subagentsList(w)
      .then((list) => {
        setItems(list);
        setErr(null);
      })
      .catch((e) => setErr(String(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  useEffect(() => {
    reload();
    setSelected(null);
    setChat(null);
  }, [reload, wsId]);

  // живой список: события реестра (событие несёт имя проекта — сверяем с выбранным)
  useEffect(() => {
    const off = backend.onEvent((e) => {
      if (e.type !== "subagent") return;
      const curName = workspaces.find((w) => w.id === wsRef.current)?.name;
      if (e.ws && curName && e.ws !== curName) return;
      reload();
    });
    return off;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, reload, workspaces]);

  const anyRunning = items.some((i) => i.status === "running");
  useEffect(() => {
    if (!anyRunning) return;
    const t = setInterval(reload, 2500);
    return () => clearInterval(t);
  }, [anyRunning, reload]);

  function openChat(id: string) {
    if (!wsId) return;
    setSelected(id);
    setChat(null);
    backend
      .subagentsChat(wsId, id, null)
      .then((r) => setChat(r.lines))
      .catch((e) => setErr(String(e)));
  }

  async function stop(id: string) {
    if (!wsId) return;
    try {
      await backend.subagentsStop(wsId, id);
      reload();
      if (selected === id) openChat(id);
    } catch (e) {
      setErr(String(e));
    }
  }

  const sel = items.find((i) => i.id === selected) ?? null;

  return (
    <section className="main sub-panel">
      <header className="head">
        <h1>Суб-агенты</h1>
        <div className="right">
          <select
            className="sub-ws"
            value={wsId ?? ""}
            onChange={(e) => setWsId(e.target.value || null)}
            title="проект, в котором работают суб-агенты"
          >
            <option value="">— проект —</option>
            {workspaces.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name}
              </option>
            ))}
          </select>
          <button className="pill" onClick={reload} title="обновить реестр">
            ⟳
          </button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      {!wsId ? (
        <div className="notes-empty">выбери проект — суб-агенты живут в его данных</div>
      ) : items.length === 0 ? (
        <div className="notes-empty">
          суб-агентов пока нет — попроси ассистента делегировать работу
          («spawn_subagent»)
        </div>
      ) : (
        <div className="sub-list">
          {items.map((it) => {
            const st = statusOf(it.status);
            return (
              <div
                key={it.id}
                className={`sub-card ${selected === it.id ? "on" : ""}`}
                role="button"
                tabIndex={0}
                onClick={() => openChat(it.id)}
                onKeyDown={(e) => e.key === "Enter" && openChat(it.id)}
              >
                <div className="sub-card-top">
                  <span className={`sub-badge ${st.tone}`}>{st.label}</span>
                  <span className="sub-name">{it.name}</span>
                  <span className="sub-date">{new Date(it.created_at).toLocaleTimeString()}</span>
                </div>
                <div className="sub-task">{it.task}</div>
                <div className="sub-meta">
                  <span>id: {it.id}</span>
                  <span>раундов: {it.rounds}</span>
                  <span>сообщений: {it.messages}</span>
                  <span>
                    токены: {it.prompt_tokens}/{it.completion_tokens}
                  </span>
                  {it.status === "running" && (
                    <button
                      className="danger"
                      onClick={(e) => {
                        e.stopPropagation();
                        void stop(it.id);
                      }}
                    >
                      ■ стоп
                    </button>
                  )}
                </div>
                {it.result && <div className="sub-result">{it.result.slice(0, 300)}</div>}
                {it.error && <div className="sub-error">{it.error}</div>}
              </div>
            );
          })}
        </div>
      )}

      {sel && (
        <div className="sub-chat">
          <div className="sub-chat-head">
            <button className="pill" onClick={() => setSelected(null)}>
              ← к списку
            </button>
            <span className="sub-chat-title">Чат: {sel.name}</span>
          </div>
          {chat === null ? (
            <div className="notes-empty">загружаю чат…</div>
          ) : chat.length === 0 ? (
            <div className="notes-empty">чат пуст</div>
          ) : (
            <div className="sub-chat-lines">
              {chat.map((l, i) => (
                <div key={i} className={`sub-line ${l.kind}`}>
                  {l.kind === "toolcall" ? (
                    <span className={l.ok ? "ok" : "err"}>{l.text}</span>
                  ) : (
                    <>
                      <span className="sub-line-role">
                        {l.kind === "user"
                          ? "Задача/вход"
                          : l.kind === "assistant"
                            ? "Саб-агент"
                            : l.kind === "head"
                              ? ""
                              : "Инструмент"}
                      </span>
                      <span className="sub-line-text">{l.text}</span>
                    </>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}