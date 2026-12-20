/**
 * Файлы Live2D, которые отдаёт webview из public/live2d (синхронизация — scripts/sync-live2d.mjs
 * копирует src-tauri/resources/live2d). Ядро Cubism скачивается отдельно по лицензии Live2D
 * и кладётся в resources/live2d/live2dcubismcore.min.js — в git его не коммитим.
 */
export const LIVE2D_BASE = "live2d/";

export interface ModelEntry {
  /** имя папки и выбора в настройках */
  name: string;
  /** путь относительно LIVE2D_BASE, напр. «Hiyori/Hiyori.model3.json» */
  file: string;
}

let corePromise: Promise<boolean> | null = null;

/** подключает ядро Cubism один раз; false — файла нет или он не загрузился */
export function loadCubismCore(): Promise<boolean> {
  const ready = () => typeof (window as unknown as { Live2DCubismCore?: unknown }).Live2DCubismCore !== "undefined";
  if (ready()) return Promise.resolve(true);
  corePromise ??= new Promise<boolean>((resolve) => {
    const s = document.createElement("script");
    s.src = `${LIVE2D_BASE}live2dcubismcore.min.js`;
    s.async = true;
    s.onload = () => resolve(ready());
    s.onerror = () => resolve(false);
    document.head.appendChild(s);
  });
  return corePromise;
}

/** список моделей из models.json (его пишет sync-скрипт); при отсутствии — пусто */
export async function loadModelList(): Promise<ModelEntry[]> {
  try {
    const r = await fetch(`${LIVE2D_BASE}models.json`);
    if (!r.ok) return [];
    const j: unknown = await r.json();
    if (!Array.isArray(j)) return [];
    return j.filter(
      (x): x is ModelEntry =>
        typeof x === "object" && x !== null && typeof (x as ModelEntry).name === "string" && typeof (x as ModelEntry).file === "string",
    );
  } catch {
    return [];
  }
}
