import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import FloatAssistant from "./components/FloatAssistant";
import { isTauri, makeBackend, type Backend } from "./lib/bridge";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./tokens.css";
import "./styles.css";
import "./material.css";

// в Tauri окно transparent + acrylic: фон должен быть полупрозрачным, иначе блюр не видно
document.documentElement.classList.toggle("tauri", isTauri());

/**
 * Флоат-окно определяется меткой окна (`float`, ставит Rust-команда float_open)
 * либо ?float=1 в URL — так флоат работает и в dev-сервере, и в собранном окне.
 */
function isFloatWindow(): boolean {
  if (new URLSearchParams(window.location.search).get("float") === "1") return true;
  try {
    // @tauri-apps/api работает через __TAURI_INTERNALS__ — withGlobalTauri не нужен
    return getCurrentWindow().label === "float";
  } catch {
    return false;
  }
}

/** Минимальная обёртка: бэкенд + маленький чат ассистента вместо всего App. */
function FloatRoot() {
  const [backend, setBackend] = useState<Backend | null>(null);
  useEffect(() => {
    void makeBackend().then(setBackend);
  }, []);
  if (!backend) return null;
  return <FloatAssistant backend={backend} />;
}

const floatMode = isFloatWindow();

// Surface boot failures in the page itself (debug aid: blank screen is otherwise silent).
window.addEventListener("error", (e) => {
  const root = document.getElementById("root");
  if (root && !root.hasChildNodes()) {
    const pre = document.createElement("pre");
    pre.style.cssText = "color:#f87171;padding:16px;font:12px/1.5 monospace;white-space:pre-wrap";
    pre.textContent = `boot error: ${e.message}\n${e.error?.stack ?? ""}`;
    root.appendChild(pre);
  }
});

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {floatMode ? <FloatRoot /> : <App />}
  </React.StrictMode>
);
