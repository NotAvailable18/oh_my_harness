// Вложения чата: файлы с диска и запись голоса. Здесь же проверка, принимает ли
// их выбранная модель (изображения — vision, аудио — флаг `audio`).
import type { Attachment, GuiSettings, ModelInfo } from "../types";

/** картинка/аудио крупнее не отправляем: запрос уйдёт в мегабайты */
export const MAX_MEDIA_BYTES = 4 * 1024 * 1024;
/** текст файла срезаем: ядро режет ещё и на 60k символов */
export const MAX_TEXT_BYTES = 200 * 1024;

const TEXT_RE = /\.(rs|ts|tsx|js|jsx|json|jsonl|md|txt|toml|yaml|yml|lock|css|html|xml|py|go|sh|ps1|bat|csv|log|ini|toml)$/i;
const AUDIO_RE = /\.(wav|mp3|webm|ogg|m4a|aac|flac|opus)$/i;

export function kindOf(file: { name: string; type: string }): "text" | "image" | "audio" | null {
  if (file.type.startsWith("image/")) return "image";
  if (file.type.startsWith("audio/") || AUDIO_RE.test(file.name)) return "audio";
  if (file.type.startsWith("text/") || TEXT_RE.test(file.name)) return "text";
  return null;
}

function toBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => {
      const s = String(fr.result ?? "");
      resolve(s.includes(",") ? s.slice(s.indexOf(",") + 1) : s);
    };
    fr.onerror = () => reject(fr.error);
    fr.readAsDataURL(blob);
  });
}

function readText(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => resolve(String(fr.result ?? ""));
    fr.onerror = () => reject(fr.error);
    fr.readAsText(blob);
  });
}

/** Файл → вложение. `null` — тип или размер не подходят. */
export async function fromFile(file: File): Promise<Attachment | null> {
  const kind = kindOf(file);
  if (!kind) return null;
  if (kind === "text") {
    const text = await readText(file.size > MAX_TEXT_BYTES ? file.slice(0, MAX_TEXT_BYTES) : file);
    return {
      kind,
      name: file.name,
      mime: file.type || "text/plain",
      size: file.size,
      text,
    };
  }
  if (file.size > MAX_MEDIA_BYTES) return null;
  const data = await toBase64(file);
  return {
    kind,
    name: file.name,
    mime: file.type || (kind === "image" ? "image/png" : "audio/webm"),
    size: file.size,
    data,
  };
}

/** Запись голоса (MediaRecorder) → аудио-вложение. */
export async function fromBlob(blob: Blob, name: string): Promise<Attachment> {
  return {
    kind: "audio",
    name,
    mime: blob.type || "audio/webm",
    size: blob.size,
    data: await toBase64(blob),
  };
}

/**
 * Модель, которая реально используется в этом чате.
 * Привязка сессии (`active_provider` в `viewSettings`) первична, но модель могла быть
 * выбрана из другого провайдера: ищем её по всем провайдерам, иначе `activeModel`
 * возвращает null и чат утверждает, что модель «не принимает» то, что она принимает.
 */
export function activeModel(s: GuiSettings | null): ModelInfo | null {
  if (!s) return null;
  const active = s.providers.find((x) => x.id === s.active_provider) ?? null;
  const id = s.selected_model ?? active?.selected_model ?? active?.models[0]?.id;
  if (!id) return null;
  const order = active ? [active, ...s.providers.filter((x) => x !== active)] : s.providers;
  for (const pr of order) {
    const m = pr.models.find((x) => x.id === id);
    if (m) return m;
  }
  return null;
}

/** Можно ли отправить эти вложения выбранной модели. `stt` — если движок включён
 * и режим не off, аудио обрабатывает харнесс (транскрипт ложится в сообщение,
 * файл остаётся в сессии; в режиме tool расшифровывает агент) — тогда запись
 * разрешена и модели без флага audio. */
export function acceptedBy(
  model: ModelInfo | null,
  atts: Attachment[],
  stt?: GuiSettings["stt"] | null,
): { ok: boolean; why?: string } {
  if (atts.some((a) => a.kind === "image")) {
    if (model?.images !== true) {
      return {
        ok: false,
        why: model
          ? model.images === null
            ? `модель ${model.id}: флаг «Изображения» не выставлен (галка у модели)`
            : `модель ${model.id} не принимает изображения (включи галку «Изображения» у модели)`
          : "модель не найдена в списке моделей — изображения не отправим",
      };
    }
  }
  if (atts.some((a) => a.kind === "audio")) {
    const sttHandles = Boolean(stt?.enabled) && stt?.mode !== "off";
    if (model?.audio !== true && !sttHandles) {
      return {
        ok: false,
        why: model
          ? model.audio === null
            ? `модель ${model.id}: флаг «Аудио» не выставлен (галка у модели)`
            : `модель ${model.id} не принимает аудио (включи галку «Аудио» у модели)`
          : "модель не найдена в списке моделей — аудио не отправим",
      };
    }
  }
  return { ok: true };
}

export function stamp(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}

/** `@<путь>`-токен в конце строки: `{ path, start }`, где `start` — позиция `@`.
 *  Триггер тот же, что у atTail (начало строки или символ после пробела/`(`);
 *  путь без пробелов и `@`, может быть абсолютным (`C:\…`, `/…`, `\\…`). */
export function parseAtToken(value: string): { path: string; start: number } | null {
  const m = /(^|[\s(])@([^\s@]+)$/.exec(value);
  if (!m) return null;
  return { path: m[2], start: value.length - m[2].length - 1 };
}

/** `@`-токен → путь для backend.readAttachment: абсолютный остаётся как есть,
 *  относительный приклеивается к корню workspace — иначе ядро прочитает его
 *  относительно CWD процесса, а не проекта. */
export function attachPath(token: string, wsPath: string | null): string {
  if (!wsPath) return token;
  if (/^[a-zA-Z]:[\\/]/.test(token) || token.startsWith("\\\\") || token.startsWith("/")) {
    return token;
  }
  return `${wsPath.replace(/[\\/]+$/, "")}/${token.replace(/^[\\/]+/, "")}`;
}

/** WAV PCM16 mono с мягким тоном: mock-запись и демо-скриншоты. */
export function silentWav(seconds = 0.5, sampleRate = 8000): string {
  const n = Math.max(1, Math.round(seconds * sampleRate));
  const dataLen = n * 2;
  const bytes = new Uint8Array(44 + dataLen);
  const put = (o: number, s: string) => {
    for (let i = 0; i < s.length; i++) bytes[o + i] = s.charCodeAt(i);
  };
  const u32 = (o: number, v: number) => {
    bytes[o] = v & 255;
    bytes[o + 1] = (v >> 8) & 255;
    bytes[o + 2] = (v >> 16) & 255;
    bytes[o + 3] = (v >> 24) & 255;
  };
  const u16 = (o: number, v: number) => {
    bytes[o] = v & 255;
    bytes[o + 1] = (v >> 8) & 255;
  };
  put(0, "RIFF");
  u32(4, 36 + dataLen);
  put(8, "WAVE");
  put(12, "fmt ");
  u32(16, 16);
  u16(20, 1);
  u16(22, 1);
  u32(24, sampleRate);
  u32(28, sampleRate * 2);
  u16(32, 2);
  u16(34, 16);
  put(36, "data");
  u32(40, dataLen);
  for (let i = 0; i < n; i++) {
    const v = Math.round(4000 * Math.sin(i / 12));
    const o = 44 + i * 2;
    bytes[o] = v & 255;
    bytes[o + 1] = (v >> 8) & 255;
  }
  let s = "";
  for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
  return btoa(s);
}
