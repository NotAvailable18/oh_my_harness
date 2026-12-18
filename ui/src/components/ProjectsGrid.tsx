import { useMemo, useState } from "react";
import type { Task, Workspace } from "../types";

/** склонение «задача/задачи/задач» */
function plural(n: number): string {
  const m10 = n % 10;
  const m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return "задача";
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return "задачи";
  return "задач";
}

const COVERS = ["cover-v1", "cover-v2", "cover-v3", "cover-v4"];

interface Props {
  workspaces: Workspace[];
  tasks: Task[];
  onOpen: (id: string) => void;
  onAdd: () => void;
}

/** Главный экран «Проекты» в стиле мокапа UI_Plan: сетка карточек с
 *  градиентными обложками, бейджами задач и пунктирной карточкой создания. */
export default function ProjectsGrid(p: Props) {
  const [q, setQ] = useState("");
  const list = useMemo(() => {
    const s = q.trim().toLowerCase();
    if (!s) return p.workspaces;
    return p.workspaces.filter(
      (w) => w.name.toLowerCase().includes(s) || w.path.toLowerCase().includes(s),
    );
  }, [p.workspaces, q]);

  return (
    <div className="home">
      <div className="home-head">
        <div className="home-titles">
          <h1>Проекты</h1>
          <p>Ваши проекты и рабочие пространства</p>
        </div>
        <input
          className="home-search"
          type="text"
          placeholder="Поиск по проектам…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        <button className="btn primary home-new" onClick={p.onAdd}>
          + Новый проект
        </button>
      </div>
      <div className="pgrid">
        <button className="pgrid-create" onClick={p.onAdd}>
          <span className="plus" aria-hidden="true">
            +
          </span>
          <span className="t">Создать проект</span>
          <span className="d">Начните новый проект с Moh</span>
        </button>
        {list.map((w, i) => {
          const open = p.tasks.filter((t) => t.workspace_path === w.path && t.status !== "done");
          const busy = open.some((t) => t.status === "doing" || t.queue_position != null);
          return (
            <button key={w.id} className="pgrid-card" onClick={() => p.onOpen(w.id)}>
              <span className={`pgrid-cover ${COVERS[i % COVERS.length]}`} aria-hidden="true">
                {w.icon ?? "⧉"}
              </span>
              <span className="pgrid-body">
                <span className="pgrid-name">{w.name}</span>
                <span className="pgrid-path">{w.path}</span>
                <span className="pgrid-badges">
                  {busy && <span className="pgrid-badge ok">Активен</span>}
                  <span className="pgrid-badge">
                    {open.length} {plural(open.length)}
                  </span>
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}