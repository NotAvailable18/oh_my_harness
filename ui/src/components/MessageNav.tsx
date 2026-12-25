import { useEffect, useRef, useState, type RefObject } from "react";

/** Запись навигатора: одно сообщение ленты (блок сессии или сообщение журнала). */
export interface NavEntry {
  /** уникальный id; по нему в ленте стоит якорь `nav-a-<id>` */
  id: string;
  /** роль для подписи: user / answer / question / assistant */
  role: string;
  /** текст сообщения — в списке показывается обрезанным сниппетом */
  text: string;
}

export const ROLE_LABEL: Record<string, string> = {
  user: "ты",
  answer: "ответ",
  question: "вопрос",
  assistant: "ассистент",
};

/** Якорь сообщения в ленте: навигатор скроллит к нему, а не к блоку целиком. */
export function navAnchorId(id: string): string {
  return `nav-a-${id}`;
}

/** Сниппет для карточки списка: одна строка, до 140 символов. */
export function snippet(text: string): string {
  const t = text.replace(/\s+/g, " ").trim();
  return t.length > 140 ? `${t.slice(0, 140)}…` : t;
}

/**
 * Навигация по сообщениям внутри сессии: рельс точек у правого края (по точке на
 * сообщение), кнопки «предыдущее/следующее» и раскрывающийся список карточек.
 * Клик по точке или карточке скроллит ленту к сообщению; активная запись
 * подсвечивается и в рельсе, и в списке. Пустой список — компонент не рисуется.
 * Во флоат-версии ассистента навигация не подключается — там лента короткая.
 */
export default function MessageNav({
  entries,
  scroller,
  onRequest,
}: {
  entries: NavEntry[];
  scroller: RefObject<HTMLDivElement | null>;
  /** якоря вне DOM (оконный рендеринг в Чате): хост расширяет окно под
   *  целевой блок и сам скроллит к якорю; без колбэка — как раньше */
  onRequest?: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState<string | null>(null);
  const activeRef = useRef<string | null>(null);

  // активная запись = последняя, чей якорь поднялся над верхом прокрутки
  useEffect(() => {
    const el = scroller.current;
    if (!el || entries.length === 0) return;
    const compute = () => {
      const top = el.getBoundingClientRect().top + 64;
      let cur: string | null = null;
      for (const e of entries) {
        const a = document.getElementById(navAnchorId(e.id));
        if (a && a.getBoundingClientRect().top <= top) cur = e.id;
      }
      if (cur !== activeRef.current) {
        activeRef.current = cur;
        setActive(cur);
      }
    };
    compute();
    el.addEventListener("scroll", compute, { passive: true });
    return () => el.removeEventListener("scroll", compute);
  }, [entries, scroller]);

  if (entries.length === 0) return null;

  function jump(id: string) {
    const anchor = document.getElementById(navAnchorId(id));
    if (anchor) {
      anchor.scrollIntoView?.({
        behavior: "smooth",
        block: "start",
      });
    } else {
      // блока нет в DOM: просим хост отрендерить его (расширить окно)
      onRequest?.(id);
    }
    activeRef.current = id;
    setActive(id);
  }

  /** шаг по ленте: без активной записи ↑ берёт последнюю, ↓ — первую */
  function step(dir: 1 | -1) {
    const i = entries.findIndex((e) => e.id === activeRef.current);
    const next =
      i < 0
        ? dir === 1
          ? 0
          : entries.length - 1
        : Math.min(entries.length - 1, Math.max(0, i + dir));
    jump(entries[next].id);
  }

  return (
    <div className="mnav">
      <div className="mnav-rail" title="навигация по сообщениям сессии">
        {entries.map((e) => (
          <button
            key={e.id}
            className={`mnav-dot${e.role === "user" ? " u" : ""}${e.id === active ? " on" : ""}`}
            title={snippet(e.text) || ROLE_LABEL[e.role] || e.role}
            aria-label={`сообщение: ${snippet(e.text) || ROLE_LABEL[e.role] || e.role}`}
            onClick={() => jump(e.id)}
          />
        ))}
      </div>
      <button
        className="mnav-toggle"
        title={open ? "закрыть список сообщений" : "список сообщений сессии"}
        onClick={() => setOpen(!open)}
      >
        ☰
      </button>
      <button className="mnav-step" title="предыдущее сообщение" onClick={() => step(-1)}>
        ↑
      </button>
      <button className="mnav-step" title="следующее сообщение" onClick={() => step(1)}>
        ↓
      </button>
      {open && (
        <div className="mnav-list">
          <div className="mnav-list-head">
            <span>Сообщения сессии</span>
            <button className="mnav-close" title="закрыть список" onClick={() => setOpen(false)}>
              ✕
            </button>
          </div>
          <div className="mnav-items">
            {entries.map((e, i) => (
              <button
                key={e.id}
                className={`mnav-item${e.id === active ? " on" : ""}`}
                onClick={() => {
                  jump(e.id);
                  setOpen(false);
                }}
              >
                <span className="mi-role">
                  {i + 1} · {ROLE_LABEL[e.role] ?? e.role}
                </span>
                <span className="mi-text">{snippet(e.text) || "—"}</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
