// Синхронизация Live2D-ассетов перед сборкой UI.
// Источник: src-tauri/resources/live2d (локально, в git не коммитим).
// Куда: ui/public/live2d — Vite положит их в dist, webview отдаст без asset-протокола.
// Пишет models.json: [{ name, file }] — список моделей для настроек «Персонаж».
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = resolve(here, "../../src-tauri/resources/live2d");
const dst = resolve(here, "../public/live2d");

rmSync(dst, { recursive: true, force: true });
mkdirSync(dst, { recursive: true });

const models = [];
if (existsSync(src)) {
  cpSync(src, dst, { recursive: true });
  // модель = папка с *.model3.json (внутри могут быть подпапки текстур — берём файл как есть)
  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (statSync(p).isDirectory()) walk(p);
      else if (name.endsWith(".model3.json")) {
        const rel = relative(dst, p).split("\\").join("/");
        models.push({ name: rel.split("/")[0], file: rel });
      }
    }
  };
  walk(dst);
  console.log(`[live2d] моделей: ${models.length}`);
} else {
  console.log("[live2d] src-tauri/resources/live2d нет — персонаж выключен, models.json пустой");
}

writeFileSync(join(dst, "models.json"), JSON.stringify(models, null, 2));
