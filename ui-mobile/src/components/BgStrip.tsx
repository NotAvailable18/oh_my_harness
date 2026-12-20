import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "../lib/api";
import type { BgJob } from "../lib/types";
import { Sheet } from "./Sheet";

const STATE_LABEL: Record<string, string> = {
  running: "исполняется",
  done: "готово",
  failed: "ошибка",
  stopped: "остановлена",
};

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

/**
 * Полоса фоновых задач (bg_exec агента) под шапкой чата: чипы с командами и
 * живым временем, тап — шторка с логом и остановкой. Пустой список не рисуется;
 * опрос — раз в 4 секунды. Задачи глобальные (не привязаны к сессии).
 */
export default function BgStrip() {
  const [jobs, setJobs] = useState<BgJob[]>([]);
  const [now, setNow] = useState(() => Date.now());
  const [openId, setOpenId] = useState<string | null>(null);
  const [log, setLog] = useState<string | null>(null);
  const openRef = useRef<string | null>(null);
  openRef.current = openId;

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const list = await invoke<BgJob[]>("bg_list");
        if (!alive) return;
        setJobs(list);
        setNow(Date.now());
        // открытый лог обновляется тем же тиком
        const id = openRef.current;
        if (id) {
          const text = await invoke<string>("bg_output", { id, tail_lines: 200 });
          if (alive && openRef.current === id) setLog(text);
        }
      } catch {
        /* мост недоступен — тихо ждём следующего тика */
      }
    };
    void tick();
    const t = setInterval(() => void tick(), 4000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);

  // тап по чипу: лог грузим сразу, не дожидаясь следующего тика
  const openLog = useCallback((id: string) => {
    setOpenId((cur) => {
      const next = cur === id ? null : id;
      setLog(null);
      if (next) {
        invoke<string>("bg_output", { id: next, tail_lines: 200 })
          .then((t) => {
            if (openRef.current === next) setLog(t);
          })
          .catch(() => {});
      }
      return next;
    });
  }, []);

  const stop = async (id: string) => {
    try {
      await invoke<boolean>("bg_stop", { id });
      // оптимистично: статус обновим сразу, следующий тик подтвердит
      setJobs((prev) => prev.map((j) => (j.id === id ? { ...j, status: "stopped" } : j)));
    } catch {
      /* ошибка покажется следующим тиком */
    }
  };

  if (jobs.length === 0) return null;
  const openJob = jobs.find((j) => j.id === openId) ?? null;

  return (
    <div className="bgstrip" aria-label="Фоновые задачи">
      {jobs.map((j) => (
        <span key={j.id} className={`bgchip ${j.status}${openId === j.id ? " open" : ""}`}>
          <button className="bgchip-main" onClick={() => openLog(j.id)}>
            <span className="bgdot" aria-hidden="true" />
            <span className="bgcmd">{j.command}</span>
            <span className="bgestate">
              {j.status === "running"
                ? fmtElapsed(j.started_at, now)
                : `${STATE_LABEL[j.status] ?? j.status}${j.exit_code != null ? ` (${j.exit_code})` : ""}`}
            </span>
          </button>
          {j.status === "running" && (
            <button className="bgchip-stop" title="остановить" aria-label="Остановить задачу" onClick={() => void stop(j.id)}>
              ✕
            </button>
          )}
        </span>
      ))}
      {openJob && (
        <Sheet
          title={`Фон · ${openJob.id}`}
          onClose={() => setOpenId(null)}
          footer={
            openJob.status === "running" ? (
              <button className="btn danger" onClick={() => void stop(openJob.id)}>
                ■ останов
              </button>
            ) : undefined
          }
        >
          <div className="bglog-meta">
            <div className="bglog-cmd">{openJob.command}</div>
            <div className="hint">
              {STATE_LABEL[openJob.status] ?? openJob.status}
              {openJob.pid != null ? ` · pid ${openJob.pid}` : ""} · запущена {openJob.started_at}
            </div>
            <div className="hint log-path">{openJob.log_path}</div>
          </div>
          <pre className="bglog">{log ?? "загрузка…"}</pre>
        </Sheet>
      )}
    </div>
  );
}