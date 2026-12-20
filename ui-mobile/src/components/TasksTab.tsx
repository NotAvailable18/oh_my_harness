import { FormEvent, useCallback, useEffect, useState } from "react";
import { invoke, onEvent } from "../lib/api";
import type { Task, TaskNew, TaskType, Workspace } from "../lib/types";
import { Confirm, Field, Sheet } from "./Sheet";

/** Вкладка «Задачи»: глобальный Todo — запуск агента в фоне, очередь, статусы. */
export default function TasksTab({
  workspaces,
  onOpenChat,
}: {
  workspaces: Workspace[];
  onOpenChat: (workspacePath: string | null, sessionId: string) => void;
}) {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [queue, setQueue] = useState<Task[]>([]);
  const [types, setTypes] = useState<TaskType[]>([]);
  const [openTask, setOpenTask] = useState<Task | null>(null);
  const [adding, setAdding] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<Task | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showDone, setShowDone] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const [list, q] = await Promise.all([
        invoke<Task[]>("todo_list"),
        invoke<Task[]>("todo_queue_list"),
      ]);
      setTasks(list);
      setQueue(q);
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, []);

  useEffect(() => {
    refresh();
    invoke<TaskType[]>("task_types_list").then(setTypes).catch(() => {});
  }, [refresh]);

  // ядро шлёт события об изменениях задач — перечитываем список; moh://lagged — события потеряны
  useEffect(() => {
    return onEvent((evt) => {
      if (
        ["task_updated", "queue_updated", "task_started", "task_error", "plan_updated", "moh://lagged"].includes(evt.name)
      ) {
        refresh();
      }
    });
  }, [refresh]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await refresh();
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  const doing = tasks.filter((t) => t.status === "doing");
  const rest = tasks.filter((t) => t.status === "todo");
  const done = tasks.filter((t) => t.status === "done");
  const queueIds = new Set(queue.map((t) => t.id));

  return (
    <div className="tab-page">
      <header className="page-head">
        <div className="head-title">Задачи</div>
        <button className="icon-btn" onClick={() => setAdding(true)} aria-label="Новая задача">
          ＋
        </button>
      </header>

      {error && <div className="error-banner">{error}</div>}

      <div className="list scroll">
        {queue.length > 0 && (
          <>
            <SectionTitle>Очередь · {queue.length}</SectionTitle>
            {queue.map((t) => (
              <TaskCard
                key={t.id}
                task={t}
                onOpen={() => setOpenTask(t)}
                onAct={(fn) => act(fn)}
                onRemoveQueue={() => act(() => invoke("todo_remove_from_queue", { id: t.id }))}
              />
            ))}
          </>
        )}

        <SectionTitle>В работе · {doing.length}</SectionTitle>
        {doing.length === 0 && <div className="empty small">Сейчас ничего не выполняется.</div>}
        {doing.map((t) => (
          <TaskCard
            key={t.id}
            task={t}
            onOpen={() => setOpenTask(t)}
            onAct={(fn) => act(fn)}
          />
        ))}

        <SectionTitle>Задачи · {rest.length}</SectionTitle>
        {rest.length === 0 && <div className="empty small">Задач нет — нажмите ＋.</div>}
        {rest.map((t) => (
          <TaskCard
            key={t.id}
            task={t}
            queued={queueIds.has(t.id)}
            onOpen={() => setOpenTask(t)}
            onAct={(fn) => act(fn)}
          />
        ))}

        <SectionTitle onClick={() => setShowDone((v) => !v)}>
          Завершённые · {done.length} {showDone ? "▾" : "▸"}
        </SectionTitle>
        {showDone &&
          done.map((t) => (
            <TaskCard key={t.id} task={t} onOpen={() => setOpenTask(t)} onAct={(fn) => act(fn)} />
          ))}
      </div>

      {openTask && (
        <TaskSheet
          task={tasks.find((t) => t.id === openTask.id) ?? openTask}
          workspaces={workspaces}
          types={types}
          onClose={() => setOpenTask(null)}
          onAct={act}
          onDelete={() => {
            setConfirmDelete(openTask);
            setOpenTask(null);
          }}
          onOpenChat={onOpenChat}
        />
      )}

      {adding && (
        <AddTaskSheet
          workspaces={workspaces}
          types={types}
          onClose={() => setAdding(false)}
          onAdded={() => {
            setAdding(false);
            refresh();
          }}
        />
      )}

      {confirmDelete && (
        <Confirm
          text={`Удалить задачу «${confirmDelete.title}»?`}
          onNo={() => setConfirmDelete(null)}
          onYes={() => {
            const t = confirmDelete;
            setConfirmDelete(null);
            act(() => invoke("todo_delete", { id: t.id }));
          }}
        />
      )}
    </div>
  );
}

function SectionTitle({ children, onClick }: { children: React.ReactNode; onClick?: () => void }) {
  return (
    <div className={`section-title ${onClick ? "clickable" : ""}`} onClick={onClick}>
      {children}
    </div>
  );
}

function TaskCard({
  task,
  queued,
  onOpen,
  onAct,
  onRemoveQueue,
}: {
  task: Task;
  queued?: boolean;
  onOpen: () => void;
  onAct: (fn: () => Promise<unknown>) => void;
  onRemoveQueue?: () => void;
}) {
  const wsName = task.workspace_path ? baseName(task.workspace_path) : null;
  return (
    <div className="row card" onClick={onOpen}>
      <div className="row-main">
        <div className="row-title">
          {task.pinned && <span title="вне очереди">📌</span>} {task.title}
        </div>
        <div className="row-sub">
          {task.task_type_name && <span className="badge">{task.task_type_name}</span>}
          {wsName && <span className="badge ws">{wsName}</span>}
          {task.model_id && <span className="badge">{task.model_id}</span>}
        </div>
        {task.current_stage && <div className="row-stage">→ {task.current_stage}</div>}
      </div>
      <div className="row-actions">
        {task.status === "todo" && (
          <button
            className="btn tiny"
            onClick={(e) => {
              e.stopPropagation();
              onAct(() => invoke("todo_start", { id: task.id }));
            }}
          >
            ▶ Запустить
          </button>
        )}
        {task.status === "doing" && (
          <button
            className="btn tiny ghost"
            onClick={(e) => {
              e.stopPropagation();
              onAct(() => invoke("todo_stop", { id: task.id }));
            }}
          >
            ■ Стоп
          </button>
        )}
        {queued && onRemoveQueue && (
          <button
            className="btn tiny ghost"
            onClick={(e) => {
              e.stopPropagation();
              onRemoveQueue();
            }}
          >
            Из очереди
          </button>
        )}
      </div>
    </div>
  );
}

function TaskSheet({
  task,
  workspaces,
  types,
  onClose,
  onAct,
  onDelete,
  onOpenChat,
}: {
  task: Task;
  workspaces: Workspace[];
  types: TaskType[];
  onClose: () => void;
  onAct: (fn: () => Promise<unknown>) => Promise<void>;
  onDelete: () => void;
  onOpenChat: (workspacePath: string | null, sessionId: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [title, setTitle] = useState(task.title);
  const [description, setDescription] = useState(task.description ?? "");
  const [prompt, setPrompt] = useState(task.prompt ?? "");
  const [wsPath, setWsPath] = useState(task.workspace_path ?? "");
  const [typeName, setTypeName] = useState(task.task_type_name ?? "");

  const save = () => {
    // task_type отправляем только непустым: пустая строка в patch не «стирает» тип
    const patch: Record<string, unknown> = {
      title,
      description: description || null,
      prompt: prompt || null,
      workspace_path: wsPath || null,
    };
    if (typeName.trim()) patch.task_type = typeName.trim();
    onAct(async () => {
      await invoke("todo_update", { id: task.id, patch });
    }).then(() => setEditing(false));
  };

  return (
    <Sheet title={task.title} onClose={onClose}>
      {!editing ? (
        <div className="task-detail">
          <div className="kv">
            <span>Статус</span>
            <b>{statusLabel(task.status)}</b>
          </div>
          {task.description && <p className="task-desc">{task.description}</p>}
          {task.prompt && (
            <div className="prompt-box">
              <div className="field-label">Промпт задачи</div>
              <pre>{task.prompt}</pre>
            </div>
          )}
          <div className="kv">
            <span>Проект</span>
            <b>{task.workspace_path ?? "—"}</b>
          </div>
          {task.task_type_name && (
            <div className="kv">
              <span>Тип</span>
              <b>{task.task_type_name}</b>
            </div>
          )}
          {task.model_id && (
            <div className="kv">
              <span>Модель</span>
              <b>{task.model_id}</b>
            </div>
          )}
          {task.plan_progress && (
            <div className="kv">
              <span>План</span>
              <b>{task.plan_progress}</b>
            </div>
          )}

          <div className="sheet-actions wrap">
            {task.status !== "done" && (
              <>
                {task.status === "todo" && (
                  <button className="btn" onClick={() => onAct(() => invoke("todo_start", { id: task.id }))}>
                    ▶ Запустить
                  </button>
                )}
                {task.status === "doing" && (
                  <button className="btn ghost" onClick={() => onAct(() => invoke("todo_stop", { id: task.id }))}>
                    ■ Остановить
                  </button>
                )}
                <button className="btn ghost" onClick={() => onAct(() => invoke("todo_complete", { id: task.id }))}>
                  ✓ Завершить
                </button>
                <button
                  className="btn ghost"
                  onClick={() => onAct(() => invoke("todo_pin", { id: task.id, pinned: !task.pinned }))}
                >
                  {task.pinned ? "📌 Убрать пин" : "📌 В приоритет"}
                </button>
              </>
            )}
            {task.session_id && (
              <button
                className="btn ghost"
                onClick={() => {
                  onClose();
                  onOpenChat(task.workspace_path, task.session_id!);
                }}
              >
                💬 Открыть чат
              </button>
            )}
            <button className="btn ghost" onClick={() => setEditing(true)}>
              ✎ Редактировать
            </button>
            <button className="btn danger ghost" onClick={onDelete}>
              Удалить
            </button>
          </div>
        </div>
      ) : (
        <div className="form">
          <Field label="Название">
            <input value={title} onChange={(e) => setTitle(e.target.value)} />
          </Field>
          <Field label="Описание">
            <textarea value={description} onChange={(e) => setDescription(e.target.value)} rows={2} />
          </Field>
          <Field label="Промпт (что сделать агенту)">
            <textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={3} />
          </Field>
          <Field label="Путь проекта (workspace)">
            <input
              value={wsPath}
              onChange={(e) => setWsPath(e.target.value)}
              list="mohm-ws-paths"
              placeholder="D:\AI\Documents\…"
            />
            <datalist id="mohm-ws-paths">
              {workspaces.map((w) => (
                <option key={w.id} value={w.path}>
                  {w.name}
                </option>
              ))}
            </datalist>
          </Field>
          <Field label="Тип задачи">
            <input value={typeName} onChange={(e) => setTypeName(e.target.value)} list="mohm-task-types" />
            <datalist id="mohm-task-types">
              {types.map((t) => (
                <option key={t.id} value={t.name} />
              ))}
            </datalist>
          </Field>
          <div className="sheet-actions">
            <button className="btn" onClick={save} disabled={!title.trim()}>
              Сохранить
            </button>
            <button className="btn ghost" onClick={() => setEditing(false)}>
              Отмена
            </button>
          </div>
        </div>
      )}
    </Sheet>
  );
}

function AddTaskSheet({
  workspaces,
  types,
  onClose,
  onAdded,
}: {
  workspaces: Workspace[];
  types: TaskType[];
  onClose: () => void;
  onAdded: () => void;
}) {
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [prompt, setPrompt] = useState("");
  const [wsPath, setWsPath] = useState("");
  const [typeName, setTypeName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    const input: TaskNew = {
      title: title.trim(),
      description: description.trim() || null,
      prompt: prompt.trim() || null,
      workspace_path: wsPath.trim() || null,
      task_type: typeName.trim() || null,
    };
    try {
      await invoke("todo_add", { input });
      onAdded();
    } catch (err) {
      setError(String((err as Error).message ?? err));
    }
  };

  return (
    <Sheet title="Новая задача" onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      <form className="form" onSubmit={submit}>
        <Field label="Название *">
          <input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus />
        </Field>
        <Field label="Описание">
          <textarea value={description} onChange={(e) => setDescription(e.target.value)} rows={2} />
        </Field>
        <Field label="Промпт (что сделать агенту)">
          <textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={3} />
        </Field>
        <Field label="Путь проекта">
          <input
            value={wsPath}
            onChange={(e) => setWsPath(e.target.value)}
            list="mohm-ws-paths-add"
            placeholder="пусто — без проекта"
          />
          <datalist id="mohm-ws-paths-add">
            {workspaces.map((w) => (
              <option key={w.id} value={w.path}>
                {w.name}
              </option>
            ))}
          </datalist>
        </Field>
        <Field label="Тип">
          <input value={typeName} onChange={(e) => setTypeName(e.target.value)} list="mohm-task-types-add" />
          <datalist id="mohm-task-types-add">
            {types.map((t) => (
              <option key={t.id} value={t.name} />
            ))}
          </datalist>
        </Field>
        <div className="sheet-actions">
          <button className="btn" type="submit" disabled={!title.trim()}>
            Создать
          </button>
          <button className="btn ghost" type="button" onClick={onClose}>
            Отмена
          </button>
        </div>
      </form>
    </Sheet>
  );
}

function statusLabel(s: string): string {
  return s === "todo" ? "к работе" : s === "doing" ? "в работе" : "завершена";
}

function baseName(p: string): string {
  const parts = p.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || p;
}
