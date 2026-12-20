import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  EXPRESSION_PREFS,
  MOTION_PREFS,
  PET_DEFAULTS,
  flashPetError,
  getPetState,
  getPetStatus,
  mouthFromRms,
  patchPetSettings,
  fallbackMouth,
  pickMouthParamId,
  pickName,
  rms,
  sanitizePetSettings,
  setPetState,
  smoothMouth,
  subscribePetState,
  getPetSettings,
} from "./pet";

describe("персонаж: состояния", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setPetState("idle");
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("подписчики получают изменение один раз; повтор того же состояния — тишина", () => {
    const seen: string[] = [];
    const off = subscribePetState(() => seen.push(getPetState()));
    setPetState("listening");
    setPetState("listening");
    setPetState("thinking");
    off();
    setPetState("speaking");
    expect(seen).toEqual(["listening", "thinking"]);
  });

  it("ошибка держится 2 секунды и возвращает idle", () => {
    flashPetError(2000);
    expect(getPetState()).toBe("error");
    vi.advanceTimersByTime(1999);
    expect(getPetState()).toBe("error");
    vi.advanceTimersByTime(2);
    expect(getPetState()).toBe("idle");
  });

  it("если за время ошибки пришло новое состояние, таймер его не трогает", () => {
    flashPetError(2000);
    setPetState("speaking");
    vi.advanceTimersByTime(2500);
    expect(getPetState()).toBe("speaking");
  });
});

describe("персонаж: настройки", () => {
  it("мусор в сохранённых настройках сводится к безопасным значениям", () => {
    const s = sanitizePetSettings({ enabled: "yes", scale: 99, opacity: -3, lipsync: 0, preset: "nowhere", offsetX: NaN });
    expect(s.enabled).toBe(PET_DEFAULTS.enabled);
    expect(s.scale).toBe(1.5);
    expect(s.opacity).toBe(0);
    expect(s.lipsync).toBe(0.5);
    expect(s.preset).toBe(PET_DEFAULTS.preset);
    expect(s.offsetX).toBe(0);
  });

  it("patchPetSettings применяет на лету и сохраняет в localStorage", () => {
    patchPetSettings({ enabled: true, scale: 0.8 });
    expect(getPetSettings().enabled).toBe(true);
    expect(getPetSettings().scale).toBe(0.8);
    // в Node 26 глобальный localStorage экспериментальный и перекрывает jsdom — берём окно
    const store = window.localStorage;
    if (store) {
      const saved = JSON.parse(store.getItem("moh.pet") ?? "{}");
      expect(saved.scale).toBe(0.8);
    }
    patchPetSettings({ enabled: false });
  });

  it("статус по умолчанию — выключен", () => {
    expect(getPetStatus()).toBe("off");
  });
});

describe("персонаж: моушен и выражение", () => {
  it("берёт первое совпавшее имя без учёта регистра", () => {
    expect(pickName(MOTION_PREFS.thinking, ["idle", "THINKING"])).toBe("THINKING");
  });

  it("нет нужного — null, и вызывающий уходит в fallback на idle", () => {
    expect(pickName(MOTION_PREFS.error, ["Idle"])).toBe("Idle");
    expect(pickName(MOTION_PREFS.error, ["Idle"].filter((x) => x !== "Idle"))).toBeNull();
  });

  it("для каждого состояния есть хотя бы одна предпочтительная моушен-группа и выражение", () => {
    for (const k of Object.keys(MOTION_PREFS) as Array<keyof typeof MOTION_PREFS>) {
      expect(MOTION_PREFS[k].length).toBeGreaterThan(0);
      expect(EXPRESSION_PREFS[k].length).toBeGreaterThan(0);
    }
  });
});

describe("персонаж: параметр рта", () => {
  it("находит ParamMouthOpenY и PARAM_MOUTH_OPEN_Y (Haru)", () => {
    expect(pickMouthParamId(["ParamAngleX", "ParamMouthOpenY"])).toBe("ParamMouthOpenY");
    expect(pickMouthParamId(["PARAM_ANGLE_X", "PARAM_MOUTH_OPEN_Y"])).toBe("PARAM_MOUTH_OPEN_Y");
  });

  it("у модели без параметра рта — null, а не первый попавшийся", () => {
    expect(pickMouthParamId(["PARAM_ANGLE_X", "PARAM_EYE_L_OPEN"])).toBeNull();
    expect(pickMouthParamId([])).toBeNull();
  });
});

describe("персонаж: сцены и вид", () => {
  it("по умолчанию — сцены, а не Live2D; мусор в kind сводится к сценам", () => {
    expect(PET_DEFAULTS.kind).toBe("scenes");
    expect(sanitizePetSettings({ kind: "что-то" }).kind).toBe("scenes");
    expect(sanitizePetSettings({ kind: "live2d" }).kind).toBe("live2d");
  });

  it("у новых состояний (writing, compacting) есть пути моушена и выражения", () => {
    expect(MOTION_PREFS.writing.length).toBeGreaterThan(0);
    expect(MOTION_PREFS.compacting.length).toBeGreaterThan(0);
    expect(EXPRESSION_PREFS.writing.length).toBeGreaterThan(0);
    expect(EXPRESSION_PREFS.compacting.length).toBeGreaterThan(0);
  });
});

describe("персонаж: запасной рот", () => {
  it("запасной рот всегда в диапазоне 0..1 и меняется во времени (рот движется)", () => {
    const samples = Array.from({ length: 60 }, (_, i) => fallbackMouth(i * 0.03, 1));
    expect(samples.every((v) => v >= 0 && v <= 1)).toBe(true);
    expect(Math.max(...samples) - Math.min(...samples)).toBeGreaterThan(0.2);
    expect(fallbackMouth(1, 0)).toBe(0);
  });
});

describe("персонаж: липсинк", () => {
  it("RMS тишины — 0, синусоида даёт ожидаемую величину", () => {
    expect(rms(new Float32Array(64))).toBe(0);
    const sine = new Float32Array(1000).map((_, i) => Math.sin((2 * Math.PI * i) / 100));
    expect(rms(sine)).toBeCloseTo(Math.SQRT1_2, 2);
  });

  it("уровень рта ограничен 0..1 и растёт с чувствительностью", () => {
    expect(mouthFromRms(0, 1)).toBe(0);
    expect(mouthFromRms(10, 2)).toBe(1);
    expect(mouthFromRms(0.1, 2)).toBeGreaterThan(mouthFromRms(0.1, 1));
  });

  it("открытие быстрее закрытия: за одинаковое время рот поднимается выше, чем опускается", () => {
    const up = smoothMouth(0, 1, 30) - 0;
    const down = 1 - smoothMouth(1, 0, 30);
    expect(up).toBeGreaterThan(down);
    expect(smoothMouth(0.5, 0.5, 100)).toBe(0.5);
    expect(smoothMouth(0, 1, 0)).toBe(0);
  });
});
