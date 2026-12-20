import { describe, expect, it } from "vitest";
import { acceptedBy, activeModel, attachPath, fromBlob, fromFile, kindOf, parseAtToken } from "./attachments";
import type { Attachment, GuiSettings, ModelInfo } from "../types";

const settings = {
  providers: [
    {
      id: "local",
      name: "Локальный",
      base_url: "http://x/v1",
      api_key: "local",
      api_key_env: null,
      models: [
        { id: "text-model", context: 8192, images: false, audio: false },
        { id: "vl", context: 32768, images: true, audio: true },
      ],
      selected_model: "text-model",
      send_images: null,
      protocol: "openai",
    },
  ],
  active_provider: "local",
  selected_model: null,
  context_budget_tokens: 16000,
  max_tool_rounds: 12,
  show_reasoning: true,
  pretty: true,
  reasoning_mode: "on",
  fake: true,
  ui: { veil: 0.24, panel: 0.28, bg: "#2a2a2e" },
  profile_id: "codex",
} as unknown as GuiSettings;

describe("attachments: типы и чтение файлов", () => {
  it("классифицирует по mime и расширению", () => {
    expect(kindOf({ name: "a.png", type: "image/png" })).toBe("image");
    expect(kindOf({ name: "voice.webm", type: "" })).toBe("audio");
    expect(kindOf({ name: "main.rs", type: "" })).toBe("text");
    expect(kindOf({ name: "Cargo.toml", type: "application/octet-stream" })).toBe("text");
    expect(kindOf({ name: "bin.exe", type: "application/octet-stream" })).toBeNull();
  });

  it("текстовый файл читается целиком до лимита", async () => {
    const body = "fn main() {}\n".repeat(10);
    const f = new File([body], "main.rs", { type: "text/plain" });
    const a = await fromFile(f);
    expect(a?.kind).toBe("text");
    expect(a?.text).toContain("fn main()");
    expect(a?.data).toBeUndefined();
  });

  it("картинка отдаётся base64 без data:-префикса", async () => {
    const png = new Uint8Array([137, 80, 78, 71]);
    const f = new File([png], "shot.png", { type: "image/png" });
    const a = await fromFile(f);
    expect(a?.kind).toBe("image");
    // 89 50 4E 47 → iVBORw== (base64 без data:-префикса)
    expect(a?.data).toBe("iVBORw==");
    expect(a?.data).not.toContain(",");
  });

  it("запись голоса → аудио-вложение", async () => {
    const blob = new Blob([new Uint8Array([1, 2, 3, 4])], { type: "audio/webm" });
    const a = await fromBlob(blob, "voice-20261130-0200.webm");
    expect(a.kind).toBe("audio");
    expect(a.name).toBe("voice-20261130-0200.webm");
    expect(a.size).toBe(4);
    expect(a.mime).toBe("audio/webm");
  });
});

describe("attachments: что принимает модель", () => {
  const img: Attachment = { kind: "image", name: "a.png", mime: "image/png", size: 10, data: "AAA" };
  const voice: Attachment = { kind: "audio", name: "v.webm", mime: "audio/webm", size: 10, data: "BBB" };
  const txt: Attachment = { kind: "text", name: "x.rs", mime: "text/plain", size: 10, text: "fn x(){}" };

  it("текстовая модель refuses картинки и аудио", () => {
    const m = activeModel(settings) as ModelInfo;
    expect(m.id).toBe("text-model");
    expect(acceptedBy(m, [txt]).ok).toBe(true);
    expect(acceptedBy(m, [img]).ok).toBe(false);
    expect(acceptedBy(m, [voice]).why).toContain("Аудио");
  });

  it("vl+audio модель принимает всё", () => {
    settings.selected_model = "vl";
    const m = activeModel(settings) as ModelInfo;
    expect(acceptedBy(m, [img, voice, txt]).ok).toBe(true);
    settings.selected_model = null;
  });

  it("модель сессии находится и в другом провайдере", () => {
    const s = {
      ...settings,
      providers: [
        settings.providers[0],
        {
          id: "cloud",
          name: "Cloud",
          base_url: "http://y/v1",
          api_key: null,
          api_key_env: null,
          models: [{ id: "vl", context: 32768, images: true, audio: true }],
          selected_model: "vl",
          send_images: null,
          protocol: "openai",
        },
      ],
      active_provider: "local",
      selected_model: "vl",
    } as unknown as GuiSettings;
    const m = activeModel(s) as ModelInfo;
    expect(m?.id).toBe("vl");
    expect(acceptedBy(m, [img]).ok).toBe(true);
  });

  it("сообщение честное: неизвестный флаг ≠ «модель не принимает»", () => {
    const unknown = { id: "vl", context: 32768, images: null, audio: null } as ModelInfo;
    expect(acceptedBy(unknown, [img]).ok).toBe(false);
    expect(acceptedBy(unknown, [img]).why).toContain("не выставлен");
    expect(acceptedBy(null, [img]).why).toContain("не найдена");
  });
});

describe("attachments: @путь в композере", () => {
  it("parseAtToken находит токен в конце строки и позицию @", () => {
    expect(parseAtToken("посмотри @src/lib.rs")).toEqual({ path: "src/lib.rs", start: 9 });
    // путь может быть абсолютным
    expect(parseAtToken("@C:\\путь\\файл.txt")).toEqual({ path: "C:\\путь\\файл.txt", start: 0 });
    // пробел закрывает токен: после пробела @-токена нет
    expect(parseAtToken("@a b")).toBeNull();
    expect(parseAtToken("@a b @c")).toEqual({ path: "c", start: 5 });
    // внутри слов и e-mail не срабатывает (тот же триггер, что у atTail)
    expect(parseAtToken("user@example.com")).toBeNull();
    expect(parseAtToken("")).toBeNull();
  });

  it("attachPath приклеивает корень workspace только к относительным путям", () => {
    expect(attachPath("src/a.rs", "D:\\proj")).toBe("D:\\proj/src/a.rs");
    expect(attachPath("D:\\other\\a.rs", "D:\\proj")).toBe("D:\\other\\a.rs");
    expect(attachPath("/home/a.rs", "D:\\proj")).toBe("/home/a.rs");
    expect(attachPath("\\\\srv\\a.rs", "D:\\proj")).toBe("\\\\srv\\a.rs");
    // без корня workspace путь остаётся как есть (ядро разберёт по CWD)
    expect(attachPath("src/a.rs", null)).toBe("src/a.rs");
  });
});
