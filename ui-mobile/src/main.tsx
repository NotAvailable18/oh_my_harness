import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { connectEvents } from "./lib/api";
import { initTheme } from "./lib/theme";
import "./styles.css";

initTheme();
connectEvents();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);