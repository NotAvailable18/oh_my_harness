// `@`-автодополнение файлов: триггер и оформление подписей для попапа композера.
// Триггер и токен вынесены отдельно от Chat, чтобы логику можно было тестировать
// без монтирования компонента.

export interface AtTail {
  /** токен после `@` (без пробелов и `@`): в `@src/ses` — `src/ses` */
  token: string;
  /** индекс символа `@` в строке — чтобы заменить `@токен` при вставке */
  start: number;
}

/**
 * Триггер `@`: только начало строки или символ после пробела / `(`.
 * Внутри слов и e-mail (`user@example.com`, `a@b`) не срабатывает —
 * перед `@` должен быть пробел, `(` или ничего.
 * Токен не содержит пробелов и `@`: в `x @a@b` вторая `@` закрывает попап.
 */
export function atTail(value: string): AtTail | null {
  const m = /(^|[\s(])@([^\s@]*)$/.exec(value);
  if (!m) return null;
  // позиция `@`: перед токеном, то есть длина строки минус токен минус сам `@`
  const start = value.length - m[2].length - 1;
  return { token: m[2], start };
}

/**
 * Метка пути для попапа: длинные пути режем по центру (`src/…/session.rs`),
 * полный путь уходит в `title` (тултип).
 */
export function midLabel(path: string, max = 42): string {
  if (path.length <= max) return path;
  const head = Math.ceil((max - 1) / 2);
  return `${path.slice(0, head)}…${path.slice(path.length - (max - 1 - head))}`;
}