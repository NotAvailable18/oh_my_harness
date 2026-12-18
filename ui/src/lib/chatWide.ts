import { useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";

/** колонка чата не уже этого (px): меньше — сообщения читать неудобно */
const MIN_PX = 360;

/**
 * Ширина колонки чата, которую тянут ручкой на её краю (`.col-grip`).
 * Колонка центрирована, поэтому край сдвигается на dx — ширина растёт на 2·dx.
 * Во время перетаскивания меняем CSS-переменную `--chat-col` напрямую (без перерисовки
 * всего чата), в конце — сохраняем в localStorage под своим ключом.
 */
export function useChatWidth(key: string) {
  const [px, setPx] = useState<number | null>(() => {
    try {
      const v = Number(localStorage.getItem(key));
      return Number.isFinite(v) && v >= MIN_PX ? v : null;
    } catch {
      return null;
    }
  });
  const latest = useRef<number | null>(px);

  /** обработчик pointerdown на ручке, которая лежит прямо в колонке .main */
  function grab(e: ReactPointerEvent<HTMLElement>) {
    const host = e.currentTarget.parentElement;
    const col = host?.querySelector<HTMLElement>(".pill-box");
    if (!host || !col) return;
    e.preventDefault();
    const startX = e.clientX;
    const startW = col.getBoundingClientRect().width;
    const maxW = host.clientWidth - 24;
    document.documentElement.classList.add("resizing");
    const move = (ev: PointerEvent) => {
      const next = Math.round(Math.min(maxW, Math.max(MIN_PX, startW + 2 * (ev.clientX - startX))));
      latest.current = next;
      host.style.setProperty("--chat-col", `${next}px`);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.documentElement.classList.remove("resizing");
      if (latest.current != null) {
        setPx(latest.current);
        try {
          localStorage.setItem(key, String(latest.current));
        } catch {
          /* приватный режим: ширина живёт до перезапуска */
        }
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  return {
    /** inline-переменная ширины; пока пользователь не тянул — берётся из CSS по умолчанию */
    style: px == null ? undefined : ({ "--chat-col": `${px}px` } as CSSProperties),
    grab,
  };
}
