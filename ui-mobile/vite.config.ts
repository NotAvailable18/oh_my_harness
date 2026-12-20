import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Мобильный фронтенд — отдельный Vite-проект (не адаптив основного UI).
// Dev: сервер слушает 0.0.0.0:5174 (локальный IP), /api и /ws проксируются в бэкенд moh-shell по HTTPS.
// Сертификат самоподписанный, поэтому secure: false. changeOrigin ставит Host 127.0.0.1:8787,
// который пропускает проверка Host на бэкенде (иначе 421).
// Prod: бэкенд сам раздаёт собранный dist из ui-mobile/dist на своём порту (8787, HTTPS).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5174,
    strictPort: true,
    host: true, // 0.0.0.0 — доступ с телефона по локальному IP
    proxy: {
      "/api": { target: "https://127.0.0.1:8787", changeOrigin: true, secure: false },
      "/ws": { target: "https://127.0.0.1:8787", ws: true, changeOrigin: true, secure: false },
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
