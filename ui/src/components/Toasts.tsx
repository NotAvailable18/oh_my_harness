import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import { notifyIcon, onNotify, type NotifyPayload } from "../lib/notify";

let nextToastId = 1;
type Toast = NotifyPayload & { id: number };

/** Стек тостов правого верхнего угла: «агент ждёт ответа», «ответ готов»,
 *  «задача выполнена»… Ядро шлёт `moh://notify` и когда окно активно — здесь
 *  карточка видна сразу; системный тост Windows добавляется отдельно, только
 *  когда окно свёрнуто. Клик по тосту убирает его, иначе — автоскрытие. */
export default function Toasts({ backend }: { backend: Backend | null }) {
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    return onNotify(backend, (p) => {
      const id = nextToastId++;
      setToasts((t) => [...t, { ...p, id }]);
      window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 9000);
    });
  }, [backend]);

  if (!toasts.length) return null;
  return (
    <div className="toast-stack" role="status" aria-live="polite">
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`toast toast-${t.kind}`}
          title="убрать"
          onClick={() => setToasts((cur) => cur.filter((x) => x.id !== t.id))}
        >
          <span className="toast-icon" aria-hidden>
            {notifyIcon(t.kind)}
          </span>
          <div className="toast-text">
            <div className="toast-title">{t.title}</div>
            <div className="toast-body">{t.body}</div>
          </div>
        </div>
      ))}
    </div>
  );
}