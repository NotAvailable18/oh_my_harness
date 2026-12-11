import { describe, expect, it } from "vitest";
import {
  alreadyTranscribed,
  composerInsert,
  insertsTranscript,
  modelHears,
  sttDot,
  sttTitle,
  sttMode,
  voiceGoesAsAttachment,
} from "./stt";
import type { Attachment, GuiSettings, ModelInfo, SttStatus } from "../types";

function settings(patch: Partial<GuiSettings["stt"]> = {}): GuiSettings {
  return {
    stt: {
      enabled: true,
      base_url: "http://127.0.0.1:8888",
      timeout_s: 60,
      mode: "insert",
      language: "ru",
      text_mode: "e2e",
      ...patch,
    },
  } as unknown as GuiSettings;
}

function model(audio?: boolean): ModelInfo {
  return { id: "m", audio } as unknown as ModelInfo;
}

describe("stt", () => {
  it("режим признаётся только off/tool/insert", () => {
    expect(sttMode(settings({ mode: "tool" }))).toBe("tool");
    expect(sttMode(settings({ mode: "crap" }))).toBe("off");
    expect(sttMode(null)).toBe("off");
  });

  it("insert работает только когда модель не слышит аудио", () => {
    expect(insertsTranscript(settings(), model(false))).toBe(true);
    // слышит — запись уходит как input_audio
    expect(insertsTranscript(settings(), model(true))).toBe(false);
    expect(insertsTranscript(settings({ mode: "tool" }), model(false))).toBe(false);
    expect(insertsTranscript(settings({ enabled: false }), model(false))).toBe(false);
    expect(modelHears(model(true))).toBe(true);
  });

  it("точка индикатора: off, warn или живая", () => {
    const live: SttStatus = { ok: true, engine: "sherpa-onnx", provider: "cpu", model: "gigaam-v4", loaded: true };
    expect(sttDot(settings(), live)).toBe("");
    expect(sttDot(settings(), { ok: false, error: "connection refused", engine: "", provider: "", model: "", loaded: false })).toBe("warn");
    // выключен — не ругаемся
    expect(sttDot(settings({ enabled: false }), live)).toBe("off");
    expect(sttTitle(settings(), { ok: true, engine: "sherpa-onnx", provider: "cuda", model: "v4_rnnt", loaded: true }))
      .toBe("STT: sherpa-onnx · cuda · v4_rnnt");
    expect(sttTitle(settings({ enabled: false }), live)).toBe("STT выключен");
  });

  it("вложение с транскриптом повторно не расшифровывается", () => {
    const att = (text?: string | null): Attachment => ({ kind: "audio", name: "v.wav", mime: "audio/wav", size: 10, text });
    expect(alreadyTranscribed(att("привет"))).toBe(true);
    expect(alreadyTranscribed(att("  "))).toBe(false);
  });

  it("голос секретаря: insert — транскрипт в поле, остальные режимы — вложением", () => {
    expect(voiceGoesAsAttachment("insert")).toBe(false);
    expect(voiceGoesAsAttachment("auto")).toBe(true);
    expect(voiceGoesAsAttachment("tool")).toBe(true);
    // режим не задан — как auto (вложение)
    expect(voiceGoesAsAttachment(undefined)).toBe(true);
    expect(voiceGoesAsAttachment(null)).toBe(true);
  });

  it("composerInsert: сообщение начинается сразу с текста расшифровки", () => {
    // пустое поле — транскрипт без ведущих пробелов и переносов
    expect(composerInsert("", " \nПривет, мир")).toBe("Привет, мир");
    // дописываем к существующему тексту через один пробел
    expect(composerInsert("текст в поле", " \nпродолжение")).toBe("текст в поле продолжение");
    // пустой транскрипт поле не трогает
    expect(composerInsert("текст", "   ")).toBe("текст");
  });
});
