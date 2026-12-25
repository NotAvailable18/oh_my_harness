import { useEffect, useRef, useState } from "react";
import type { BgJob } from "../types";
import { ChevronDownIcon } from "./NavIcons";

/** Что нужно фоновым задачам: список, остановка, вывод. App собирает его
 *  из backend — компонент не зависит от Tauri и живёт на моке в тестах. */
export interface BgApi {
  list(): Promise<BgJob[]>;
  stop(id: string): Promise<boolean>;
  output(id: string, tailLines?: number): Promise<string>;
}

/** Сколько времени задача в работе: «1:23» / «1:02:03». */
export function fmtElapsed(startedAt: string, now: number): string {
  const t0 = Date.parse(startedAt);
  if (!Number.isFinite(t0)) return "";
  const s = Math.max(0, Math.floor((now - t0) / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(sec).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${m}:${ss}`;
}

export const STATE_LABEL: Record<string, string> = {
  running: "исполняется",
  done: "готово",
  failed: "ошибка",
  stopped: "остановлена",
};

/** Как выглядит источник задачи (этап 10): номер GUI-задачи или короткий id
 *  чата. Пустая строка — источник неизвестен (старые задачи или вызов без
 *  сессии). */
export function fmtSource(s: BgJob["source"] | undefined): string {
  if (s?.task_id != null) return `задача #${s.task_id}`;
  if (s?.session_id) return `чат ${s.session_id.slice(0, 4)}`;
  return "";
}

/** Полная подсказка источника для title-атрибута строки. */
export function srcTitle(s: BgJob["source"] | undefined): string {
  if (s?.task_id != null) return `GUI-задача #${s.task_id}`;
  if (s?.session_id) return `чат ${s.session_id}`;
  return "";
}

/** Живой опрос списка фоновых задач (раз в 3 секунды). Общий хук: им пользуются
 *  и кнопка с флоат-списком (только исполняющиеся), и вкладка «Процессы»
 *  правой панели (только завершившиеся). */
export function useBgJobs(bg: BgApi | null) {
  const [jobs, setJobs] = useState<BgJob[]>([]);
  const [now, setNow] = useState(() => Date.now());
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    if (!bg) return;
    let alive = true;
    const tick = async () => {
      try {
        const list = await bg.list();
        if (!alive) return;
        setJobs(list);
        setNow(Date.now());
        setErr(null);
      } catch (e) {
        if (alive) setErr(String(e));
      }
    };
    void tick();
    const t = setInterval(() => void tick(), 3000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [bg]);
  /** остановка с Immediate-обновлением: не ждём следующего тика опроса */
  const stop = (id: string) => {
    if (!bg) return;
    void bg
      .stop(id)
      .then(() => setJobs((prev) => prev.map((x) => (x.id === id ? { ...x, status: "stopped" as const } : x))))
      .catch((e) => setErr(String(e)));
  };
  return { jobs, now, stop, err };
}

/** Одна кнопка «Фон»: раскрывает флоат-список Исполняющихся задач.
 *  Если что-то работает — кнопка подсвечена и несёт счётчик.
 *  Завершившиеся (done/failed/stopped) здесь спрятаны — их показывает
 *  вкладка «Процессы» правой панели. Пустой список не рисуется;
 *  опрос — раз в 3 секунды; клик мимо списка закрывает его. */
export default function BgJobs({ bg }: { bg: BgApi | null }) {
  const { jobs, now, stop, err } = useBgJobs(bg);
  const [open, setOpen] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [log, setLog] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  /** открытый чип виден тикам опроса без переподписки эффекта */
  const openRef = useRef<string | null>(null);
  openRef.current = openId;

  // лог открытой задачи обновляется тем же ритмом опроса
  useEffect(() => {
    if (!bg || !openId) {
      setLog(null);
      return;
    }
    let alive = true;
    const pull = async () => {
      const id = openRef.current;
      if (!id) return;
      try {
        const t = await bg.output(id, 300);
        if (alive && openRef.current === id) setLog(t);
      } catch {
        /* лог не обязательно доступен — молчим */
      }
    };
    void pull();
    const t = setInterval(() => void pull(), 3000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [bg, openId]);

  // клик мимо кнопки и списка закрывает флоат-список
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!wrapRef.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  if (!bg) return null;
  const running = jobs.filter((j) => j.status === "running");

  return (
    <div className="bgwrap" ref={wrapRef}>
      {/* общая с остальными кнопками шапки пилюля (.pill); стрелка после
          слова, как везде; открытое состояние разворачивает её */}
      <button
        className={`pill bgbtn${running.length > 0 ? " active" : ""}${open ? " open" : ""}`}
        title={err ?? "Фоновые задачи: раскрывает список исполняющихся"}
        onClick={() => setOpen((v) => !v)}
      >
        Фон
        <span className="chev" aria-hidden="true">
          <ChevronDownIcon />
        </span>
        {running.length > 0 && <span className="bgbtn-count">{running.length}</span>}
      </button>
      {open && (
        <div className="bgpop">
          <div className="bgpop-head">исполняющиеся задачи</div>
          {running.length === 0 && (
            <div className="bgpop-empty">
              Ничего не исполняется. Завершившиеся — во вкладке «Процессы».
            </div>
          )}
          {running.map((j) => (
            <div className={`bgpop-row${openId === j.id ? " open" : ""}`} key={j.id}>
              <button
                className="bgpop-main"
                title={`${j.command}${srcTitle(j.source) ? `\nисточник: ${srcTitle(j.source)}` : ""}\nлог: ${j.log_path}`}
                onClick={() => setOpenId(openId === j.id ? null : j.id)}
              >
                <span className="bgdot" aria-hidden="true" />
                <span className="bgcmd">{j.command}</span>
                {fmtSource(j.source) && <span className="bgsrc">{fmtSource(j.source)}</span>}
                <span className="bgestate">{fmtElapsed(j.started_at, now)}</span>
              </button>
              <button className="bgchip-stop" title="остановить задачу" onClick={() => stop(j.id)}>
                ✕
              </button>
              {openId === j.id && <pre className="bglog">{log ?? "загрузка…"}</pre>}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
