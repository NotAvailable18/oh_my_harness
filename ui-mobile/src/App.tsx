import { useCallback, useEffect, useState } from "react";
import { connectEvents, invoke, onUnauthorized } from "./lib/api";
import { getToken } from "./lib/auth";
import type { Workspace } from "./lib/types";
import ChatTab from "./components/ChatTab";
import AssistantTab from "./components/AssistantTab";
import TasksTab from "./components/TasksTab";
import NotesTab from "./components/NotesTab";
import SettingsTab from "./components/SettingsTab";
import NotifyToast from "./components/NotifyToast";
import PairScreen from "./components/PairScreen";

export type Tab = "chat" | "assistant" | "tasks" | "notes" | "settings";

/** Куда перейти после «Открыть чат» из задачи. */
export interface ChatTarget {
  workspaceId: string;
  sessionId: string;
}

/** Корень: без токена показываем сопряжение; при 401 или отзыве (4401) возвращаемся на него. */
export default function App() {
  const [paired, setPaired] = useState(() => getToken() !== null);

  useEffect(() => onUnauthorized(() => setPaired(false)), []);

  if (!paired) {
    return (
      <PairScreen
        onPaired={() => {
          setPaired(true);
          connectEvents();
        }}
      />
    );
  }
  return <PairedApp onUnpaired={() => setPaired(false)} />;
}

function PairedApp({ onUnpaired }: { onUnpaired: () => void }) {
  const [tab, setTab] = useState<Tab>("chat");
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [activeWsId, setActiveWsId] = useState<string | null>(
    () => localStorage.getItem("mohm.ws") || null,
  );
  const [chatTarget, setChatTarget] = useState<ChatTarget | null>(null);

  const refreshWorkspaces = useCallback(async () => {
    try {
      const list = await invoke<Workspace[]>("list_workspaces");
      setWorkspaces(list);
      setActiveWsId((cur) => {
        if (cur && list.some((w) => w.id === cur)) return cur;
        const first = list[0]?.id ?? null;
        if (first) localStorage.setItem("mohm.ws", first);
        return first;
      });
    } catch (e) {
      console.error("list_workspaces", e);
    }
  }, []);

  useEffect(() => {
    refreshWorkspaces();
  }, [refreshWorkspaces]);

  const pickWorkspace = useCallback((id: string | null) => {
    setActiveWsId(id);
    if (id) localStorage.setItem("mohm.ws", id);
    else localStorage.removeItem("mohm.ws");
  }, []);

  /** Перейти в чат конкретной сессии (из задачи или уведомления). */
  const openChat = useCallback(
    async (workspacePath: string | null, sessionId: string) => {
      let wsId = activeWsId;
      if (workspacePath) {
        // задача может ссылаться на проект, которого ещё нет в реестре — регистрируем
        const known = workspaces.find((w) => w.path === workspacePath);
        if (known) {
          wsId = known.id;
        } else {
          try {
            const ws = await invoke<Workspace>("add_workspace", { path: workspacePath });
            await refreshWorkspaces();
            wsId = ws.id;
          } catch (e) {
            console.error("add_workspace", e);
          }
        }
      }
      if (!wsId) return;
      pickWorkspace(wsId);
      setChatTarget({ workspaceId: wsId, sessionId });
      setTab("chat");
    },
    [activeWsId, workspaces, refreshWorkspaces, pickWorkspace],
  );

  return (
    <div className="app">
      {/* уведомления ядра поверх всего: «ждёт ответа» / «ответ готов» */}
      <NotifyToast />
      <main className="app-main">
        {tab === "chat" && (
          <ChatTab
            workspaces={workspaces}
            activeWsId={activeWsId}
            onPickWorkspace={pickWorkspace}
            onWorkspacesChanged={refreshWorkspaces}
            chatTarget={chatTarget}
            onChatTargetConsumed={() => setChatTarget(null)}
          />
        )}
        {tab === "assistant" && <AssistantTab />}
        {tab === "tasks" && <TasksTab workspaces={workspaces} onOpenChat={openChat} />}
        {tab === "notes" && <NotesTab />}
        {tab === "settings" && <SettingsTab onForgotten={onUnpaired} />}
      </main>
      <nav className="tabbar" aria-label="Разделы">
        {(
          [
            ["chat", "💬", "Чат"],
            ["assistant", "🎧", "Ассистент"],
            ["tasks", "🗂", "Задачи"],
            ["notes", "📝", "Заметки"],
            ["settings", "⚙️", "Настройки"],
          ] as [Tab, string, string][]
        ).map(([id, icon, label]) => (
          <button
            key={id}
            className={`tab ${tab === id ? "active" : ""}`}
            onClick={() => setTab(id)}
          >
            <span className="tab-icon">{icon}</span>
            <span className="tab-label">{label}</span>
          </button>
        ))}
      </nav>
    </div>
  );
}
