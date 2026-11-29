import React from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles.css";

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
    <App />
  </React.StrictMode>
);
