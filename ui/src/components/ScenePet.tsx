import { useEffect, useRef, useSyncExternalStore } from "react";
import { getPetSettings, getPetState, patchPetSettings, subscribePetSettings, subscribePetState, type PetState } from "../lib/pet";
import { petMouth } from "../lib/petRuntime";

/** подписи для подсказки и тестов: что делает персонаж в каждом состоянии */
export const SCENE_TITLE: Record<PetState, string> = {
  idle: "отдыхает",
  listening: "слушает",
  thinking: "читает",
  writing: "пишет",
  speaking: "говорит",
  compacting: "сжигает бумаги",
  error: "ошибка",
};

const W = 220;

/** общий персонаж: тело, глаза, рот. Реквизит (книжка, стол, печь) — отдельные слои вокруг */
function Body({ state, mouthRef }: { state: PetState; mouthRef: React.RefObject<SVGEllipseElement | null> }) {
  const sad = state === "error";
  const reading = state === "thinking";
  return (
    <g className={`pc-figure${sad ? " pc-shake" : ""}`}>
      {/* тело: мягкое «пузо» с дыханием */}
      <g className="pc-breathe">
        <ellipse cx="100" cy="122" rx="52" ry="48" className="pc-shell" />
        <ellipse cx="100" cy="128" rx="34" ry="28" className="pc-belly" />
      </g>
      {/* глаза: моргают, а при чтении смотрят по строчкам */}
      <g className={`pc-eyes${reading ? " pc-read" : " pc-blink"}`}>
        <ellipse cx="82" cy="106" rx="6" ry={sad ? 4 : 7} className="pc-eye" />
        <ellipse cx="118" cy="106" rx="6" ry={sad ? 4 : 7} className="pc-eye" />
      </g>
      {sad && (
        <>
          <path d="M74 92 L88 97" className="pc-brow" />
          <path d="M126 92 L112 97" className="pc-brow" />
          <path d="M116 116 q3 8 0 12 q-3 -4 0 -12z" className="pc-tear" />
          <path d="M88 146 Q100 136 112 146" className="pc-frown" />
        </>
      )}
      {!sad && (
        // рот: в «говорит» открыт и растягивается по уровню липсинка (petMouth), в остальных — улыбка
        state === "speaking" ? (
          <ellipse ref={mouthRef} cx="100" cy="140" rx="9" ry="6" className="pc-mouth talking" />
        ) : (
          <path d="M90 138 Q100 147 110 138" className="pc-smile" />
        )
      )}
      {/* щёчки */}
      <circle cx="70" cy="124" r="5" className="pc-cheek" />
      <circle cx="130" cy="124" r="5" className="pc-cheek" />
    </g>
  );
}

/** реквизит на каждое состояние */
function Prop({ state }: { state: PetState }) {
  switch (state) {
    case "listening":
      return (
        <g>
          <path d="M58 98 Q58 58 100 58 Q142 58 142 98" className="pc-phones" />
          <rect x="50" y="96" width="14" height="22" rx="5" className="pc-cup" />
          <rect x="136" y="96" width="14" height="22" rx="5" className="pc-cup" />
          <path d="M170 110 q6 10 0 20" className="pc-wave w1" />
          <path d="M180 104 q9 16 0 32" className="pc-wave w2" />
        </g>
      );
    case "thinking":
      // книжка на коленях: раскрытые страницы
      return (
        <g className="pc-book">
          <path d="M60 170 Q80 160 100 166 Q120 160 140 170 L140 192 Q120 186 100 192 Q80 186 60 192Z" className="pc-pages" />
          <path d="M100 166 L100 192" className="pc-spine" />
          <path d="M70 176 Q82 172 94 176 M106 176 Q118 172 130 176" className="pc-lines" />
        </g>
      );
    case "writing":
      // стол, листок и перо, которое пишет
      return (
        <g>
          <rect x="24" y="178" width="152" height="12" rx="4" className="pc-desk" />
          <rect x="112" y="156" width="54" height="24" rx="3" className="pc-paper" />
          <path d="M118 166 h40 M118 172 h30" className="pc-scribble" />
          <rect x="96" y="170" width="46" height="5" rx="2.5" className="pc-pen" />
        </g>
      );
    case "speaking":
      return (
        <g className="pc-bubble">
          <circle cx="164" cy="58" r="4" className="pc-dot d1" />
          <circle cx="178" cy="50" r="5" className="pc-dot d2" />
          <circle cx="194" cy="42" r="6" className="pc-dot d3" />
        </g>
      );
    case "compacting":
      // печь выезжает снизу справа, листы летят в топку, пламя мерцает
      return (
        <g>
          <g className="pc-furnace">
            <rect x="152" y="128" width="58" height="72" rx="8" className="pc-stove" />
            <rect x="162" y="150" width="38" height="28" rx="5" className="pc-mouthfire" />
            <path d="M170 176 q5 -14 10 0 q5 -12 10 0 q5 -10 6 0" className="pc-flame" />
            <rect x="158" y="124" width="46" height="6" rx="3" className="pc-vent" />
          </g>
          <rect x="18" y="108" width="20" height="26" rx="2" className="pc-sheet s1" />
          <rect x="22" y="134" width="20" height="26" rx="2" className="pc-sheet s2" />
          <rect x="12" y="158" width="20" height="26" rx="2" className="pc-sheet s3" />
        </g>
      );
    case "error":
      return <g className="pc-sweat"><circle cx="148" cy="80" r="3" className="pc-dot d2" /></g>;
    case "idle":
    default:
      return (
        <g className="pc-sparkle">
          <path d="M168 60 l3 -8 l3 8 l8 3 l-8 3 l-3 8 l-3 -8 l-8 -3z" className="pc-star" />
        </g>
      );
  }
}

/**
 * Персонаж-сцены: один и тот же герой, но вокруг него меняется реквизит по состоянию ассистента.
 * Перетаскивается мышью (сдвиг сохраняется), положение и масштаб — из настроек «Персонаж».
 */
export default function ScenePet() {
  const s = useSyncExternalStore(subscribePetSettings, getPetSettings);
  const state = useSyncExternalStore(subscribePetState, getPetState);
  const mouthRef = useRef<SVGEllipseElement | null>(null);
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);

  // рот в «говорит» растягивается по уровню липсинка: тот же petMouth, что и у Live2D
  useEffect(() => {
    if (state !== "speaking" || typeof requestAnimationFrame !== "function") return;
    let raf = 0;
    const tick = () => {
      const el = mouthRef.current;
      if (el) el.style.transform = `scaleY(${0.3 + petMouth.level * 1.6})`;
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [state]);

  if (!s.enabled || s.kind !== "scenes") return null;

  const pos: React.CSSProperties =
    s.preset === "bottom-left"
      ? { left: 16, bottom: 16 }
      : s.preset === "bottom-right"
        ? { right: 16, bottom: 16 }
        : { left: "50%", top: "50%", marginLeft: -(W * s.scale) / 2, marginTop: -(W * s.scale) / 2 };

  const onDown = (e: React.PointerEvent<HTMLDivElement>) => {
    drag.current = { x: e.clientX, y: e.clientY, ox: s.offsetX, oy: s.offsetY };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (d) patchPetSettings({ offsetX: d.ox + e.clientX - d.x, offsetY: d.oy + e.clientY - d.y });
  };
  const onUp = () => {
    drag.current = null;
  };

  return (
    <div
      className="pet-scene"
      aria-label={`персонаж: ${SCENE_TITLE[state]}`}
      style={{ ...pos, width: W * s.scale, opacity: s.opacity, transform: `translate(${s.offsetX}px, ${s.offsetY}px)` }}
      onPointerDown={onDown}
      onPointerMove={onMove}
      onPointerUp={onUp}
      onPointerCancel={onUp}
    >
      <svg viewBox="0 0 220 220" width="100%" height="auto" data-scene={state} role="img" aria-label={SCENE_TITLE[state]}>
        <Prop state={state} />
        <Body state={state} mouthRef={mouthRef} />
      </svg>
      {/* подпись: пока персонаж занят, видно, что он делает (читает, пишет, сжигает…) */}
      {state !== "idle" && <div className="pet-caption">{SCENE_TITLE[state]}…</div>}
    </div>
  );
}
