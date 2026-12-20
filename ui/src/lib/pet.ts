/**
 * Live2D-персонаж: состояние, настройки и чистая логика (без DOM и без pixi,
 * поэтому тестируется в jsdom). Рендер — в components/Live2DOverlay.tsx.
 */

/** состояния персонажа: переключают моушен и выражение */
export type PetState = "idle" | "listening" | "thinking" | "writing" | "speaking" | "compacting" | "error";

/** вид персонажа: векторные сцены (книжка, письмо, печь) или Live2D-модель */
export type PetKind = "scenes" | "live2d";

/** статус оверлея — для вкладки «Персонаж» и отладки */
export type PetStatus = "off" | "loading" | "ready" | "no-core" | "no-model" | "error";

export type PetPreset = "bottom-left" | "bottom-right" | "center";

export interface PetSettings {
  enabled: boolean;
  kind: PetKind;
  /** имя модели = имя папки в resources/live2d (список — models.json) */
  model: string;
  preset: PetPreset;
  /** сдвиг от пресета, px: появляется, когда персонажа перетащили мышью */
  offsetX: number;
  offsetY: number;
  /** масштаб относительно высоты окна: 0.2..1.5 */
  scale: number;
  /** прозрачность: 0..1 */
  opacity: number;
  /** множитель амплитуды липсинка: 0.5..2 */
  lipsync: number;
}

/** по умолчанию выключен: без моделей и ядра оверлей ничего не рисует */
export const PET_DEFAULTS: PetSettings = {
  enabled: false,
  kind: "scenes",
  model: "",
  preset: "bottom-right",
  offsetX: 0,
  offsetY: 0,
  scale: 1,
  opacity: 1,
  lipsync: 1,
};

const PRESETS: readonly PetPreset[] = ["bottom-left", "bottom-right", "center"];

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const num = (v: unknown, fallback: number) => (typeof v === "number" && Number.isFinite(v) ? v : fallback);

/** читает сохранённое (в т.ч. повреждённое) в безопасные значения */
export function sanitizePetSettings(raw: unknown): PetSettings {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const preset = PRESETS.includes(r.preset as PetPreset) ? (r.preset as PetPreset) : PET_DEFAULTS.preset;
  return {
    enabled: typeof r.enabled === "boolean" ? r.enabled : PET_DEFAULTS.enabled,
    kind: r.kind === "live2d" ? "live2d" : "scenes",
    model: typeof r.model === "string" ? r.model : PET_DEFAULTS.model,
    preset,
    offsetX: num(r.offsetX, 0),
    offsetY: num(r.offsetY, 0),
    scale: clamp(num(r.scale, PET_DEFAULTS.scale), 0.2, 1.5),
    opacity: clamp(num(r.opacity, PET_DEFAULTS.opacity), 0, 1),
    lipsync: clamp(num(r.lipsync, PET_DEFAULTS.lipsync), 0.5, 2),
  };
}

/* ── маленькие сторы: getter, setter с уведомлением, подписка ── */

type Listener = () => void;

function store<T>(initial: T) {
  let value = initial;
  const subs = new Set<Listener>();
  return {
    get: (): T => value,
    set: (next: T): void => {
      if (Object.is(next, value)) return;
      value = next;
      subs.forEach((f) => f());
    },
    sub: (f: Listener): (() => void) => {
      subs.add(f);
      return () => {
        subs.delete(f);
      };
    },
  };
}

const stateStore = store<PetState>("idle");
const statusStore = store<PetStatus>("off");
const settingsStore = store<PetSettings>(PET_DEFAULTS);

export const getPetState = stateStore.get;
export const subscribePetState = stateStore.sub;
export const getPetStatus = statusStore.get;
export const subscribePetStatus = statusStore.sub;
export const getPetSettings = settingsStore.get;
export const subscribePetSettings = settingsStore.sub;

/** единая точка для ассистента: STT, LLM, TTS, ошибки */
export function setPetState(next: PetState): void {
  stateStore.set(next);
}

export function setPetStatus(next: PetStatus): void {
  statusStore.set(next);
}

let errorTimer = 0;
/** ошибка запроса/таймаута: выражение «ошибка» на время, потом обратно в idle */
export function flashPetError(ms = 2000): void {
  setPetState("error");
  window.clearTimeout(errorTimer);
  errorTimer = window.setTimeout(() => {
    if (getPetState() === "error") setPetState("idle");
  }, ms);
}

const KEY = "moh.pet";

function readStored(): PetSettings {
  try {
    return sanitizePetSettings(JSON.parse(localStorage.getItem(KEY) ?? "null"));
  } catch {
    return { ...PET_DEFAULTS };
  }
}

/** инициализация из localStorage — один раз при загрузке модуля */
settingsStore.set(readStored());

/** частичное изменение: применяется на лету и сохраняется */
export function patchPetSettings(p: Partial<PetSettings>): void {
  const next = sanitizePetSettings({ ...settingsStore.get(), ...p });
  settingsStore.set(next);
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* приватный режим: настройки живут до перезапуска */
  }
}

/* ── моушен и выражение: предпочтения по состоянию, fallback на idle ── */

/** имена моушен-групп, которые ищем в модели (без учёта регистра) по порядку */
export const MOTION_PREFS: Record<PetState, string[]> = {
  idle: ["Idle"],
  listening: ["Listening", "Idle"],
  thinking: ["Thinking", "Idle"],
  writing: ["Writing", "Idle"],
  speaking: ["Talk", "Speak", "Idle"],
  compacting: ["Idle"],
  error: ["Error", "Idle"],
};

/** имена выражений; «ближайшие по смыслу» — ошибка → sad, внимание → attentive */
export const EXPRESSION_PREFS: Record<PetState, string[]> = {
  idle: ["neutral", "normal"],
  listening: ["attentive", "happy"],
  thinking: ["think", "thinking", "neutral"],
  writing: ["attentive", "neutral"],
  speaking: ["happy", "neutral"],
  compacting: ["neutral"],
  error: ["sad", "error", "neutral"],
};

/** первое имя из предпочтений, которое есть у модели (без учёта регистра); null — нет */
export function pickName(prefs: string[], available: string[]): string | null {
  const byLower = new Map(available.map((a) => [a.toLowerCase(), a] as const));
  for (const p of prefs) {
    const hit = byLower.get(p.toLowerCase());
    if (hit !== undefined) return hit;
  }
  return null;
}

/**
 * id параметра открытия рта: у разных моделей имена разные (ParamMouthOpenY в Cubism-стандарте,
 * PARAM_MOUTH_OPEN_Y у Haru и др.). Ищем по списку параметров конкретной модели.
 */
export function pickMouthParamId(ids: readonly string[]): string | null {
  return ids.find((id) => /mouth_?open_?y/i.test(id)) ?? null;
}

/* ── липсинк: математика уровня рта ── */

/** RMS сэмплов (−1..1) */
export function rms(samples: ArrayLike<number>): number {
  let sum = 0;
  for (let i = 0; i < samples.length; i++) sum += samples[i] * samples[i];
  return samples.length ? Math.sqrt(sum / samples.length) : 0;
}

/** RMS → открытость рта 0..1: речь даёт RMS ~0.02–0.2, поэтому множитель 5 */
export function mouthFromRms(level: number, sensitivity: number): number {
  return clamp(level * 5 * sensitivity, 0, 1);
}

/**
 * Запасной рот по времени: когда анализатор не слышит речь (AudioContext не запущен,
 * webview не отдаёт сигнал) — рот всё равно открывается и закрывается в такт воспроизведения.
 */
export function fallbackMouth(timeS: number, sensitivity: number): number {
  const v = 0.5 + 0.5 * Math.sin(2 * Math.PI * 5.2 * timeS) * Math.sin(2 * Math.PI * 0.9 * timeS + 1);
  return clamp(v * 0.7 * sensitivity, 0, 1);
}

/**
 * Сглаживание уровня рта: открытие быстрее (35 мс), закрытие плавнее (110 мс),
 * чтобы рот не дёргался от пика к пику.
 */
export function smoothMouth(current: number, target: number, dtMs: number): number {
  const halfLife = target > current ? 35 : 110;
  const a = 1 - Math.pow(0.5, Math.max(0, dtMs) / halfLife);
  return current + (target - current) * a;
}
