import type { Backend } from "./bridge";

/** Уведомление ядра: `moh://notify` (ход агента ждёт ответа / готов ответ /
 *  ошибка; секретарь ждёт ответа / ответил / ошибка; задача выполнена/ошибка). */
/** Вопрос `ask_user` в контексте уведомления: Флоат отвечает прямо у себя. */
export type NotifyQuestion = {
  id: string;
  question: string;
  options?: string[];
  multi?: boolean;
};

export type NotifyPayload = {
  kind: string;
  title: string;
  body: string;
  /** у вопроса: проект и сессия-отправитель */
  ws?: string;
  sid?: string;
  /** у вопроса: сами вопросы — Флоат рендерит карточку с ответом */
  ask?: NotifyQuestion[];
};

/** Подписка на уведомления ядра; возвращает off-функцию.
 *  В mock-режиме просто не срабатывает — событий там нет. */
export function onNotify(backend: Backend | null, cb: (p: NotifyPayload) => void): () => void {
  if (!backend) return () => {};
  return backend.onNamed("moh://notify", (p) => {
    // payload целиком: у вопроса там ещё ws/sid/ask — карточка отвечает прямо у клиента
    if (p && typeof p.title === "string" && typeof p.body === "string") {
      cb(p as NotifyPayload);
    }
  });
}

/** Иконка по типу уведомления (тост, мобильный баннер). */
export function notifyIcon(kind: string): string {
  switch (kind) {
    case "question":
      return "❓";
    case "approval":
      return "🛡";
    case "answer":
      return "✅";
    case "error":
      return "⚠️";
    default:
      return "🔔";
  }
}