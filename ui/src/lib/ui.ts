import type { UiPrefs } from "../types";

export const DEFAULT_UI: UiPrefs = { veil: 0.24, panel: 0.28, bg: "#2a2a2e" };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** `#rgb` / `#rrggbb` → [r,g,b]; при мусоре возвращает графит */
export function hexToRgb(hex: string): [number, number, number] {
  const h = (hex || "").trim().replace("#", "");
  const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h;
  if (!/^[0-9a-f]{6}$/i.test(full)) return [42, 42, 46];
  const n = parseInt(full, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** превращает настройки UI в CSS-переменные (живой предпросмотр в модалке) */
export function applyUiPrefs(ui: UiPrefs | null | undefined): void {
  const prefs = ui ?? DEFAULT_UI;
  const [r, g, b] = hexToRgb(prefs.bg);
  const veil = clamp(Number.isFinite(prefs.veil) ? prefs.veil : DEFAULT_UI.veil, 0, 1);
  const panel = clamp(Number.isFinite(prefs.panel) ? prefs.panel : DEFAULT_UI.panel, 0, 1);
  const css = document.documentElement.style;
  css.setProperty("--bg", `rgb(${r}, ${g}, ${b})`);
  // вуаль = альфа фона окна: под ним acrylic от Windows, поэтому плотность регулируется
  // именно альфа-каналом (0..1), а не смешением с чёрным
  css.setProperty("--window-veil", `rgba(${r}, ${g}, ${b}, ${veil.toFixed(3)})`);
  css.setProperty("--panel", `rgba(0, 0, 0, ${panel.toFixed(3)})`);
  css.setProperty("--panel-2", `rgba(0, 0, 0, ${clamp(panel + 0.08, 0, 1).toFixed(3)})`);
  css.setProperty("--panel-3", `rgba(0, 0, 0, ${clamp(panel + 0.18, 0, 1).toFixed(3)})`);
}
