import { useEffect, useRef, useState } from "react";
import type { Block, GuiSettings } from "../types";
import { fmtBytes, fmtMs, oneLine } from "../lib/format";

interface Props {
  blocks: Block[];
  running: boolean;
  settings: GuiSettings | null;
  error: string | null;
  onSend: (text: string) => void;
  onOpenSettings: () => void;
  sessionTitle: string | null;
}

export default function Chat(p: Props) {
  const [draft, setDraft] = useState("");
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [p.blocks]);

  function send() {
    const text = draft.trim();
    if (!text || p.running) return;
    setDraft("");
    p.onSend(text);
  }

  return (
    <section className="pane chat">
      <header className="chat-head">
        <strong>{p.sessionTitle ?? "Новая сессия"}</strong>
        <span className="chip">{p.settings?.model_label ?? modelLabel(p.settings)}</span>
        <span className={`chip ${p.settings?.show_reasoning ? "on" : ""}`}>раздумья</span>
        <div className="spacer" />
        <button className="btn" onClick={p.onOpenSettings}>
          ⚙ Настройки
        </button>
      </header>

      <div className="messages" ref={scroller}>
        {p.blocks.length === 0 && (
          <div className="empty">
            О чём поговорим? Сессия начнётся с первого сообщения — раздумья, вызовы инструментов и
            ответы появятся здесь таймлайном.
          </div>
        )}
        {p.blocks.map((b) => (
          <BlockView key={b.id} block={b} running={p.running} />
        ))}
        {p.error && <div className="notice">⚠ {p.error}</div>}
      </div>

      <footer className="composer">
        <textarea
          value={draft}
          placeholder="Сообщение агенту… (Enter — отправить, Shift+Enter — перенос)"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
        />
        <button className="send" onClick={send} disabled={p.running || !draft.trim()}>
          {p.running ? "…" : "➤"}
        </button>
      </footer>
    </section>
  );
}

function modelLabel(s: GuiSettings | null): string {
  if (!s) return "модель не выбрана";
  const p = s.providers.find((x) => x.id === s.active_provider);
  return s.selected_model ?? p?.selected_model ?? p?.models[0]?.id ?? "модель не выбрана";
}

function BlockView({ block, running }: { block: Block; running: boolean }) {
  if (block.kind === "round") {
    return <div className="notice" style={{ opacity: 0.6 }}>── раунд {(block.meta?.round as number) ?? "?"} ──</div>;
  }
  if (block.kind === "user") {
    return (
      <div className="msg user">
        <div className="who">вы</div>
        <pre>{block.text}</pre>
      </div>
    );
  }
  if (block.kind === "notice") {
    return <div className="notice">⚠ {block.text}</div>;
  }
  if (block.kind === "reasoning") {
    const closed = Boolean(block.meta?.closed);
    const chars = (block.meta?.chars as number) ?? (block.text?.length ?? 0);
    const ms = block.meta?.ms as number | undefined;
    return (
      <details className="msg reasoning" open={!closed || running}>
        <summary>
          раздумье · {chars} симв.{ms ? ` · ≈${fmtMs(ms)}` : ""}
        </summary>
        <div className="body">{block.text}</div>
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
      <div className="msg tool">
        <div className="head">
          <span className={`badge ${done ? (ok ? "ok" : "err") : ""}`}>
            {done ? (ok ? "✓" : "✗") : "…"}
          </span>
          <strong>{name}</strong>
          {done && ms !== undefined && <span style={{ color: "var(--text-2)" }}>{fmtMs(ms)}</span>}
          {done && output && <span style={{ color: "var(--text-2)" }}>{fmtBytes(output.length)}</span>}
        </div>
        {args && <div className="args">{oneLine(args)}</div>}
        {output && <pre>{output.slice(0, 1200)}</pre>}
      </div>
    );
  }
  return (
    <div className="msg">
      <div className="who">агент</div>
      <pre>{block.text}</pre>
    </div>
  );
}
