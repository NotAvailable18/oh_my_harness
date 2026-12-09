import { FormEvent, useCallback, useEffect, useState } from "react";
import { invoke } from "../lib/api";
import type { Note } from "../lib/types";
import { Confirm, Field, Sheet } from "./Sheet";

/** Вкладка «Заметки»: поиск, список, редактор. */
export default function NotesTab() {
  const [notes, setNotes] = useState<Note[]>([]);
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<Note | null>(null);
  const [creating, setCreating] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<Note | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async (q?: string) => {
    try {
      setNotes(await invoke<Note[]>("notes_list", q ? { query: q } : {}));
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  // поиск с дебаунсом
  useEffect(() => {
    const t = setTimeout(() => refresh(query.trim() || undefined), 300);
    return () => clearTimeout(t);
  }, [query, refresh]);

  return (
    <div className="tab-page">
      <header className="page-head">
        <input
          className="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Поиск заметок…"
        />
        <button className="icon-btn" onClick={() => setCreating(true)} aria-label="Новая заметка">
          ＋
        </button>
      </header>

      {error && <div className="error-banner">{error}</div>}

      <div className="list scroll">
        {notes.length === 0 && <div className="empty">Заметок нет.</div>}
        {notes.map((n) => (
          <div key={n.id} className="row" onClick={() => setOpen(n)}>
            <div className="row-main">
              <div className="row-title">{n.title || "(без названия)"}</div>
              <div className="row-sub">{snippet(n.content)}</div>
              {n.tags.length > 0 && (
                <div className="row-sub tags">
                  {n.tags.map((t) => (
                    <span key={t} className="badge">
                      #{t}
                    </span>
                  ))}
                </div>
              )}
            </div>
          </div>
        ))}
      </div>

      {open && (
        <NoteEditor
          note={open}
          onClose={() => setOpen(null)}
          onSaved={() => {
            setOpen(null);
            refresh(query.trim() || undefined);
          }}
          onDelete={() => {
            setConfirmDelete(open);
            setOpen(null);
          }}
        />
      )}

      {creating && (
        <NoteEditor
          note={null}
          onClose={() => setCreating(false)}
          onSaved={() => {
            setCreating(false);
            refresh(query.trim() || undefined);
          }}
        />
      )}

      {confirmDelete && (
        <Confirm
          text={`Удалить заметку «${confirmDelete.title || "без названия"}»?`}
          onNo={() => setConfirmDelete(null)}
          onYes={async () => {
            try {
              await invoke("notes_delete", { id: confirmDelete.id });
              refresh(query.trim() || undefined);
            } catch (e) {
              setError(String((e as Error).message ?? e));
            }
            setConfirmDelete(null);
          }}
        />
      )}
    </div>
  );
}

function NoteEditor({
  note,
  onClose,
  onSaved,
  onDelete,
}: {
  note: Note | null;
  onClose: () => void;
  onSaved: () => void;
  onDelete?: () => void;
}) {
  const [title, setTitle] = useState(note?.title ?? "");
  const [content, setContent] = useState(note?.content ?? "");
  const [tags, setTags] = useState((note?.tags ?? []).join(", "));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async (e?: FormEvent) => {
    e?.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    const tagList = tags
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
    try {
      if (note) {
        await invoke("notes_update", { id: note.id, title, content, tags: tagList });
      } else {
        await invoke("notes_create", { title, content, tags: tagList });
      }
      onSaved();
    } catch (err) {
      setError(String((err as Error).message ?? err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Sheet title={note ? "Заметка" : "Новая заметка"} onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      <form className="form" onSubmit={save}>
        <Field label="Название">
          <input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus={!note} />
        </Field>
        <Field label="Текст">
          <textarea value={content} onChange={(e) => setContent(e.target.value)} rows={10} />
        </Field>
        <Field label="Теги (через запятую)">
          <input value={tags} onChange={(e) => setTags(e.target.value)} placeholder="идеи, работа" />
        </Field>
        <div className="sheet-actions wrap">
          <button className="btn" type="submit" disabled={busy}>
            Сохранить
          </button>
          <button className="btn ghost" type="button" onClick={onClose}>
            Отмена
          </button>
          {onDelete && (
            <button className="btn danger ghost" type="button" onClick={onDelete}>
              Удалить
            </button>
          )}
        </div>
      </form>
    </Sheet>
  );
}

function snippet(s: string): string {
  const one = s.replace(/\s+/g, " ").trim();
  return one.length > 90 ? `${one.slice(0, 90)}…` : one;
}