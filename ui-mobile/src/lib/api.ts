// Мост к бэкенду moh-shell: команды — POST /api/<cmd>, события — WebSocket /ws.
// В проде фронтенд раздаётся тем же сервером, поэтому относительные пути работают всегда.

export async function invoke<T = any>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const res = await fetch(`/api/${cmd}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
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

export function connectEvents(): void {
  if (ws || closedByUser) return;
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const sock = new WebSocket(`${proto}://${location.host}/ws`);
  ws = sock;
  sock.onopen = () => {
    retries = 0;
  };
  sock.onmessage = (e) => {
    try {
      const evt = JSON.parse(e.data) as BusEvent;
      for (const h of handlers) h(evt);
    } catch {
      /* битый кадр — пропускаем */
    }
  };
  sock.onclose = () => {
    ws = null;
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

export function closeEvents(): void {
  closedByUser = true;
  ws?.close();
  ws = null;
}