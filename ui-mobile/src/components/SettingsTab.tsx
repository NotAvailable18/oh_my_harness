import { useCallback, useEffect, useState } from "react";
import { forgetDevice, invoke } from "../lib/api";
import { getMode, setMode, type ThemeMode } from "../lib/theme";
import type { GuiSettings, Profile } from "../lib/types";
import { Confirm, Field } from "./Sheet";

/** Вкладка «Настройки»: провайдеры, модели, контекст, поведение, профиль, устройство. */
export default function SettingsTab({ onForgotten }: { onForgotten: () => void }) {
  const [settings, setSettings] = useState<GuiSettings | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [fetching, setFetching] = useState(false);
  const [themeMode, setThemeModeState] = useState<ThemeMode>(() => getMode());
  const [confirmForget, setConfirmForget] = useState(false);

  const pickTheme = (m: ThemeMode) => {
    setMode(m);
    setThemeModeState(m);
  };

  const load = useCallback(async () => {
    try {
      const [s, p] = await Promise.all([
        invoke<GuiSettings>("get_settings"),
        invoke<Profile[]>("list_profiles"),
      ]);
      setSettings(s);
      setProfiles(p);
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  /** Отзыв собственного токена на ПК. Локально токен стирается всегда, поэтому уходим на сопряжение. */
  const forget = async () => {
    setConfirmForget(false);
    try {
      await forgetDevice();
    } catch (e) {
      // ПК мог не ответить: на телефоне токен всё равно стёрт, доступ на ПК отзовите в /pair
      console.error("pair/forget", e);
    }
    onForgotten();
  };

  const patch = (p: Partial<GuiSettings>) => {
    setSettings((s) => (s ? { ...s, ...p } : s));
    setSaved(false);
  };

  const save = async () => {
    if (!settings) return;
    try {
      await invoke("save_settings", { settings });
      setSaved(true);
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  const fetchModels = async (providerId: string) => {
    setFetching(true);
    try {
      await invoke("fetch_models", { provider_id: providerId });
      await load();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setFetching(false);
    }
  };

  const activeProvider = settings?.providers.find((p) => p.id === settings.active_provider) ?? null;

  return (
    <div className="tab-page">
      <header className="page-head">
        <div className="head-title">Настройки</div>
        <button className={`btn tiny ${saved ? "ghost" : ""}`} onClick={save} disabled={!settings}>
          {saved ? "✓ Сохранено" : "Сохранить"}
        </button>
      </header>

      {error && <div className="error-banner">{error}</div>}

      <div className="list scroll settings">
        <SectionTitle>Тема оформления</SectionTitle>
        <div className="settings-block">
          <div className="chip-row">
            {(
              [
                ["auto", "Авто (система)"],
                ["light", "☀ Светлая"],
                ["dark", "🌙 Тёмная"],
              ] as [ThemeMode, string][]
            ).map(([m, label]) => (
              <button
                key={m}
                className={`chip ${themeMode === m ? "active" : ""}`}
                onClick={() => pickTheme(m)}
              >
                {label}
              </button>
            ))}
          </div>
          <div className="hint">
            «Авто» следует теме телефона. Выбор запоминается на этом устройстве.
          </div>
        </div>

        {!settings && <div className="empty">Загрузка…</div>}

        {settings && (
          <>
            <SectionTitle>Провайдеры</SectionTitle>
            {settings.providers.map((p) => (
              <div
                key={p.id}
                className={`row selectable ${p.id === settings.active_provider ? "active" : ""}`}
                onClick={() => patch({ active_provider: p.id })}
              >
                <div className="row-main">
                  <div className="row-title">
                    {p.name} {p.id === settings.active_provider && "✓"}
                  </div>
                  <div className="row-sub">{p.base_url}</div>
                  <div className="row-sub">
                    моделей: {p.models.length}
                    {p.api_key_env ? ` · ключ из env ${p.api_key_env}` : p.api_key ? " · ключ задан" : ""}
                  </div>
                </div>
                <button
                  className="btn tiny ghost"
                  disabled={fetching}
                  onClick={(e) => {
                    e.stopPropagation();
                    fetchModels(p.id);
                  }}
                >
                  ↻ Модели
                </button>
              </div>
            ))}

            <SectionTitle>Активная модель</SectionTitle>
            <div className="settings-block">
              <Field label="Модель">
                <select
                  value={settings.selected_model ?? ""}
                  onChange={(e) => patch({ selected_model: e.target.value || null })}
                >
                  <option value="">— не выбрана —</option>
                  {(activeProvider?.models ?? []).map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.display || m.id}
                      {m.missing ? " (нет на сервере)" : ""}
                    </option>
                  ))}
                </select>
              </Field>
              {(activeProvider?.models ?? []).length === 0 && (
                <div className="hint">Нажмите «↻ Модели» у провайдера, чтобы загрузить список.</div>
              )}
            </div>

            <SectionTitle>Контекст</SectionTitle>
            <div className="settings-block">
              <div className="num-row">
                <Field label="Бюджет контекста, токенов">
                  <input
                    type="number"
                    value={settings.context_budget_tokens}
                    onChange={(e) => patch({ context_budget_tokens: Number(e.target.value) || 0 })}
                  />
                </Field>
                <Field label="Порог автосжатия, %">
                  <input
                    type="number"
                    value={settings.compact_trigger_percent}
                    onChange={(e) => patch({ compact_trigger_percent: Number(e.target.value) || 0 })}
                  />
                </Field>
              </div>
              <Switch
                label="Автосжатие контекста"
                value={settings.auto_compact}
                onChange={(v) => patch({ auto_compact: v })}
              />
            </div>

            <SectionTitle>Поведение агента</SectionTitle>
            <div className="settings-block">
              <div className="num-row">
                <Field label="Раундов инструментов">
                  <input
                    type="number"
                    value={settings.max_tool_rounds}
                    onChange={(e) => patch({ max_tool_rounds: Number(e.target.value) || 1 })}
                  />
                </Field>
                <Field label="Повторов цикла">
                  <input
                    type="number"
                    value={settings.loop_repeats}
                    onChange={(e) => patch({ loop_repeats: Number(e.target.value) || 1 })}
                  />
                </Field>
              </div>
              <Switch
                label="Показывать раздумья"
                value={settings.show_reasoning}
                onChange={(v) => patch({ show_reasoning: v })}
              />
              <Switch
                label="Красивый вывод (pretty)"
                value={settings.pretty}
                onChange={(v) => patch({ pretty: v })}
              />
              <Switch
                label="Fake-режим (мок-модель)"
                value={settings.fake}
                onChange={(v) => patch({ fake: v })}
              />
            </div>

            <SectionTitle>Профиль по умолчанию</SectionTitle>
            <div className="settings-block">
              <Field label="Профиль новых чатов">
                <select value={settings.profile_id} onChange={(e) => patch({ profile_id: e.target.value })}>
                  {profiles.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                      {p.builtin ? " (встроенный)" : ""}
                    </option>
                  ))}
                </select>
              </Field>
              <div className="hint">Профили правятся в десктоп-приложении (Настройки → Профили).</div>
            </div>
          </>
        )}

        <SectionTitle>Устройство</SectionTitle>
        <div className="settings-block">
          <div className="hint">
            Этот телефон подключён к Moh по коду сопряжения. «Забыть» отзывает его доступ на ПК. Чтобы
            подключиться снова, понадобится новый код.
          </div>
          <div className="sheet-actions">
            <button className="btn danger ghost" onClick={() => setConfirmForget(true)}>
              Забыть устройство
            </button>
          </div>
        </div>
      </div>

      {confirmForget && (
        <Confirm
          text="Забыть это устройство? Доступ телефона к Moh на ПК будет отозван."
          yesLabel="Забыть"
          onNo={() => setConfirmForget(false)}
          onYes={() => void forget()}
        />
      )}
    </div>
  );
}

function SectionTitle({ children }: { children: React.ReactNode }) {
  return <div className="section-title">{children}</div>;
}

function Switch({
  label,
  value,
  onChange,
}: {
  label: string;
  value: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="switch-row" onClick={() => onChange(!value)}>
      <span>{label}</span>
      <span className={`switch ${value ? "on" : ""}`} role="switch" aria-checked={value}>
        <span className="knob" />
      </span>
    </div>
  );
}
