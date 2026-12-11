import { useEffect, useState } from "react";
import { onEvent } from "../lib/api";

/** Уведомление ядра: `moh://notify` {kind, title, body} — ход агента ждёт ответа /
 *  готов ответ / ошибка, секретарь, выполненные задачи. */
interface NotifyPayload {
  kind: string;
  title: string;
  body: string;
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
  const [perm, setPerm] = useState<string>(
    () => (typeof Notification !== "undefined" ? Notification.permission : "unsupported"),
  );

  useEffect(() => {
    return onEvent((evt) => {
      if (evt.name !== "moh://notify") return;
      const p = evt.payload as NotifyPayload | undefined;
      if (!p || typeof p.title !== "string") return;
      const id = nextId++;
      setToasts((t) => [...t, { ...p, id }]);
      window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 9000);
      systemNotify({ kind: p.kind ?? "info", title: p.title, body: p.body ?? "" });
    });
  }, []);

  async function askPermission() {
    if (typeof Notification === "undefined") return;
    try {
      const r = await Notification.requestPermission();
      setPerm(r);
    } catch {
      /* iOS требует жеста — если не вышло, просто оставим баннеры */
    }
  }

  if (!toasts.length && perm !== "default") return null;
  return (
    <div className="nt-stack" role="status" aria-live="polite">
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