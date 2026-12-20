import { useEffect, useMemo, useRef, useState } from "react";
import type { GuiSettings, ModelInfo, Provider } from "../types";
import { group } from "../lib/format";

interface Props {
  settings: GuiSettings | null;
  onPick: (providerId: string, modelId: string) => void;
}

export interface ModelRow {
  provider: Provider;
  model: ModelInfo;
}

/** Поиск по id/отображаемому имени провайдера и модели (без учёта регистра). */
export function modelMatches(row: ModelRow, q: string): boolean {
  if (!q) return true;
  const needle = q.toLowerCase();
  const hay = [
    row.model.id,
    row.model.display ?? "",
    row.provider.name,
    row.provider.id,
  ]
    .join(" ")
    .toLowerCase();
  return needle.split(/\s+/).every((part) => hay.includes(part));
}

/** Порядок обхода: активный провайдер первым, остальные — как в настройках. */
export function orderedProviders(s: GuiSettings): Provider[] {
  // выключенные провайдеры в пикере не висят вовсе
  const list = s.providers.filter((x) => x.enabled !== false);
  const active = list.find((x) => x.id === s.active_provider);
  return active ? [active, ...list.filter((x) => x.id !== active.id)] : list;
}

/** Модель по умолчанию: глобальный выбор, иначе первая модель активного провайдера.
    Именно её система берёт там, где модель не указана явно (чат, Todo, секретарь). */
export function defaultModelId(s: GuiSettings | null): string | null {
  if (!s) return null;
  const active = s.providers.find((x) => x.id === s.active_provider);
  return s.selected_model ?? active?.selected_model ?? active?.models[0]?.id ?? null;
}

export default function ModelPicker(p: Props) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const wrap = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    search.current?.focus();
    const close = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest?.(".pickwrap.model")) setOpen(false);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const t = setTimeout(() => document.addEventListener("click", close), 0);
    document.addEventListener("keydown", key);
    return () => {
      clearTimeout(t);
      document.removeEventListener("click", close);
      document.removeEventListener("keydown", key);
    };
  }, [open]);

  const allRows = useMemo<ModelRow[]>(() => {
    if (!p.settings) return [];
    const out: ModelRow[] = [];
    for (const provider of orderedProviders(p.settings)) {
      for (const model of provider.models) out.push({ provider, model });
    }
    return out;
  }, [p.settings]);
  // выключенные провайдеры в списке пикера скрыты; подпись текущей модели
  // ищется по полному allRows — привязанная к сессии модель остаётся видимой
  const rows = useMemo(
    () => allRows.filter((r) => r.provider.enabled !== false && modelMatches(r, q.trim())),
    [allRows, q],
  );

  const currentId =
    p.settings?.selected_model ?? p.settings?.providers.find((x) => x.id === p.settings?.active_provider)?.selected_model ?? null;
  // метка пиллы не зависит от поиска: иначе при фильтре она бы «теряла» текущую модель
  const current = allRows.find((r) => r.model.id === currentId);
  const label = current
    ? (current.model.display ?? current.model.id)
    : p.settings
      ? "выбрать модель"
      : "модель";

  function pick(row: ModelRow) {
    p.onPick(row.provider.id, row.model.id);
    setOpen(false);
    setQ("");
  }

  // сгруппировать по провайдеру, сохраняя порядок обхода
  const groups: { provider: Provider; rows: ModelRow[] }[] = [];
  for (const row of rows) {
    const g = groups.find((x) => x.provider.id === row.provider.id);
    if (g) g.rows.push(row);
    else groups.push({ provider: row.provider, rows: [row] });
  }

  return (
    <div className="pickwrap model">
      <button className="pill" title="Модель: поиск по всем провайдерам" onClick={() => setOpen((v) => !v)}>
        {label}
        <span className="caret" aria-hidden="true" />
      </button>
      {open && (
        <div className="menu mnu">
          <input
            ref={search}
            className="msearch"
            type="text"
            value={q}
            placeholder="Поиск модели или провайдера…"
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && rows[0]) {
                e.preventDefault();
                pick(rows[0]);
              }
            }}
          />
          {groups.length === 0 && <div className="mempty">ничего не найдено</div>}
          {groups.map((g) => (
            <div className="mgroup" key={g.provider.id}>
              <div className="msec">
                <b>{g.provider.name}</b>
                {g.provider.id === p.settings?.active_provider && <span className="chip accent">активный</span>}
                <span className="mcount">{g.rows.length}</span>
              </div>
              {g.rows.map((row) => {
                const on = row.model.id === currentId;
                return (
                  <button
                    key={`${g.provider.id}:${row.model.id}`}
                    className={`mrow ${on ? "on" : ""}`}
                    onClick={() => pick(row)}
                  >
                    <span className="mtick">{on ? "●" : "○"}</span>
                    <span className="mtext">
                      <b>{row.model.display ?? row.model.id}</b>
                      <span className="sub">
                        {row.model.context ? `контекст ${group(row.model.context)}` : "контекст неизвестен"}
                        {row.model.max_output ? ` · генерация ${group(row.model.max_output)}` : ""}
                      </span>
                      <span className="ptl">
                        {row.model.images === true ? "изображения · " : row.model.images === false ? "только текст · " : ""}
                        {row.model.audio === true ? "аудио · " : ""}
                        {row.model.reasoning_enabled ? "размышления: " + (row.model.reasoning_levels ?? []).map((l) => l.level).join("/") : "без размышлений"}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          ))}
          <div className="mfoot">
            <button className="link" onClick={() => setOpen(false)}>
              закрыть
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
