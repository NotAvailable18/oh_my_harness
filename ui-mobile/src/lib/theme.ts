/**
 * Тема сайта: auto (как в системе) / light / dark.
 * Выбранный режим хранится в localStorage "mohm.theme" и применяется атрибутом
 * data-theme на <html> — в CSS две палитры. color-scheme сообщает браузеру,
 * что страница сама управляет цветами, поэтому принудительное затемнение
 * (force-dark) на Android его больше не красит криво.
 */

export type ThemeMode = "auto" | "light" | "dark";

const KEY = "mohm.theme";
const DARK_BG = "#0e1015";
const LIGHT_BG = "#eef1f6";

export function getMode(): ThemeMode {
  const v = localStorage.getItem(KEY);
  return v === "light" || v === "dark" ? v : "auto";
}

/** Эффективная тема для режима: auto раскрывается через системную preference. */
export function resolve(mode: ThemeMode): "light" | "dark" {
  if (mode !== "auto") return mode;
  try {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  } catch {
    return "dark";
  }
}

export function applyMode(mode: ThemeMode) {
  const eff = resolve(mode);
  document.documentElement.dataset.theme = eff;
  const tc = document.querySelector('meta[name="theme-color"]');
  if (tc) tc.setAttribute("content", eff === "dark" ? DARK_BG : LIGHT_BG);
}

export function setMode(mode: ThemeMode) {
  localStorage.setItem(KEY, mode);
  applyMode(mode);
}

/** Вызывается при старте: применяет режим и следит за системной темой в auto. */
export function initTheme() {
  applyMode(getMode());
  let mq: MediaQueryList;
  try {
    mq = window.matchMedia("(prefers-color-scheme: dark)");
  } catch {
    return;
  }
  const onChange = () => {
    if (getMode() === "auto") applyMode("auto");
  };
  if (typeof mq.addEventListener === "function") mq.addEventListener("change", onChange);
  else if (typeof mq.addListener === "function") mq.addListener(onChange);
}