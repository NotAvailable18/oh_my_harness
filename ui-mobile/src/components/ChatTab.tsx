import { useCallback, useEffect, useState } from "react";
import { invoke, onEvent } from "../lib/api";
import type { SessionMeta, Workspace } from "../lib/types";
import type { ChatTarget } from "../App";
import { Confirm, Sheet } from "./Sheet";
import ProjectsSheet from "./ProjectsSheet";
import ChatView from "./ChatView";

/** Вкладка «Чат»: выбор проекта → список сессий → открытый чат. */
export default function ChatTab({
  workspaces,
  activeWsId,
  onPickWorkspace,
  onWorkspacesChanged,
  chatTarget,
  onChatTargetConsumed,
}: {
  workspaces: Workspace[];
  activeWsId: string | null;
  onPickWorkspace: (id: string | null) => void;
  onWorkspacesChanged: () => void;
  chatTarget: ChatTarget | null;
  onChatTargetConsumed: () => void;
}) {
  const [sessions, setSessions] = useState<SessionMeta[]>([]);
  const [open, setOpen] = useState<{ wsId: string; sessionId: string | null } | null>(null);
  const [showProjects, setShowProjects] = useState(false);
  const [menuFor, setMenuFor] = useState<SessionMeta | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<SessionMeta | null>(null);
  const [error, setError] = useState<string | null>(null);

  const ws = workspaces.find((w) => w.id === activeWsId) ?? null;

  const refresh = useCallback(async () => {
    if (!activeWsId) {
      setSessions([]);
      return;
    }
    try {
      setSessions(await invoke<SessionMeta[]>("list_sessions", { workspace_id: activeWsId }));
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, [activeWsId]);

  useEffect(() => {
    refresh();
  }, [refresh]);

  // moh://lagged: события потеряны, перечитываем список сессий;
  // sessions_changed: сессия появилась (например, с десктопа) — тоже обновляем
  useEffect(() => {
    return onEvent((evt) => {
      if (evt.name === "moh://lagged" || evt.name === "sessions_changed") refresh();
    });
  }, [refresh]);

  // переход из задачи: открыть конкретную сессию
  useEffect(() => {
    if (chatTarget) {
      setOpen({ wsId: chatTarget.workspaceId, sessionId: chatTarget.sessionId });
      onChatTargetConsumed();
    }
  }, [chatTarget, onChatTargetConsumed]);

  // Лень-создание сессии: запись в базе появляется вместе с первым отправленным
  // сообщением (как на десктопе), поэтому «＋» не оставляет пустую «новую сессию»
  // в списке, если ничего не отправили.
  const newChat = () => {
    if (!ws) return;
    setOpen({ wsId: ws.id, sessionId: null });
  };

  if (open) {
    return (
      <ChatView
        workspaceId={open.wsId}
        sessionId={open.sessionId}
        onBack={() => {
          setOpen(null);
          refresh();
        }}
      />
    );
  }

  return (
    <div className="tab-page">
      <header className="page-head">
        <button className="ws-picker" onClick={() => setShowProjects(true)} disabled={workspaces.length === 0 && false}>
          <span className="ws-picker-name">{ws ? ws.name : "Проект не выбран"}</span>
          <span className="ws-picker-sub">{ws ? ws.path : "нажмите, чтобы открыть проекты"}</span>
        </button>
        <button className="icon-btn" onClick={newChat} disabled={!ws} aria-label="Новый чат">
          ＋
        </button>
      </header>

      {error && <div className="error-banner">{error}</div>}

      <div className="list scroll">
        {!ws && <div className="empty">Выберите или добавьте проект, чтобы начать чат.</div>}
        {ws && sessions.length === 0 && <div className="empty">Сессий пока нет — нажмите ＋.</div>}
        {ws &&
          sessions.map((s) => (
            <div key={s.id} className="row" onClick={() => setOpen({ wsId: ws.id, sessionId: s.id })}>
            <div className="row-main">
              <div className="row-title">{s.title || "Новый чат"}</div>
              <div className="row-sub">
                {s.messages} сообщ. · ~{s.est_tokens} ток · {fmtDate(s.updated_at)}
                {s.model ? ` · ${s.model}` : ""}
              </div>
            </div>
            <button
              className="icon-btn"
              aria-label="Действия с сессией"
              onClick={(e) => {
                e.stopPropagation();
                setMenuFor(s);
              }}
            >
              ⋯
            </button>
          </div>
        ))}
      </div>

      {showProjects && (
        <ProjectsSheet
          workspaces={workspaces}
          activeWsId={activeWsId}
          onPick={onPickWorkspace}
          onChanged={onWorkspacesChanged}
          onClose={() => setShowProjects(false)}
        />
      )}

      {menuFor && (
        <Sheet title={menuFor.title || "Новый чат"} onClose={() => setMenuFor(null)}>
          <div className="list">
            <div
              className="row"
              onClick={async () => {
                const s = menuFor;
                setMenuFor(null);
                if (!ws) return;
                try {
                  await invoke("archive_session", { workspace_id: ws.id, session_id: s.id });
                  await refresh();
                } catch (e) {
                  setError(String((e as Error).message ?? e));
                }
              }}
            >
              <div className="row-main">
                <div className="row-title">В архив</div>
              </div>
            </div>
            <div className="row" onClick={() => setConfirmDelete(menuFor)}>
              <div className="row-main">
                <div className="row-title danger-text">Удалить</div>
              </div>
            </div>
          </div>
        </Sheet>
      )}

      {confirmDelete && (
        <Confirm
          text={`Удалить сессию «${confirmDelete.title || "Новый чат"}»? Файл истории сотрётся.`}
          onNo={() => setConfirmDelete(null)}
          onYes={async () => {
            const s = confirmDelete;
            setConfirmDelete(null);
            if (!ws) return;
            try {
              await invoke("delete_session", { workspace_id: ws.id, session_id: s.id });
              await refresh();
            } catch (e) {
              setError(String((e as Error).message ?? e));
            }
          }}
        />
      )}
    </div>
  );
}

function fmtDate(iso: string): string {
  try {
    const d = new Date(iso);
    const now = new Date();
    const sameDay = d.toDateString() === now.toDateString();
    return sameDay
      ? d.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" });
  } catch {
    return "";
  }
}
