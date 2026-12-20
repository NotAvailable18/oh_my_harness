import { useEffect, useState, useSyncExternalStore } from "react";
import {
  getPetSettings,
  getPetStatus,
  patchPetSettings,
  subscribePetSettings,
  subscribePetStatus,
  type PetPreset,
} from "../lib/pet";
import { loadModelList, type ModelEntry } from "../lib/cubism";

const PRESETS: Array<{ id: PetPreset; label: string }> = [
  { id: "bottom-left", label: "левый нижний" },
  { id: "bottom-right", label: "правый нижний" },
  { id: "center", label: "центр" },
];

/** статус оверлея человеческим языком: что именно мешает показать персонажа */
const STATUS_TEXT: Record<string, string> = {
  off: "выключен",
  loading: "загружается…",
  ready: "показан",
  "no-core": "нет ядра Cubism: положите live2dcubismcore.min.js в resources/live2d",
  "no-model": "нет моделей: положите папку модели (*.model3.json) в resources/live2d",
  error: "модель не загрузилась — подробности в консоли",
};

/** вкладка «Персонаж» в настройках: применяется на лету, хранится в localStorage */
export default function PetSettings() {
  const s = useSyncExternalStore(subscribePetSettings, getPetSettings);
  const status = useSyncExternalStore(subscribePetStatus, getPetStatus);
  const [models, setModels] = useState<ModelEntry[] | null>(null);

  useEffect(() => {
    let alive = true;
    void loadModelList().then((list) => {
      if (alive) setModels(list);
    });
    return () => {
      alive = false;
    };
  }, []);

  return (
    <div className="pet-settings">
      <div className="field">
        <label>Персонаж на экране</label>
        <input type="checkbox" className="switch" checked={s.enabled} onChange={(e) => patchPetSettings({ enabled: e.target.checked })} />
      </div>

      <div className="field">
        <label>Вид</label>
        <select value={s.kind} onChange={(e) => patchPetSettings({ kind: e.target.value as "scenes" | "live2d" })}>
          <option value="scenes">сцены: книжка, письмо, печь</option>
          <option value="live2d">Live2D-модель</option>
        </select>
      </div>
      {s.kind === "scenes" ? (
        <p className="hint">Сцены рисуются прямо в приложении: модели и ядро Cubism не нужны.</p>
      ) : (
        <p className="hint">Статус: {STATUS_TEXT[status] ?? status}</p>
      )}

      {s.kind === "live2d" && (
      <div className="field">
        <label>Модель</label>
        <select
          value={s.model}
          disabled={!models?.length}
          onChange={(e) => patchPetSettings({ model: e.target.value })}
        >
          {!models?.length && <option value="">нет моделей</option>}
          {models?.map((m) => (
            <option key={m.name} value={m.name}>
              {m.name}
            </option>
          ))}
        </select>
      </div>
      )}

      <div className="field">
        <label>Положение</label>
        <div className="pet-presets">
          {PRESETS.map((p) => (
            <button key={p.id} className={`pill ${s.preset === p.id ? "on" : ""}`} onClick={() => patchPetSettings({ preset: p.id })}>
              {p.label}
            </button>
          ))}
        </div>
      </div>

      <div className="field">
        <label>Масштаб · {Math.round(s.scale * 100)}%</label>
        <input type="range" min={0.2} max={1.5} step={0.05} value={s.scale} onChange={(e) => patchPetSettings({ scale: Number(e.target.value) })} />
      </div>

      <div className="field">
        <label>Прозрачность · {Math.round(s.opacity * 100)}%</label>
        <input type="range" min={0} max={1} step={0.05} value={s.opacity} onChange={(e) => patchPetSettings({ opacity: Number(e.target.value) })} />
      </div>

      <div className="field">
        <label>Чувствительность липсинка · ×{s.lipsync.toFixed(1)}</label>
        <input type="range" min={0.5} max={2} step={0.1} value={s.lipsync} onChange={(e) => patchPetSettings({ lipsync: Number(e.target.value) })} />
      </div>

      <div className="field">
        <label>Позиция</label>
        <button className="btn" onClick={() => patchPetSettings({ offsetX: 0, offsetY: 0 })}>
          Сбросить позицию
        </button>
      </div>
      <p className="hint">Персонажа можно перетаскивать мышью прямо на экране — сдвиг сохраняется.</p>
    </div>
  );
}
