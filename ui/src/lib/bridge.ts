// One bridge, two backends: real Tauri IPC when it exists, a scripted mock in the
// browser (tests + screenshots without any live model requests).
import type { GuiSettings, MohEvent, ModelInfo, Provider, SessionMeta, Workspace } from "../types";

export interface Backend {
  appRoot(): Promise<string>;
  listWorkspaces(): Promise<Workspace[]>;
  addWorkspace(path: string, name?: string, icon?: string): Promise<Workspace>;
  removeWorkspace(id: string): Promise<boolean>;
  /** нативный пикер папок Windows; в mock — null */
  pickFolder(): Promise<string | null>;
  listSessions(workspaceId: string): Promise<SessionMeta[]>;
  createSession(workspaceId: string, title?: string): Promise<SessionMeta>;
  getSettings(): Promise<GuiSettings>;
  saveSettings(s: GuiSettings): Promise<void>;
  fetchModels(providerId: string): Promise<ModelInfo[]>;
  runTurn(workspaceId: string, sessionId: string, text: string): Promise<void>;
  onEvent(cb: (e: MohEvent) => void): () => void;
  /** управление нативным окном (в mock — no-op) */
  win: {
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    hideToTray(): Promise<void>;
  };
}

export function isTauri(): boolean {
  const params = new URLSearchParams(window.location.search);
  if (params.get("mock") === "1") return false;
  return typeof (window as any).__TAURI_INTERNALS__ !== "undefined";
}

async function tauriBridge(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  return {
    appRoot: () => invoke<string>("app_root"),
    listWorkspaces: () => invoke<Workspace[]>("list_workspaces"),
    addWorkspace: (path, name, icon) => invoke<Workspace>("add_workspace", { path, name, icon }),
    removeWorkspace: (id) => invoke<boolean>("remove_workspace", { id }),
    pickFolder: () => invoke<string | null>("pick_folder"),
    listSessions: (workspaceId) => invoke<SessionMeta[]>("list_sessions", { workspaceId }),
    createSession: (workspaceId, title) => invoke<SessionMeta>("create_session", { workspaceId, title }),
    getSettings: () => invoke<GuiSettings>("get_settings"),
    saveSettings: (settings) => invoke<void>("save_settings", { settings }),
    fetchModels: (providerId) => invoke<ModelInfo[]>("fetch_models", { providerId }),
    runTurn: (workspaceId, sessionId, text) => invoke<void>("run_turn", { workspaceId, sessionId, text }),
    onEvent: (cb) => {
      let disposed = false;
      const promise = listen<MohEvent>("moh://event", (e) => {
        if (!disposed) cb(e.payload);
      });
      return () => {
        disposed = true;
        promise.then((un) => un());
      };
    },
    win: {
      minimize: () => invoke<void>("win_minimize"),
      toggleMaximize: () => invoke<void>("win_toggle_maximize"),
      hideToTray: () => invoke<void>("win_hide"),
    },
  };
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const LEVELS = ["off", "low", "medium", "high"].map((l) => ({ level: l, api_value: l }));

function model(
  id: string,
  display: string,
  context: number,
  max_output: number,
  images: boolean | null,
  reasoning = true,
): ModelInfo {
  return { id, display, context, max_output, images, reasoning_enabled: reasoning, reasoning_levels: LEVELS };
}

function fakeProvider(): Provider {
  return {
    id: "local",
    name: "Локальный (v1)",
    base_url: "http://127.0.0.1:8080/v1",
    api_key: "local",
    api_key_env: null,
    models: [
      model("qwen3.8-flash-next-gyro-gyro-m", "qwen3.8-flash-next-gyro", 262144, 131072, false),
      model("qwen3.8-flash-next-iq2_xs", "qwen3.8-flash-next-iq", 262144, 131072, false),
      model("inking-2-mini-gsq-rco-iq3_s", "inking-2-mini-gsq-rco", 131072, 65536, true),
    ],
    selected_model: "qwen3.8-flash-next-gyro-gyro-m",
    send_images: null,
    protocol: "openai",
    kind: null,
  };
}

export function mockBackend(): Backend {
  const listeners = new Set<(e: MohEvent) => void>();
  const ws: Workspace[] = [
    { id: "ws-demo1", name: "oh_my_harness", path: "D:\\AI\\Documents\\oh_my_harness", icon: "⧉", added_at: "2026-11-29T05:20:00Z" },
    { id: "ws-demo2", name: "pet-project", path: "D:\\AI\\pet-project", icon: "✦", added_at: "2026-11-28T21:10:00Z" },
  ];
  const sessions: Record<string, SessionMeta[]> = {
    "ws-demo1": [
      { id: "s-1001", path: ".moh/sessions/s-1001.jsonl", title: "Собрать GUI по UI_Plan", messages: 14, est_tokens: 3120, updated_at: "2026-11-29T05:58:00Z" },
      { id: "s-1002", path: ".moh/sessions/s-1002.jsonl", title: "Парсер раздумий", messages: 8, est_tokens: 1740, updated_at: "2026-11-29T05:35:00Z" },
      { id: "s-1003", path: ".moh/sessions/s-1003.jsonl", title: "новая сессия", messages: 0, est_tokens: 0, updated_at: "2026-11-29T04:50:00Z" },
    ],
    "ws-demo2": [
      { id: "s-2001", path: ".moh/sessions/s-2001.jsonl", title: "Тест API", messages: 4, est_tokens: 900, updated_at: "2026-11-28T20:00:00Z" },
    ],
  };
  let settings: GuiSettings = {
    providers: [fakeProvider(), {
      id: "cloud",
      name: "DeepSeek",
      base_url: "https://api.deepseek.com/v1",
      api_key: null,
      api_key_env: "DEEPSEEK_API_KEY",
      models: [model("deepseek-chat", "deepseek-chat", 65536, 8192, null, false)],
      selected_model: "deepseek-chat",
      send_images: false,
      protocol: "openai",
      kind: null,
    }, {
      id: "strata",
      name: "strata",
      base_url: "https://gateway.strata.example/v1",
      api_key: "sk-…",
      api_key_env: null,
      models: [model("strata-large", "strata-large", 131072, 32768, true)],
      selected_model: "strata-large",
      send_images: null,
      protocol: "openai",
      kind: "custom",
    }, {
      id: "llm",
      name: "llm",
      base_url: "http://192.168.0.7:8080/v1",
      api_key: "local",
      api_key_env: null,
      models: [model("llama-3.3-70b", "llama-3.3-70b", 131072, 16384, false)],
      selected_model: "llama-3.3-70b",
      send_images: null,
      protocol: "openai",
      kind: "custom",
    }],
    active_provider: "local",
    selected_model: null,
    context_budget_tokens: 16000,
    max_tool_rounds: 12,
    show_reasoning: true,
    pretty: true,
    reasoning_mode: "on",
    fake: true,
    ui: { veil: 0.24, panel: 0.28, bg: "#2a2a2e" },
  };

  const emit = (e: MohEvent) => listeners.forEach((cb) => cb(e));

  return {
    appRoot: async () => "D:\\AI\\Documents\\oh_my_harness",
    listWorkspaces: async () => ws,
    addWorkspace: async (path, name, icon) => {
      const item: Workspace = {
        id: `ws-${Math.floor(Math.random() * 1e6).toString(16)}`,
        name: name ?? path.split(/[\\/]/).pop() ?? path,
        path,
        icon: icon ?? "⧉",
        added_at: new Date().toISOString(),
      };
      ws.push(item);
      sessions[item.id] = [];
      return item;
    },
    pickFolder: async () => null,
    removeWorkspace: async (id) => {
      const i = ws.findIndex((w) => w.id === id);
      if (i < 0) return false;
      ws.splice(i, 1);
      delete sessions[id];
      return true;
    },
    listSessions: async (workspaceId) => sessions[workspaceId] ?? [],
    createSession: async (workspaceId, title) => {
      const meta: SessionMeta = {
        id: `s-${Date.now()}`,
        path: `.moh/sessions/s-${Date.now()}.jsonl`,
        title: title?.trim() || "новая сессия",
        messages: 0,
        est_tokens: 0,
        updated_at: new Date().toISOString(),
      };
      (sessions[workspaceId] ??= []).unshift(meta);
      return meta;
    },
    getSettings: async () => settings,
    saveSettings: async (s) => {
      settings = s;
    },
    fetchModels: async (providerId) => {
      await sleep(350);
      const p = settings.providers.find((x) => x.id === providerId) ?? fakeProvider();
      const fresh: ModelInfo[] = [
        { id: p.models[0]?.id ?? "scripted-model", context: 262144, images: false },
        { id: "llama-3.3-70b-instruct", context: 131072, images: false },
        { id: "qwen3-vl-8b-instruct", context: 32768, images: true },
      ];
      p.models = fresh;
      p.selected_model = fresh[0].id;
      return fresh;
    },
    runTurn: async (_workspaceId, _sessionId, text) => {
      emit({ type: "round", round: 1 });
      for (const part of ["Разбираю запрос: ", `«${text.slice(0, 40)}». `, "Сначала посмотрю ", "структуру проекте."]) {
        emit({ type: "reasoning", text: part });
        await sleep(60);
      }
      emit({ type: "reasoning_end", chars: 96, ms: 2400 });
      emit({ type: "tool_start", name: "list_dir", arguments: "{\"path\":\"src\"}" });
      await sleep(180);
      emit({
        type: "tool_end",
        name: "list_dir",
        ok: true,
        ms: 180,
        output: "agent.rs (4.6 KB)\nconfig.rs (3.9 KB)\nllm.rs (13.7 KB)\nrender.rs (13.2 KB)\nsession.rs (3.6 KB)\ntools.rs (8.4 KB)",
      });
      emit({ type: "round", round: 2 });
      for (const part of ["Файлы прочитаны. ", "Соберу ответ: ", "ядро на Rust, GUI на Tauri."] as string[]) {
        emit({ type: "reasoning", text: part });
        await sleep(50);
      }
      emit({ type: "reasoning_end", chars: 58, ms: 1600 });
      for (const part of [
        "В `src/` лежит ядро: агентный цикл, ",
        "SSE-парсер раздумий и вызовов, ",
        "JSONL-сессии с окном под бюджет, инструменты и рендер.\n\nGUI подключается к тому же ядру через IPC Tauri.",
      ]) {
        emit({ type: "delta", text: part });
        await sleep(90);
      }
      emit({
        type: "turn_end",
        stats: {
          rounds: 2,
          reasoning_ms: 4000,
          answer_ms: 2600,
          tools_ms: 180,
          ttft_ms: 700,
          total_ms: 7400,
          prompt_tokens: 5622,
          completion_tokens: 348,
          reasoning_tokens: 154,
          tool_calls: 1,
          tool_errors: 0,
          provider_tok_per_sec: 32.6,
          provider_prompt_tok_per_sec: 18.3,
        },
      });
      emit({ type: "done", error: null });
    },
    onEvent: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    win: {
      minimize: async () => {},
      toggleMaximize: async () => {},
      hideToTray: async () => {},
    },
  };
}

export async function makeBackend(): Promise<Backend> {
  return isTauri() ? tauriBridge() : mockBackend();
}
