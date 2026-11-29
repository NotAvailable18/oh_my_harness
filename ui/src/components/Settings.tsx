import { useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { GuiSettings } from "../types";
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

  async function persist() {
    await p.backend.saveSettings(draft);
    p.onSaved(draft);
    savedRef.current = draft;
  }

  async function save() {
    setBusy(true);
    try {
      await persist();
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

          {tab === "providers" && (
            <Providers draft={draft} patch={patch} persist={persist} backend={p.backend} busy={busy} setBusy={setBusy} />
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
              <div className="field">
                <label>Модель</label>
                <select
                  value={draft.selected_model ?? active?.selected_model ?? ""}
                  onChange={(e) =>
                    patch((s) => {
                      s.selected_model = e.target.value || null;
                      const pr = s.providers.find((x) => x.id === s.active_provider);
                      if (pr) pr.selected_model = e.target.value || null;
                    })
                  }
                >
                  {(active?.models ?? []).map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.display || m.id}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label>Режим раздумий</label>
                <select value={draft.reasoning_mode ?? ""} onChange={(e) => patch((s) => (s.reasoning_mode = e.target.value || null))}>
                  <option value="">не слать</option>
                  <option value="on">on (значение «high» из таблицы модели)</option>
                  <option value="off">off</option>
                  <option value="auto">auto</option>
                </select>
              </div>
              <div className="field">
                <label>Картинки</label>
                <select
                  value={active?.send_images === null || !active ? "auto" : active.send_images ? "yes" : "no"}
                  onChange={(e) =>
                    patch((s) => {
                      const pr = s.providers.find((x) => x.id === s.active_provider);
                      if (pr) pr.send_images = e.target.value === "auto" ? null : e.target.value === "yes";
                    })
                  }
                >
                  <option value="auto">авто (по данным API)</option>
                  <option value="yes">слать даже если не подтверждено</option>
                  <option value="no">не слать</option>
                </select>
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

          {tab !== "providers" && (
            <div className="set-actions">
              <button className="btn primary" disabled={busy} onClick={save}>
                Сохранить
              </button>
              <button className="btn" onClick={p.onClose}>
                Отмена
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

import Providers from "./Providers";
