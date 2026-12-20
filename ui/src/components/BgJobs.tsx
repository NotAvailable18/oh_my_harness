import { useEffect, useRef, useState } from "react";
import type { BgJob } from "../types";

/** Что нужно полоске фоновых задач: список, остановка, вывод. App собирает его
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

const STATE_LABEL: Record<string, string> = {
  running: "исполняется",
  done: "готово",
  failed: "ошибка",
  stopped: "остановлена",
};

/** Чип одной фоновой задачи: точка статуса + команда + время/состояние.
 *  Клик по чипу — лог ниже; ✕ — остановка (только у исполняющейся). */
export function BgChip({
  job,
  now,
  open,
  onToggle,
  onStop,
}: {
  job: BgJob;
  now: number;
  open: boolean;
  onToggle: () => void;
  onStop: () => void;
}) {
  const state =
    job.status === "running"
      ? fmtElapsed(job.started_at, now)
      : `${STATE_LABEL[job.status] ?? job.status}${job.exit_code != null ? ` (${job.exit_code})` : ""}`;
  return (
    <span className={`bgchip ${job.status}${open ? " open" : ""}`} title={`${job.command}\nлог: ${job.log_path}`}>
      <button className="bgchip-main" onClick={onToggle}>
        <span className="bgdot" aria-hidden="true" />
        <span className="bgcmd">{job.command}</span>
        <span className="bgestate">{state}</span>
      </button>
      {job.status === "running" && (
        <button className="bgchip-stop" title="остановить задачу" onClick={onStop}>
          ✕
        </button>
      )}
    </span>
  );
}

/** Полоска фоновых задач в шапке сессии: чипы запускает агент (bg_exec),
 *  здесь — список, живой время, просмотр лога и ручная остановка.
 *  Пустой список не рисуется; опрос — раз в 3 секунды. */
export default function BgJobs({ bg }: { bg: BgApi | null }) {
  const [jobs, setJobs] = useState<BgJob[]>([]);
  const [now, setNow] = useState(() => Date.now());
  const [openId, setOpenId] = useState<string | null>(null);
  const [log, setLog] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  /** открытый чип виден тикам опроса без переподписки эффекта */
  const openRef = useRef<string | null>(null);
  openRef.current = openId;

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
        // открытый лог обновляется тем же тиком
        const id = openRef.current;
        if (id) {
          const text = await bg.output(id, 300);
          if (alive && openRef.current === id) setLog(text);
        }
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

  // клик по чипу: лог грузим сразу, не дожидаясь следующего тика
  useEffect(() => {
    if (!bg || !openId) {
      setLog(null);
      return;
    }
    let alive = true;
    bg
      .output(openId, 300)
      .then((t) => {
        if (alive) setLog(t);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [bg, openId]);

  if (!bg) return null;
  if (jobs.length === 0 && !err) return null;
  const openJob = jobs.find((j) => j.id === openId) ?? null;

  /** остановка с Immediate-обновлением: не ждём следующего тика опроса */
  const stopJob = (id: string) => {
    void bg
      .stop(id)
      .then(() => {
        setJobs((prev) => prev.map((x) => (x.id === id ? { ...x, status: "stopped" as const } : x)));
      })
      .catch((e) => setErr(String(e)));
  };

  return (
    <div className="bgbar-wrap">
      <div className="bgbar">
        <span className="bgbar-title" title="фоновые задачи, запущенные агентом через bg_exec">
          <span aria-hidden="true">⏵</span> Фон
        </span>
        {jobs.map((j) => (
          <BgChip
            key={j.id}
            job={j}
            now={now}
            open={openId === j.id}
            onToggle={() => setOpenId(openId === j.id ? null : j.id)}
            onStop={() => stopJob(j.id)}
          />
        ))}
        {err && (
          <span className="bgbar-err" title={err}>
            ⚠
          </span>
        )}
      </div>
      {openJob && (
        <div className="bgdrawer">
          <div className="bgdrawer-head">
            <b>{openJob.id}</b>
            <span className="bgdrawer-state">{STATE_LABEL[openJob.status] ?? openJob.status}</span>
            <span className="bgdrawer-path" title={openJob.log_path}>
              {openJob.log_path}
            </span>
            {openJob.status === "running" && <button onClick={() => stopJob(openJob.id)}>■ останов</button>}
          </div>
          <pre className="bglog">{log ?? "загрузка…"}</pre>
        </div>
      )}
    </div>
  );
}