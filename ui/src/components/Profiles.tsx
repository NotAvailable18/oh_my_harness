import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { McpServer, Profile } from "../types";

interface Props {
  backend: Backend;
  /** профиль по умолчанию для новых чатов */
  defaultId: string;
  onDefault: (id: string) => Promise<void>;
  busy: boolean;
  setBusy: (b: boolean) => void;
}

const ID_RE = /^[a-z][a-z0-9_-]*$/;

/** Имя/описание/системный промпт/галочки инструментов — всё правится здесь. */
export default function Profiles(p: Props) {
  const [list, setList] = useState<Profile[]>([]);
  const [tools, setTools] = useState<string[]>([]);
  const [servers, setServers] = useState<McpServer[]>([]);
  const [view, setView] = useState<"list" | "edit">("list");
  const [form, setForm] = useState<Profile | null>(null);
  const [isNew, setIsNew] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    p.backend.listProfiles().then(setList).catch((e) => setMessage(String(e)));
    p.backend.listTools().then(setTools).catch(() => setTools([]));
    p.backend.listMcp().then(setServers).catch(() => setServers([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function startNew() {
    setIsNew(true);
    setForm({ id: "", name: "", description: "", prompt: "", tools: [], mcp: [], builtin: false });
    setView("edit");
  }

  function startEdit(pr: Profile) {
    setIsNew(false);
    setForm(structuredClone(pr));
    setView("edit");
  }

  async function commit() {
    if (!form) return;
    if (!ID_RE.test(form.id)) {
      setMessage("id: строчные буквы/цифры/-/_, начинать с буквы");
      return;
    }
    if (!form.name.trim()) {
      setMessage("нужно название");
      return;
    }
    p.setBusy(true);
    try {
      const saved = await p.backend.saveProfile({
        ...form,
        prompt: form.prompt?.trim() ? form.prompt : null,
        tools: form.tools.filter(Boolean),
        mcp: (form.mcp ?? []).filter(Boolean),
      });
      setList(await p.backend.listProfiles());
      setView("list");
      setForm(null);
      setMessage(null);
      void saved;
    } catch (e) {
      setMessage(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  async function remove(pr: Profile) {
    p.setBusy(true);
    try {
      await p.backend.deleteProfile(pr.id);
      setList(await p.backend.listProfiles());
    } catch (e) {
      setMessage(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  if (view === "edit" && form) {
    return (
      <div className="pf-edit">
        <div className="grid2">
          <div className="field">
            <label>Id</label>
            <input
              type="text"
              value={form.id}
              disabled={!isNew}
              placeholder="gui-tester"
              onChange={(e) => setForm({ ...form, id: e.target.value })}
            />
          </div>
          <div className="field">
            <label>Название</label>
            <input type="text" value={form.name} placeholder="Тестировщик UI" onChange={(e) => setForm({ ...form, name: e.target.value })} />
          </div>
        </div>
        <div className="field">
          <label>Описание (видно в пикере профиля)</label>
          <input type="text" value={form.description} placeholder="Собирает GUI и снимает окно" onChange={(e) => setForm({ ...form, description: e.target.value })} />
        </div>
        <div className="field">
          <label>
            Системный промпт
            <button
              className="link"
              title="Убрать свой текст — ядро подставит базовый промпт"
              onClick={() => setForm({ ...form, prompt: "" })}
            >
              базовый промпт ядра
            </button>
          </label>
          <textarea
            className="pf-prompt"
            value={form.prompt ?? ""}
            placeholder="Пусто = базовый промпт ядра (правила + harness.md)."
            onChange={(e) => setForm({ ...form, prompt: e.target.value })}
            spellCheck={false}
          />
        </div>
        <div className="field">
          <label>
            Инструменты
            <button
              className="link"
              onClick={() => setForm({ ...form, tools: [] })}
              title="Пустой список = все инструменты ядра"
            >
              все
            </button>
          </label>
          <div className="checks tools">
            {tools.map((t) => (
              <label className="chk" key={t}>
                <input
                  type="checkbox"
                  checked={form.tools.includes(t)}
                  onChange={(e) =>
                    setForm({
                      ...form,
                      tools: e.target.checked ? [...form.tools, t] : form.tools.filter((x) => x !== t),
                    })
                  }
                />
                <code>{t}</code>
              </label>
            ))}
          </div>
          <p className="set-sub">
            Динамические инструменты — не чекбоксы профиля, выдаются по ходу:{" "}
            <code>spawn_subagent</code>, <code>subagent_status</code>, <code>subagent_chat</code>,{" "}
            <code>subagent_send</code>, <code>subagent_wait</code>, <code>subagent_stop</code> — когда в
            чате включена галка «Командная работа»; <code>list_skills</code>, <code>load_skill</code> —
            когда в проекте есть скилы.
          </p>
          <p className="set-sub">
            {form.tools.length === 0
              ? "Ничего не снято — доступны все инструменты, включая exec и запись файлов."
              : `Разрешено ${form.tools.length} из ${tools.length}: ${form.tools.join(", ")}. Остальные модель не увидит, а вызов вернёт ошибку.`}
          </p>
        </div>
        <div className="field">
          <label>
            MCP-серверы
            <button className="link" onClick={() => setForm({ ...form, mcp: [] })} title="Пустой список — MCP не попадает в контекст">
              ничего
            </button>
          </label>
          {servers.length === 0 ? (
            <p className="set-sub">Серверов нет — добавь их во вкладке MCP.</p>
          ) : (
            <div className="checks tools">
              {servers.map((s) => (
                <label className="chk" key={s.id}>
                  <input
                    type="checkbox"
                    checked={(form.mcp ?? []).includes(s.id)}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        mcp: e.target.checked
                          ? [...(form.mcp ?? []), s.id]
                          : (form.mcp ?? []).filter((x) => x !== s.id),
                      })
                    }
                  />
                  <code>{s.id}</code>
                  <span className="mcp-count">{s.tools.length}</span>
                </label>
              ))}
            </div>
          )}
          <p className="set-sub">
            {(form.mcp ?? []).length === 0
              ? "MCP выключен: схемы серверов не попадают в запрос модели и не тратят контекст."
              : `Включено ${(form.mcp ?? []).length} из ${servers.length}: ${(form.mcp ?? []).join(", ")} — ` +
                `${(form.mcp ?? []).reduce((n, id) => n + (servers.find((s) => s.id === id)?.tools.length ?? 0), 0)} схем инструментов пойдут в контекст этого профиля.`}
          </p>
        </div>
        <div className="row-actions">
          <button className="btn primary" disabled={p.busy} onClick={commit}>
            Сохранить профиль
          </button>
          <button
            className="btn"
            onClick={() => {
              setView("list");
              setForm(null);
              setMessage(null);
            }}
          >
            Отмена
          </button>
        </div>
        {message && <div className="warn-note">⚠ {message}</div>}
      </div>
    );
  }

  return (
    <>
      <div className="sec-head">
        <p className="set-sub">
          Профиль = системный промпт + набор инструментов. Выбор фиксируется в чате при первом
          сообщении; для нового чата — пикер в шапке.
        </p>
        <button className="btn primary add-wide" onClick={startNew}>
          ＋ Новый профиль
        </button>
      </div>
      {list.map((pr) => (
        <div className="pf-row" key={pr.id}>
          <label className="pf-pick" title="Профиль по умолчанию для новых чатов">
            <input
              type="radio"
              name="profile-of-default"
              checked={pr.id === p.defaultId}
              onChange={() => void p.onDefault(pr.id)}
            />
          </label>
          <div className="pf-main">
            <b>{pr.name}</b>
            <span className="pf-id">{pr.id}</span>
            {pr.builtin && <span className="chip">встроенный</span>}
            <p className="pf-desc">{pr.description}</p>
            <p className="pf-tools">{pr.tools.length ? pr.tools.join(" · ") : "все инструменты"}</p>
            <p className="pf-tools mcp-line">
              {(pr.mcp ?? []).length ? `MCP: ${pr.mcp!.join(" · ")}` : "MCP: выключен"}</p>
            {pr.prompt && <pre className="pf-prev">{pr.prompt.slice(0, 180)}{pr.prompt.length > 180 ? "…" : ""}</pre>}
          </div>
          <div className="pf-acts">
            <button className="btn" onClick={() => startEdit(pr)}>
              Править
            </button>
            {!pr.builtin && (
              <button className="btn danger" disabled={p.busy} onClick={() => remove(pr)} title="Удалить профиль">
                🗑
              </button>
            )}
          </div>
        </div>
      ))}
      {message && <div className="warn-note">⚠ {message}</div>}
    </>
  );
}
