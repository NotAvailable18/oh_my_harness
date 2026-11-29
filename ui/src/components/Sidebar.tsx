import type { SessionMeta, Workspace } from "../types";
import { group, shortTime } from "../lib/format";

interface Props {
  workspaces: Workspace[];
  activeId: string | null;
  sessions: SessionMeta[];
  activeSessionId: string | null;
  onSelect: (id: string) => void;
  onAdd: () => void;
  onRemove: (id: string) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  fake: boolean;
  tauri: boolean;
}

export default function Sidebar(p: Props) {
  const active = p.workspaces.find((w) => w.id === p.activeId) ?? null;

  return (
    <aside className="pane">
      {active && (
        <div className="ws-glow">
          <div className="name">{active.name}</div>
          <div className="path">{active.path}</div>
        </div>
      )}

      <div className="section-label">Воркспейсы</div>
      {p.workspaces.map((w) => (
        <div
          key={w.id}
          className={`row${w.id === p.activeId ? " active" : ""}`}
          onClick={() => p.onSelect(w.id)}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => e.key === "Enter" && p.onSelect(w.id)}
        >
          <div className="grow">
            <div className="title">{w.name}</div>
            <div className="sub">{w.path}</div>
          </div>
          <button
            className="danger"
            title="Убрать воркспейс"
            onClick={(e) => {
              e.stopPropagation();
              p.onRemove(w.id);
            }}
          >
            ✕
          </button>
        </div>
      ))}
      <div className="row" onClick={p.onAdd} role="button" tabIndex={0}>
        <div className="grow">
          <div className="title">＋ новый воркспейс</div>
        </div>
      </div>

      <div className="section-label">Сессии</div>
      {p.sessions.length === 0 && <div className="empty">нет сессий — создайте новую</div>}
      {p.sessions.map((s) => (
        <div
          key={s.id}
          className={`row${s.id === p.activeSessionId ? " active" : ""}`}
          onClick={() => p.onSelectSession(s.id)}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => e.key === "Enter" && p.onSelectSession(s.id)}
        >
          <div className="grow">
            <div className="title">{s.title}</div>
            <div className="sub">
              {s.messages} сообщ. · ≈{group(s.est_tokens)} ток. · {shortTime(s.updated_at)}
            </div>
          </div>
        </div>
      ))}
      {p.activeId && (
        <div className="row" onClick={p.onNewSession} role="button" tabIndex={0}>
          <div className="grow">
            <div className="title">＋ новая сессия</div>
          </div>
        </div>
      )}

      <div className="status-bar">
        <span className={`dot ${p.tauri ? "" : "warn"}`} />
        <span>{p.tauri ? "Tauri IPC" : "mock-режим"}</span>
        <span className={`dot ${p.fake ? "" : "off"}`} />
        <span>{p.fake ? "fake-поток" : "живой провайдер"}</span>
      </div>
    </aside>
  );
}
