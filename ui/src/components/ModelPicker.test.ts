import { describe, expect, it } from "vitest";
import { modelMatches, orderedProviders, type ModelRow } from "./ModelPicker";
import type { GuiSettings } from "../types";

const settings = {
  providers: [
    {
      id: "local",
      name: "Локальный (v1)",
      base_url: "http://127.0.0.1:8080/v1",
      api_key: "local",
      api_key_env: null,
      models: [
        { id: "llama-3.3-70b", display: "llama 3.3 70B", context: 131072, images: false, reasoning_enabled: false },
        { id: "qwen3-vl-8b", context: 32768, images: true },
      ],
      selected_model: "llama-3.3-70b",
      send_images: null,
      protocol: "openai",
    },
    {
      id: "cloud",
      name: "DeepSeek",
      base_url: "https://api.deepseek.com/v1",
      api_key: null,
      api_key_env: "DEEPSEEK_API_KEY",
      models: [{ id: "deepseek-chat", context: 65536, images: null }],
      selected_model: "deepseek-chat",
      send_images: false,
      protocol: "openai",
    },
  ],
  active_provider: "cloud",
  selected_model: null,
  context_budget_tokens: 16000,
  max_tool_rounds: 12,
  show_reasoning: true,
  pretty: true,
  reasoning_mode: "on",
  fake: false,
  ui: { veil: 0.24, panel: 0.28, bg: "#2a2a2e" },
  profile_id: "codex",
} as unknown as GuiSettings;

const row = (providerId: string, modelId: string): ModelRow => ({
  provider: settings.providers.find((x) => x.id === providerId)!,
  model: settings.providers.find((x) => x.id === providerId)!.models.find((m) => m.id === modelId)!,
});

describe("ModelPicker helpers", () => {
  it("ищет по модели, display-имени и провайдеру", () => {
    expect(modelMatches(row("local", "qwen3-vl-8b"), "")).toBe(true);
    expect(modelMatches(row("local", "qwen3-vl-8b"), "qwen")).toBe(true);
    expect(modelMatches(row("local", "llama-3.3-70b"), "LLAMA 70B")).toBe(true);
    expect(modelMatches(row("cloud", "deepseek-chat"), "deepseek")).toBe(true);
    expect(modelMatches(row("cloud", "deepseek-chat"), "локальн")).toBe(false);
    // несколько слов должны пересечься в одном кандидате
    expect(modelMatches(row("local", "llama-3.3-70b"), "локальный 70b")).toBe(true);
  });

  it("активный провайдер идёт первым в списке", () => {
    const ids = orderedProviders(settings).map((x) => x.id);
    expect(ids[0]).toBe("cloud");
    expect(ids.slice(1)).toEqual(["local"]);
  });
});
