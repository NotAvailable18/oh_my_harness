import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "../lib/api";
import type { Subagent, SubagentLine } from "../lib/types";
import { Sheet } from "./Sheet";

const STATE_LABEL: Record<string, string> = {
  running: "выполняется",
  done: "готово",
  failed: "ошибка",
  stopped: "остановлен",
};

function short(s: string, n: number): string {
  return s.length > n ? `${s.slice(0, n)}…` : s;
}

/**
 * Шторка «Суб-агенты» проекта: карточки (статус, раунды, токены, итог),
 * тап по карточке — чат делегата, ■ — остановка исполняющегося.
 * Опрос — раз в 4 секунды, пока шторка открыта.
 */
export default function SubAgentsSheet({
  workspaceId,
  onClose,
}: {
  workspaceId: string;
  onClose: () => void;
}) {
  const [items, setItems] = useState<Subagent[] | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const [lines, setLines] = useState<SubagentLine[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // открытый id держим в ref: гонка «успел ли ещё быть открытым» после await
  const openRef = useRef<string | null>(null);
  openRef.current = openId;

  const refresh = useCallback(async () => {
    try {
      setItems(await invoke<Subagent[]>("subagents_list", { workspace_id: workspaceId }));
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, [workspaceId]);

  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), 4000);
    return () => clearInterval(t);
  }, [refresh]);

  const openChat = async (id: string) => {
    if (openId === id) {
      setOpenId(null);
      return;
    }
    setOpenId(id);
    setLines(null);
    try {
      const r = await invoke<{ id: string; lines: SubagentLine[] }>("subagents_chat", {
        workspace_id: workspaceId,
        id,
        tail: 60,
      });
      if (openRef.current === id) setLines(r.lines);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  const stop = async (id: string) => {
    try {
      await invoke<boolean>("subagents_stop", { workspace_id: workspaceId, id });
      await refresh();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  return (
    <Sheet title="Суб-агенты" onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      {!items && <div className="empty">Загрузка…</div>}
      {items && items.length === 0 && (
        <div className="empty">
          Суб-агентов нет. Включи «Командную работу» в чате — модель сама делегирует задачи.
        </div>
      )}
      <div className="list">
        {(items ?? []).map((s) => (
          <div key={s.id} className="sub-card">
            <div className={`row selectable ${openId === s.id ? "active" : ""}`} onClick={() => void openChat(s.id)}>
              <div className="row-main">
                <div className="row-title">
                  <span className={`sdot ${s.status}`} aria-hidden="true" />
                  {s.name}
                </div>
                <div className="row-sub">{short(s.task, 140)}</div>
                <div className="row-sub">
                  {STATE_LABEL[s.status] ?? s.status} · ↻ {s.rounds} · ▣{" "}
                  {s.prompt_tokens + s.completion_tokens} ток
                </div>
                {s.status === "done" && s.result && <div className="row-sub result">{short(s.result, 160)}</div>}
                {s.error && <div className="row-sub error-text">{short(s.error, 160)}</div>}
              </div>
              {s.status === "running" && (
                <div className="row-actions">
                  <button
                    className="icon-btn"
                    aria-label="Остановить суб-агента"
                    onClick={(e) => {
                      e.stopPropagation();
                      void stop(s.id);
                    }}
                  >
                    ■
                  </button>
                </div>
              )}
            </div>
            {openId === s.id && (
              <div className="sub-chat">
                {!lines && <div className="empty">Загрузка чата…</div>}
                {(lines ?? []).map((l, i) => (
                  <div key={i} className={`sub-line ${l.kind}`}>
                    {l.kind === "toolcall" && (
                      <span className={l.ok === false ? "err" : "ok"}>
                        🔧 {l.name} {l.ok === false ? "✗" : "✓"}
                      </span>
                    )}
                    {l.kind === "tool" && <span className="tool-out">└ {short(l.text, 400)}</span>}
                    {l.kind === "head" && <span className="head">{l.text}</span>}
                    {(l.kind === "user" || l.kind === "assistant") && <span>{l.text}</span>}
                  </div>
                ))}
              </div>
            )}
          </div>
        ))}
      </div>
    </Sheet>
  );
}
