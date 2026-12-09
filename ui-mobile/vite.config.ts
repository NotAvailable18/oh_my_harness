import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Мобильный фронтенд — отдельный Vite-проект (не адаптив основного UI).
// Dev: сервер слушает 0.0.0.0:5174 (локальный IP), /api и /ws проксируются в бэкенд moh-shell.
// Prod: бэкенд сам раздаёт собранный dist из ui-mobile/dist на своём порту (8787).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5174,
    strictPort: true,
    host: true, // 0.0.0.0 — доступ с телефона по локальному IP
    proxy: {
      "/api": { target: "http://127.0.0.1:8787", changeOrigin: true },
      "/ws": { target: "ws://127.0.0.1:8787", ws: true },
    },
    watch: {
      ignored: [/\.tmpdir[\\/]/, /\.[^\\/]+\.tmp$/],
    },
  },
  build: {
    target: "es2021",
    outDir: "dist",
  },
});