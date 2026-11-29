import { useState } from "react";
import type { SessionMeta, Workspace } from "../types";
import { shortTime } from "../lib/format";

interface Props {
  workspaces: Workspace[];
  activeId: string | null;
  sessions: SessionMeta[];
  activeSessionId: string | null;
  model: string;
  onSelect: (id: string) => void;
  onAdd: () => void;
  onRemove: (id: string) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  onOpenSettings: () => void;
  fake: boolean;
  tauri: boolean;
  onToggle: () => void;
}

export default function Sidebar(p: Props) {
  const [openProjects, setOpenProjects] = useState(true);

  return (
    <aside className="side">
      <div className="brand">
        <span className="lights">
          <i className="r" />
          <i className="y" />
          <i className="g" />
        </span>
        <span className="mark">◆</span>
        <span className="name">Moh</span>
        <button className="collapse" title="Свернуть панель" onClick={p.onToggle}>
          ⧈
        </button>
      </div>

      <div className="nav">
        <div className="nav-row" onClick={p.onNewSession} role="button" tabIndex={0}>
          <span className="ico">＋</span>
          <span>Создать</span>
          <span className="chev">⌄</span>
        </div>
        <div className="nav-row" onClick={() => setOpenProjects((v) => !v)} role="button" tabIndex={0}>
          <span className="ico">⧉</span>
          <span>Проекты</span>
          <span className="chev">{openProjects ? "⌄" : "›"}</span>
        </div>
      </div>

      {openProjects && (
        <div className="projects">
          {p.workspaces.map((w) => (
            <button
              key={w.id}
              className={`card${w.id === p.activeId ? " active" : ""}`}
              onClick={() => p.onSelect(w.id)}
            >
              <span className="glyph">⧉</span>
              <span className="body">
                <span className="t">{w.name}</span>
                <span className="p">{w.path}</span>
              </span>
              <button
                className="chev"
                style={{ marginLeft: "auto", color: "var(--text-3)", background: "none", border: 0, cursor: "pointer" }}
                title="Убрать проект"
                onClick={(e) => {
                  e.stopPropagation();
                  p.onRemove(w.id);
                }}
              >
                ⋯
              </button>
            </button>
          ))}
          <button className="nav-row" onClick={p.onAdd}>
            <span className="ico">＋</span>
            <span>Добавить проект</span>
          </button>
        </div>
      )}

      <div className="side-label">Сегодня</div>
      <div className="sessions">
        {p.sessions.length === 0 && <div className="empty">нет сессий в проекте</div>}
        {p.sessions.map((s) => (
          <button
            key={s.id}
            className={`card${s.id === p.activeSessionId ? " active" : ""}`}
            onClick={() => p.onSelectSession(s.id)}
          >
            <span className="glyph">◫</span>
            <span className="body">
              <span className="t">
                {s.title}
                <i className="live" />
              </span>
              <span className="p">{shortTime(s.updated_at)} · {s.messages} сообщ.</span>
              <span className="meta">
                <span>{p.fake ? "fake" : "живой"}</span>
                <span>{p.model}</span>
              </span>
            </span>
          </button>
        ))}
      </div>

      <div className="side-foot">
        <div className="nav-row" onClick={p.onOpenSettings} role="button" tabIndex={0}>
          <span className="ico">⚙</span>
          <span>Настройки</span>
        </div>
        <div className="dots">
          <span>
            <i />
            core
          </span>
          <span>
            <i className={p.tauri ? "" : "warn"} />
            {p.tauri ? "ipc" : "mock"}
          </span>
          <span>
            <i className={p.fake ? "" : "off"} />
            fake
          </span>
        </div>
      </div>
    </aside>
  );
}
