import { useEffect, useState, type ReactNode } from "react";
import type { ArchivedWorkspace, SessionMeta, Workspace } from "../types";
import { shortTime } from "../lib/format";
import brandUrl from "../assets/brand.png";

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

/** модель в строке сессии: своя привязка важнее глобальной — каждая сессия своя */
export function rowModel(s: SessionMeta, globalModel: string): string {
  return s.model || globalModel;
}

/** чем именно эта модель в строке: привязкой сессии или общей настройкой */
export function rowTitle(s: SessionMeta, globalModel: string): string {
  return s.model ? "модель привязана к этой сессии" : `глобальная модель: ${globalModel}`;
}

interface Props {
  workspaces: Workspace[];
  activeId: string | null;
  sessions: SessionMeta[];
  activeSessionId: string | null;
  /** сессия, где прямо сейчас идёт ход: точка live только на ней, а не на открытой */
  liveSessionId: string | null;
  /** глобальная модель: её показывают строки без своей привязки; модель открытого чата — не она */
  globalModel: string;
  onSelect: (id: string) => void;
  onAdd: () => void;
  /** ⋯ на карточке проекта: открыть наше окно подтверждения архивации */
  onArchive: (id: string) => void;
  archives: ArchivedWorkspace[];
  onRestoreArchive: (id: string) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  onBackToProjects: () => void;
  /** выход из открытого чата к панели проекта (клик по закреплённому проекту) */
  onExitSession: () => void;
  /** архив отдельных сессий этого проекта */
  sessionArchives: SessionMeta[];
  onArchiveSession: (id: string) => void;
  onDeleteSession: (id: string) => void;
  onRestoreSession: (id: string) => void;
  onOpenSettings: () => void;
  fake: boolean;
  tauri: boolean;
  /** класс точки STT: "" — живой, "warn" — включён, но сервер не отвечает, "off" — выключен */
  stt?: string;
  /** наведение на точку: движок, фактический provider и модель */
  sttTitle?: string;
  /** глобальная вкладка (задача 41226): todo/notes/secretary/subagents или null */
  globalView?: "todo" | "notes" | "secretary" | "subagents" | null;
  onOpenGlobal?: (v: "todo" | "notes" | "secretary" | "subagents" | null) => void;
  /** мокап: пункт навигации «Главная» (дашборд) */
  dash?: boolean;
  onDash?: () => void;
  /** мокап: пункт «Проекты» — сетка проектов */
  onProjects?: () => void;
}

export default function Sidebar(p: Props) {
  const activeWs = p.workspaces.find((w) => w.id === p.activeId) ?? null;
  const [menu, setMenu] = useState<string | null>(null);

  // открытое меню закрывается кликом мимо него
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    const t = setTimeout(() => document.addEventListener("click", close), 0);
    return () => {
      clearTimeout(t);
      document.removeEventListener("click", close);
    };
  }, [menu]);

  return (
    <aside className="side">
      <div className="brand">
        <img className="mark" src={brandUrl} alt="" />
        <span className="brand-txt">
          <span className="name">Moh</span>
          <span className="sub">Ваш ИИ-помощник</span>
        </span>
      </div>

      {/* мокап: навигация pill-ами под брендом */}
      <nav className="side-nav">
        <div
          className={`nav-row ${p.dash ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={p.onDash}
        >
          <span className="ico" aria-hidden="true">
            ⌂
          </span>
          <span>Главная</span>
        </div>
        {/* мокап: «Проекты» горит, пока открыт проект/чат/сетка (не дашборд и не панели) */}
        <div
          className={`nav-row ${!p.dash && !p.globalView ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={p.onProjects}
        >
          <span className="ico" aria-hidden="true">
            🗂
          </span>
          <span>Проекты</span>
        </div>
        <div
          className={`nav-row ${p.globalView === "todo" ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={() => p.onOpenGlobal?.(p.globalView === "todo" ? null : "todo")}
        >
          <span className="ico" aria-hidden="true">
            ☑
          </span>
          <span>Задачи</span>
        </div>
        <div
          className={`nav-row ${p.globalView === "notes" ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={() => p.onOpenGlobal?.(p.globalView === "notes" ? null : "notes")}
        >
          <span className="ico" aria-hidden="true">
            ✎
          </span>
          <span>Заметки</span>
        </div>
        <div
          className={`nav-row ${p.globalView === "secretary" ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={() => p.onOpenGlobal?.(p.globalView === "secretary" ? null : "secretary")}
        >
          <span className="ico" aria-hidden="true">
            ✆
          </span>
          <span>Ассистент</span>
        </div>
        <div
          className={`nav-row ${p.globalView === "subagents" ? "on" : ""}`}
          role="button"
          tabIndex={0}
          onClick={() => p.onOpenGlobal?.(p.globalView === "subagents" ? null : "subagents")}
        >
          <span className="ico" aria-hidden="true">
            ⑂
          </span>
          <span>Суб-агенты</span>
        </div>
        <div className="nav-row" role="button" tabIndex={0} onClick={p.onOpenSettings}>
          <span className="ico" aria-hidden="true">
            ⚙
          </span>
          <span>Настройки</span>
        </div>
      </nav>

      {/* выбранный проект закреплён над списком; клик — выход из чата к панели проекта */}
      {activeWs && (
        <div className="pinned">
          <div
            className="pinned-card clickable"
            role="button"
            tabIndex={0}
            title="к панели проекта (сессия закроется)"
            onClick={p.onExitSession}
            onKeyDown={(e) => e.key === "Enter" && p.onExitSession()}
          >
            <span className="glyph">{activeWs.icon ?? "⧉"}</span>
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

      <div className="sessions">
        <div className="side-label side-head">
          <span>{activeWs ? "Сессии" : "Проекты"}</span>
          <button
            className="side-add"
            onClick={activeWs ? p.onNewSession : p.onAdd}
            title={activeWs ? "Создать сессию" : "Добавить проект"}
            aria-label={activeWs ? "Создать сессию" : "Добавить проект"}
          >
            <span className={`sico ${activeWs ? "session" : "add"}`} aria-hidden="true" />
          </button>
        </div>

        {!activeWs &&
          p.workspaces.map((w) => (
            <button key={w.id} className="card" onClick={() => p.onSelect(w.id)}>
              <span className="glyph">{w.icon ?? "⧉"}</span>
              <span className="body">
                <span className="t">{w.name}</span>
                <PathText path={w.path} />
              </span>
              <button
                className="chev"
                title="Архивировать проект"
                onClick={(e) => {
                  e.stopPropagation();
                  p.onArchive(w.id);
                }}
              >
                ⋯
              </button>
            </button>
          ))}

        {!activeWs && p.archives.length > 0 && (
          <>
            <div className="side-label">Архив</div>
            {p.archives.map((a) => (
              <div key={a.id} className="arch-row" title={`${a.path}\n${a.archive_dir}`}>
                <span className="glyph">🗄</span>
                <span className="t">
                  {a.name} · {a.sessions} сесс.
                </span>
                <button onClick={() => p.onRestoreArchive(a.id)}>Вернуть</button>
              </div>
            ))}
          </>
        )}

        {activeWs && p.sessions.length === 0 && <div className="empty">в проекте пока нет сессий</div>}
        {activeWs &&
          p.sessions.map((s) => (
            <button
              key={s.id}
              className={`card${s.id === p.activeSessionId ? " active" : ""}`}
              onClick={() => p.onSelectSession(s.id)}
              title={s.id === p.activeSessionId ? "клик — выйти из чата к панели проекта" : undefined}
            >
              <span className="glyph">◫</span>
              <span className="body">
                <span className="t">
                  {s.title}
                  {/* точка live — на сессии, где идёт ход; открытая строка и так подсвечена */}
                  {s.id === p.liveSessionId && <i className="live" title="отвечает сейчас" />}
                </span>
                <span className="p">
                  {shortTime(s.updated_at)} · {s.messages} сообщ.
                </span>
                <span className="meta">
                  <span title={rowTitle(s, p.globalModel)}>{rowModel(s, p.globalModel)}</span>
                </span>
              </span>
              <span className="row-acts">
                <span
                  className="row-act"
                  title="действия с сессией"
                  onClick={(e) => {
                    e.stopPropagation();
                    setMenu(menu === s.id ? null : s.id);
                  }}
                >
                  ⋯
                </span>
                {menu === s.id && (
                  <span className="row-menu">
                    <span
                      className="row-mi"
                      title="вернуть можно там же"
                      onClick={(e) => {
                        e.stopPropagation();
                        p.onArchiveSession(s.id);
                        setMenu(null);
                      }}
                    >
                      В архив
                    </span>
                    <span
                      className="row-mi del"
                      onClick={(e) => {
                        e.stopPropagation();
                        p.onDeleteSession(s.id);
                        setMenu(null);
                      }}
                    >
                      Удалить
                    </span>
                  </span>
                )}
              </span>
            </button>
          ))}

        {activeWs && p.sessionArchives.length > 0 && (
          <>
            <div className="side-label">Архив сессий</div>
            {p.sessionArchives.map((s) => (
              <div key={s.id} className="arch-row" title={s.path}>
                <span className="glyph">🗄</span>
                <span className="t">
                  {s.title} · {s.messages} сообщ.
                </span>
                <button onClick={() => p.onRestoreSession(s.id)}>Вернуть</button>
              </div>
            ))}
          </>
        )}

      </div>

      {/* мокап: нижняя карточка статуса «Moh Core · работает» */}
      <div className="side-foot">
        <div className="core-card" title={p.sttTitle ?? "STT"}>
          <span className={`cc-dot ${p.tauri ? "" : "warn"}`} />
          <span className="cc-body">
            <b>Moh Core</b>
            <span>{p.tauri ? "работает · ipc" : "mock · работает"}</span>
          </span>
          <span className="cc-ico" aria-hidden="true">
            📊
          </span>
        </div>
      </div>
    </aside>
  );
}
