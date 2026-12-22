import { useState } from "react";
import type { Backend } from "../lib/bridge";
import type { GuiSettings, ModelInfo, Provider, ReasoningLevel } from "../types";
import { defaultModelId } from "./ModelPicker";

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

/** Правки провайдера не затирают глобальную «модель по умолчанию»:
    чиним её, только если она «слетела» и больше нет ни у одного провайдера. */
function fixDefault(s: GuiSettings) {
  if (s.selected_model && !s.providers.some((x) => x.models.some((m) => m.id === s.selected_model))) s.selected_model = null;
}

/**
 * Один редактор на провайдера: поля подключения и карточки моделей вместе.
 * Раскрывается прямо под карточкой в списке (панель растёт вниз и скроллится),
 * никаких отдельных панелей «Модели» / «Изменить».
 */
export default function Providers(p: Props) {
  /** id провайдера с открытым редактором или "new" — добавление внизу списка */
  const [openForm, setOpenForm] = useState<string | null>(null);
  const [mode, setMode] = useState<"preset" | "custom">("custom");
  const [preset, setPreset] = useState(PRESETS[0]);
  const [form, setForm] = useState<Provider>(newBlank());
  /** раскрытая карточка модели в редакторе */
  const [openId, setOpenId] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  /** false — сообщение успехом, а не ошибкой */
  const [bad, setBad] = useState(true);
  /** черновик, автосохранённый ради GET /models; при «Отмена» убирается */
  const [ghost, setGhost] = useState<string | null>(null);

  const provider = (id: string | null) => p.draft.providers.find((x) => x.id === id);
  const note = (text: string | null, isBad = true) => {
    setMessage(text);
    setBad(isBad);
  };

  /** правка модели по индексу (её id может меняться в этот же момент) */
  function patchModel(i: number, updater: (m: ModelInfo) => ModelInfo) {
    setForm((f) => ({ ...f, models: f.models.map((m, j) => (j === i ? updater(structuredClone(m)) : m)) }));
  }

  function patchModels(mut: (models: ModelInfo[]) => ModelInfo[]) {
    setForm((f) => ({ ...f, models: mut(f.models) }));
  }

  function startAdd() {
    setForm(newBlank());
    setMode("preset");
    setPreset(PRESETS[0]);
    setOpenId(null);
    setOpenForm("new");
    note(null);
  }

  function startEdit(id: string) {
    const pr = provider(id);
    if (!pr) return;
    setForm(structuredClone(pr));
    setMode("custom");
    setOpenId(null);
    setOpenForm(openForm === id ? null : id);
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
    // черновик (ghost) — это мы сами ради /models, а не чужой провайдер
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
      fixDefault(s);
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
      fixDefault(s);
    });
    if (openForm === id) setOpenForm(null);
    await save();
  }

  /** загрузить /models и слить: ручные настройки модели не теряются */
  async function loadModels() {
    if (!idValid(form.id)) {
      note("Для загрузки заполни ID провайдера");
      return;
    }
    if (openForm === "new") {
      // Rust ищет провайдера в settings.json — сохраняем черновик под его id
      p.patch((s) => {
        const i = s.providers.findIndex((x) => x.id === form.id);
        if (i >= 0) s.providers[i] = { ...form, id: form.id };
        else {
          s.providers.push({ ...form, kind: "custom" });
          setGhost(form.id);
        }
      });
    }
    p.setBusy(true);
    note(null);
    const old = form.models;
    try {
      await p.persist();
      const fetched = await p.backend.fetchModels(form.id);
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
      setForm((f) => ({ ...f, models: merged, selected_model: f.selected_model ?? merged[0]?.id ?? null }));
      // сливаем результат в общий draft и сохраняем: Rust записал merge в settings.json,
      // а без этого окна настройки и App живут старым списком — после перезахода
      // «загруженная» модель исчезала
      p.patch((s) => {
        const i = s.providers.findIndex((x) => x.id === form.id);
        if (i < 0) return;
        s.providers[i] = { ...s.providers[i], models: merged };
        if (!s.providers[i].selected_model || !merged.some((m) => m.id === s.providers[i].selected_model)) {
          s.providers[i].selected_model = merged.find((m) => !m.missing)?.id ?? merged[0]?.id ?? null;
        }
        fixDefault(s);
      });
      await save();
      note(`загружено моделей: ${merged.length}`, false);
    } catch (e) {
      note(`ошибка загрузки: ${String(e)}`);
    } finally {
      p.setBusy(false);
    }
  }

  /** закрыть редактор без сохранения: убрать черновик, который был нужен только ради /models */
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

  /** Выключить/включить провайдер: выключенный не висит в пикере моделей. */
  async function toggleEnabled(id: string) {
    p.patch((s) => {
      const i = s.providers.findIndex((x) => x.id === id);
      if (i < 0) return;
      const wasOn = s.providers[i].enabled !== false;
      s.providers[i] = { ...s.providers[i], enabled: !wasOn };
      if (wasOn) {
        // гасим активного: следующий активный — первый включённый
        if (s.active_provider === id) {
          const next = s.providers.find((x, j) => j !== i && x.enabled !== false);
          if (next) s.active_provider = next.id;
        }
        // глобальная модель из выключенного провайдера больше не выбирается
        if (s.selected_model && s.providers[i].models.some((m) => m.id === s.selected_model)) {
          s.selected_model = null;
        }
      }
      fixDefault(s);
    });
    await save();
  }

  /* ---------- карточка модели внутри редактора ---------- */
  function modelCard(m: ModelInfo, i: number) {
    const expanded = openId === `${form.id}#${i}`;
    const key = `${form.id}#${i}`;
    return (
      <div key={key} className={`mcard ${m.missing ? "stop" : ""}`}>
        <div className="mcard-head">
          <input
            type="radio"
            name="pick-model"
            title="использовать эту модель"
            checked={(form.selected_model ?? "") === m.id}
            onChange={() => setForm((f) => ({ ...f, selected_model: m.id }))}
          />
          <span className="handle" title="порядок в списке">
            ≡
          </span>
          <input
            className="mono"
            value={m.id}
            onChange={(e) => patchModel(i, (x) => ({ ...x, id: e.target.value }))}
          />
          <input
            value={m.display ?? ""}
            placeholder={m.id}
            onChange={(e) => patchModel(i, (x) => ({ ...x, display: e.target.value || null }))}
          />
          {m.missing && (
            <em className="mstop" title="сервер в этот раз её не вернул (остановлена/убрана) — в списке она остаётся">
              нет в /models
            </em>
          )}
          <button
            className="x"
            title={expanded ? "свернуть" : "настройки модели"}
            onClick={() => setOpenId(expanded ? null : key)}
          >
            {expanded ? "⌄" : "›"}
          </button>
          <button
            className="x danger"
            title="удалить модель"
            onClick={() => {
              patchModels((list) => list.filter((_, j) => j !== i));
              if (expanded) setOpenId(null);
              setForm((f) => ({ ...f, selected_model: f.selected_model === m.id ? null : f.selected_model }));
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
                  onChange={(e) => patchModel(i, (x) => ({ ...x, context: Number(e.target.value) || null }))}
                />
              </div>
              <div className="field">
                <label>Максимум токенов генерации</label>
                <input
                  type="number"
                  min={256}
                  step={256}
                  value={m.max_output ?? ""}
                  placeholder="16384"
                  title="Реальный лимит ответа модели. Не ставь значение ближе четверти окна контекста — оно вычитается из бюджета истории."
                  onChange={(e) => patchModel(i, (x) => ({ ...x, max_output: Number(e.target.value) || null }))}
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
                    onChange={(e) => patchModel(i, (x) => ({ ...x, images: e.target.checked }))}
                  />
                  Изображения
                </label>
                <label className="chk">
                  <input
                    type="checkbox"
                    checked={m.audio === true}
                    onChange={(e) => patchModel(i, (x) => ({ ...x, audio: e.target.checked }))}
                  />
                  Аудио
                </label>
              </div>
            </div>

            <div className="field">
              <label>Уровни размышлений</label>
              <input
                type="checkbox"
                className="switch"
                checked={m.reasoning_enabled ?? true}
                onChange={(e) => patchModel(i, (x) => ({ ...x, reasoning_enabled: e.target.checked }))}
              />
            </div>

            {(m.reasoning_enabled ?? true) && (
              <div className="levels">
                {(m.reasoning_levels ?? DEFAULT_LEVELS()).map((lv, k) => (
                  <div key={k} className="lvl">
                    <select
                      value={lv.level}
                      onChange={(e) =>
                        patchModel(i, (x) => ({
                          ...x,
                          reasoning_levels: (x.reasoning_levels ?? DEFAULT_LEVELS()).map((y, j) =>
                            j === k ? { ...y, level: e.target.value } : y
                          ),
                        }))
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
                        patchModel(i, (x) => ({
                          ...x,
                          reasoning_levels: (x.reasoning_levels ?? DEFAULT_LEVELS()).map((y, j) =>
                            j === k ? { ...y, api_value: e.target.value } : y
                          ),
                        }))
                      }
                    />
                    <button
                      className="x danger"
                      title="убрать уровень"
                      onClick={() =>
                        patchModel(i, (x) => ({
                          ...x,
                          reasoning_levels: (x.reasoning_levels ?? DEFAULT_LEVELS()).filter((_, j) => j !== k),
                        }))
                      }
                    >
                      🗑
                    </button>
                  </div>
                ))}
                <button
                  className="add-wide"
                  onClick={() =>
                    patchModel(i, (x) => ({
                      ...x,
                      reasoning_levels: [...(x.reasoning_levels ?? DEFAULT_LEVELS()), { level: "low", api_value: "low" }],
                    }))
                  }
                >
                  ＋ Добавить уровень
                </button>
                <div className="lvl pick">
                  <span className="k">уровень по умолчанию</span>
                  <select
                    value={m.reasoning_selected ?? ""}
                    onChange={(e) => patchModel(i, (x) => ({ ...x, reasoning_selected: e.target.value || null }))}
                  >
                    <option value="">авто (общая настройка)</option>
                    {(m.reasoning_levels ?? DEFAULT_LEVELS())
                      .filter((lv) => lv.level !== "off")
                      .map((lv) => (
                        <option key={lv.level} value={lv.level}>
                          {lv.level}
                        </option>
                      ))}
                    <option value="off">выключить размышления</option>
                  </select>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    );
  }

  /* ---------- редактор: поля подключения + модели в одном месте ---------- */
  function editorCard() {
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
          Relay, self-хостинг или любой OpenAI-, Anthropic-, Gemini-совместимый эндпоинт: baseUrl, протокол, ключи и модели.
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

        <div className="grid2">
          <div className="field">
            <label>ID провайдера</label>
            <input
              type="text"
              value={form.id}
              placeholder="acme-gateway"
              disabled={!!editing}
              onChange={(e) => setForm((f) => ({ ...f, id: e.target.value.trim().toLowerCase() }))}
            />
            <span className="hint">строчный идентификатор, начинать с буквы — в запросах и в имени ключа</span>
          </div>
          <div className="field">
            <label>Отображаемое имя</label>
            <input type="text" value={form.name} placeholder="Название" onChange={(e) => setForm((f) => ({ ...f, name: e.target.value }))} />
          </div>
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
        <div className="grid2">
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
            <label>Картинки этому провайдеру</label>
            <select
              value={form.send_images === null ? "auto" : form.send_images ? "yes" : "no"}
              onChange={(e) => setForm((f) => ({ ...f, send_images: e.target.value === "auto" ? null : e.target.value === "yes" }))}
            >
              <option value="auto">авто</option>
              <option value="yes">слать</option>
              <option value="no">не слать</option>
            </select>
          </div>
        </div>
        <div className="grid2">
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
        </div>

        <div className="sec-head">
          <span>Модели · {form.name || form.id || "новый провайдер"}</span>
          <div className="row-actions">
            <button className="link" onClick={() => patchModels((list) => list.map((m) => ({ ...m, max_output: null, reasoning_enabled: true, reasoning_levels: DEFAULT_LEVELS() })))}>
              По умолчанию
            </button>
            <button className="link" disabled={p.busy} onClick={() => void loadModels()}>
              {p.busy ? "загрузка…" : "Загрузить доступные"}
            </button>
          </div>
        </div>

        {form.models.length === 0 ? (
          <div className="dashed">
            селектор моделей пуст: загрузи из API или добавь вручную — не перечисленный id всё равно можно слать
          </div>
        ) : (
          form.models.map((m, i) => modelCard(m, i))
        )}

        <button
          className="add-wide"
          onClick={() => {
            const id = `model-${Math.random().toString(36).slice(2, 6)}`;
            patchModels((list) => [
              ...list,
              {
                id,
                display: null,
                context: null,
                max_output: null,
                images: null,
                audio: null,
                reasoning_enabled: true,
                reasoning_levels: DEFAULT_LEVELS(),
              },
            ]);
            setOpenId(`${form.id}#${form.models.length}`);
          }}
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

  /* ---------- список: карточки + раскрытый редактор под ними ---------- */
  const allRows: { providerId: string; providerName: string; model: ModelInfo }[] = [];
  // выключенные провайдеры не участвуют в выборе «модели по умолчанию»
  for (const pr of p.draft.providers) {
    if (pr.enabled === false) continue;
    for (const m of pr.models) allRows.push({ providerId: pr.id, providerName: pr.name, model: m });
  }
  const defId = defaultModelId(p.draft);
  return (
    <>
      <p className="set-sub">Ключи API, чтобы пользоваться моделями из этих провайдеров.</p>
      <div className="field">
        <label>Модель по умолчанию</label>
        <select
          value={p.draft.selected_model ?? ""}
          onChange={(e) => p.patch((s) => (s.selected_model = e.target.value || null))}
        >
          <option value="">{defId ? `авто — ${defId}` : "авто — первая модель активного провайдера"}</option>
          {allRows.map((r) => (
            <option key={`${r.providerId}:${r.model.id}`} value={r.model.id}>
              {r.model.display ?? r.model.id} · {r.providerName}
            </option>
          ))}
        </select>
        <p className="set-sub">
          Берётся везде, где модель не указана явно: чат, задачи, ассистент.
          {defId ? ` Сейчас по умолчанию: ${defId}.` : ""}
        </p>
      </div>
      {p.draft.providers.map((pr) => (
        <div key={pr.id} className="pblock">
          <div
            className={`prow ${pr.id === p.draft.active_provider ? "on" : ""} ${pr.enabled === false ? "off" : ""}`}
          >
            <button className="pmain" onClick={() => p.patch((s) => (s.active_provider = pr.id))} title="Сделать активным">
              <span className="pname">{pr.name}</span>
              {pr.kind === "custom" && <span className="chip">Custom</span>}
              {pr.enabled === false && <span className="chip">выключен</span>}
              <span className={`dot ${ready(pr) ? "ok" : "bad"}`} title={ready(pr) ? "готов к работе" : "не хватает URL или ключа"} />
              {pr.id === p.draft.active_provider && <span className="chip accent">активный</span>}
              <span className="sub">
                {pr.models.length ? `${pr.models.length} модел.` : "моделей нет"}
                {pr.selected_model ? ` · ${pr.selected_model}` : ""}
              </span>
            </button>
            <div className="pbtns">
              <button
                className="btn"
                title={
                  pr.enabled === false
                    ? "включить: провайдер вернётся в пикер моделей"
                    : "выключить: провайдер не висит в пикере моделей и не берётся по умолчанию"
                }
                onClick={() => void toggleEnabled(pr.id)}
              >
                {pr.enabled === false ? "Включить" : "Выключить"}
              </button>
              <button className={`btn${openForm === pr.id ? " on" : ""}`} onClick={() => startEdit(pr.id)}>
                Настроить
              </button>
              {pr.kind === "custom" && (
                <button className="btn danger" onClick={() => void remove(pr.id)}>
                  Удалить
                </button>
              )}
            </div>
          </div>
          {openForm === pr.id && editorCard()}
        </div>
      ))}
      <button className="add-wide" onClick={startAdd}>
        ＋ Добавить провайдера
      </button>
      {openForm === "new" && editorCard()}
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
