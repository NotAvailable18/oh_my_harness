import { FormEvent, useEffect, useState } from "react";
import { invoke } from "../lib/api";
import type { ArchivedWorkspace, Workspace } from "../lib/types";
import { Confirm, Field, Sheet } from "./Sheet";

/** Управление проектами: выбор, добавление по пути, архив. */
export default function ProjectsSheet({
  workspaces,
  activeWsId,
  onPick,
  onChanged,
  onClose,
}: {
  workspaces: Workspace[];
  activeWsId: string | null;
  onPick: (id: string) => void;
  onChanged: () => void;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<"list" | "add" | "archive">("list");
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [archives, setArchives] = useState<ArchivedWorkspace[] | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<Workspace | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (mode === "archive") {
      invoke<ArchivedWorkspace[]>("list_archives")
        .then(setArchives)
        .catch((e) => setError(String(e.message ?? e)));
    }
  }, [mode]);

  const add = async (e: FormEvent) => {
    e.preventDefault();
    if (!path.trim()) return;
    setError(null);
    try {
      const ws = await invoke<Workspace>("add_workspace", {
        path: path.trim(),
        name: name.trim() || null,
      });
      onChanged();
      onPick(ws.id);
      onClose();
    } catch (err) {
      setError(String((err as Error).message ?? err));
    }
  };

  return (
    <Sheet title={mode === "add" ? "Новый проект" : mode === "archive" ? "Архив" : "Проекты"} onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      {mode === "list" && (
        <>
          <div className="list">
            {workspaces.length === 0 && <div className="empty">Проектов нет — добавьте путь к папке.</div>}
            {workspaces.map((w) => (
              <div
                key={w.id}
                className={`row ${w.id === activeWsId ? "active" : ""}`}
                onClick={() => {
                  onPick(w.id);
                  onClose();
                }}
              >
                <div className="row-main">
                  <div className="row-title">
                    {w.icon ? <span className="ws-icon">{w.icon}</span> : null}
                    {w.name}
                  </div>
                  <div className="row-sub">{w.path}</div>
                </div>
                <button
                  className="icon-btn"
                  aria-label="Удалить проект"
                  onClick={(e) => {
                    e.stopPropagation();
                    setConfirmRemove(w);
                  }}
                >
                  🗑
                </button>
              </div>
            ))}
          </div>
          <div className="sheet-actions">
            <button className="btn" onClick={() => setMode("add")}>
              ＋ Добавить проект
            </button>
            <button className="btn ghost" onClick={() => setMode("archive")}>
              Архив
            </button>
          </div>
        </>
      )}
      {mode === "add" && (
        <form onSubmit={add} className="form">
          <Field label="Путь к папке проекта">
            <input
              value={path}
              onChange={(e) => setPath(e.target.value)}
              placeholder="D:\AI\Documents\my-project"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
            />
          </Field>
          <Field label="Название (необязательно)">
            <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Из пути" />
          </Field>
          <div className="sheet-actions">
            <button className="btn" type="submit" disabled={!path.trim()}>
              Добавить
            </button>
            <button className="btn ghost" type="button" onClick={() => setMode("list")}>
              Назад
            </button>
          </div>
        </form>
      )}
      {mode === "archive" && (
        <>
          <div className="list">
            {(archives ?? []).length === 0 && <div className="empty">Архив пуст.</div>}
            {(archives ?? []).map((a) => (
              <div key={a.id} className="row">
                <div className="row-main">
                  <div className="row-title">{a.name}</div>
                  <div className="row-sub">
                    {a.sessions} сессий · {a.path}
                  </div>
                </div>
                <button
                  className="btn tiny ghost"
                  onClick={async () => {
                    try {
                      await invoke("restore_workspace", { id: a.id });
                      onChanged();
                      setArchives(await invoke<ArchivedWorkspace[]>("list_archives"));
                    } catch (e) {
                      setError(String((e as Error).message ?? e));
                    }
                  }}
                >
                  Вернуть
                </button>
              </div>
            ))}
          </div>
          <div className="sheet-actions">
            <button className="btn ghost" onClick={() => setMode("list")}>
              Назад
            </button>
          </div>
        </>
      )}
      {confirmRemove && (
        <Confirm
          text={`Удалить проект «${confirmRemove.name}» из списка? Папка на диске останется, сессии — в архиве данных.`}
          onNo={() => setConfirmRemove(null)}
          onYes={async () => {
            try {
              await invoke("remove_workspace", { id: confirmRemove.id });
              onChanged();
            } catch (e) {
              setError(String((e as Error).message ?? e));
            }
            setConfirmRemove(null);
          }}
        />
      )}
    </Sheet>
  );
}