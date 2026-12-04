import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { Note } from "../types";

/** Глобальные Заметки: список, поиск, превью, Новая / Редактировать / Удалить. */
export default function NotesPanel({ backend }: { backend: Backend }) {
  const [notes, setNotes] = useState<Note[]>([]);
  const [query, setQuery] = useState("");
  const [editing, setEditing] = useState<Note | "new" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [confirmDel, setConfirmDel] = useState<Note | null>(null);

  function reload(q: string = query) {
    backend.notesList(q || null).then(setNotes).catch((e) => setErr(String(e)));
  }
  useEffect(() => {
    reload("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  async function del(n: Note) {
    try {
      await backend.notesDelete(n.id);
      setConfirmDel(null);
      reload();
    } catch (e) {
      setErr(String(e));
    }
  }

  return (
    <section className="main notes-panel">
      <header className="head">
        <h1>Заметки</h1>
        <div className="right">
          <input
            className="notes-search"
            value={query}
            placeholder="поиск по title/content/tags…"
            onChange={(e) => {
              setQuery(e.target.value);
              reload(e.target.value);
            }}
          />
          <button className="pill on" onClick={() => setEditing("new")}>＋ Новая</button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      <div className="notes-list">
        {notes.length === 0 && <div className="notes-empty">{query ? "ничего не найдено" : "заметок пока нет"}</div>}
        {notes.map((n) => (
          <div key={n.id} className="note-card" onClick={() => setEditing(n)}>
            <div className="note-title">{n.title || "(без заголовка)"}</div>
            <div className="note-preview">{n.content.slice(0, 160)}{n.content.length > 160 ? "…" : ""}</div>
            <div className="note-tags">
              {n.tags.map((t) => (
                <span key={t} className="badge">{t}</span>
              ))}
              <span className="note-date">{new Date(n.updated_at).toLocaleString()}</span>
              <button
                className="danger"
                onClick={(e) => {
                  e.stopPropagation();
                  setConfirmDel(n);
                }}
              >
                🗑
              </button>
            </div>
          </div>
        ))}
      </div>

      {editing && (
        <NoteModal
          backend={backend}
          note={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
        />
      )}

      {confirmDel && (
        <div className="dlg-back" onClick={() => setConfirmDel(null)}>
          <div className="dlg" onClick={(e) => e.stopPropagation()}>
            <h2>Удалить заметку?</h2>
            <p className="note-del-body">«{confirmDel.title}» будет удалена безвозвратно.</p>
            <div className="modal-foot">
              <button className="pill" onClick={() => setConfirmDel(null)}>Отмена</button>
              <button className="pill danger" onClick={() => void del(confirmDel)}>Удалить</button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

function NoteModal({
  backend,
  note,
  onClose,
  onSaved,
}: {
  backend: Backend;
  note: Note | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(note?.title ?? "");
  const [content, setContent] = useState(note?.content ?? "");
  const [tags, setTags] = useState((note?.tags ?? []).join(", "));
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  async function save() {
    setBusy(true);
    try {
      const tagList = tags.split(",").map((t) => t.trim()).filter(Boolean);
      if (note) await backend.notesUpdate(note.id, { title: title.trim(), content, tags: tagList });
      else await backend.notesCreate(title.trim() || "(без заголовка)", content, tagList);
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
        <h2>{note ? "Заметка" : "Новая заметка"}</h2>
        <label>Заголовок<input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus /></label>
        <label>Текст<textarea value={content} rows={10} onChange={(e) => setContent(e.target.value)} /></label>
        <label>Теги (через запятую)<input value={tags} onChange={(e) => setTags(e.target.value)} /></label>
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
