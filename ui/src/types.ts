// Shapes mirrored from the Rust core (src-tauri commands + moh://event payloads).

export interface Workspace {
  id: string;
  name: string;
  path: string;
  /** глиф карточки проекта, по умолчанию ⧉ */
  icon?: string;
  added_at: string;
}

export interface SessionMeta {
  id: string;
  path: string;
  title: string;
  messages: number;
  est_tokens: number;
  updated_at: string;
}

export interface ModelInfo {
  id: string;
  context: number | null;
  images: boolean | null;
}

export interface Provider {
  id: string;
  name: string;
  base_url: string;
  api_key: string | null;
  api_key_env: string | null;
  models: ModelInfo[];
  selected_model: string | null;
  send_images: boolean | null;
}

export interface UiPrefs {
  /** альфа серой вуали окна под acrylic (0..1) */
  veil: number;
  /** альфа чёрных панелей (0..1) */
  panel: number;
  /** базовый цвет окна */
  bg: string;
}

export interface GuiSettings {
  providers: Provider[];
  active_provider: string;
  selected_model: string | null;
  context_budget_tokens: number;
  max_tool_rounds: number;
  show_reasoning: boolean;
  pretty: boolean;
  reasoning_mode: string | null;
  fake: boolean;
  ui: UiPrefs;
}

export interface TurnStats {
  rounds: number;
  reasoning_ms: number;
  answer_ms: number;
  tools_ms: number;
  ttft_ms: number;
  total_ms: number;
  prompt_tokens: number;
  completion_tokens: number;
  reasoning_tokens: number;
  tool_calls: number;
  tool_errors: number;
  provider_tok_per_sec: number;
  provider_prompt_tok_per_sec: number;
}

export type MohEvent =
  | { type: "round"; round: number }
  | { type: "reasoning"; text: string }
  | { type: "reasoning_end"; chars: number; ms: number }
  | { type: "delta"; text: string }
  | { type: "tool_start"; name: string; arguments: string }
  | { type: "tool_end"; name: string; ok: boolean; ms: number; output: string }
  | { type: "notice"; text: string }
  | { type: "turn_end"; stats: TurnStats }
  | { type: "done"; error: string | null };

export interface ToolCallView {
  kind: "tool";
  id: number;
  name: string;
  arguments: string;
  ok?: boolean;
  ms?: number;
  output?: string;
}

export interface Block {
  kind: "user" | "answer" | "reasoning" | "tool" | "notice" | "round";
  id: number;
  text?: string;
  meta?: Record<string, unknown>;
}
