import { useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { GuiSettings, ModelInfo } from "../types";
import { group } from "../lib/format";
import { applyUiPrefs, DEFAULT_UI } from "../lib/ui";

interface Props {
  settings: GuiSettings;
  backend: Backend;
  onClose: () => void;
  onSaved: (s: GuiSettings) => void;
}

type Tab = "providers" | "tokens" | "ui";

const TITLES: Record<Tab, string> = { providers: "Провайдеры", tokens: "Токены", ui: "Интерфейс" };
const SWATCHES = ["#2a2a2e", "#1c1c20", "#232634", "#2e2a28", "#2f3339"];

export default function Settings(p: Props) {
  const [draft, setDraft] = useState<GuiSettings>(() => ({ ...structuredClone(p.settings), ui: { ...DEFAULT_UI, ...p.settings.ui } }));
  const [tab, setTab] = useState<Tab>("providers");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const savedRef = useRef(p.settings);
  savedRef.current = p.settings;

  const active = draft.providers.find((x) => x.id === draft.active_provider) ?? draft.providers[0];

  // живой предпросмотр прозрачности/цвета; при закрытии без сохранения — откат
  useEffect(() => applyUiPrefs(draft.ui), [draft.ui]);
  useEffect(() => () => applyUiPrefs(savedRef.current.ui), []);

  function patch(mut: (s: GuiSettings) => void) {
    setDraft((s) => {
      const next = structuredClone(s);
      mut(next);
      return next;
    });
  }

  async function loadModels() {
    if (!active) return;
    setBusy(true);
    setMessage(null);
    try {
      const models = await p.backend.fetchModels(active.id);
      patch((s) => {
        const prov = s.providers.find((x) => x.id === active.id);
        if (prov) {
          prov.models = models;
          prov.selected_model = models[0]?.id ?? null;
        }
        s.selected_model = models[0]?.id ?? null;
      });
      setMessage(`моделей: ${models.length}`);
    } catch (e) {
      setMessage(`ошибка: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  async function save() {
    setBusy(true);
    try {
      await p.backend.saveSettings(draft);
      p.onSaved(draft);
      savedRef.current = draft;
      setMessage("сохранено");
      setTimeout(p.onClose, 350);
    } catch (e) {
      setMessage(`ошибка: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="backdrop" onClick={p.onClose}>
      <div className="modal settings" onClick={(e) => e.stopPropagation()}>
        <nav className="set-nav">
          <button className={tab === "providers" ? "on" : ""} onClick={() => setTab("providers")}>
            ⛁ Провайдеры
          </button>
          <button className={tab === "tokens" ? "on" : ""} onClick={() => setTab("tokens")}>
            ▤ Токены
          </button>
          <button className={tab === "ui" ? "on" : ""} onClick={() => setTab("ui")}>
            ◐ Интерфейс
          </button>
        </nav>

        <div className="set-body">
          <div className="set-head">
            <h2>{TITLES[tab]}</h2>
            <button className="x" title="Закрыть" onClick={p.onClose}>
              ✕
            </button>
          </div>

          {tab === "providers" && active && (
            <>
              <div className="field">
                <label>Активный провайдер</label>
                <select value={draft.active_provider} onChange={(e) => patch((s) => (s.active_provider = e.target.value))}>
                  {draft.providers.map((pr) => (
                    <option key={pr.id} value={pr.id}>
                      {pr.name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label>Имя</label>
                <input
                  type="text"
                  value={active.name}
                  onChange={(e) => patch((s) => (s.providers.find((x) => x.id === active.id)!.name = e.target.value))}
                />
              </div>
              <div className="field">
                <label>Base URL (v1)</label>
                <input
                  type="text"
                  value={active.base_url}
                  onChange={(e) => patch((s) => (s.providers.find((x) => x.id === active.id)!.base_url = e.target.value))}
                />
              </div>
              <div className="field">
                <label>Переменная с ключом</label>
                <input
                  type="text"
                  value={active.api_key_env ?? ""}
                  placeholder="DEEPSEEK_API_KEY (сам ключ не хранится)"
                  onChange={(e) => patch((s) => (s.providers.find((x) => x.id === active.id)!.api_key_env = e.target.value || null))}
                />
              </div>
              <div className="field">
                <label>Режим раздумий</label>
                <select value={draft.reasoning_mode ?? ""} onChange={(e) => patch((s) => (s.reasoning_mode = e.target.value || null))}>
                  <option value="">не слать</option>
                  <option value="on">on</option>
                  <option value="off">off</option>
                  <option value="auto">auto</option>
                </select>
              </div>

              <div className="set-actions">
                <button className="btn primary" disabled={busy} onClick={loadModels}>
                  {busy ? "загрузка…" : "Загрузить модели из API"}
                </button>
                <button
                  className="btn"
                  onClick={() =>
                    patch((s) =>
                      s.providers.push({
                        id: `p-${Math.random().toString(36).slice(2, 8)}`,
                        name: "Новый провайдер",
                        base_url: "http://127.0.0.1:8080/v1",
                        api_key: "local",
                        api_key_env: null,
                        models: [],
                        selected_model: null,
                        send_images: null,
                      })
                    )
                  }
                >
                  ＋ провайдер
                </button>
                <button className="btn" onClick={() => patch((s) => (s.providers = s.providers.filter((x) => x.id !== active.id)))}>
                  Удалить
                </button>
              </div>

              <div className="side-label" style={{ padding: "8px 0 4px" }}>
                Модели ({active.models.length})
              </div>
              {active.models.length === 0 && (
                <div className="empty" style={{ padding: "10px 0" }}>
                  моделей нет — загрузите из API или впишите вручную позже
                </div>
              )}
              {active.models.map((m) => (
                <ModelRow
                  key={m.id}
                  model={m}
                  selected={(draft.selected_model ?? active.selected_model) === m.id}
                  onPick={() =>
                    patch((s) => {
                      s.selected_model = m.id;
                      s.providers.find((x) => x.id === active.id)!.selected_model = m.id;
                    })
                  }
                />
              ))}

              <div className="field">
                <label>Картинки</label>
                <select
                  value={active.send_images === null ? "auto" : active.send_images ? "yes" : "no"}
                  onChange={(e) =>
                    patch(
                      (s) =>
                        (s.providers.find((x) => x.id === active.id)!.send_images = e.target.value === "auto" ? null : e.target.value === "yes")
                    )
                  }
                >
                  <option value="auto">авто (по данным API)</option>
                  <option value="yes">слать даже если не подтверждено</option>
                  <option value="no">не слать</option>
                </select>
              </div>
            </>
          )}

          {tab === "tokens" && (
            <>
              <div className="field">
                <label>Бюджет контекста</label>
                <input
                  type="number"
                  min={1000}
                  step={500}
                  value={draft.context_budget_tokens}
                  onChange={(e) => patch((s) => (s.context_budget_tokens = Number(e.target.value) || 8000))}
                />
              </div>
              <div className="field">
                <label>Максимум раундов</label>
                <input
                  type="number"
                  min={1}
                  max={64}
                  value={draft.max_tool_rounds}
                  onChange={(e) => patch((s) => (s.max_tool_rounds = Number(e.target.value) || 12))}
                />
              </div>
              <div className="sec" style={{ marginTop: 10 }}>
                <div className="mini">
                  <div>
                    <span className="k">окно истории</span>
                    <b>{group(draft.context_budget_tokens)} ток.</b>
                    <span className="k">≈ {Math.round((draft.context_budget_tokens * 3) / 1000)}k симв.</span>
                  </div>
                </div>
              </div>
            </>
          )}

          {tab === "ui" && (
            <>
              <div className="field">
                <label>Прозрачность окна</label>
                <div className="range">
                  <input
                    type="range"
                    min={10}
                    max={95}
                    step={1}
                    value={Math.round((1 - draft.ui.veil) * 100)}
                    onChange={(e) => patch((s) => (s.ui.veil = 1 - Number(e.target.value) / 100))}
                  />
                  <b>{Math.round((1 - draft.ui.veil) * 100)}%</b>
                </div>
              </div>
              <div className="field">
                <label>Прозрачность панелей</label>
                <div className="range">
                  <input
                    type="range"
                    min={10}
                    max={95}
                    step={1}
                    value={Math.round((1 - draft.ui.panel) * 100)}
                    onChange={(e) => patch((s) => (s.ui.panel = 1 - Number(e.target.value) / 100))}
                  />
                  <b>{Math.round((1 - draft.ui.panel) * 100)}%</b>
                </div>
              </div>
              <div className="field">
                <label>Цвет фона</label>
                <div className="swatches">
                  {SWATCHES.map((c) => (
                    <button
                      key={c}
                      title={c}
                      className={draft.ui.bg.toLowerCase() === c ? "on" : ""}
                      style={{ background: c }}
                      onClick={() => patch((s) => (s.ui.bg = c))}
                    />
                  ))}
                  <input type="color" value={draft.ui.bg} onChange={(e) => patch((s) => (s.ui.bg = e.target.value))} />
                  <b style={{ font: "0.8rem var(--mono)", color: "var(--text-2)" }}>{draft.ui.bg}</b>
                </div>
              </div>
              <div className="field">
                <label>Показывать раздумья</label>
                <input type="checkbox" checked={draft.show_reasoning} onChange={(e) => patch((s) => (s.show_reasoning = e.target.checked))} />
              </div>
              <div className="field">
                <label>Цвет в консоли (REPL)</label>
                <input type="checkbox" checked={draft.pretty} onChange={(e) => patch((s) => (s.pretty = e.target.checked))} />
              </div>
              <div className="field">
                <label>Fake-провайдер (без сети)</label>
                <input type="checkbox" checked={draft.fake} onChange={(e) => patch((s) => (s.fake = e.target.checked))} />
              </div>
            </>
          )}

          {message && <div className="warn-note" style={{ marginTop: 10 }}>⚠ {message}</div>}

          <div className="set-actions">
            <button className="btn primary" disabled={busy} onClick={save}>
              Сохранить
            </button>
            <button className="btn" onClick={p.onClose}>
              Отмена
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function ModelRow({ model, selected, onPick }: { model: ModelInfo; selected: boolean; onPick: () => void }) {
  return (
    <div className="mrow" onClick={onPick} role="button" tabIndex={0}>
      <input type="radio" checked={selected} readOnly />
      <span style={{ flex: 1 }}>{model.id}</span>
      {model.context && <span>контекст {group(model.context)}</span>}
      {model.images === true && <span className="img-badge" style={{ color: "var(--ok)" }}>⛨ vision</span>}
      {model.images === false && <span className="img-badge" style={{ color: "var(--text-2)" }}>текст</span>}
      {model.images === null && <span className="img-badge" style={{ color: "var(--warn)" }}>неизвестно</span>}
    </div>
  );
}
