import { useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { AppCfg, GuiSettings, Task, TaskNew, TaskStatus, TaskType, Workspace } from "../types";
import { defaultModelId } from "./ModelPicker";

interface Props {
  backend: Backend;
  workspaces: Workspace[];
  settings: GuiSettings | null;
  /** data/config.json: галочка «автовыполнение» */
  appCfg: AppCfg | null;
  tasks: Task[];
  onChanged: () => void;
  onOpenSession: (task: Task) => void;
  onAppCfg: (cfg: AppCfg) => void;
  /** sid сессии → фаза хода: «🧠 думает» на карточке запущенной задачи */
  activity?: Record<string, { phase: string; at: number }>;
}

/** все модели всех провайдеров — для селектора модели задачи */
function allModels(settings: GuiSettings | null): string[] {
  if (!settings) return [];
  const out: string[] = [];
  for (const p of settings.providers) for (const m of p.models) if (!out.includes(m.id)) out.push(m.id);
  return out;
}

const PRIORITIES = ["low", "normal", "high"] as const;
const PRIO_RANK: Record<string, number> = { high: 0, normal: 1, low: 2 };

/** Порядок списка «Задачи»: сначала «вне очереди» (свежие перетаскивания в верх),
 *  затем приоритет (high → normal → low), затем время создания. */
function sortTodo(list: Task[]): Task[] {
  return [...list].sort((a, b) => {
    const pa = a.pinned ? 1 : 0;
    const pb = b.pinned ? 1 : 0;
    if (pa !== pb) return pb - pa;
    if (pa && (a.pinned_at ?? "") !== (b.pinned_at ?? "")) {
      return (b.pinned_at ?? "").localeCompare(a.pinned_at ?? "");
    }
    const ra = PRIO_RANK[a.priority ?? "normal"] ?? 1;
    const rb = PRIO_RANK[b.priority ?? "normal"] ?? 1;
    if (ra !== rb) return ra - rb;
    return a.created_at.localeCompare(b.created_at) || a.id - b.id;
  });
}

function wsName(workspaces: Workspace[], path: string | null): string | null {
  if (!path) return null;
  const norm = (s: string) => s.replace(/[\\/]+$/, "").replace(/\//g, "\\").toLowerCase();
  return workspaces.find((w) => norm(w.path) === norm(path))?.name ?? path;
}

/** Результат наведения курсора: колонка + карточка под курсором + верхняя половина ли */
interface Hit {
  col: TaskStatus;
  cardId: number | null;
  above: boolean;
  /** позиция подсказки «вне очереди» (фикс. оверлей, поток списка не сдвигает) */
  hintAt: { left: number; top: number } | null;
}

/** Состояние перетаскивания для отрисовки (призрак + подсветки) */
interface DragState {
  id: number;
  x: number;
  y: number;
  overCol: TaskStatus | null;
  /** карточка-цель «вне очереди» (верхняя половина); может совпадать с drag-карточкой */
  pinTarget: number | null;
  above: boolean;
  hintAt: { left: number; top: number } | null;
}

/** Порог активации перетаскивания в px: меньше — это клик, а не drag */
const DRAG_THRESHOLD = 6;

export default function TodoPanel(p: Props) {
  const [editing, setEditing] = useState<Task | "new" | null>(null);
  const [typesOpen, setTypesOpen] = useState(false);
  const [types, setTypes] = useState<TaskType[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const defModel = defaultModelId(p.settings);
  const autoRun = !!p.appCfg?.auto_run_tasks;

  /** перетаскивание на pointer-событиях: HTML5 drag-image в WebView2 (прозрачное
   *  акриловое окно) внутри окна не отрисовывается, поэтому призрак рисуем сами */
  const sectionRef = useRef<HTMLElement | null>(null);
  const [drag, setDrag] = useState<DragState | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const pressRef = useRef<{ id: number; el: HTMLElement; startX: number; startY: number } | null>(null);

  useEffect(() => {
    p.backend.taskTypesList().then(setTypes).catch(() => {});
  }, [p.backend]);

  const todo = sortTodo(p.tasks.filter((t) => t.status === "todo"));
  const doing = p.tasks.filter((t) => t.status === "doing");
  const done = p.tasks.filter((t) => t.status === "done");

  async function act(fn: Promise<unknown>) {
    try {
      await fn;
      p.onChanged();
    } catch (e) {
      setErr(String(e));
    }
  }

  function setDragBoth(next: DragState | null) {
    dragRef.current = next;
    setDrag(next);
  }

  /** попадание курсора в колонку/карточку — по rect'ам (elementsFromPoint в jsdom нет) */
  function hitTest(x: number, y: number): Hit | null {
    const root = sectionRef.current;
    if (!root) return null;
    for (const col of Array.from(root.querySelectorAll<HTMLElement>(".kan-col"))) {
      const r = col.getBoundingClientRect();
      if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
      const status = col.dataset.status as TaskStatus | undefined;
      if (!status) return null;
      const cards = Array.from(col.querySelectorAll<HTMLElement>(".task-card"));
      for (const card of cards) {
        const cr = card.getBoundingClientRect();
        if (y < cr.top || y > cr.bottom) continue;
        const above = y < cr.top + cr.height / 2;
        const cid = Number(card.dataset.taskid);
        return {
          col: status,
          cardId: Number.isFinite(cid) ? cid : null,
          above,
          hintAt: above ? { left: cr.left, top: cr.top } : null,
        };
      }
      // «Задачи»: пустая зона над первой карточкой — тоже «отпусти сюда» (вне очереди),
      // иначе верхнюю задачу невозможно закрепить, тащась в самый верх списка
      if (status === "todo" && cards.length > 0) {
        const fr = cards[0].getBoundingClientRect();
        if (y < fr.top + fr.height / 2) {
          const cid = Number(cards[0].dataset.taskid);
          return {
            col: status,
            cardId: Number.isFinite(cid) ? cid : null,
            above: true,
            hintAt: { left: fr.left, top: fr.top },
          };
        }
      }
      return { col: status, cardId: null, above: false, hintAt: null };
    }
    return null;
  }

  /** отпускание курсора: смена колонки или «вне очереди» (верх первой половины карточки) */
  function finishDrop(st: DragState) {
    const t = p.tasks.find((x) => x.id === st.id);
    if (!t) return;
    if (st.overCol && st.overCol !== t.status) {
      if (st.overCol === "doing") void act(p.backend.todoStart(t.id));
      else if (st.overCol === "done") void act(p.backend.todoComplete(t.id));
      else if (t.status === "doing") void act(p.backend.todoStop(t.id));
      else void act(p.backend.todoUpdate(t.id, { status: "todo" }));
      return;
    }
    // верхняя половина колонки/карточки = «вне очереди»; можно закрепить и саму себя
    if (st.overCol === "todo" && st.pinTarget != null && st.above) {
      void act(p.backend.todoPin(st.id, true));
    }
  }

  useEffect(() => {
    function onMove(e: PointerEvent) {
      const press = pressRef.current;
      if (!press) return;
      const cur = dragRef.current;
      if (!cur) {
        // порог активации: короткое движение — это клик, а не перетаскивание
        if (Math.hypot(e.clientX - press.startX, e.clientY - press.startY) < DRAG_THRESHOLD) return;
        e.preventDefault();
        try {
          press.el.setPointerCapture(e.pointerId);
        } catch {
          /* захват не обязателен */
        }
        setDragBoth({ id: press.id, x: e.clientX, y: e.clientY, overCol: null, pinTarget: null, above: false, hintAt: null });
        return;
      }
      const hit = hitTest(e.clientX, e.clientY);
      setDragBoth({
        ...cur,
        x: e.clientX,
        y: e.clientY,
        overCol: hit?.col ?? null,
        pinTarget: hit?.cardId ?? null,
        above: hit?.above ?? false,
        hintAt: hit?.hintAt ?? null,
      });
    }
    function onUp() {
      const cur = dragRef.current;
      pressRef.current = null;
      setDragBoth(null);
      if (cur) finishDrop(cur);
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
    // finishDrop замкнут на p.tasks/p.backend: переприсоединяем при смене списка задач
  }, [p.tasks, p.backend]);

  /** нажатие на карточку: начало возможного перетаскивания (кнопки — не трогать) */
  function onCardPointerDown(e: React.PointerEvent<HTMLDivElement>, id: number) {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest("button")) return;
    pressRef.current = { id, el: e.currentTarget, startX: e.clientX, startY: e.clientY };
  }

  async function toggleAutoRun(on: boolean) {
    try {
      const base = p.appCfg ?? (await p.backend.appCfgGet());
      const saved = await p.backend.appCfgSet({ ...base, auto_run_tasks: on });
      p.onAppCfg(saved);
      if (on) {
        // сразу берём первую из списка (pinned → приоритет → время), если есть слот
        await p.backend.todoStartNext().then(() => p.onChanged()).catch(() => {});
      }
    } catch (e) {
      setErr(String(e));
    }
  }

  /** бейдж модели: явная модель задачи или та, что подставится по умолчанию */
  function modelBadge(t: Task) {
    if (t.model_id) {
      return (
        <span className="badge" title="модель задачи">
          🧠 {t.model_id}
        </span>
      );
    }
    if (defModel) {
      return (
        <span className="badge def" title="модель задачи не задана — пойдёт модель по умолчанию">
          🧠 по умолчанию · {defModel}
        </span>
      );
    }
    return (
      <span className="badge def" title="выбери модель в настройках провайдеров">
        🧠 модель не выбрана
      </span>
    );
  }

  /** «🧠 думает / пишет ответ / инструмент…» — живой ход задачи виден прямо на карточке */
  function liveBadge(t: Task) {
    const a = t.session_id ? p.activity?.[t.session_id] : undefined;
    if (!a || Date.now() - a.at > 30000) return null;
    return (
      <span className="badge live" title="ход задачи идёт: модель сейчас делает это">
        🧠 {a.phase}
      </span>
    );
  }

  const dragTask = drag ? p.tasks.find((t) => t.id === drag.id) ?? null : null;

  return (
    <section ref={sectionRef} className={`main todo-panel${drag ? " dnd-active" : ""}`}>
      <header className="head">
        <h1>Задачи</h1>
        <div className="right">
          <label
            className="auto-run"
            title="По завершении задачи следующая запускается автоматически: сначала «вне очереди», затем по приоритету, затем по времени создания"
          >
            <input type="checkbox" checked={autoRun} onChange={(e) => void toggleAutoRun(e.target.checked)} />
            Автовыполнение
          </label>
          <button className="pill on" onClick={() => setEditing("new")}>＋ Новая задача</button>
          <button className="pill" onClick={() => void act(p.backend.todoStartNext())}>▷ Запустить следующую</button>
          <button className="pill" onClick={() => setTypesOpen(true)}>Типы задач</button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      <div className="kanban">
        <Column
          title="Задачи"
          status="todo"
          count={todo.length}
          active={drag?.overCol === "todo"}
          cards={todo.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              modelBadge={modelBadge(t)}
              dragging={drag?.id === t.id}
              onPointerDown={(e) => onCardPointerDown(e, t.id)}
              actions={
                <>
                  <button onClick={() => void act(p.backend.todoStart(t.id))}>Запустить</button>
                  {t.pinned && (
                    <button title="снять метку «вне очереди»" onClick={() => void act(p.backend.todoPin(t.id, false))}>
                      📌 снять
                    </button>
                  )}
                  {t.queue_position != null && (
                    <button title="убрать из очереди" onClick={() => void act(p.backend.todoRemoveFromQueue(t.id))}>
                      ✕ очередь
                    </button>
                  )}
                  <button onClick={() => setEditing(t)}>✎</button>
                  <button className="danger" onClick={() => void act(p.backend.todoDelete(t.id))}>🗑</button>
                </>
              }
            />
          ))}
        />
        <Column
          title="В работе"
          status="doing"
          count={doing.length}
          active={drag?.overCol === "doing"}
          cards={doing.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              modelBadge={modelBadge(t)}
              live={liveBadge(t)}
              dragging={drag?.id === t.id}
              onPointerDown={(e) => onCardPointerDown(e, t.id)}
              actions={
                <>
                  <button onClick={() => void act(p.backend.todoStop(t.id))}>Остановить</button>
                  <button onClick={() => void act(p.backend.todoComplete(t.id))}>Завершить</button>
                  {t.session_id && <button onClick={() => p.onOpenSession(t)}>Открыть сессию</button>}
                </>
              }
            />
          ))}
        />
        <Column
          title="Завершённые"
          status="done"
          count={done.length}
          active={drag?.overCol === "done"}
          cards={done.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              modelBadge={modelBadge(t)}
              dragging={drag?.id === t.id}
              onPointerDown={(e) => onCardPointerDown(e, t.id)}
              actions={
                <>
                  {t.session_id && (
                    <button
                      title="посмотреть отчёт — переход в сессию этой задачи"
                      onClick={() => p.onOpenSession(t)}
                    >
                      📋 отчёт
                    </button>
                  )}
                  <button onClick={() => void act(p.backend.todoUpdate(t.id, { status: "todo" }))}>↩ вернуть</button>
                  <button className="danger" onClick={() => void act(p.backend.todoDelete(t.id))}>🗑</button>
                </>
              }
            />
          ))}
        />
      </div>

      {/* подсказка «вне очереди» — фикс. оверлей над карточкой-целью: поток списка
          не сдвигается, мерцания при наведении нет */}
      {drag && drag.hintAt && (
        <div className="pin-hint" style={{ left: drag.hintAt.left, top: drag.hintAt.top - 26 }}>
          ⚡ вне очереди — запустится первым
        </div>
      )}

      {/* собственный «призрак» перетаскивания: position:fixed поверх всего,
          z-index высокий — рисуется внутри окна WebView2, не полагаясь на drag-image */}
      {drag && dragTask && (
        <div className="drag-ghost" style={{ left: drag.x + 14, top: drag.y + 12 }}>
          <div className="task-title">{dragTask.title}</div>
          <div className="task-meta">
            {dragTask.task_type_name && <span className="badge">{dragTask.task_type_name}</span>}
            <span className={`badge${dragTask.priority === "high" ? " hi" : ""}`}>
              {dragTask.priority ?? "normal"}
            </span>
          </div>
        </div>
      )}

      {editing && (
        <TaskModal
          backend={p.backend}
          task={editing === "new" ? null : editing}
          workspaces={p.workspaces}
          models={allModels(p.settings)}
          defaultModel={defModel}
          types={types}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            p.onChanged();
          }}
        />
      )}

      {typesOpen && (
        <div className="dlg-back" onClick={() => setTypesOpen(false)}>
          <div className="dlg" onClick={(e) => e.stopPropagation()}>
            <h2>Справочник типов задач</h2>
            <ul className="type-list">
              {types.map((t) => (
                <li key={t.id}>
                  <span>{t.name}</span>
                  <button
                    className="danger"
                    onClick={() =>
                      void p.backend
                        .taskTypesDelete(t.id)
                        .then(() => p.backend.taskTypesList().then(setTypes))
                        .catch((e) => setErr(String(e)))
                    }
                  >
                    удалить
                  </button>
                </li>
              ))}
            </ul>
            <NewTypeForm
              onAdd={(name) =>
                void p.backend
                  .taskTypesUpsert(name)
                  .then(() => p.backend.taskTypesList().then(setTypes))
                  .catch((e) => setErr(String(e)))
              }
            />
            <button className="pill" onClick={() => setTypesOpen(false)}>Закрыть</button>
          </div>
        </div>
      )}
    </section>
  );
}

function Column({
  title,
  status,
  count,
  cards,
  active,
}: {
  title: string;
  status: TaskStatus;
  count: number;
  cards: React.ReactNode;
  active: boolean;
}) {
  return (
    <div className={`kan-col${active ? " dragover" : ""}`} data-status={status}>
      <div className="kan-col-head">
        {title} <span className="kan-count">{count}</span>
      </div>
      <div className="kan-col-body">{cards}</div>
    </div>
  );
}

function Card({
  task,
  wsName,
  modelBadge,
  live,
  actions,
  dragging,
  onPointerDown,
}: {
  task: Task;
  wsName: string | null;
  modelBadge: React.ReactNode;
  live?: React.ReactNode;
  actions: React.ReactNode;
  dragging: boolean;
  onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
}) {
  return (
    <div
      className={`task-card pr-${task.priority ?? "normal"}${dragging ? " dragging" : ""}`}
      data-taskid={task.id}
      onPointerDown={onPointerDown}
      // нативный HTML5-drag отключён: перетаскивание своё (pointer-события + .drag-ghost)
      onDragStart={(e) => e.preventDefault()}
    >
      <div className="task-title">{task.title}</div>
      {(() => {
        // план сессии: «done/total» → полоска прогресса (шаги пишет агент plan_update_step)
        const m = task.plan_progress?.match(/^(\d+)\/(\d+)$/);
        if (!m) return null;
        const done = Number(m[1]);
        const total = Number(m[2]);
        if (!total) return null;
        const pct = task.status === "done" ? 100 : Math.round((done / total) * 100);
        return (
          <div className="task-prog" title={`план: ${done} из ${total} шагов`}>
            <i className={task.status === "done" ? "done" : ""} style={{ width: `${pct}%` }} />
          </div>
        );
      })()}
      <div className="task-meta">
        {task.status === "done" && <span className="badge done">✔ готова</span>}
        {task.task_type_name && <span className="badge">{task.task_type_name}</span>}
        {wsName && <span className="badge ws">⧉ {wsName}</span>}
        {modelBadge}
        {live}
        {task.pinned && (
          <span className="badge offq" title="вне очереди — запустится первым">
            ⚡ вне очереди
          </span>
        )}
        {task.priority === "high" && <span className="badge hi">high</span>}
        {task.queue_position != null && <span className="badge queue">⏳ #{task.queue_position}</span>}
        {task.current_stage && <span className="badge stage">▸ {task.current_stage}</span>}
        {task.plan_progress && <span className="badge prog">{task.plan_progress}</span>}
      </div>
      {task.prompt && <div className="task-prompt">{task.prompt.slice(0, 140)}{task.prompt.length > 140 ? "…" : ""}</div>}
      <div className="task-actions">{actions}</div>
    </div>
  );
}

function NewTypeForm({ onAdd }: { onAdd: (name: string) => void }) {
  const [name, setName] = useState("");
  return (
    <div className="type-add">
      <input value={name} placeholder="новый тип…" onChange={(e) => setName(e.target.value)} />
      <button
        onClick={() => {
          if (name.trim()) {
            onAdd(name.trim());
            setName("");
          }
        }}
      >
        добавить
      </button>
    </div>
  );
}

function TaskModal({
  backend,
  task,
  workspaces,
  models,
  defaultModel,
  types,
  onClose,
  onSaved,
}: {
  backend: Backend;
  task: Task | null;
  workspaces: Workspace[];
  models: string[];
  defaultModel: string | null;
  types: TaskType[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(task?.title ?? "");
  const [description, setDescription] = useState(task?.description ?? "");
  const [prompt, setPrompt] = useState(task?.prompt ?? "");
  const [workspace, setWorkspace] = useState(task?.workspace_path ?? "");
  const [taskType, setTaskType] = useState(task?.task_type_name ?? "");
  const [model, setModel] = useState(task?.model_id ?? "");
  const [priority, setPriority] = useState<string>(task?.priority ?? "normal");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  async function save() {
    if (!title.trim()) {
      setErr("заголовок обязателен");
      return;
    }
    setBusy(true);
    try {
      if (task) {
        await backend.todoUpdate(task.id, {
          title: title.trim(),
          description: description || null,
          prompt: prompt || null,
          workspace_path: workspace || null,
          task_type: taskType || undefined,
          model_id: model || null,
          priority,
        });
      } else {
        const input: TaskNew = {
          title: title.trim(),
          description: description || null,
          prompt: prompt || null,
          workspace_path: workspace || null,
          task_type: taskType || null,
          model_id: model || null,
          priority,
        };
        await backend.todoAdd(input);
      }
      onSaved();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="dlg-back" onClick={onClose}>
      <div className="dlg wide" onClick={(e) => e.stopPropagation()}>
        <h2>{task ? "Задача" : "Новая задача"}</h2>
        <label>Заголовок<input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus /></label>
        <label>Пояснение<textarea value={description} rows={2} onChange={(e) => setDescription(e.target.value)} /></label>
        <label>Prompt (что надо сделать агенту)<textarea value={prompt} rows={4} onChange={(e) => setPrompt(e.target.value)} /></label>
        <div className="row2">
          <label>Проект
            <select value={workspace} onChange={(e) => setWorkspace(e.target.value)}>
              <option value="">без проекта</option>
              {workspaces.map((w) => (
                <option key={w.id} value={w.path}>{w.name}</option>
              ))}
            </select>
          </label>
          <label>Тип
            <select value={taskType} onChange={(e) => setTaskType(e.target.value)}>
              <option value="">—</option>
              {types.map((t) => (
                <option key={t.id} value={t.name}>{t.name}</option>
              ))}
            </select>
          </label>
        </div>
        <div className="row2">
          <label>Модель
            <select value={model} onChange={(e) => setModel(e.target.value)}>
              <option value="">по умолчанию{defaultModel ? ` — ${defaultModel}` : ""}</option>
              {models.map((m) => (
                <option key={m} value={m}>{m}</option>
              ))}
            </select>
          </label>
          <label>Приоритет
            <select value={priority} onChange={(e) => setPriority(e.target.value)}>
              {PRIORITIES.map((x) => (
                <option key={x} value={x}>{x}</option>
              ))}
            </select>
          </label>
        </div>
        {err && <div className="warn-note">⚠ {err}</div>}
        <div className="modal-foot">
          <button className="pill" onClick={onClose}>Отмена</button>
          <button className="pill on" disabled={busy} onClick={() => void save()}>
            {busy ? "сохраняю…" : "Сохранить"}
          </button>
        </div>
      </div>
    </div>
  );
}