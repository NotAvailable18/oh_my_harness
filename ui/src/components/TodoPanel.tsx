import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { GuiSettings, Task, TaskNew, TaskType, Workspace } from "../types";
import { defaultModelId } from "./ModelPicker";

interface Props {
  backend: Backend;
  workspaces: Workspace[];
  settings: GuiSettings | null;
  tasks: Task[];
  onChanged: () => void;
  onOpenSession: (task: Task) => void;
}

/** все модели всех провайдеров — для селектора модели задачи */
function allModels(settings: GuiSettings | null): string[] {
  if (!settings) return [];
  const out: string[] = [];
  for (const p of settings.providers) for (const m of p.models) if (!out.includes(m.id)) out.push(m.id);
  return out;
}

const PRIORITIES = ["low", "normal", "high"] as const;

function wsName(workspaces: Workspace[], path: string | null): string | null {
  if (!path) return null;
  const norm = (s: string) => s.replace(/[\\/]+$/, "").replace(/\//g, "\\").toLowerCase();
  return workspaces.find((w) => norm(w.path) === norm(path))?.name ?? path;
}

export default function TodoPanel(p: Props) {
  const [editing, setEditing] = useState<Task | "new" | null>(null);
  const [typesOpen, setTypesOpen] = useState(false);
  const [types, setTypes] = useState<TaskType[]>([]);
  const [drag, setDrag] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    p.backend.taskTypesList().then(setTypes).catch(() => {});
  }, [p.backend]);

  const todo = p.tasks.filter((t) => t.status === "todo");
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

  function drop(status: "todo" | "doing" | "done") {
    if (drag == null) return;
    const id = drag;
    setDrag(null);
    const t = p.tasks.find((x) => x.id === id);
    if (!t || t.status === status) return;
    if (status === "doing") void act(p.backend.todoStart(id));
    else if (status === "done") void act(p.backend.todoComplete(id));
    else if (t.status === "doing") void act(p.backend.todoStop(id));
    else void act(p.backend.todoUpdate(id, { status: "todo" }));
  }

  return (
    <section className="main todo-panel">
      <header className="head">
        <h1>Задачи</h1>
        <div className="right">
          <button className="pill on" onClick={() => setEditing("new")}>＋ Новая задача</button>
          <button className="pill" onClick={() => void act(p.backend.todoStartNext())}>▷ Запустить следующую</button>
          <button className="pill" onClick={() => setTypesOpen(true)}>Типы задач</button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      <div className="kanban">
        <Column
          title="Задачи"
          count={todo.length}
          onDrop={() => drop("todo")}
          cards={todo.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              onDragStart={() => setDrag(t.id)}
              actions={
                <>
                  <button onClick={() => void act(p.backend.todoStart(t.id))}>Запустить</button>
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
          count={doing.length}
          onDrop={() => drop("doing")}
          cards={doing.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              onDragStart={() => setDrag(t.id)}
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
          count={done.length}
          onDrop={() => drop("done")}
          cards={done.map((t) => (
            <Card
              key={t.id}
              task={t}
              wsName={wsName(p.workspaces, t.workspace_path)}
              onDragStart={() => setDrag(t.id)}
              actions={
                <>
                  <button onClick={() => void act(p.backend.todoUpdate(t.id, { status: "todo" }))}>↩ вернуть</button>
                  {t.session_id && <button onClick={() => p.onOpenSession(t)}>Открыть сессию</button>}
                  <button className="danger" onClick={() => void act(p.backend.todoDelete(t.id))}>🗑</button>
                </>
              }
            />
          ))}
        />
      </div>

      {editing && (
        <TaskModal
          backend={p.backend}
          task={editing === "new" ? null : editing}
          workspaces={p.workspaces}
          models={allModels(p.settings)}
          defaultModel={defaultModelId(p.settings)}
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
  count,
  cards,
  onDrop,
}: {
  title: string;
  count: number;
  cards: React.ReactNode;
  onDrop: () => void;
}) {
  return (
    <div
      className="kan-col"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        onDrop();
      }}
    >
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
  actions,
  onDragStart,
}: {
  task: Task;
  wsName: string | null;
  actions: React.ReactNode;
  onDragStart: () => void;
}) {
  return (
    <div className={`task-card pr-${task.priority ?? "normal"}`} draggable onDragStart={onDragStart}>
      <div className="task-title">{task.title}</div>
      <div className="task-meta">
        {task.task_type_name && <span className="badge">{task.task_type_name}</span>}
        {wsName && <span className="badge ws">⧉ {wsName}</span>}
        {task.model_id && <span className="badge">🧠 {task.model_id}</span>}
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
