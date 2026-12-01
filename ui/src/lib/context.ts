import type { ModelInfo } from "../types";

// Бюджет контекста — то же правило, что в src/providers.rs: окно сообщает модель,
// настройка работает только когда модель своё окно не сообщает.

/** ниже этого окна историю сжимать бессмысленно (mirrors `providers::MIN_CONTEXT_BUDGET`) */
export const MIN_CONTEXT_BUDGET = 1024;

/** Бюджет для хода: окно модели минус резерв на генерацию, иначе значение настройки. */
export function contextBudget(model: ModelInfo | null | undefined, fallback: number): number {
  const win = model?.context ?? 0;
  if (win >= MIN_CONTEXT_BUDGET) {
    return Math.max(MIN_CONTEXT_BUDGET, win - (model?.max_output ?? 0));
  }
  return fallback;
}

/** Откуда бюджет: из модели или из настроек — подпись в панели метрик. */
export function contextSource(model: ModelInfo | null | undefined): "model" | "settings" {
  return (model?.context ?? 0) >= MIN_CONTEXT_BUDGET ? "model" : "settings";
}
