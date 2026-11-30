/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: "127.0.0.1",
    watch: {
      // редакторы (и наш write/edit) меняют файлы через временный файл + rename:
      // chokidar лезет watcher'ом в `.XXXX.tmpdir/…tmp`, ловит EBUSY и роняет dev-сервер
      ignored: [/\.tmpdir[\\/]/, /\.[^\\/]+\.tmp$/],
    },
  },
  build: {
    target: "es2021",
    outDir: "dist",
  },
  test: {
    environment: "jsdom",
    globals: true,
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
