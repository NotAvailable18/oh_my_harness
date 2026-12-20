import { useCallback, useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { Block, Subagent } from "../types";
import { toolIcon } from "./Chat";

/** статусы реестра: подпись + тон бейджа (те же, что в панели «Суб-агенты») */
const STATUS: Record<string, { label: string; tone: string }> = {
  running: { label: "выполняется", tone: "run" },
  done: { label: "готово", tone: "ok" },
  failed: { label: "ошибка", tone: "err" },
  stopped: { label: "остановлен", tone: "stop" },
};

function statusOf(s: string) {
  return STATUS[s] ?? { label: s, tone: "stop" };
}

/** Один блок таймлайна суб-агента: простые блоки на CSS-классах чата.
 *  Карандаш на user-блоке возвращает текст в композер (правка и повторная отправка). */
function SubBlock({ block, onEdit }: { block: Block; onEdit: (text: string) => void }) {
  if (block.kind === "user") {
    return (
      <div className="msg-user suba-user">
        <span className="suba-text">{block.text}</span>
        <button
          className="suba-edit"
          title="отредактировать и отправить заново"
          onClick={() => onEdit(block.text ?? "")}
        >
          ✎
        </button>
      </div>
    );
  }
  if (block.kind === "notice") {
    return <div className="warn-note">⚠ {block.text}</div>;
  }
  if (block.kind === "tool") {
    const name = (block.meta?.name as string) ?? "tool";
    const done = Boolean(block.meta?.done);
    const ok = block.meta?.ok as boolean | undefined;
    const output = (block.meta?.output as string) ?? "";
    return (
      <details className="turn think" open>
        <summary>
          <span className="ticon" data-tool={toolIcon(name)} />
          <span className="ti">{name}</span>
          <span className={`st ${done ? (ok ? "ok" : "err") : ""}`}>{done ? (ok ? "✓" : "✗") : "…"}</span>
        </summary>
        {output && (
          <div className="txt">
            <pre className="suba-pre">{output}</pre>
          </div>
        )}
      </details>
    );
  }
  // answer и прочие текстовые блоки — ответ суб-агента
  return (
    <div className="turn answer">
      <div className="turn-who">
        <span className="who-name">Суб-агент</span>
      </div>
      <pre className="suba-pre">{block.text}</pre>
    </div>
  );
}

/** Чат суб-агента как обычный: заголовок с задачей и стопом, таймлайн из
 *  backend.subagentsOpen, композер через backend.subagentsSend. Живые обновления:
 *  опрос subagentsOpen каждые 2.5 с, пока статус running, плюс перерисовка по
 *  событию `subagent` с совпадающим id. */
export default function SubAgentChat({
  backend,
  workspaceId,
  id,
  onBack,
}: {
  backend: Backend;
  workspaceId: string;
  id: string;
  onBack: () => void;
}) {
  const [info, setInfo] = useState<Subagent | null>(null);
  const [blocks, setBlocks] = useState<Block[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const feedRef = useRef<HTMLDivElement | null>(null);

  /** перечитать карточку и таймлайн суб-агента */
  const reload = useCallback(() => {
    backend
      .subagentsOpen(workspaceId, id)
      .then((r) => {
        setInfo(r.info);
        setBlocks(r.blocks.map((b, i) => ({ ...b, id: i + 1 })));
        setErr(null);
      })
      .catch((e) => setErr(String(e)));
  }, [backend, workspaceId, id]);

  useEffect(() => {
    reload();
  }, [reload]);

  // другой суб-агент — чистый лист
  useEffect(() => {
    setDraft("");
    setNote(null);
    setErr(null);
  }, [id]);

  // живые обновления: событие реестра с этим id подтягивает таймлайн
  useEffect(() => {
    const off = backend.onEvent((e) => {
      if (e.type !== "subagent" || e.id !== id) return;
      setInfo(e.info);
      reload();
    });
    return off;
  }, [backend, id, reload]);

  // пока суб-агент исполняется — опрос (событие могло прийти раньше подписки)
  const running = info?.status === "running";
  useEffect(() => {
    if (!running) return;
    const t = window.setInterval(reload, 2500);
    return () => window.clearInterval(t);
  }, [running, reload]);

  // лента всегда у конца: новые блоки видны без прокрутки
  useEffect(() => {
    const el = feedRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [blocks]);

  async function stop() {
    try {
      await backend.subagentsStop(workspaceId, id);
      reload();
    } catch (e) {
      setErr(String(e));
    }
  }

  async function send() {
    const text = draft.trim();
    if (!text || sending) return;
    setSending(true);
    try {
      const resumed = await backend.subagentsSend(workspaceId, id, text);
      setNote(resumed ? "субагент возобновлён" : "сообщение доставлено в очередь");
      setDraft("");
      reload();
    } catch (e) {
      setErr(String(e));
    } finally {
      setSending(false);
    }
  }

  const st = statusOf(info?.status ?? "");

  return (
    <section className="main suba">
      <header className="head">
        <button className="pill" onClick={onBack} title="назад к чату / панели проекта">
          ← назад
        </button>
        <div className="head-titles">
          <h1 className="suba-head-title">
            <span>{info?.name ?? id}</span>
            <span className={`sub-badge ${st.tone}`}>{st.label}</span>
          </h1>
          <span className="head-sub" title={info?.task}>
            {info?.task ?? "загрузка…"}
          </span>
        </div>
        <div className="right">
          {running && (
            <button className="pill danger" onClick={() => void stop()} title="остановить суб-агента">
              ■ стоп
            </button>
          )}
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      <div className="suba-feed" ref={feedRef}>
        {blocks.length === 0 && <div className="notes-empty">чат суб-агента пуст</div>}
        {blocks.map((b) => (
          <SubBlock key={b.id} block={b} onEdit={(text) => setDraft(text)} />
        ))}
      </div>
      {note && <div className="suba-note">{note}</div>}
      <div className="suba-compose">
        <textarea
          className="suba-input"
          value={draft}
          placeholder="сообщение суб-агенту… (Enter — отправить)"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <button className="btn" disabled={!draft.trim() || sending} onClick={() => void send()}>
          ➤
        </button>
      </div>
    </section>
  );
}