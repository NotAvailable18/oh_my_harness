// Общий попап-список композера: слэш-команды `/` и `@`-автодополнение файлов
// используют один и тот же механизм (role=listbox, стрелки/Enter/Tab/Esc —
// в родительском компоненте, мы только рендерим и ловим hover/mousedown).
// `mousedown` с preventDefault не даёт textarea потерять фокус до клика.
import type { ReactNode } from "react";

export interface PopupItem {
  key: string;
  /** подпись слева (для путей может быть урезана midLabel) */
  label: string;
  /** описание по центру */
  detail?: string;
  /** бейдж справа: «скил» / «команда» */
  badge?: string;
  /** тултип: полный путь для длинных подписей */
  title?: string;
}

export function CompletionPopup({
  items,
  idx,
  ariaLabel,
  onHover,
  onPick,
  empty,
}: {
  items: PopupItem[];
  idx: number;
  ariaLabel: string;
  onHover: (i: number) => void;
  onPick: (i: number) => void;
  /** состояние «пусто» (индекс строится / ничего не найдено) */
  empty?: ReactNode;
}) {
  return (
    <div className="slash-menu" role="listbox" aria-label={ariaLabel}>
      {items.length === 0 && empty}
      {items.slice(0, 9).map((it, i) => (
        <button
          key={it.key}
          type="button"
          role="option"
          aria-selected={i === idx}
          className={i === idx ? "on" : ""}
          title={it.title}
          onMouseEnter={() => onHover(i)}
          onMouseDown={(e) => {
            e.preventDefault();
            onPick(i);
          }}
        >
          <b>{it.label}</b>
          {it.detail !== undefined && <span>{it.detail}</span>}
          {it.badge !== undefined && <i>{it.badge}</i>}
        </button>
      ))}
    </div>
  );
}