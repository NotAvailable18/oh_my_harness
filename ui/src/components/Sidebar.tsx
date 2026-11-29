import type { ReactNode } from "react";
import type { SessionMeta, Workspace } from "../types";
import { shortTime } from "../lib/format";

/** путь переносится по разделителям, а не посреди имени */
function PathText({ path }: { path: string }) {
  const parts = path.split(/([\\/])/).filter(Boolean);
  const out: ReactNode[] = [];
  parts.forEach((part, i) => {
    out.push(part);
    if (i < parts.length - 1) out.push(<wbr key={i} />);
  });
  return <span className="p">{out}</span>;
}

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
  onBackToProjects: () => void;
  onOpenSettings: () => void;
  fake: boolean;
  tauri: boolean;
  onToggle: () => void;
  win: { minimize(): Promise<void>; toggleMaximize(): Promise<void>; hideToTray(): Promise<void> };
}

export default function Sidebar(p: Props) {
  const activeWs = p.workspaces.find((w) => w.id === p.activeId) ?? null;

  return (
    <aside className="side">
      <div className="brand" data-tauri-drag-region>
        <span className="lights">
          <button className="r" title="Закрыть в трей" onClick={() => void p.win.hideToTray()} />
          <button className="g" title="Развернуть на весь экран" onClick={() => void p.win.toggleMaximize()} />
          <button className="y" title="Свернуть" onClick={() => void p.win.minimize()} />
        </span>
        <span className="mark">◆</span>
        <span className="name">Moh</span>
        <button className="collapse" title="Свернуть панель" onClick={p.onToggle}>
          ⧈
        </button>
      </div>

      {/* выбранный проект закреплён над списком */}
      {activeWs && (
        <div className="pinned">
          <div className="pinned-card">
            <span className="glyph">⧉</span>
            <span className="body">
              <span className="t">{activeWs.name}</span>
              <PathText path={activeWs.path} />
            </span>
          </div>
          <button className="back" onClick={p.onBackToProjects}>
            ← проекты
          </button>
        </div>
      )}

      <div className="side-label">{activeWs ? "Сессии" : "Проекты"}</div>

      <div className="sessions">
        {!activeWs &&
          p.workspaces.map((w) => (
            <button key={w.id} className="card" onClick={() => p.onSelect(w.id)}>
              <span className="glyph">⧉</span>
              <span className="body">
                <span className="t">{w.name}</span>
                <PathText path={w.path} />
              </span>
              <button
                className="chev"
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

        {!activeWs && (
          <button className="nav-row" onClick={p.onAdd}>
            <span className="ico">＋</span>
            <span>Добавить проект</span>
          </button>
        )}

        {activeWs && p.sessions.length === 0 && <div className="empty">в проекте пока нет сессий</div>}
        {activeWs &&
          p.sessions.map((s) => (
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
                <span className="p">
                  {shortTime(s.updated_at)} · {s.messages} сообщ.
                </span>
                <span className="meta">
                  <span>{p.fake ? "fake" : "живой"}</span>
                  <span>{p.model}</span>
                </span>
              </span>
            </button>
          ))}

        {activeWs && (
          <button className="nav-row" onClick={p.onNewSession}>
            <span className="ico">＋</span>
            <span>Создать сессию</span>
          </button>
        )}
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
