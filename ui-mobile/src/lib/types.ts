// Формы данных мобильного клиента — зеркало Rust-ядра (команды moh-shell).
// Отдельный проект: сюда сознательно ничего не импортируется из основного UI.

export interface Workspace {
  id: string;
  name: string;
  path: string;
  icon?: string;
  added_at: string;
}

export interface ArchivedWorkspace {
  id: string;
  name: string;
  path: string;
  archive_dir: string;
  archived_at: string;
  sessions: number;
}

export interface SessionMeta {
  id: string;
  path: string;
  title: string;
  messages: number;
  est_tokens: number;
  updated_at: string;
  profile?: string | null;
  provider?: string | null;
  model?: string | null;
  /** «Командная работа» (суб-агенты) для этой сессии. */
  subagents?: boolean | null;
}

export interface Profile {
  id: string;
  name: string;
  description: string;
  prompt: string | null;
  tools: string[];
  mcp?: string[];
  builtin: boolean;
}

export interface ModelInfo {
  id: string;
  display?: string | null;
  context: number | null;
  max_output?: number | null;
  images: boolean | null;
  audio?: boolean | null;
  reasoning_enabled?: boolean;
  missing?: boolean;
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
  protocol?: string;
  kind?: string | null;
}

export interface SttSettings {
  enabled: boolean;
  base_url: string;
  timeout_s: number;
  mode: string;
  language: string;
  text_mode: string;
  auto_send?: boolean;
}

export interface UiPrefs {
  veil: number;
  panel: number;
  bg: string;
}

export interface GuiSettings {
  providers: Provider[];
  active_provider: string;
  selected_model: string | null;
  context_budget_tokens: number;
  auto_compact: boolean;
  compact_trigger_percent: number;
  max_tool_rounds: number;
  loop_repeats: number;
  show_reasoning: boolean;
  pretty: boolean;
  reasoning_mode: string | null;
  fake: boolean;
  stt: SttSettings;
  ui: UiPrefs;
  profile_id: string;
}

export type TaskStatus = "todo" | "doing" | "done";

export interface Task {
  id: number;
  title: string;
  description: string | null;
  prompt: string | null;
  workspace_path: string | null;
  task_type_id: number | null;
  task_type_name: string | null;
  model_id: string | null;
  status: TaskStatus;
  priority: string | null;
  session_id: string | null;
  queued_at: string | null;
  queue_position: number | null;
  pinned?: boolean;
  pinned_at?: string | null;
  current_stage: string | null;
  plan_progress: string | null;
  created_at: string;
  updated_at: string;
  started_at: string | null;
  finished_at: string | null;
}

export interface TaskNew {
  title: string;
  description?: string | null;
  prompt?: string | null;
  workspace_path?: string | null;
  task_type?: string | null;
  model_id?: string | null;
  priority?: string | null;
}

export interface TaskType {
  id: number;
  name: string;
  created_at: string;
}

export interface Note {
  id: string;
  title: string;
  content: string;
  tags: string[];
  created_at: string;
  updated_at: string;
}

export interface QuestionItem {
  id: string;
  question: string;
  options: string[];
  multi: boolean;
  answered?: string;
}

export interface TurnStats {
  rounds: number;
  total_ms: number;
  ttft_ms: number;
  prompt_tokens: number;
  completion_tokens: number;
  reasoning_tokens?: number;
  cached_tokens?: number;
  context_tokens?: number;
  tool_calls: number;
  finish?: string;
  compacted?: boolean;
  turn_id?: number;
  /** серверные тайминги провайдера (tok/с) — для скорости ответа */
  provider_tok_per_sec?: number;
  /** время только на печать ответа — для локальной оценки tok/с */
  answer_ms?: number;
}

/** Блок таймлайна (как load_session из бэкенда). */
export interface Block {
  kind: "user" | "answer" | "reasoning" | "tool" | "notice" | "round" | "turn" | "compact" | "question";
  id?: number;
  text?: string;
  meta?: Record<string, any>;
}

/** Событие `moh://event` (живой ход). */
export type MohEvent =
  | { type: "round"; round: number; max?: number; last?: boolean; sid?: string }
  | { type: "reasoning"; text: string; sid?: string }
  | { type: "reasoning_end"; chars: number; ms: number; sid?: string }
  | { type: "delta"; text: string; sid?: string }
  | { type: "tool_start"; name: string; arguments: string; sid?: string }
  | { type: "tool_end"; name: string; ok: boolean; ms: number; output: string; sid?: string }
  | { type: "notice"; text: string; sid?: string }
  | { type: "question"; id: string; items: QuestionItem[]; sid?: string }
  /** вопрос закрыт на другом клиенте: карточка гаснет и здесь */
  | { type: "question_answered"; qid: string; answer: string; sid?: string }
  | { type: "compact_start"; messages: number; sid?: string }
  | { type: "compact_end"; messages: number; freed_tokens: number; summary_tokens: number; ms: number; sid?: string }
  | { type: "round_end"; round: number; stats: TurnStats; sid?: string }
  | { type: "turn_end"; stats: TurnStats; sid?: string }
  | { type: "skills_changed"; sid?: string }
  | { type: "done"; error: string | null; sid?: string };

/** Сообщение журнала секретаря (scope: desktop / mobile — у каждого свой чат). */
export interface SecretaryMessage {
  id: number;
  role: "user" | "assistant";
  content: string;
  created_at: string;
  scope?: string;
}

/** Аудио/файловое вложение (как у десктопа). */
export interface Attachment {
  kind: "text" | "image" | "audio";
  name: string;
  mime: string;
  size: number;
  data?: string | null;
  text?: string | null;
}

/** Конфиг приложения (data/config.json): голос и секретарь. */
export interface AppCfg {
  tts_enabled: boolean;
  tts_muted: boolean;
  secretary_stt_mode?: string;
  secretary_auto_send_voice?: boolean;
  stt_auto_stop_ms?: number;
}

/** Метрики сессии для нижней панели (как session_stats на десктопе). */
export interface SessionMetrics {
  turns: number;
  steps: number;
  promptTokens: number;
  completionTokens: number;
  cachedTokens: number;
  llmMs: number;
  toolsMs: number;
  contextBudget: number;
  budgetSource?: "model" | "settings";
  hasStats: boolean;
  estimated?: boolean;
  contextTokens: number;
  lastTurn: TurnStats | null;
}

/** Разбивка контекста (как context_report на десктопе). */
export interface ContextReport {
  system: number;
  tools: number;
  messages: number;
  history_total: number;
  summary: number;
  covered: number;
  count: number;
  compacted: boolean;
  budget: number;
  budgetSource?: "model" | "settings";
  model: string;
  messages_total: number;
}

/** Фоновая задача процесса (bg_exec агента): долгий процесс с логом на диске. */
export interface BgJob {
  id: string;
  /** команда целиком (как её отдала модель) */
  command: string;
  /** running | done | failed | stopped */
  status: string;
  pid: number | null;
  started_at: string;
  finished_at: string | null;
  exit_code: number | null;
  log_path: string;
}

/** Карточка суб-агента (реестр `subagents/registry.json` проекта). */
export interface Subagent {
  id: string;
  name: string;
  task: string;
  /** running | done | failed | stopped */
  status: string;
  chat_file: string;
  created_at: string;
  finished_at: string | null;
  result: string | null;
  error: string | null;
  rounds: number;
  prompt_tokens: number;
  completion_tokens: number;
  messages: number;
}

/** Строка чата суб-агента: kind — реплика/инструмент/заголовок среза. */
export interface SubagentLine {
  kind: "user" | "assistant" | "tool" | "toolcall" | "head";
  text: string;
  name?: string;
  ok?: boolean;
}
