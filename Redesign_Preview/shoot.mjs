// Временный скрипт съёмки: подключается к headless Edge по DevTools-протоколу,
// кликает по экранам демо-режима и сохраняет PNG рядом с этим файлом.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const port = 9333;

const appUrl = "http://127.0.0.1:4173/?demo=1";
const listTargets = async () => (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
let targets = await listTargets();
let page = targets.find((t) => t.type === "page" && t.url.includes("127.0.0.1:4173"));
if (!page) {
  // нужной вкладки нет (в профиле открылись служебные страницы): открываем приложение в новой
  await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(appUrl)}`, { method: "PUT" });
  await new Promise((r) => setTimeout(r, 2500));
  targets = await listTargets();
  page = targets.find((t) => t.type === "page" && t.url.includes("127.0.0.1:4173"));
}
if (!page) throw new Error("вкладка приложения не найдена (порт 4173 / 9333)");
console.log("target:", page.url);

const ws = new WebSocket(page.webSocketDebuggerUrl);
let seq = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  }
};
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});

const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = ++seq;
    // страховка: если ответа нет — не висим, а логируем и идём дальше
    const guard = setTimeout(() => {
      console.log("no reply to", method);
      pending.delete(id);
      resolve({ result: {} });
    }, 15000);
    pending.set(id, (m) => {
      clearTimeout(guard);
      resolve(m);
    });
    ws.send(JSON.stringify({ id, method, params }));
  });
const evalJs = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  return r.result?.result?.value ?? r.result?.exceptionDetails?.text ?? null;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const shot = async (name) => {
  // фоновая вкладка headless не рисует кадр — без этого снимок не приходит
  await send("Page.bringToFront");
  await sleep(400);
  const r = await send("Page.captureScreenshot", { format: "png" });
  if (!r.result?.data) {
    console.log("no image for", name);
    return;
  }
  writeFileSync(join(here, `${name}.png`), Buffer.from(r.result.data, "base64"));
  console.log("saved", name);
};
// клик по первому элементу селектора, чей текст содержит подстроку
const clickText = (selector, text) =>
  evalJs(`(() => {
    const el = [...document.querySelectorAll(${JSON.stringify(selector)})]
      .find((e) => e.textContent.includes(${JSON.stringify(text)}));
    if (!el) return "miss: " + ${JSON.stringify(text)};
    el.click();
    return "ok";
  })()`);
const clickSel = (selector) =>
  evalJs(`(() => { const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return "miss: " + ${JSON.stringify(selector)}; el.click(); return "ok"; })()`);

await send("Page.enable");
await send("Emulation.setDeviceMetricsOverride", {
  width: 1672,
  height: 941,
  deviceScaleFactor: 1,
  mobile: false,
});
// чистый старт: перезагрузка, чтобы дашборд снимался с первого экрана, а не с прошлого состояния
await send("Page.reload", { ignoreCache: true });
await sleep(3500);
await shot("01-dashboard");

console.log(await clickText(".nav-row", "Проекты"));
await sleep(900);
await shot("02-projects");

console.log(await clickSel(".pgrid-card"));
await sleep(900);
await shot("03-project-panel");

console.log(await clickSel(".sessions .card"));
await sleep(1500);
await shot("04-chat");

// правая панель: открываем кнопкой «панель» и смотрим вкладку «Файлы» (дерево должно быть свёрнуто)
console.log(await clickSel('[title="панель"]'));
await sleep(700);
await shot("06-panel-open");
console.log(await clickText(".tab", "Файлы"));
await sleep(700);
await shot("07-files-tree");

console.log(await clickText(".side-nav .nav-row", "Настройки"));
await sleep(900);
await shot("05-settings");

ws.close();
