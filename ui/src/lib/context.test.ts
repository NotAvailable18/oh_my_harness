import { describe, expect, it } from "vitest";
import { MIN_CONTEXT_BUDGET, contextBudget, contextSource } from "./context";
import type { ModelInfo } from "../types";

const model = (over: Partial<ModelInfo>): ModelInfo => ({
  id: "m",
  display: null,
  context: null,
  max_output: null,
  images: null,
  audio: null,
  ...over,
});

describe("бюджет контекста берётся из модели", () => {
  it("окно модели важнее настройки, резерв на генерацию вычитается", () => {
    const m = model({ context: 262144, max_output: 4096 });
    expect(contextBudget(m, 16000)).toBe(258048);
    expect(contextSource(m)).toBe("model");
  });

  it("без резерва идёт всё окно; без окна — запасное значение настройки", () => {
    expect(contextBudget(model({ context: 131072 }), 16000)).toBe(131072);
    expect(contextBudget(model({}), 16000)).toBe(16000);
    expect(contextBudget(null, 8000)).toBe(8000);
    expect(contextSource(model({}))).toBe("settings");
  });

  it("сообщённое окно меньше минимума не сжимает бюджет ниже MIN_CONTEXT_BUDGET", () => {
    expect(contextBudget(model({ context: 512 }), 16000)).toBe(16000);
    expect(MIN_CONTEXT_BUDGET).toBe(1024);
  });

  it("панель показывает, откуда цифра", () => {
    expect(contextSource(model({ context: 32768 }))).toBe("model");
    expect(contextSource(model({ context: 900 }))).toBe("settings");
  });
});
