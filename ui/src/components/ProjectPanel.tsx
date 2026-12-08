import { useEffect, useRef, useState } from "react";
import type { GuiSettings, PlanStep, PlanSummary, ProjectInfo, Task, Workspace } from "../types";
import type { Backend } from "../lib/bridge";
import ModelPicker from "./ModelPicker";
import PlanWidget from "./PlanWidget";

interface Props {
  workspace: Workspace | null;
  settings: GuiSettings | null;
  /** null, пока ядро не ответило */
  info: ProjectInfo | null;
  loading: boolean;
  /** ход сборки документации идёт */
  building: boolean;
  error: string | null;
  /** превью скриншотов проекта (temp/*.png) */
  readImage: ((rel: string) => Promise<string | null>) | null;
  onStartChat: () => void;
  /** модель для сборки выбирается здесь, а не «активная в чате» */
  onBuild: (providerId: string | null, modelId: string | null) => void;
  onRefresh: () => void;
  // ── экран проекта (задача 41226) ──
  /** все задачи глобального Todo — панель фильтрует по workspace_path */
  tasks?: Task[];
  /** сколько задач в очереди всего (для подписи про другие проекты) */
  globalQueueCount?: number;
  /** план активной сессии */
  plan?: { steps: PlanStep[]; summary: PlanSummary } | null;
  onOpenSession?: (task: Task) => void;
  onChanged?: () => void;
  backend?: Backend | null;
  /** sid сессии → фаза хода: «🧠 думает» на активной задаче */
  activity?: Record<string, { phase: string; at: number }>;
}

/** Панель проекта: открыт проект, чат ещё не выбран. */
export default function ProjectPanel(p: Props) {
  const [shots, setShots] = useState<{ rel: string; url: string }[]>([]);
  const [picked, setPicked] = useState<{ providerId: string; modelId: string } | null>(null);

  // rels/readImage меняются каждый рендер — deps строка + ref, иначе эффект зациклится
  const relKey = (p.info?.screenshots ?? []).join("|");
  const readRef = useRef(p.readImage);
  readRef.current = p.readImage;
  useEffect(() => {
    let dead = false;
    const rels = relKey ? relKey.split("|") : [];
    const read = readRef.current;
    if (!read || rels.length === 0) {
      setShots((cur) => (cur.length ? [] : cur));
      return;
    }
    Promise.all(
      rels.map(async (rel) => {
        const url = await read(rel).catch(() => null);
        return url ? { rel, url } : null;
      })
    ).then((list) => {
      if (!dead) setShots((cur) => (list.filter(Boolean).length === cur.length ? cur : (list.filter(Boolean) as { rel: string; url: string }[])));
    });
    return () => {
      dead = true;
    };
  }, [relKey]);

  const info = p.info;
  // ── данные экрана проекта: задачи этого workspace ──
  const norm = (s: string) => s.replace(/[\\/]+$/, "").replace(/\//g, "\\").toLowerCase();
  const wsPath = p.workspace?.path ? norm(p.workspace.path) : null;
  const my = (p.tasks ?? []).filter((t) => wsPath && t.workspace_path && norm(t.workspace_path) === wsPath);
  const active = my.find((t) => t.status === "doing") ?? null;
  const queue = my.filter((t) => t.status === "todo" && t.queue_position != null);
  const otherQueue = Math.max(0, (p.globalQueueCount ?? 0) - queue.length);
  const myTodo = my.filter((t) => t.status === "todo" && t.queue_position == null);
  const myDone = my.filter((t) => t.status === "done");
  const act = (fn: Promise<unknown>) => {
    void fn.then(() => p.onChanged?.()).catch(() => {});
  };
  // ручные действия над задачей: завершить / удалить (как в TodoPanel)
  const completeBtn = (t: Task) =>
    p.backend && (
      <button className="btn mini" title="отметить выполненной" onClick={() => act(p.backend!.todoComplete(t.id))}>
        ✓ готово
      </button>
    );
  const deleteBtn = (t: Task) =>
    p.backend && (
      <button
        className="btn mini danger"
        title="удалить задачу"
        onClick={() => {
          if (window.confirm(`Удалить задачу «${t.title}»?`)) act(p.backend!.todoDelete(t.id));
        }}
      >
        🗑
      </button>
    );
  return (
    <div className="proj">
      <div className="proj-head">
        <div>
          <h2>{p.workspace?.name ?? "проект"}</h2>
          <code className="proj-path">{info?.path ?? p.workspace?.path ?? "—"}</code>
        </div>
        <div className="proj-head-r">
          {info?.stack.length ? (
            <div className="proj-stack">
              {info.stack.map((s) => (
                <span key={s} className="chip">
                  {s}
                </span>
              ))}
            </div>
          ) : (
            <span className="proj-none">стек не определён</span>
          )}
          <button className="btn" onClick={p.onRefresh} disabled={p.loading} title="перечитать проект с диска">
            {p.loading ? "читаю…" : "обновить"}
          </button>
        </div>
      </div>

      {p.error && <div className="warn-note">⚠ {p.error}</div>}

      {(active || queue.length > 0 || my.length > 0) && (
        <div className="proj-task-zone">
          {active && (
            <section className="pcard active-task">
              <h3>Активная задача</h3>
              <div className="at-title">{active.title}</div>
              <div className="task-meta">
                {active.task_type_name && <span className="badge">{active.task_type_name}</span>}
                {active.model_id && <span className="badge">🧠 {active.model_id}</span>}
                {(() => {
                  const a = active.session_id ? p.activity?.[active.session_id] : undefined;
                  if (!a || Date.now() - a.at > 30000) return null;
                  return (
                    <span className="badge live" title="ход задачи идёт: модель сейчас делает это">
                      🧠 {a.phase}
                    </span>
                  );
                })()}
                {active.current_stage && (
                  <span className="badge stage">
                    ▸ {active.current_stage}
                    {active.plan_progress ? ` · ${active.plan_progress}` : ""}
                  </span>
                )}
                {!active.current_stage && active.plan_progress && <span className="badge prog">{active.plan_progress}</span>}
              </div>
              {p.plan && p.plan.steps.length > 0 && <PlanWidget steps={p.plan.steps} summary={p.plan.summary} />}
              <div className="task-actions">
                {p.workspace && active.session_id && (
                  <button className="btn primary" onClick={() => p.onOpenSession?.(active)}>
                    Открыть сессию
                  </button>
                )}
                {p.backend && <button className="btn" onClick={() => act(p.backend!.todoStop(active.id))}>Остановить</button>}
                {completeBtn(active)}
                {deleteBtn(active)}
              </div>
            </section>
          )}
          {queue.length > 0 && (
            <section className="pcard proj-queue">
              <h3>Очередь этого проекта</h3>
              <ul className="pq-list">
                {queue.map((t) => (
                  <li key={t.id}>
                    <span className="pq-pos">#{t.queue_position}</span>
                    <span className="pq-title">{t.title}</span>
                    {t.task_type_name && <span className="badge">{t.task_type_name}</span>}
                    {p.backend && (
                      <>
                        <button className="btn mini" onClick={() => act(p.backend!.todoRemoveFromQueue(t.id))}>
                          убрать
                        </button>
                        <button className="btn mini" onClick={() => act(p.backend!.todoStart(t.id))}>
                          запустить сейчас
                        </button>
                        {completeBtn(t)}
                        {deleteBtn(t)}
                      </>
                    )}
                  </li>
                ))}
              </ul>
              {otherQueue > 0 && <div className="pq-other">Глобальная очередь: {otherQueue} задач в других проектах</div>}
            </section>
          )}
          <section className="pcard proj-todo">
            <h3>Задачи проекта</h3>
            <div className="pt-cols">
              <div>
                <b>Задачи ({myTodo.length})</b>
                {myTodo.map((t) => (
                  <div key={t.id} className="pt-row">
                    <span>{t.title}</span>
                    {p.backend && (
                      <>
                        <button className="btn mini" onClick={() => act(p.backend!.todoStart(t.id))}>
                          запустить
                        </button>
                        {completeBtn(t)}
                        {deleteBtn(t)}
                      </>
                    )}
                  </div>
                ))}
              </div>
              <div>
                <b>Завершённые ({myDone.length})</b>
                {myDone.map((t) => (
                  <div key={t.id} className="pt-row muted">
                    <span>{t.title}</span>
                    {p.backend && (
                      <>
                        <button
                          className="btn mini"
                          title="вернуть в «Задачи»"
                          onClick={() => act(p.backend!.todoUpdate(t.id, { status: "todo" }))}
                        >
                          ↩
                        </button>
                        {deleteBtn(t)}
                      </>
                    )}
                  </div>
                ))}
              </div>
            </div>
          </section>
        </div>
      )}

      <div className="proj-grid">
        <section className="pcard">
          <h3>О проекте</h3>
          {info?.readme ? (
            <pre className="proj-md">{info.readme}</pre>
          ) : (
            <p className="proj-none">
              README не найден — «собрать информацию» напишет его обзор в `Project_Docs/`.
            </p>
          )}
        </section>

        <section className="pcard">
          <h3>Как запускать</h3>
          {info?.run.length ? (
            <ul className="proj-run">
              {info.run.map((r) => (
                <li key={r}>
                  <code>{r}</code>
                </li>
              ))}
            </ul>
          ) : (
            <p className="proj-none">команды запуска не найдены</p>
          )}
        </section>

        <section className="pcard wide">
          <h3>Карта проекта</h3>
          {info?.tree.length ? (
            <ul className="proj-tree">
              {info.tree.map((t) => (
                <li key={t.path} className={t.kind}>
                  {t.kind === "dir" ? "▸" : "·"} {t.path}
                </li>
              ))}
            </ul>
          ) : (
            <p className="proj-none">папка пуста</p>
          )}
        </section>

        {shots.length > 0 && (
          <section className="pcard">
            <h3>Скриншоты</h3>
            <div className="proj-shots">
              {shots.map((s) => (
                <img key={s.rel} src={s.url} alt={s.rel} />
              ))}
            </div>
          </section>
        )}

        <section className="pcard">
          <h3>Project_Docs</h3>
          {info?.docs.length ? (
            <div className="proj-docs">
              {info.docs.map((d) => (
                <details key={d.name}>
                  <summary>{d.name}</summary>
                  <pre>{d.preview}</pre>
                </details>
              ))}
            </div>
          ) : (
            <p className="proj-none">
              папки `Project_Docs/` нет — агент соберёт обзор, стек, карту и запуск туда.
            </p>
          )}
        </section>
      </div>

      <div className="proj-actions">
        <span className="lbl">модель для сборки:</span>
        <ModelPicker settings={p.settings} onPick={(providerId, modelId) => setPicked({ providerId, modelId })} />
        <button
          className="btn primary"
          onClick={() => p.onBuild(picked?.providerId ?? null, picked?.modelId ?? null)}
          disabled={p.building}
          title="агент изучит проект и запишет Project_Docs/ — прогресс в чате"
        >
          {p.building ? "собираю…" : "собрать информацию о проекте"}
        </button>
        <button className="btn" onClick={p.onStartChat}>
          начать чат
        </button>
      </div>
    </div>
  );
}
