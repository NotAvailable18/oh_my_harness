import { useEffect, useRef, useState } from "react";
import type { Block, GuiSettings, Profile, Workspace } from "../types";
import { fmtBytes, fmtMs, oneLine } from "../lib/format";

interface Props {
  blocks: Block[];
  running: boolean;
  settings: GuiSettings | null;
  error: string | null;
  workspaceName: string | null;
  sessionTitle: string | null;
  panelOpen: boolean;
  workspaces: Workspace[];
  activeWorkspaceId: string | null;
  profiles: Profile[];
  profileId: string | null;
  /** профиль меняется только до первого сообщения чата */
  profileLocked: boolean;
  onSend: (text: string) => void;
  onOpenSettings: () => void;
  onTogglePanel: () => void;
  onReasoningMode: (mode: string | null) => void;
  onToggleShowReasoning: () => void;
  onPickWorkspace: (id: string | null) => void;
  onPickProfile: (id: string) => void;
}

const HINTS = [
  "Объясни разницу между mutex и rwlock в Rust",
  "Напиши обработчик ошибок для async fn",
  "Найди в README места, где нужна проверка",
];

export default function Chat(p: Props) {
  const [draft, setDraft] = useState("");
  const [picker, setPicker] = useState(false);
  const [profilePicker, setProfilePicker] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [p.blocks]);

  useEffect(() => {
    if (!picker && !profilePicker) return;
    const close = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (!t.closest?.(".pickwrap")) setPicker(false);
      if (!t.closest?.(".pickwrap.profile")) setProfilePicker(false);
    };
    const t = setTimeout(() => document.addEventListener("click", close), 0);
    return () => {
      clearTimeout(t);
      document.removeEventListener("click", close);
    };
  }, [picker, profilePicker]);

  function send() {
    const text = draft.trim();
    if (!text || p.running) return;
    setDraft("");
    p.onSend(text);
  }

  const mode = p.settings?.reasoning_mode ?? "auto";

  return (
    <section className="main">
      <header className="head" data-tauri-drag-region>
        <h1>{p.sessionTitle ?? "Новый чат"}</h1>
        <div className="right">
          <div className="pickwrap">
            <button className="pill" onClick={() => setPicker((v) => !v)}>
              {p.workspaceName ?? "Без проекта"} ⌄
            </button>
            {picker && (
              <div className="menu">
                <button
                  className={p.activeWorkspaceId === null ? "on" : ""}
                  onClick={() => {
                    setPicker(false);
                    p.onPickWorkspace(null);
                  }}
                >
                  Без проекта
                </button>
                {p.workspaces.map((w) => (
                  <button
                    key={w.id}
                    className={w.id === p.activeWorkspaceId ? "on" : ""}
                    onClick={() => {
                      setPicker(false);
                      p.onPickWorkspace(w.id);
                    }}
                  >
                    <span className="gi">{w.icon ?? "⧉"}</span>
                    {w.name}
                  </button>
                ))}
              </div>
            )}
          </div>
          <div className="pickwrap profile">
            <button
              className="pill"
              disabled={p.profileLocked}
              title={
                p.profileLocked
                  ? "Профиль зафиксирован: менять можно только до первого сообщения"
                  : "Профиль: системный промпт и доступные инструменты"
              }
              onClick={() => setProfilePicker((v) => !v)}
            >
              ⛁ {p.profiles.find((f) => f.id === p.profileId)?.name ?? "профиль"} ⌄
            </button>
            {profilePicker && !p.profileLocked && (
              <div className="menu">
                {p.profiles.map((f) => (
                  <button
                    key={f.id}
                    className={f.id === p.profileId ? "on" : ""}
                    onClick={() => {
                      setProfilePicker(false);
                      p.onPickProfile(f.id);
                    }}
                  >
                    <b>{f.name}</b>
                    <span className="sub">{f.description}</span>
                    <span className="ptl">{f.tools.length ? f.tools.join(" · ") : "все инструменты"}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
          <button
            className={`pill ${p.settings?.show_reasoning ? "on" : ""}`}
            title="Показывать блок раздумий"
            onClick={p.onToggleShowReasoning}
          >
            раздумья
          </button>
          <button className={`pill ${p.panelOpen ? "on" : ""}`} onClick={p.onTogglePanel}>
            ⧈ панель
          </button>
        </div>
      </header>

      {p.blocks.length === 0 ? (
        <div className="blank">
          <h2>О чём поговорим?</h2>
          <p>Открытый чат с проектом. Выбери проект и профиль слева/вверху — профиль задаёт системный промпт и инструменты, потом его не сменить.</p>
          <div className="hints">
            {HINTS.map((h) => (
              <button key={h} className="hint" onClick={() => setDraft(h)}>
                {h}
              </button>
            ))}
          </div>
        </div>
      ) : (
        <div className="tl" ref={scroller}>
          {p.blocks.map((b) => (
            <BlockView key={b.id} block={b} running={p.running} showReasoning={p.settings?.show_reasoning ?? true} />
          ))}
          {p.error && <div className="warn-note">⚠ {p.error}</div>}
        </div>
      )}

      <footer className="composer">
        <div className="pill-box">
          <textarea
            value={draft}
            placeholder="Написать сообщение… — Enter"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }}
          />
          <div className="row2">
            <div className="seg" role="group" aria-label="режим раздумий">
              {(["off", "auto", "on"] as const).map((m) => (
                <button
                  key={m}
                  className={mode === m ? "on" : ""}
                  onClick={() => p.onReasoningMode(m === "auto" ? null : m)}
                >
                  {m === "off" ? "без мыслей" : m === "auto" ? "авто" : "раздумья"}
                </button>
              ))}
            </div>
            <button className="pill" onClick={p.onOpenSettings}>
              {modelLabel(p.settings)} ⌄
            </button>
            <button className="send" onClick={send} disabled={p.running || !draft.trim()}>
              ↑
            </button>
          </div>
        </div>
      </footer>
    </section>
  );
}

function modelLabel(s: GuiSettings | null): string {
  if (!s) return "модель";
  const id = s.selected_model ?? s.providers.find((x) => x.id === s.active_provider)?.selected_model;
  if (!id) return "модель";
  return id.length > 18 ? `${id.slice(0, 16)}…` : id;
}

function BlockView({ block, running, showReasoning }: { block: Block; running: boolean; showReasoning: boolean }) {
  if (block.kind === "round") {
    return <div className="round-tag">раунд {(block.meta?.round as number) ?? "?"}</div>;
  }
  if (block.kind === "user") {
    return <div className="msg-user">{block.text}</div>;
  }
  if (block.kind === "notice") {
    return <div className="warn-note">⚠ {block.text}</div>;
  }
  if (block.kind === "reasoning") {
    const closed = Boolean(block.meta?.closed);
    const chars = (block.meta?.chars as number) ?? (block.text?.length ?? 0);
    const ms = block.meta?.ms as number | undefined;
    if (!showReasoning && closed) return null;
    return (
      <details className="turn think" open={!closed || running}>
        <summary>
          Думал… {chars} симв.{ms ? ` · ${fmtMs(ms)}` : ""}
        </summary>
        <div className="txt">{block.text}</div>
      </details>
    );
  }
  if (block.kind === "tool") {
    const name = (block.meta?.name as string) ?? "tool";
    const args = (block.meta?.arguments as string) ?? "";
    const done = Boolean(block.meta?.done);
    const ok = block.meta?.ok as boolean | undefined;
    const ms = block.meta?.ms as number | undefined;
    const output = (block.meta?.output as string) ?? "";
    return (
      <div className="tcard">
        <div className="r">
          <span className={`chip ${done ? (ok ? "ok" : "err") : ""}`}>{done ? (ok ? "✓" : "✗") : "…"}</span>
          <b style={{ fontFamily: "var(--mono)" }}>{name}</b>
          {done && ms !== undefined && <span style={{ color: "var(--text-3)" }}>{fmtMs(ms)}</span>}
          {done && output && <span style={{ color: "var(--text-3)" }}>{fmtBytes(output.length)}</span>}
        </div>
        {args && <div style={{ color: "var(--text-3)", font: "11px var(--mono)" }}>{oneLine(args)}</div>}
        {output && (
          <details className="toutput" open>
            <summary>вывод · {fmtBytes(output.length)}</summary>
            <pre>{output}</pre>
          </details>
        )}
      </div>
    );
  }
  return <div className="turn answer">{block.text}</div>;
}
