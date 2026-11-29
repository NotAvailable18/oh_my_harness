import { useState } from "react";
import { isTauri, type Backend } from "../lib/bridge";
import type { Workspace } from "../types";

interface Props {
  backend: Backend;
  onClose: () => void;
  onCreated: (ws: Workspace) => void;
}

const ICONS = ["⧉", "▤", "◈", "✦", "⬢", "⌘", "☘", "⚙", "♜", "⛵", "⌬", "✂"];

/** Полноценное окно создания проекта: имя, рабочая директория (пикер Windows), иконка. */
export default function ProjectDialog(p: Props) {
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [icon, setIcon] = useState("⧉");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const dirName = path.split(/[\\/]/).filter(Boolean).pop() ?? "";

  async function browse() {
    setError(null);
    // нативный пикер есть только в Tauri; в браузерном превью честно об этом говорим
    if (!isTauri()) {
      setError("Пикер папок работает в нативном окне (npm run tauri dev). В превью веди путь вручную.");
      return;
    }
    try {
      const dir = await p.backend.pickFolder();
      if (!dir) return;
      setPath(dir);
      if (!name) setName(dir.split(/[\\/]/).filter(Boolean).pop() ?? "");
    } catch (e) {
      setError(String(e));
    }
  }

  async function create() {
    const dir = path.trim();
    if (!dir) {
      setError("Укажи рабочую директорию");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const ws = await p.backend.addWorkspace(dir, name.trim() || undefined, icon);
      p.onCreated(ws);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="backdrop" onClick={p.onClose}>
      <div className="modal project" onClick={(e) => e.stopPropagation()}>
        <div className="set-head">
          <span className="glyph-preview">{icon}</span>
          <h2>Новый проект</h2>
          <button className="x" title="Закрыть" onClick={p.onClose}>
            ✕
          </button>
        </div>

        <div className="field">
          <label>Название</label>
          <input
            type="text"
            value={name}
            placeholder={dirName || "например, pet-project"}
            onChange={(e) => setName(e.target.value)}
          />
        </div>

        <div className="field">
          <label>Рабочая директория</label>
          <div className="path-row">
            <input
              type="text"
              value={path}
              placeholder="D:\\AI\\documents\\my-project"
              onChange={(e) => setPath(e.target.value)}
            />
            <button className="btn" onClick={browse} disabled={busy} title="Пикер папок Windows">
              Обзор…
            </button>
          </div>
        </div>

        <div className="field">
          <label>Иконка</label>
          <div className="icon-row">
            {ICONS.map((g) => (
              <button key={g} className={g === icon ? "on" : ""} title={g} onClick={() => setIcon(g)}>
                {g}
              </button>
            ))}
          </div>
        </div>

        {error && <div className="warn-note">⚠ {error}</div>}

        <div className="set-actions">
          <button className="btn primary" disabled={busy} onClick={create}>
            {busy ? "создаю…" : "Создать проект"}
          </button>
          <button className="btn" onClick={p.onClose}>
            Отмена
          </button>
        </div>
      </div>
    </div>
  );
}
