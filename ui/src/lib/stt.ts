// STT: решение «что делать с записанным голосом» вынесено из компонентов,
// чтобы его можно было проверить без React и без сервера.
import type { Attachment, GuiSettings, ModelInfo, SttStatus } from "../types";

export type SttMode = "off" | "tool" | "insert";

export function sttMode(s: GuiSettings | null): SttMode {
  const m = s?.stt?.mode;
  return m === "tool" || m === "insert" ? m : "off";
}

/** модель слышит аудио — значит запись уходит как input_audio, без движка */
export function modelHears(model: ModelInfo | null): boolean {
  return Boolean(model?.audio);
}

/**
 * Режим insert: харнесс расшифровывает запись сервером и отправляет транскрипт
 * вместе с аудиофайлом в сессию (файл сохраняется в media/). Работает только
 * когда движок включён, режим insert и модель аудио не принимает — иначе
 * запись уходит модели как есть.
 */
export function insertsTranscript(s: GuiSettings | null, model: ModelInfo | null): boolean {
  return Boolean(s?.stt?.enabled) && sttMode(s) === "insert" && !modelHears(model);
}

/** класс точки индикатора: пусто — живой, warn — включён, но не отвечает, off — выключен */
export function sttDot(s: GuiSettings | null, status: SttStatus | null): string {
  if (!s?.stt?.enabled) return "off";
  return status?.ok ? "" : "warn";
}

/** подпись под индикатором: движок и фактический исполнительный провайдер */
export function sttTitle(s: GuiSettings | null, status: SttStatus | null): string {
  if (!s?.stt?.enabled) return "STT выключен";
  if (!status?.ok) return `STT: ${status?.error || "сервер не отвечает"}`;
  return `STT: ${status.engine || "stt"} · ${status.provider || "?"} · ${status.model || "модель"}`;
}

/** транскрипт уже получен (например, в композере) — второй раз расшифровывать не нужно */
export function alreadyTranscribed(a: Attachment): boolean {
  return a.kind === "audio" && Boolean(a.text?.trim());
}

/**
 * Режим секретаря для голосовой записи: всё кроме «insert» — запись уйдёт
 * вложением (слышащая модель получит аудио как есть; иначе его расшифрует
 * бэкенд (auto) или агент через инструмент transcribe). «insert» — сервер
 * расшифровывает запись и кладёт транскрипт в поле ввода.
 */
export function voiceGoesAsAttachment(secretarySttMode?: string | null): boolean {
  return (secretarySttMode ?? "auto") !== "insert";
}

/**
 * Транскрипт в поле ввода: сообщение начинается сразу с текста расшифровки —
 * без ведущих пробелов и переносов строки; дописываем к существующему тексту
 * через один пробел. Пустой транскрипт поле не трогает.
 */
export function composerInsert(existing: string, trText: string): string {
  const ins = trText.trim();
  if (!ins) return existing;
  return existing.trim() ? `${existing} ${ins}` : ins;
}
