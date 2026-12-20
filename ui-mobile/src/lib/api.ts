// Мост к бэкенду moh-shell: команды — POST /api/<cmd>, события — WebSocket /ws.
// В проде фронтенд раздаётся тем же сервером, поэтому относительные пути работают всегда.
// Защищённые маршруты требуют device-токен: Bearer для HTTP, ?access_token= для WS.

import { clearToken, getDeviceId, getToken, setToken } from "./auth";

// ── Авторизация ─────────────────────────────────────────────────────────────────

type UnauthorizedHandler = () => void;

const unauthorizedHandlers = new Set<UnauthorizedHandler>();

/** Подписка на потерю доступа (401 или код 4401 на WS): токен уже стёрт, нужно сопряжение заново. */
export function onUnauthorized(handler: UnauthorizedHandler): () => void {
  unauthorizedHandlers.add(handler);
  return () => {
    unauthorizedHandlers.delete(handler);
  };
}

/** Стирает токен и сокет и оповещает подписчиков. Отказ по уже заменённому токену игнорируем. */
function revokeSession(sentToken: string | null): void {
  if (getToken() !== sentToken) return;
  clearToken();
  dropSocket();
  for (const h of unauthorizedHandlers) h();
}

function authHeaders(token: string | null): Record<string, string> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (token) headers.Authorization = `Bearer ${token}`;
  return headers;
}

// ── Команды ─────────────────────────────────────────────────────────────────────

export async function invoke<T = any>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const token = getToken();
  const res = await fetch(`/api/${cmd}`, {
    method: "POST",
    headers: authHeaders(token),
    body: JSON.stringify(args),
  });
  if (res.status === 401) revokeSession(token);
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const body = await res.json();
      if (body && typeof body.error === "string") msg = body.error;
    } catch {
      /* тело не JSON */
    }
    throw new Error(msg);
  }
  return (await res.json()) as T;
}

// ── Сопряжение ──────────────────────────────────────────────────────────────────

async function readJson(res: Response): Promise<any> {
  try {
    return await res.json();
  } catch {
    return null;
  }
}

/** Русское сообщение по ответу /api/pair/complete: bad_code, expired, locked. */
function pairError(status: number, body: any): Error {
  const code = typeof body?.error === "string" ? body.error : "";
  if (code === "bad_code" || status === 401) {
    const left = typeof body?.attempts_left === "number" ? body.attempts_left : null;
    if (left === null) return new Error("Неверный код.");
    if (left > 0) return new Error(`Неверный код. Осталось попыток: ${left}.`);
    return new Error("Неверный код. Попытки закончились — создайте новый код на ПК.");
  }
  if (code === "expired" || status === 410) {
    return new Error("Код истёк. Создайте новый код на ПК.");
  }
  if (code === "locked" || status === 429) {
    return new Error("Слишком много неверных попыток. Подождите или создайте новый код на ПК.");
  }
  return new Error(`Не удалось выполнить сопряжение (HTTP ${status}).`);
}

/** Сопряжение по 6-значному коду с ПК. При успехе сохраняет device-токен. */
export async function pairWithCode(code: string, deviceName: string): Promise<void> {
  let res: Response;
  try {
    res = await fetch("/api/pair/complete", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code, device_id: getDeviceId(), device_name: deviceName }),
    });
  } catch {
    throw new Error("Нет связи с ПК. Проверьте, что Moh запущен и телефон в той же сети.");
  }
  const body = await readJson(res);
  if (res.ok && typeof body?.token === "string") {
    setToken(body.token);
    return;
  }
  throw pairError(res.status, body);
}

/** «Забыть устройство»: отзывает токен на ПК и стирает его локально, даже если ПК не ответил. */
export async function forgetDevice(): Promise<void> {
  const token = getToken();
  try {
    const res = await fetch("/api/pair/forget", {
      method: "POST",
      headers: authHeaders(token),
      body: "{}",
    });
    // 401 значит, что токен уже отозван на ПК, цель достигнута
    if (!res.ok && res.status !== 401) {
      throw new Error(`Не удалось отозвать устройство на ПК (HTTP ${res.status}).`);
    }
  } finally {
    clearToken();
    dropSocket();
  }
}

// ── События ────────────────────────────────────────────────────────────────────

export interface BusEvent {
  name: string;
  payload: any;
}

type Handler = (evt: BusEvent) => void;

const handlers = new Set<Handler>();
let ws: WebSocket | null = null;
let retries = 0;
let closedByUser = false;

/** Открывает /ws с токеном. Без токена не подключаемся: сервер всё равно ответил бы 401. */
export function connectEvents(): void {
  const token = getToken();
  if (ws || closedByUser || !token) return;
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const sock = new WebSocket(`${proto}://${location.host}/ws?access_token=${encodeURIComponent(token)}`);
  ws = sock;
  sock.onopen = () => {
    retries = 0;
  };
  sock.onmessage = (e) => {
    if (ws !== sock) return; // сокет уже заменён или сброшен
    try {
      const evt = JSON.parse(e.data) as BusEvent;
      for (const h of handlers) h(evt);
    } catch {
      /* битый кадр — пропускаем */
    }
  };
  sock.onclose = (e) => {
    if (ws === sock) ws = null;
    if (e.code === 4401) {
      // токен отозван на ПК: стираем и просим сопряжение, без переподключения
      revokeSession(token);
      return;
    }
    if (!closedByUser) {
      const delay = Math.min(500 * 2 ** retries++, 8000);
      setTimeout(connectEvents, delay);
    }
  };
  sock.onerror = () => {
    sock.close();
  };
}

export function onEvent(h: Handler): () => void {
  handlers.add(h);
  return () => handlers.delete(h);
}

/** Закрывает текущий сокет без переподключения (токен уже не действителен). */
function dropSocket(): void {
  const s = ws;
  ws = null;
  s?.close();
}

export function closeEvents(): void {
  closedByUser = true;
  dropSocket();
}
