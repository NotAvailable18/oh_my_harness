import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  EXPRESSION_PREFS,
  MOTION_PREFS,
  getPetSettings,
  getPetState,
  patchPetSettings,
  pickMouthParamId,
  pickName,
  setPetStatus,
  subscribePetSettings,
  subscribePetState,
  type PetSettings,
  type PetState,
} from "../lib/pet";
import { petMouth } from "../lib/petRuntime";
import { LIVE2D_BASE, loadCubismCore, loadModelList } from "../lib/cubism";

/** минимум из API pixi / pixi-live2d-display, который используем (типы библиотек не тащим целиком) */
interface LModel {
  width: number;
  height: number;
  scale: { x: number; y: number; set(v: number): void };
  position: { set(x: number, y: number): void };
  getBounds(): { x: number; y: number; width: number; height: number };
  motion(group: string, index?: number): Promise<boolean>;
  expression(id?: string | number): Promise<boolean>;
  internalModel: {
    motionManager: { definitions: Record<string, unknown> };
    expressionManager?: { definitions: Array<{ Name?: string; name?: string }> };
    coreModel: { setParameterValueById(id: string, value: number): void };
    on(event: "beforeModelUpdate", fn: () => void): void;
  };
  destroy(opts?: unknown): void;
  textureUrls?: string[];
}

interface Runtime {
  /** выгружает текстуры модели из кеша pixi: новая сцена грузит их заново, а не берёт удалённые */
  unload: () => void;
  app: { canvas: HTMLCanvasElement; screen: { width: number; height: number }; destroy(removeView?: boolean): void; ticker: { add(fn: () => void): void; remove(fn: () => void): void }; stage: { addChild(c: unknown): void } };
  model: LModel;
  /** высота модели при масштабе 1: от неё считаем масштаб под выбранный размер */
  baseH: number;
  /** момент тряски при ошибке (performance.now) */
  shakeUntil: number;
  tick: () => void;
}

/**
 * Ядро Cubism 6 отдаёт порядок отрисовки методом `getRenderOrders()`, а pixi-live2d-display 1.4
 * читает свойство `drawables.renderOrders` (как в Cubism 5). Без этого отрисовка падает каждый кадр.
 * Добавляем свойство-геттер, если его нет: не меняет поведения там, где оно уже есть.
 */
function shimCubism6RenderOrders(model: LModel) {
  const core = model.internalModel.coreModel as unknown as Record<string, unknown>;
  for (const holder of [core, core?._model as Record<string, unknown> | undefined]) {
    const drawables = holder?.drawables as Record<string, unknown> | undefined;
    // в ядре 6 порядок лежит на самой модели (model.renderOrders), у drawables его нет
    if (!holder || !drawables || drawables.renderOrders !== undefined || holder.renderOrders === undefined) continue;
    Object.defineProperty(drawables, "renderOrders", {
      get: () => holder.renderOrders,
      configurable: true,
    });
  }
}

/** минимум из обёртки ядра библиотеки: список id параметров и их число (поля приватные у библиотеки) */
interface CoreLike {
  _parameterIds?: string[];
  _model?: { parameters?: { count?: number } };
  getParameterIndex?: (id: string) => number;
}

/** id параметра рта: из списка ids, а если его нет — прямая проверка двух известных имён */
function findMouthParam(core: CoreLike): string | null {
  const fromList = pickMouthParamId(core._parameterIds ?? []);
  if (fromList) return fromList;
  const count = core._model?.parameters?.count ?? 0;
  for (const id of ["ParamMouthOpenY", "PARAM_MOUTH_OPEN_Y"]) {
    if (core.getParameterIndex && core.getParameterIndex(id) < count) return id;
  }
  return null;
}

/** предупреждаем о нехватке моушена/выражения один раз на сочетание, не на каждый переход */
function warnOnce(seen: Set<string>, key: string, text: string) {
  if (seen.has(key)) return;
  seen.add(key);
  console.warn(`[персонаж] ${text}`);
}

/** переключает моушен и выражение под состояние; нет нужного — fallback, без падения */
function applyState(model: LModel, s: PetState, seen: Set<string>): boolean {
  const im = model.internalModel;
  const groups = Object.keys(im.motionManager.definitions);
  const exact = pickName(MOTION_PREFS[s], groups);
  const group = exact ?? pickName(MOTION_PREFS.idle, groups);
  if (group) void model.motion(group);
  if (!exact) warnOnce(seen, `motion:${s}`, `у модели нет моушена для «${s}» — использую idle`);

  const exprNames = (im.expressionManager?.definitions ?? []).map((d) => d.Name ?? d.name ?? "").filter(Boolean);
  const expr = pickName(EXPRESSION_PREFS[s], exprNames);
  if (expr) void model.expression(expr);
  else if (exprNames.length) warnOnce(seen, `expr:${s}`, `у модели нет выражения для «${s}» — оставляю текущее`);
  // ошибка без своего моушена — короткая тряска, чтобы состояние всё равно читалось
  return s === "error" && !pickName(MOTION_PREFS.error, groups);
}

/** раскладка: пресет + сдвиг, масштаб от высоты окна, тряска при ошибке */
function place(rt: Runtime, s: PetSettings, now: number) {
  const { app, model } = rt;
  const W = app.screen.width;
  const H = app.screen.height;
  model.scale.set((H * 0.55 * s.scale) / rt.baseH);
  const w = model.width;
  const h = model.height;
  let x: number;
  let y: number;
  if (s.preset === "bottom-left") {
    x = 16;
    y = H - h - 16;
  } else if (s.preset === "bottom-right") {
    x = W - w - 16;
    y = H - h - 16;
  } else {
    x = (W - w) / 2;
    y = (H - h) / 2;
  }
  const shake = now < rt.shakeUntil ? Math.sin(now / 35) * 6 : 0;
  model.position.set(x + s.offsetX + shake, y + s.offsetY);
  app.canvas.style.opacity = String(s.opacity);
}

export default function Live2DOverlay() {
  const settings = useSyncExternalStore(subscribePetSettings, getPetSettings);
  const host = useRef<HTMLDivElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const rt = useRef<Runtime | null>(null);
  const seen = useRef(new Set<string>());
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  /** увеличиваем, когда контекст WebGL потерян: сцена пересоздаётся (как при вкл/выкл) */
  const [epoch, setEpoch] = useState(0);
  // окно свернули надолго: WebGL-контекст портится (шейдеры падают) — когда окно снова видно,
  // сцену пересоздаём, вместо того чтобы ждать вкл/выкл вручную
  useEffect(() => {
    // пересоздаём только если окно действительно было скрыто (а не при каждом событии видимости)
    let wasHidden = document.visibilityState === "hidden";
    const onVis = () => {
      if (document.visibilityState === "hidden") {
        wasHidden = true;
        return;
      }
      if (wasHidden) {
        wasHidden = false;
        setEpoch((n) => n + 1);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  // жизненный цикл: включили / сменили модель → поднимаем pixi и модель; выключили → снимаем
  useEffect(() => {
    let cancelled = false;
    const teardown = () => {
      const cur = rt.current;
      rt.current = null;
      if (!cur) return;
      cur.app.ticker.remove(cur.tick);
      // текстуры не удаляем вместе с моделью: они общие в кеше pixi (см. unload ниже)
      cur.model.destroy({ children: true, texture: false, textureSource: false });
      cur.unload();
      cur.app.destroy(true);
      if (hit.current) hit.current.style.display = "none";
    };

    if (!settings.enabled) {
      teardown();
      setPetStatus("off");
      return () => {
        cancelled = true;
      };
    }

    void (async () => {
      setPetStatus("loading");
      const list = await loadModelList();
      const wanted = getPetSettings().model;
      const entry = list.find((e) => e.name === wanted) ?? list[0];
      if (!entry) {
        setPetStatus("no-model");
        return;
      }
      if (!(await loadCubismCore())) {
        setPetStatus("no-core");
        return;
      }
      // pixi и live2d грузим только когда персонаж реально нужен (отдельные чанки)
      // cubism4-вход: модели Cubism 3/4 без рантайма Cubism 2 (тот требует live2d.min.js)
      const [pixi, live] = await Promise.all([import("pixi.js"), import("@jannchie/pixi-live2d-display/cubism4")]);
      if (cancelled) return;
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const Live2DModel = live.Live2DModel as any;
      Live2DModel.registerTicker(pixi.Ticker);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const app = new pixi.Application() as any;
      await app.init({
        backgroundAlpha: 0,
        resizeTo: window,
        antialias: true,
        autoDensity: true,
        resolution: window.devicePixelRatio || 1,
      });
      if (cancelled) {
        app.destroy(true);
        return;
      }
      host.current?.appendChild(app.canvas);
      // потеря контекста WebGL (сброс GPU, сворачивание): без восстановления персонаж пропадает
      app.canvas.addEventListener("webglcontextlost", (e: Event) => {
        e.preventDefault();
        setEpoch((n) => n + 1);
      });
      const model = (await Live2DModel.from(`${LIVE2D_BASE}${entry.file}`)) as LModel;
      if (cancelled) {
        model.destroy({ children: true, texture: false, textureSource: false });
        app.destroy(true);
        return;
      }
      shimCubism6RenderOrders(model);
      app.stage.addChild(model);
      const baseH = model.height / model.scale.y;
      // рот пишем до расчёта модели: так параметр не перекрывается анимацией
      // id рта берём из модели: у Haru это PARAM_MOUTH_OPEN_Y, а неизвестный id библиотека молча игнорирует
      const mouthId = findMouthParam(model.internalModel.coreModel as unknown as CoreLike);
      if (!mouthId) console.warn("[персонаж] у модели нет параметра открытия рта — липсинк не будет двигать рот");
      model.internalModel.on("beforeModelUpdate", () => {
        if (mouthId) model.internalModel.coreModel.setParameterValueById(mouthId, petMouth.level);
      });
      const tick = () => {
        const s = getPetSettings();
        const cur = rt.current;
        if (!cur) return;
        place(cur, s, performance.now());
        const b = model.getBounds();
        const el = hit.current;
        if (el) {
          el.style.display = "block";
          el.style.left = `${b.x}px`;
          el.style.top = `${b.y}px`;
          el.style.width = `${b.width}px`;
          el.style.height = `${b.height}px`;
        }
      };
      const textureUrls = model.textureUrls ?? [];
      rt.current = {
        app,
        model,
        baseH,
        shakeUntil: 0,
        tick,
        unload: () => {
          void pixi.Assets.unload(textureUrls).catch(() => {});
        },
      };
      app.ticker.add(tick);
      setPetStatus("ready");
      applyState(model, getPetState(), seen.current);
    })().catch((err) => {
      console.warn("[персонаж] не удалось поднять модель:", err);
      setPetStatus("error");
    });

    return () => {
      cancelled = true;
      teardown();
    };
    // модель меняется — пересоздаём сцену; остальные настройки применяются в тике на лету
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settings.enabled, settings.model, epoch]);

  // состояние ассистента → моушен/выражение; подписка живёт, пока есть модель
  useEffect(() => {
    const apply = () => {
      const cur = rt.current;
      if (!cur) return;
      const needShake = applyState(cur.model, getPetState(), seen.current);
      if (needShake) cur.shakeUntil = performance.now() + 1500;
    };
    apply();
    return subscribePetState(apply);
  }, [settings.enabled, settings.model]);

  // перетаскивание: сдвиг хранится в настройках (переживает перезапуск)
  const onDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const s = getPetSettings();
    drag.current = { x: e.clientX, y: e.clientY, ox: s.offsetX, oy: s.offsetY };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    patchPetSettings({ offsetX: d.ox + e.clientX - d.x, offsetY: d.oy + e.clientY - d.y });
  };
  const onUp = () => {
    drag.current = null;
  };

  return (
    <div className="pet-root" aria-label="персонаж ассистента" style={{ display: settings.enabled ? "block" : "none" }}>
      <div className="pet-canvas" ref={host} />
      <div className="pet-hit" ref={hit} style={{ display: "none" }} onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp} />
    </div>
  );
}
