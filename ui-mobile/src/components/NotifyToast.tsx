import { useEffect, useState } from "react";
import { invoke, onEvent } from "../lib/api";

/** Вопрос `ask_user` в контексте уведомления: отвечаем прямо с телефона. */
interface NotifyQuestion {
  id: string;
  question: string;
  options?: string[];
  multi?: boolean;
}

/** Уведомление ядра: `moh://notify` {kind, title, body, ws?, ask?} — ход агента
 *  ждёт ответа / готов ответ / ошибка, секретарь, выполненные задачи. */
interface NotifyPayload {
  kind: string;
  title: string;
  body: string;
  ws?: string;
  ask?: NotifyQuestion[];
}

interface Toast extends NotifyPayload {
  id: number;
}

let nextId = 1;

function icon(kind: string): string {
  switch (kind) {
    case "question":
      return "❓";
    case "answer":
      return "✅";
    case "error":
      return "⚠️";
    default:
      return "🔔";
  }
}

/** Системное уведомление браузера (когда вкладка свёрнута/фон) — по той же
 *  поддержке Notification API, что и у любого веб-сайта. */
function systemNotify(p: NotifyPayload) {
  if (typeof Notification === "undefined" || Notification.permission !== "granted") return;
  try {
    new Notification(p.title, { body: p.body, tag: `moh-${p.kind}` });
  } catch {
    /* некоторые мобильные браузеры не дают конструктор — не критично */
  }
}

/**
 * Тосты уведомлений для мобильного сайта: баннер сверху + системное уведомление,
 * если пользователь дал разрешение. Разрешение запрашиваем по кнопке (браузеры
 * требуют жеста пользователя), иначе — просто баннер в приложении.
 */
export default function NotifyToast() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  /** вопрос сессии: карточка с ответом прямо на телефоне */
  const [ask, setAsk] = useState<{ ws?: string; items: NotifyQuestion[] } | null>(null);
  const [askAnswers, setAskAnswers] = useState<Record<string, string>>({});
  const [perm, setPerm] = useState<string>(
    () => (typeof Notification !== "undefined" ? Notification.permission : "unsupported"),
  );

  useEffect(() => {
    const offNotify = onEvent((evt) => {
      if (evt.name !== "moh://notify") return;
      const p = evt.payload as NotifyPayload | undefined;
      if (!p || typeof p.title !== "string") return;
      // вопрос с сессии — карточка с ответом вместо короткого тоста
      if (p.kind === "question" && p.ask?.length) {
        setAsk({ ws: p.ws, items: p.ask });
      } else {
        const id = nextId++;
        setToasts((t) => [...t, { ...p, id }]);
        window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 9000);
      }
      systemNotify({ kind: p.kind ?? "info", title: p.title, body: p.body ?? "" });
    });
    // вопрос закрыли на другом клиенте (чат/десктоп) — карточку гасим и здесь
    const offAnswered = onEvent((evt) => {
      if (evt.name !== "moh://event") return;
      const p = evt.payload as { type?: string; qid?: string } | undefined;
      if (p?.type !== "question_answered") return;
      setAsk((a) => (a && a.items.some((it) => it.id === p.qid) ? null : a));
    });
    return () => {
      offNotify();
      offAnswered();
    };
  }, []);

  /** ответ на вопрос сессии: закрыли — убрали из карточки */
  async function answer(it: NotifyQuestion, text: string) {
    if (!text.trim()) return;
    try {
      await invoke("answer_question", { id: it.id, answer: text.trim() });
    } catch {
      return; // вопрос уже закрыт или ход остановлен
    }
    setAsk((a) => {
      if (!a) return a;
      const items = a.items.filter((x) => x.id !== it.id);
      return items.length ? { ...a, items } : null;
    });
  }

  async function askPermission() {
    if (typeof Notification === "undefined") return;
    try {
      const r = await Notification.requestPermission();
      setPerm(r);
    } catch {
      /* iOS требует жеста — если не вышло, просто оставим баннеры */
    }
  }

  if (!toasts.length && !ask && perm !== "default") return null;
  return (
    <div className="nt-stack" role="status" aria-live="polite">
      {ask && (
        <div className="nt-ask">
          <div className="nt-ask-head">
            <span>❓ {ask.ws ? `проект «${ask.ws}» ждёт ответа` : "агент ждёт ответа"}</span>
            <button title="скрыть" onClick={() => setAsk(null)}>
              ×
            </button>
          </div>
          {ask.items.map((it) => (
            <div key={it.id} className="nt-ask-item">
              <div className="nt-ask-q">{it.question}</div>
              {!!it.options?.length && (
                <div className="nt-ask-opts">
                  {it.options.map((o) => (
                    <button key={o} onClick={() => void answer(it, o)}>
                      {o}
                    </button>
                  ))}
                </div>
              )}
              <div className="nt-ask-row">
                <input
                  value={askAnswers[it.id] ?? ""}
                  placeholder={it.multi ? "несколько — через запятую" : "свой ответ…"}
                  onChange={(e) => setAskAnswers((m) => ({ ...m, [it.id]: e.target.value }))}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void answer(it, askAnswers[it.id] ?? "");
                  }}
                />
                <button onClick={() => void answer(it, askAnswers[it.id] ?? "")}>↑</button>
              </div>
            </div>
          ))}
        </div>
      )}
      {perm === "default" && !toasts.length && (
        <button className="nt-perm" onClick={() => void askPermission()}>
          🔔 Включить системные уведомления
        </button>
      )}
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`nt-toast nt-${t.kind}`}
          onClick={() => setToasts((cur) => cur.filter((x) => x.id !== t.id))}
        >
          <span className="nt-icon" aria-hidden>
            {icon(t.kind)}
          </span>
          <div className="nt-text">
            <div className="nt-title">{t.title}</div>
            <div className="nt-body">{t.body}</div>
          </div>
        </div>
      ))}
    </div>
  );
}