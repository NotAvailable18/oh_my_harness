import type { Backend } from "./bridge";

/** Уведомление ядра: `moh://notify` (ход агента ждёт ответа / готов ответ /
 *  ошибка; секретарь ждёт ответа / ответил / ошибка; задача выполнена/ошибка). */
export type NotifyPayload = {
  kind: string;
  title: string;
  body: string;
};

/** Подписка на уведомления ядра; возвращает off-функцию.
 *  В mock-режиме просто не срабатывает — событий там нет. */
export function onNotify(backend: Backend | null, cb: (p: NotifyPayload) => void): () => void {
  if (!backend) return () => {};
  return backend.onNamed("moh://notify", (p) => {
    if (p && typeof p.title === "string" && typeof p.body === "string") {
      cb({ kind: p.kind ?? "info", title: p.title, body: p.body });
    }
  });
}

/** Иконка по типу уведомления (тост, мобильный баннер). */
export function notifyIcon(kind: string): string {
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