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

/** Модель, которая реально используется в этом чате. */
export function activeModel(s: GuiSettings | null): ModelInfo | null {
  if (!s) return null;
  const p = s.providers.find((x) => x.id === s.active_provider);
  const id = s.selected_model ?? p?.selected_model ?? p?.models[0]?.id;
  if (!id) return null;
  return p?.models.find((m) => m.id === id) ?? null;
}

/** Можно ли отправить эти вложения выбранной модели. */
export function acceptedBy(model: ModelInfo | null, atts: Attachment[]): { ok: boolean; why?: string } {
  if (atts.some((a) => a.kind === "image") && model?.images !== true) {
    return { ok: false, why: "модель не принимает изображения (включи галку «Изображения» у модели)" };
  }
  if (atts.some((a) => a.kind === "audio") && model?.audio !== true) {
    return { ok: false, why: "модель не принимает аудио (включи галку «Аудио» у модели)" };
  }
  return { ok: true };
}

export function stamp(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}
