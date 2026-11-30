import { useState } from "react";
import type { Backend } from "../lib/bridge";
import type { GuiSettings, ModelInfo, Provider, ReasoningLevel } from "../types";

interface Props {
  draft: GuiSettings;
  patch: (mut: (s: GuiSettings) => void) => void;
  persist: () => Promise<void>;
  backend: Backend;
  busy: boolean;
  setBusy: (v: boolean) => void;
}

const PRESETS: { id: string; name: string; base_url: string; protocol: string; env?: string; key?: string }[] = [
  { id: "llamacpp", name: "llama.cpp", base_url: "http://127.0.0.1:8080/v1", protocol: "openai", key: "local" },
  { id: "ollama", name: "Ollama", base_url: "http://127.0.0.1:11434/v1", protocol: "openai", key: "ollama" },
  { id: "deepseek", name: "DeepSeek", base_url: "https://api.deepseek.com/v1", protocol: "openai", env: "DEEPSEEK_API_KEY" },
  { id: "openai", name: "OpenAI", base_url: "https://api.openai.com/v1", protocol: "openai", env: "OPENAI_API_KEY" },
  { id: "openrouter", name: "OpenRouter", base_url: "https://openrouter.ai/api/v1", protocol: "openai", env: "OPENROUTER_API_KEY" },
  { id: "anthropic", name: "Anthropic", base_url: "https://api.anthropic.com/v1", protocol: "anthropic" },
  { id: "gemini", name: "Google Gemini", base_url: "https://generativelanguage.googleapis.com/v1beta/openai", protocol: "gemini" },
];

const PROTOCOLS = [
  { v: "openai", label: "OpenAI Chat Completions" },
  { v: "anthropic", label: "Anthropic Messages" },
  { v: "gemini", label: "Gemini generateContent" },
];

const LEVEL_NAMES = ["off", "low", "medium", "high", "minimal", "xhigh"];
const DEFAULT_LEVELS = (): ReasoningLevel[] => ["off", "low", "medium", "high"].map((l) => ({ level: l, api_value: l }));

const newBlank = (): Provider => ({
  id: "",
  name: "",
  base_url: "",
  api_key: null,
  api_key_env: null,
  models: [],
  selected_model: null,
  send_images: null,
  protocol: "openai",
  kind: "custom",
});

/**
 * Один цельный экран, как в DeepSeek: список провайдеров, а редактор формы и каталог
 * моделей раскрываются прямо под карточкой (панель растёт вниз и скроллится),
 * без отдельных «видов», из которых надо выходить.
 */
export default function Providers(p: Props) {
  /** id провайдера с открытой формой или "new" — форма добавления внизу списка */
  const [openForm, setOpenForm] = useState<string | null>(null);
  /** id провайдера с открытым каталогом моделей */
  const [openCatalog, setOpenCatalog] = useState<string | null>(null);
  const [mode, setMode] = useState<"preset" | "custom">("custom");
  const [preset, setPreset] = useState(PRESETS[0]);
  const [form, setForm] = useState<Provider>(newBlank());
  // какая карточка модели в каталоге раскрыта
  const [openId, setOpenId] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  /** false — сообщение успехом, а не ошибкой */
  const [bad, setBad] = useState(true);
  // провайдер, автосохранённый ради загрузки списка моделей; при «Отмена» он убирается
  const [ghost, setGhost] = useState<string | null>(null);

  const provider = (id: string | null) => p.draft.providers.find((x) => x.id === id);
  const note = (text: string | null, isBad = true) => {
    setMessage(text);
    setBad(isBad);
  };
  const setIn = (id: string, mut: (pr: Provider) => void) =>
    p.patch((s) => {
      const pr = s.providers.find((x) => x.id === id);
      if (pr) mut(pr);
    });

  function startAdd() {
    setForm(newBlank());
    setMode("preset");
    setPreset(PRESETS[0]);
    setOpenCatalog(null);
    setOpenForm("new");
    note(null);
  }

  function startEdit(id: string) {
    const pr = provider(id);
    if (!pr) return;
    setForm(structuredClone(pr));
    setMode("custom");
    setOpenCatalog(null);
    setOpenForm(openForm === id ? null : id);
    note(null);
  }

  function toggleCatalog(id: string) {
    setOpenForm(null);
    setOpenCatalog(openCatalog === id ? null : id);
    setOpenId(null);
    note(null);
  }

  function applyPreset(next: (typeof PRESETS)[number]) {
    setPreset(next);
    setForm((f) => ({
      ...f,
      name: next.name,
      base_url: next.base_url,
      protocol: next.protocol,
      api_key_env: next.env ?? null,
      api_key: next.key ?? f.api_key,
    }));
  }

  function idValid(id: string) {
    return /^[a-z][a-z0-9_-]*$/.test(id);
  }

  async function commitForm() {
    const editing = openForm && openForm !== "new" ? openForm : null;
    if (!idValid(form.id)) {
      note("ID провайдера: строчные буквы, начинать с буквы (например acme-gateway)");
      return;
    }
    if (!form.name.trim()) {
      note("Нужно отображаемое имя");
      return;
    }
    // черновик, автосохранённый ради /models (ghost), — это мы сами, а не чужой провайдер
    const keep = editing ?? ghost ?? form.id;
    if (p.draft.providers.some((x) => x.id === form.id && x.id !== keep)) {
      note(`провайдер «${form.id}» уже есть`);
      return;
    }
    const adding = !editing && ghost !== form.id;
    p.patch((s) => {
      const entry: Provider = editing ? { ...form, id: editing } : { ...form, kind: "custom" };
      const i = s.providers.findIndex((x) => x.id === entry.id);
      if (i >= 0) s.providers[i] = entry;
      else s.providers.push(entry);
      if (!s.active_provider) s.active_provider = entry.id;
      if (s.active_provider === entry.id && entry.selected_model) s.selected_model = entry.selected_model;
    });
    setGhost(null);
    note(adding ? `провайдер «${form.name}» добавлен` : `провайдер «${form.name}» сохранён`, false);
    setOpenForm(null);
    await save();
  }

  async function save() {
    p.setBusy(true);
    try {
      await p.persist();
    } catch (e) {
      note(String(e));
    } finally {
      p.setBusy(false);
    }
  }

  async function remove(id: string) {
    p.patch((s) => {
      s.providers = s.providers.filter((x) => x.id !== id);
      if (s.active_provider === id) s.active_provider = s.providers[0]?.id ?? "";
      if (s.selected_model && !s.providers.some((x) => x.models.some((m) => m.id === s.selected_model))) s.selected_model = null;
    });
    if (openForm === id) setOpenForm(null);
    if (openCatalog === id) setOpenCatalog(null);
    await save();
  }

  async function fetchInto(id: string, base?: ModelInfo[]) {
    p.setBusy(true);
    note(null);
    const old = base ?? provider(id)?.models ?? [];
    try {
      await p.persist();
      const fetched = await p.backend.fetchModels(id);
      const merged = fetched.map((m) => {
        const prev = old.find((x) => x.id === m.id);
        return prev
          ? {
              ...m,
              display: prev.display,
              max_output: prev.max_output,
              images: prev.images ?? m.images,
              audio: prev.audio ?? m.audio,
              reasoning_enabled: prev.reasoning_enabled,
              reasoning_levels: prev.reasoning_levels,
            }
          : m;
      });
      p.patch((s) => {
        const pr = s.providers.find((x) => x.id === id);
        if (!pr) return;
        pr.models = merged;
        if (!pr.selected_model) pr.selected_model = merged[0]?.id ?? null;
      });
      if (openForm && (openForm === id || (openForm === "new" && form.id === id))) {
        setForm((f) => ({ ...f, models: merged, selected_model: f.selected_model ?? merged[0]?.id ?? null }));
      }
      note(`загружено моделей: ${merged.length}`, false);
    } catch (e) {
      note(`ошибка загрузки: ${String(e)}`);
    } finally {
      p.setBusy(false);
    }
  }

  /** в форме сначала сохраняем черновик, иначе Rust не найдёт его в settings.json */
  async function loadInForm() {
    if (!idValid(form.id)) {
      note("Для загрузки заполни ID провайдера");
      return;
    }
    p.patch((s) => {
      const i = s.providers.findIndex((x) => x.id === form.id);
      if (i >= 0) s.providers[i] = { ...form, id: form.id };
      else {
        s.providers.push({ ...form, kind: "custom" });
        setGhost(form.id);
      }
    });
    await fetchInto(form.id, form.models);
  }

  /** закрыть форму без создания: убирает черновик, сохранённый только ради /models */
  function cancelForm() {
    if (ghost) {
      const drop = ghost;
      setGhost(null);
      p.patch((s) => {
        const i = s.providers.findIndex((x) => x.id === drop);
        if (i >= 0) s.providers.splice(i, 1);
        if (s.active_provider === drop) s.active_provider = s.providers[0]?.id ?? null;
      });
    }
    note(null);
    setOpenForm(null);
  }

  /* ---------- форма (раскрывается под карточкой или внизу списка) ---------- */
  function formCard() {
    const editing = openForm && openForm !== "new" ? openForm : null;
    return (
      <div className="pinline">
        <div className="ptabs">
          <button className={mode === "preset" ? "on" : ""} onClick={() => setMode("preset")}>
            Готовый провайдер
          </button>
          <button className={mode === "custom" ? "on" : ""} onClick={() => setMode("custom")}>
            Своя модель API
          </button>
        </div>
        <p className="set-sub">
          Relay, self-хостинг или любой OpenAI-, Anthropic-, Gemini-совместимый эндпоинт: baseUrl, протокол и модели.
        </p>

        {mode === "preset" && (
          <div className="field">
            <label>Пресет</label>
            <div className="preset-row">
              {PRESETS.map((x) => (
                <button key={x.id} className={preset.id === x.id ? "on" : ""} onClick={() => applyPreset(x)}>
                  {x.name}
                </button>
              ))}
            </div>
          </div>
        )}

        <div className="field">
          <label>ID провайдера</label>
          <input
            type="text"
            value={form.id}
            placeholder="acme-gateway"
            disabled={!!editing}
            onChange={(e) => setForm((f) => ({ ...f, id: e.target.value.trim().toLowerCase() }))}
          />
          <span className="hint">строчный идентификатор, начинать с буквы — используется в запросах и в имени ключа</span>
        </div>
        <div className="field">
          <label>Отображаемое имя</label>
          <input type="text" value={form.name} placeholder="Название" onChange={(e) => setForm((f) => ({ ...f, name: e.target.value }))} />
        </div>
        <div className="field">
          <label>Base URL</label>
          <input
            type="text"
            value={form.base_url}
            placeholder="https://gateway.example/v1"
            onChange={(e) => setForm((f) => ({ ...f, base_url: e.target.value }))}
          />
        </div>
        <div className="field">
          <label>Протокол API</label>
          <select value={form.protocol ?? "openai"} onChange={(e) => setForm((f) => ({ ...f, protocol: e.target.value }))}>
            {PROTOCOLS.map((x) => (
              <option key={x.v} value={x.v}>
                {x.label}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label>Ключ API</label>
          <input
            type="password"
            value={form.api_key ?? ""}
            placeholder={form.api_key_env ? `из переменной ${form.api_key_env}` : "введи ключ (или оставь local)"}
            onChange={(e) => setForm((f) => ({ ...f, api_key: e.target.value || null }))}
          />
        </div>
        <div className="field">
          <label>Переменная с ключом</label>
          <input
            type="text"
            value={form.api_key_env ?? ""}
            placeholder="DEEPSEEK_API_KEY"
            onChange={(e) => setForm((f) => ({ ...f, api_key_env: e.target.value || null }))}
          />
        </div>

        <div className="sec-head">
          <span>Модели</span>
          <button className="link" disabled={p.busy} onClick={() => void loadInForm()}>
            {p.busy ? "загрузка…" : "Загрузить доступные"}
          </button>
        </div>
        {form.models.length === 0 ? (
          <div className="dashed">в селекторе моделей ничего не будет; не перечисленные ID всё равно можно слать напрямую</div>
        ) : (
          form.models.map((m) => (
            <label key={m.id} className="mini-row">
              <input
                type="radio"
                name="pick-model"
                checked={(form.selected_model ?? "") === m.id}
                onChange={() => setForm((f) => ({ ...f, selected_model: m.id }))}
              />
              <span className="mono">{m.display || m.id}</span>
              {m.context && <span className="k">контекст {m.context}</span>}
              {m.images === true && <span className="k">vision</span>}
              {m.audio === true && <span className="k">аудио</span>}
            </label>
          ))
        )}
        <button
          className="add-wide"
          onClick={() => setForm((f) => ({ ...f, models: [...f.models, { id: "new-model", context: null, images: null, audio: null }] }))}
        >
          ＋ Добавить модель
        </button>
        <div className="set-actions">
          <button className="btn" onClick={cancelForm}>
            Отмена
          </button>
          <button className="btn primary" disabled={p.busy} onClick={() => void commitForm()}>
            {editing ? "Сохранить провайдера" : "Создать провайдера"}
          </button>
        </div>
      </div>
    );
  }

  /* ---------- каталог моделей (раскрывается под карточкой) ---------- */
  function catalogCard(id: string) {
    const pr = provider(id);
    if (!pr) return null;
    const models = pr.models;
    return (
      <div className="pinline">
        <div className="sec-head">
          <span>Модели · {pr.name}</span>
          <div className="row-actions">
            <select
              className="tiny"
              title="слать картинки этому провайдеру"
              value={pr.send_images === null ? "auto" : pr.send_images ? "yes" : "no"}
              onChange={(e) =>
                setIn(pr.id, (prov) => {
                  prov.send_images = e.target.value === "auto" ? null : e.target.value === "yes";
                })
              }
            >
              <option value="auto">картинки: авто</option>
              <option value="yes">картинки: слать</option>
              <option value="no">картинки: не слать</option>
            </select>
            <button
              className="link"
              onClick={() =>
                setIn(pr.id, (prov) => {
                  for (const m of prov.models) {
                    m.max_output = null;
                    m.reasoning_enabled = true;
                    m.reasoning_levels = DEFAULT_LEVELS();
                  }
                })
              }
            >
              По умолчанию
            </button>
            <button className="link" disabled={p.busy} onClick={() => void fetchInto(pr.id)}>
              {p.busy ? "загрузка…" : "Загрузить доступные"}
            </button>
          </div>
        </div>

        {models.length === 0 && <div className="dashed">моделей нет — загрузи из API или добавь вручную</div>}

        {models.map((m) => {
          const expanded = openId === m.id;
          return (
            <div key={m.id} className="mcard">
              <div className="mcard-head">
                <input
                  type="radio"
                  name={`model-of-${pr.id}`}
                  title="использовать эту модель"
                  checked={(pr.selected_model ?? "") === m.id}
                  onChange={() =>
                    p.patch((s) => {
                      const target = s.providers.find((x) => x.id === pr.id);
                      if (!target) return;
                      target.selected_model = m.id;
                      if (s.active_provider === pr.id) s.selected_model = m.id;
                    })
                  }
                />
                <span className="handle" title="порядок в списке">
                  ≡
                </span>
                <input
                  className="mono"
                  value={m.id}
                  onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.id = e.target.value))}
                />
                <input
                  value={m.display ?? ""}
                  placeholder={m.id}
                  onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.display = e.target.value || null))}
                />
                <button className="x" title={expanded ? "свернуть" : "развернуть"} onClick={() => setOpenId(expanded ? null : m.id)}>
                  {expanded ? "⌄" : "›"}
                </button>
                <button
                  className="x danger"
                  title="удалить модель"
                  onClick={() => {
                    setIn(pr.id, (prov) => {
                      prov.models = prov.models.filter((x) => x.id !== m.id);
                      if (prov.selected_model === m.id) prov.selected_model = prov.models[0]?.id ?? null;
                    });
                    if (expanded) setOpenId(null);
                  }}
                >
                  🗑
                </button>
              </div>

              {expanded && (
                <div className="mcard-body">
                  <div className="grid2">
                    <div className="field">
                      <label>Окно контекста</label>
                      <input
                        type="number"
                        min={1024}
                        step={1024}
                        value={m.context ?? ""}
                        placeholder="262144"
                        onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.context = Number(e.target.value) || null))}
                      />
                    </div>
                    <div className="field">
                      <label>Максимум токенов генерации</label>
                      <input
                        type="number"
                        min={256}
                        step={256}
                        value={m.max_output ?? ""}
                        placeholder="131072"
                        onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.max_output = Number(e.target.value) || null))}
                      />
                    </div>
                  </div>

                  <div className="field">
                    <label>Типы входа</label>
                    <div className="checks">
                      <span className="chk fixed" title="текст есть у любой модели, отключить нельзя">
                        ✓ Текст
                      </span>
                      <label className="chk">
                        <input
                          type="checkbox"
                          checked={m.images === true}
                          onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.images = e.target.checked))}
                        />
                        Изображения
                      </label>
                      <label className="chk">
                        <input
                          type="checkbox"
                          checked={m.audio === true}
                          onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.audio = e.target.checked))}
                        />
                        Аудио
                      </label>
                    </div>
                  </div>

                  <div className="field">
                    <label>Уровни раздумий</label>
                    <input
                      type="checkbox"
                      className="switch"
                      checked={m.reasoning_enabled ?? true}
                      onChange={(e) => setIn(pr.id, (prov) => (prov.models.find((x) => x.id === m.id)!.reasoning_enabled = e.target.checked))}
                    />
                  </div>

                  {(m.reasoning_enabled ?? true) && (
                    <div className="levels">
                      {(m.reasoning_levels ?? []).map((lv, i) => (
                        <div key={i} className="lvl">
                          <select
                            value={lv.level}
                            onChange={(e) =>
                              setIn(pr.id, (prov) => {
                                const mm = prov.models.find((x) => x.id === m.id)!;
                                mm.reasoning_levels![i].level = e.target.value;
                              })
                            }
                          >
                            {LEVEL_NAMES.map((n) => (
                              <option key={n} value={n}>
                                {n}
                              </option>
                            ))}
                          </select>
                          <input
                            value={lv.api_value}
                            placeholder={lv.level}
                            onChange={(e) =>
                              setIn(pr.id, (prov) => {
                                const mm = prov.models.find((x) => x.id === m.id)!;
                                mm.reasoning_levels![i].api_value = e.target.value;
                              })
                            }
                          />
                          <button
                            className="x danger"
                            title="убрать уровень"
                            onClick={() =>
                              setIn(pr.id, (prov) => {
                                prov.models.find((x) => x.id === m.id)!.reasoning_levels!.splice(i, 1);
                              })
                            }
                          >
                            🗑
                          </button>
                        </div>
                      ))}
                      <button
                        className="add-wide"
                        onClick={() =>
                          setIn(pr.id, (prov) => {
                            const mm = prov.models.find((x) => x.id === m.id)!;
                            mm.reasoning_levels = [...(mm.reasoning_levels ?? []), { level: "low", api_value: "low" }];
                          })
                        }
                      >
                        ＋ Добавить уровень
                      </button>
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })}

        <button
          className="add-wide"
          onClick={() => {
            const id = `model-${Math.random().toString(36).slice(2, 6)}`;
            setIn(pr.id, (prov) =>
              prov.models.push({
                id,
                display: null,
                context: null,
                max_output: null,
                images: null,
                audio: null,
                reasoning_enabled: true,
                reasoning_levels: DEFAULT_LEVELS(),
              })
            );
            setOpenId(id);
          }}
        >
          ＋ Добавить модель
        </button>
        <div className="set-actions">
          <button className="btn" onClick={() => { setOpenCatalog(null); note(null); }}>
            Свернуть
          </button>
          <button className="btn primary" disabled={p.busy} onClick={() => void applyCatalog()}>
            Применить
          </button>
        </div>
      </div>
    );
  }

  async function applyCatalog() {
    await save();
    note(null);
    setOpenCatalog(null);
  }

  /* ---------- один список: карточки + раскрытые редакторы под ними ---------- */
  return (
    <>
      <p className="set-sub">Ключи API, чтобы пользоваться моделями из этих провайдеров.</p>
      {p.draft.providers.map((pr) => (
        <div key={pr.id} className="pblock">
          <div className={`prow ${pr.id === p.draft.active_provider ? "on" : ""}`}>
            <button className="pmain" onClick={() => p.patch((s) => (s.active_provider = pr.id))} title="Сделать активным">
              <span className="pname">{pr.name}</span>
              {pr.kind === "custom" && <span className="chip">Custom</span>}
              <span className={`dot ${ready(pr) ? "ok" : "bad"}`} title={ready(pr) ? "готов к работе" : "не хватает URL или ключа"} />
              {pr.id === p.draft.active_provider && <span className="chip accent">активный</span>}
            </button>
            <div className="pbtns">
              <button className={`btn${openCatalog === pr.id ? " on" : ""}`} onClick={() => toggleCatalog(pr.id)}>
                Модели
              </button>
              <button className={`btn${openForm === pr.id ? " on" : ""}`} onClick={() => startEdit(pr.id)}>
                Изменить
              </button>
              {pr.kind === "custom" && (
                <button className="btn danger" onClick={() => void remove(pr.id)}>
                  Удалить
                </button>
              )}
            </div>
          </div>
          {openForm === pr.id && formCard()}
          {openCatalog === pr.id && catalogCard(pr.id)}
        </div>
      ))}
      <button className="add-wide" onClick={startAdd}>
        ＋ Добавить провайдера
      </button>
      {openForm === "new" && formCard()}
      {message && (
        <div className={bad ? "warn-note" : "ok-note"}>
          {bad ? "⚠ " : "✓ "}
          {message}
        </div>
      )}
    </>
  );
}

function ready(pr: Provider): boolean {
  return !!pr.base_url && (!!pr.api_key || !!pr.api_key_env);
}
