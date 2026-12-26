// One bridge, two backends: real Tauri IPC when it exists, a scripted mock in the
// browser (tests + screenshots without any live model requests).
import type { AppCfg, ArchivedWorkspace, Attachment, AuditEvent, BgJob, Block, ContextReport, DocFile, FileEntry, FileHit, FileText, GuiSettings, McpServer, McpTool, MohEvent, ModelInfo, Note, PendingAsk, PendingApproval, PhoneDevice, PhoneOffer, PhoneStatus, PlanStep, Profile, ProjectInfo, Provider, SecretaryMessage, SessionMeta, SessionMetrics, SkillEntry, SlotRect, SttStatus, SttTranscript, Subagent, SubagentLine, Task, TaskNew, TaskPatch, TaskType, ToolEntry, TurnStats, TtsVoicesResp, ValidationIssue, Workspace } from "../types";
import { silentWav, activeModel } from "./attachments";
import { contextBudget, contextSource } from "./context";
import { parseSkillFrontmatter } from "./skills";

/** блок таймлайна без id: id назначает App */
export type TimelineBlock = Omit<Block, "id">;

export interface MicRecording {
  wav_b64: string;
  ms: number;
  sample_rate: number;
}

/** то, что нужно композеру для записи: старт/стоп нативного микрофона */
export interface MicApi {
  start(): Promise<void>;
  stop(): Promise<MicRecording>;
}

export interface Backend {
  appRoot(): Promise<string>;
  listWorkspaces(): Promise<Workspace[]>;
  addWorkspace(path: string, name?: string, icon?: string): Promise<Workspace>;
  removeWorkspace(id: string): Promise<boolean>;
  /** проект в архив: сессии переезжают в `<root>/archive/…`, папка цела */
  archiveWorkspace(id: string): Promise<ArchivedWorkspace>;
  listArchives(): Promise<ArchivedWorkspace[]>;
  restoreWorkspace(id: string): Promise<Workspace>;
  /** нативный пикер папок Windows; в mock — null */
  pickFolder(): Promise<string | null>;
  listSessions(workspaceId: string): Promise<SessionMeta[]>;
  /** удалить сессию: файл jsonl стирается безвозвратно (медиа остаётся) */
  deleteSession(workspaceId: string, sessionId: string): Promise<boolean>;
  /** сессию в архив проекта — обратимо через listArchivedSessions/restoreSession */
  archiveSession(workspaceId: string, sessionId: string): Promise<boolean>;
  listArchivedSessions(workspaceId: string): Promise<SessionMeta[]>;
  restoreSession(workspaceId: string, sessionId: string): Promise<boolean>;
  /** таймлайн сохранённой сессии: user/answer/reasoning/tool (+вложения из media/) */
  loadSession(workspaceId: string, sessionId: string): Promise<TimelineBlock[]>;
  /** превью PNG из папки проекта (`shots/…`) как data: URL; null, если файла нет или он крупный */
  readImage(workspaceId: string, rel: string): Promise<string | null>;
  /** файлы проекта для обзора в правой панели */
  projectFiles(workspaceId: string, limit?: number): Promise<FileEntry[]>;
  /** текстовый файл проекта для просмотра с подсветкой */
  readTextFile(workspaceId: string, rel: string): Promise<FileText | null>;
  /** встроенный браузер: child webview главного окна */
  browserNavigate(url: string): Promise<void>;
  browserBack(): Promise<void>;
  browserForward(): Promise<void>;
  browserReload(): Promise<void>;
  browserCurrentUrl(): Promise<string>;
  /** панель сообщает rect слота: child webview приставляется к нему; visible=false — спрятать */
  browserSlot(slot: SlotRect, visible: boolean): Promise<void>;
  createSession(workspaceId: string, title?: string, profile?: string, providerId?: string | null, modelId?: string | null): Promise<SessionMeta>;
  getSettings(): Promise<GuiSettings>;
  saveSettings(s: GuiSettings): Promise<void>;
  /** профили агента (встроенные + пользовательские) */
  listProfiles(): Promise<Profile[]>;
  saveProfile(p: Profile): Promise<Profile>;
  deleteProfile(id: string): Promise<boolean>;
  /** профиль ещё не начатого чата (сообщений в сессии быть не должно) */
  setSessionProfile(workspaceId: string, sessionId: string, profile: string): Promise<boolean>;
  /** привязать модель к сессии — следующий ход этого чата пойдёт этой моделью */
  setSessionModel(workspaceId: string, sessionId: string, providerId: string, modelId: string): Promise<boolean>;
  /** включить/выключить командную работу (суб-агентов) для чата: флаг в мета-строке
   *  сессии, менять можно в любой момент */
  setSessionSubagents(workspaceId: string, sessionId: string, enabled: boolean): Promise<boolean>;
  /** режим подтверждений чата: "read" | "project" | "full" — флаг в мета-строке
   *  сессии, действует со следующего хода */
  setSessionApprovalMode(workspaceId: string, sessionId: string, mode: "read" | "project" | "full"): Promise<boolean>;
  /** имена всех инструментов ядра — для чекбоксов профиля */
  listTools(): Promise<string[]>;
  /** MCP-серверы: реестр, добавление, удаление */
  listMcp(): Promise<McpServer[]>;
  saveMcp(server: McpServer): Promise<McpServer>;
  deleteMcp(id: string): Promise<boolean>;
  /** tools/list по-настоящему: ядро поднимает сервер и спрашивает его */
  mcpTools(id: string): Promise<McpTool[]>;
  /** что занимает контекст (системный промпт / схемы тулов / история / конспект) */
  contextReport(workspaceId: string, sessionId: string): Promise<ContextReport | null>;
  /** сводка по сессии из записанных метрик ходов — для нижней панели */
  sessionStats(workspaceId: string, sessionId: string): Promise<SessionMetrics | null>;
  /** ручное сжатие контекста (`/compact`); null — сжимать нечего */
  compactNow(workspaceId: string, sessionId: string): Promise<{ covered: number; count: number; summaryTokens: number } | null>;
  // ── скилы ──
  /** список скилов менеджера: глобальные + скилы активного проекта (включая ошибочные) */
  skillsList(workspaceId?: string | null): Promise<SkillEntry[]>;
  /** тело SKILL.md: scope `global` | `project` (для проектного нужен workspaceId) */
  skillRead(name: string, scope: "global" | "project", workspaceId?: string | null): Promise<string>;
  skillSave(name: string, scope: "global" | "project", workspaceId: string | null | undefined, content: string): Promise<boolean>;
  skillCreate(name: string, scope: "global" | "project", workspaceId?: string | null): Promise<boolean>;
  skillDelete(name: string, scope: "global" | "project", workspaceId?: string | null): Promise<boolean>;
  /** валидация SKILL.md до сохранения: список замечаний (пусто = всё чисто) */
  skillValidate(content: string): Promise<ValidationIssue[]>;
  /** `@`-автодополнение файлов: fuzzy-поиск по путям workspace (индекс в Rust) */
  filesSearch(query: string, workspaceId: string | null, limit?: number): Promise<FileHit[]>;
  /** что известно о проекте: README-фрагмент, стек, карта, команды, скриншоты, Project_Docs */
  projectInfo(workspaceId: string): Promise<ProjectInfo | null>;
  /** «собрать информацию о проекте»: ход агента пишет Project_Docs/; модель — выбранная в панели */
  buildProjectDocs(workspaceId: string, sessionId: string, providerId?: string | null, modelId?: string | null): Promise<void>;
  fetchModels(providerId: string): Promise<ModelInfo[]>;
  runTurn(workspaceId: string, sessionId: string, text: string, attachments?: Attachment[]): Promise<void>;
  /** нативная запись микрофона (cpal → WAV PCM16), без разрешений WebView;
      silence_ms — VAD-авто-остановка по тишине (задача 41226) */
  micStart(silenceMs?: number | null): Promise<void>;
  micStop(): Promise<MicRecording>;
  /** STT-сервер: живой ли, чем работает и какой provider реально поднял onnxruntime */
  sttStatus(): Promise<SttStatus | null>;
  /** WAV base64 → транскрипт (режим insert в композере) */
  sttTranscribe(wavB64: string): Promise<SttTranscript>;
  /** «стоп» хода: ядро прекращает чтение потока на ближайшем фрагменте */
  stopTurn(): Promise<boolean>;
  /** ответ на вопрос `ask_user`: выбранный вариант (или несколько) либо свой текст */
  answerQuestion(id: string, answer: string): Promise<boolean>;
  /** открытые вопросы сессии: перерисовать карточки при входе в сессию */
  pendingQuestions(sessionId: string): Promise<PendingAsk[]>;
  /** ответ на подтверждение policy-движка (этап 6): разрешить или отклонить
      вызов инструмента с ТОЧНЫМИ аргументами, показанными на карточке.
      `scope` — запомнить авто-одобрение: "session" (весь инструмент) или
      "window" (только эта цель; для computer — это окно) */
  answerApproval(id: string, allow: boolean, scope?: "session" | "window" | "turn"): Promise<boolean>;
  /** открытые подтверждения сессии: перерисовать карточки при входе в сессию */
  pendingApprovals(sessionId: string): Promise<PendingApproval[]>;
  /** кнопка «Остановить» в оверлее «Moh управляет компьютером» (computer use) */
  computerControlStop(): Promise<boolean>;
  /** журнал решений (этап 7): глобальный + журнал сессии (нужны обе пары),
      фильтр `event` — по типу события; свежие первыми */
  auditEvents(workspaceId?: string | null, sessionId?: string | null, event?: string | null): Promise<AuditEvent[]>;
  onEvent(cb: (e: MohEvent) => void): () => void;
  /** подписка на именованные события ядра (plan_updated/task_updated/queue_updated/
      task_started/secretary://event/tts_audio/mic_auto_stopped) */
  onNamed(name: string, cb: (payload: any) => void): () => void;
  // ── глобальный Todo ──
  todoList(workspacePath?: string | null): Promise<Task[]>;
  todoAdd(input: TaskNew): Promise<Task>;
  todoUpdate(id: number, patch: TaskPatch): Promise<Task | null>;
  todoDelete(id: number): Promise<boolean>;
  todoStart(id: number): Promise<unknown>;
  todoStop(id: number): Promise<unknown>;
  todoComplete(id: number): Promise<unknown>;
  todoQueueList(): Promise<Task[]>;
  todoReorderQueue(ids: number[]): Promise<void>;
  todoStartNext(): Promise<unknown>;
  todoRemoveFromQueue(id: number): Promise<boolean>;
  /** «вне очереди»: перетащить задачу в верх списка — она запускается первой */
  todoPin(id: number, pinned: boolean): Promise<Task | null>;
  taskTypesList(): Promise<TaskType[]>;
  taskTypesUpsert(name: string): Promise<TaskType>;
  taskTypesDelete(id: number): Promise<boolean>;
  // ── заметки ──
  notesList(query?: string | null): Promise<Note[]>;
  notesCreate(title: string, content: string, tags?: string[]): Promise<Note>;
  notesUpdate(id: string, patch: { title?: string; content?: string; tags?: string[] }): Promise<Note | null>;
  notesDelete(id: string): Promise<boolean>;
  // ── план сессии ──
  planGet(sessionId: string): Promise<{ plan: { id: number; title: string; steps: PlanStep[] } | null }>;
  // ── суб-агенты ──
  /** карточки суб-агентов проекта: статус, раунды, токены, итог/ошибка */
  subagentsList(workspaceId: string): Promise<Subagent[]>;
  /** чат суб-агента структурированными строками (tail — последние N) */
  subagentsChat(workspaceId: string, id: string, tail?: number | null): Promise<{ id: string; lines: SubagentLine[] }>;
  /** остановить суб-агента: true — был в работе */
  subagentsStop(workspaceId: string, id: string): Promise<boolean>;
  /** чат суб-агента как обычный: карточка + блоки таймлайна (GUI открывает его чатом) */
  subagentsOpen(workspaceId: string, id: string): Promise<{ info: Subagent; blocks: TimelineBlock[] }>;
  /** сообщение суб-агенту из GUI: исполняющемуся — в очередь, завершившемуся —
   *  возобновить работу. true — цикл возобновлён */
  subagentsSend(workspaceId: string, id: string, text: string): Promise<boolean>;
  /** файл по пути → вложение чата (null — тип не поддерживается или крупнее лимита).
   *  Путь проверяется на уровне ядра: внутри workspace или папок данных проекта */
  readAttachment(path: string, workspaceId: string): Promise<Attachment | null>;
  /** показать файл выделенным в проводнике ОС: false — файла нет;
   *  путь, как и у readAttachment, привязан к workspace */
  revealInExplorer(path: string, workspaceId: string): Promise<boolean>;
  // ── фоновые задачи (bg_exec агента) ──
  /** список фоновых задач процесса: id, команда, статус, pid, лог */
  bgList(): Promise<BgJob[]>;
  /** вывод фоновой задачи: статус + лог (tailLines — последние N строк) */
  bgOutput(id: string, tailLines?: number | null): Promise<string>;
  /** остановить фоновую задачу (дерево процессов): true — была в работе */
  bgStop(id: string): Promise<boolean>;
  // ── секретарь ──
  secretaryList(limit?: number | null): Promise<SecretaryMessage[]>;
  secretarySend(text: string, attachments?: Attachment[]): Promise<void>;
  /** остановка хода секретаря (свой флаг, чат не трогает) */
  secretaryStop(): Promise<boolean>;
  secretaryClear(): Promise<number>;
  // ── TTS / настройки data/config.json ──
  ttsSpeak(text: string): Promise<string | null>;
  ttsSetMuted(muted: boolean): Promise<boolean>;
  /** модели TTS с сервера: GET {base}/v1/models (как tts_models в local_ai_assist) */
  ttsFetchModels(base: string): Promise<string[]>;
  /** движки и голоса с сервера: GET {base}/engines/tts + GET {base}/v1/audio/voices */
  ttsFetchVoices(base: string): Promise<TtsVoicesResp>;
  appCfgGet(): Promise<AppCfg>;
  appCfgSet(cfg: AppCfg): Promise<AppCfg>;
  /** дефолтные инструменты секретаря: config.json `secretary_tools: null` = этот набор */
  secretaryToolsDefault(): Promise<string[]>;
  /** каталог инструментов ядра (имя + описание): список с поиском в настройках */
  toolCatalog(): Promise<ToolEntry[]>;
  /** управление нативным окном (в mock — no-op) */
  win: {
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    hideToTray(): Promise<void>;
  };
  /** флоат-ассистент: отдельное always-on-top окно (десктоп; в mock — no-op) */
  floatOpen(): Promise<void>;
  floatClose(): Promise<void>;
  floatState(): Promise<boolean>;
  /** состояние окна флоата: панель / свёрнутая полоска / иконка-уведомление */
  floatSetMode(mode: "open" | "collapsed" | "notify" | "cc"): Promise<void>;
  // ── телефон: вкладка «Телефон» в настройках ──
  /** статус мобильного моста: жив ли, порт, отпечаток, адреса, число устройств */
  phoneStatus(): Promise<PhoneStatus>;
  /** новый код сопряжения: QR + код + срок жизни (старый гаснет) */
  phoneOffer(): Promise<PhoneOffer>;
  /** список сопряжённых устройств */
  phoneDevices(): Promise<PhoneDevice[]>;
  /** отозвать устройство: телефон потеряет доступ до повторного сопряжения */
  phoneRevoke(deviceId: string): Promise<boolean>;
  phoneRevokeOffer(): Promise<boolean>;
  /** перевыпустить сертификат: новый отпечаток, все устройства отзываются */
  phoneRegenerateCert(): Promise<string>;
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
    archiveWorkspace: (id) => invoke<ArchivedWorkspace>("archive_workspace", { id }),
    listArchives: () => invoke<ArchivedWorkspace[]>("list_archives"),
    restoreWorkspace: (id) => invoke<Workspace>("restore_workspace", { id }),
    pickFolder: () => invoke<string | null>("pick_folder"),
    listSessions: (workspaceId) => invoke<SessionMeta[]>("list_sessions", { workspaceId }),
    deleteSession: (workspaceId, sessionId) =>
      invoke<boolean>("delete_session", { workspaceId, sessionId }),
    archiveSession: (workspaceId, sessionId) =>
      invoke<boolean>("archive_session", { workspaceId, sessionId }),
    listArchivedSessions: (workspaceId) =>
      invoke<SessionMeta[]>("list_archived_sessions", { workspaceId }),
    restoreSession: (workspaceId, sessionId) =>
      invoke<boolean>("restore_session", { workspaceId, sessionId }),
    loadSession: (workspaceId, sessionId) =>
      invoke<TimelineBlock[]>("load_session", { workspaceId, sessionId }),
    readImage: (workspaceId, rel) => invoke<string | null>("read_image", { workspaceId, rel }),
    projectFiles: (workspaceId, limit) => invoke<FileEntry[]>("project_files", { workspaceId, limit: limit ?? null }),
    readTextFile: (workspaceId, rel) => invoke<FileText | null>("read_text", { workspaceId, rel, max_chars: null }),
    browserNavigate: (url) => invoke<void>("browser_navigate", { url }),
    browserBack: () => invoke<void>("browser_back"),
    browserForward: () => invoke<void>("browser_forward"),
    browserReload: () => invoke<void>("browser_reload"),
    browserCurrentUrl: () => invoke<string>("browser_current_url"),
    browserSlot: (slot, visible) =>
      invoke<void>("browser_slot", { x: slot.x, y: slot.y, w: slot.w, h: slot.h, visible }),
    createSession: (workspaceId, title, profile, providerId, modelId) =>
      invoke<SessionMeta>("create_session", { workspaceId, title, profile, provider: providerId ?? null, model: modelId ?? null }),
    getSettings: () => invoke<GuiSettings>("get_settings"),
    saveSettings: (settings) => invoke<void>("save_settings", { settings }),
    listProfiles: () => invoke<Profile[]>("list_profiles"),
    saveProfile: (profile) => invoke<Profile>("save_profile", { profile }),
    deleteProfile: (id) => invoke<boolean>("delete_profile", { id }),
    setSessionProfile: (workspaceId, sessionId, profile) =>
      invoke<boolean>("set_session_profile", { workspaceId, sessionId, profile }),
    setSessionModel: (workspaceId, sessionId, providerId, modelId) =>
      invoke<boolean>("set_session_model", { workspaceId, sessionId, providerId, modelId }),
    setSessionSubagents: (workspaceId, sessionId, enabled) =>
      invoke<boolean>("set_session_subagents", { workspaceId, sessionId, enabled }),
    setSessionApprovalMode: (workspaceId, sessionId, mode) =>
      invoke<boolean>("set_session_approval_mode", { workspaceId, sessionId, mode }),
    listTools: () => invoke<string[]>("list_tools"),
    listMcp: () => invoke<McpServer[]>("list_mcp"),
    saveMcp: (server) => invoke<McpServer>("save_mcp", { server }),
    deleteMcp: (id) => invoke<boolean>("delete_mcp", { id }),
    mcpTools: (id) => invoke<McpTool[]>("mcp_tools", { id }),
    contextReport: (workspaceId, sessionId) =>
      invoke<ContextReport | null>("context_report", { workspaceId, sessionId }),
    sessionStats: (workspaceId, sessionId) =>
      invoke<SessionMetrics>("session_stats", { workspaceId, sessionId }),
    compactNow: (workspaceId, sessionId) =>
      invoke<{ covered: number; count: number; summaryTokens: number }>("compact_now", { workspaceId, sessionId }),
    skillsList: async (workspaceId) => {
      const r = await invoke<{ items: SkillEntry[] }>("skills_list", { workspaceId: workspaceId ?? null });
      return r.items;
    },
    skillRead: (name, scope, workspaceId) =>
      invoke<{ content: string }>("skill_read", { name, scope, workspaceId: workspaceId ?? null }).then((r) => r.content),
    skillSave: (name, scope, workspaceId, content) =>
      invoke<{ saved: boolean }>("skill_save", { name, scope, workspaceId: workspaceId ?? null, content }).then((r) => r.saved),
    skillCreate: (name, scope, workspaceId) =>
      invoke<{ created: boolean }>("skill_create", { name, scope, workspaceId: workspaceId ?? null }).then((r) => r.created),
    skillDelete: (name, scope, workspaceId) =>
      invoke<{ deleted: boolean }>("skill_delete", { name, scope, workspaceId: workspaceId ?? null }).then((r) => r.deleted),
    skillValidate: (content) => invoke<ValidationIssue[]>("skill_validate", { content }),
    filesSearch: (query, workspaceId, limit) =>
      invoke<FileHit[]>("files_search", { query, workspaceId: workspaceId ?? null, limit: limit ?? null }),
    projectInfo: (workspaceId) => invoke<ProjectInfo | null>("project_info", { workspaceId }),
    buildProjectDocs: (workspaceId, sessionId, providerId, modelId) =>
      invoke<void>("build_project_docs", { workspaceId, sessionId, providerId: providerId ?? null, modelId: modelId ?? null }),
    fetchModels: (providerId) => invoke<ModelInfo[]>("fetch_models", { providerId }),
    runTurn: (workspaceId, sessionId, text, attachments) =>
      invoke<void>("run_turn", { workspaceId, sessionId, text, attachments: attachments ?? [] }),
    micStart: (silenceMs) => invoke<void>("mic_start", { silence_ms: silenceMs ?? null }),
    micStop: () => invoke<MicRecording>("mic_stop"),
    sttStatus: () => invoke<SttStatus | null>("stt_status"),
    sttTranscribe: (wavB64) => invoke<SttTranscript>("stt_transcribe", { wavB64 }),
    stopTurn: () => invoke<boolean>("stop_turn"),
    answerQuestion: (id, answer) => invoke<boolean>("answer_question", { id, answer }),
    pendingQuestions: (sessionId) => invoke<PendingAsk[]>("pending_questions", { sessionId }),
    answerApproval: (id, allow, scope) => invoke<boolean>("answer_approval", { id, allow, scope: scope ?? null }),
    computerControlStop: () => invoke<boolean>("computer_control_stop"),
    pendingApprovals: (sessionId) => invoke<PendingApproval[]>("pending_approvals", { sessionId }),
    auditEvents: (workspaceId, sessionId, event) =>
      invoke<AuditEvent[]>("audit_events", { workspaceId: workspaceId ?? null, sessionId: sessionId ?? null, event: event ?? null }),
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
    onNamed: (name, cb) => {
      let disposed = false;
      const promise = listen<any>(name, (e) => {
        if (!disposed) cb(e.payload);
      });
      return () => {
        disposed = true;
        promise.then((un) => un());
      };
    },
    todoList: (workspacePath) => invoke<Task[]>("todo_list", { workspacePath: workspacePath ?? null }),
    todoAdd: (input) => invoke<Task>("todo_add", { input }),
    todoUpdate: (id, patch) => invoke<Task | null>("todo_update", { id, patch }),
    todoDelete: (id) => invoke<boolean>("todo_delete", { id }),
    todoStart: (id) => invoke<unknown>("todo_start", { id }),
    todoStop: (id) => invoke<unknown>("todo_stop", { id }),
    todoComplete: (id) => invoke<unknown>("todo_complete", { id }),
    todoQueueList: () => invoke<Task[]>("todo_queue_list"),
    todoReorderQueue: (ids) => invoke<void>("todo_reorder_queue", { ids }),
    todoStartNext: () => invoke<unknown>("todo_start_next"),
    todoRemoveFromQueue: (id) => invoke<boolean>("todo_remove_from_queue", { id }),
    todoPin: (id, pinned) => invoke<Task | null>("todo_pin", { id, pinned }),
    taskTypesList: () => invoke<TaskType[]>("task_types_list"),
    taskTypesUpsert: (name) => invoke<TaskType>("task_types_upsert", { name }),
    taskTypesDelete: (id) => invoke<boolean>("task_types_delete", { id }),
    notesList: (query) => invoke<Note[]>("notes_list", { query: query ?? null }),
    notesCreate: (title, content, tags) => invoke<Note>("notes_create", { title, content, tags: tags ?? null }),
    notesUpdate: (id, patch) =>
      invoke<Note | null>("notes_update", { id, title: patch.title ?? null, content: patch.content ?? null, tags: patch.tags ?? null }),
    notesDelete: (id) => invoke<boolean>("notes_delete", { id }),
    planGet: (sessionId) => invoke<{ plan: { id: number; title: string; steps: PlanStep[] } | null }>("plan_get_cmd", { sessionId }),
    subagentsList: (workspaceId) => invoke<Subagent[]>("subagents_list", { workspaceId }),
    subagentsChat: (workspaceId, id, tail) =>
      invoke<{ id: string; lines: SubagentLine[] }>("subagents_chat", { workspaceId, id, tail: tail ?? null }),
    subagentsStop: (workspaceId, id) => invoke<boolean>("subagents_stop", { workspaceId, id }),
    subagentsOpen: (workspaceId, id) =>
      invoke<{ info: Subagent; blocks: TimelineBlock[] }>("subagents_open", { workspaceId, id }),
    subagentsSend: (workspaceId, id, text) => invoke<boolean>("subagents_send", { workspaceId, id, text }),
    readAttachment: (path, workspaceId) =>
      invoke<Attachment | null>("read_attachment", { path, workspaceId }),
    revealInExplorer: (path, workspaceId) =>
      invoke<boolean>("reveal_in_explorer", { path, workspaceId }),
    bgList: () => invoke<BgJob[]>("bg_list"),
    bgOutput: (id, tailLines) => invoke<string>("bg_output", { id, tailLines: tailLines ?? null }),
    bgStop: (id) => invoke<boolean>("bg_stop", { id }),
    secretaryList: (limit) => invoke<SecretaryMessage[]>("secretary_messages_list", { limit: limit ?? null }),
    secretarySend: (text, attachments) => invoke<void>("secretary_send", { text, attachments: attachments ?? [] }),
    secretaryStop: () => invoke<boolean>("secretary_stop"),
    secretaryClear: () => invoke<number>("secretary_clear_history"),
    ttsSpeak: (text) => invoke<string | null>("tts_speak", { text }),
    ttsSetMuted: (muted) => invoke<boolean>("tts_set_muted", { muted }),
    ttsFetchModels: (base) => invoke<string[]>("tts_fetch_models", { base }),
    ttsFetchVoices: (base) => invoke<TtsVoicesResp>("tts_fetch_voices", { base }),
    appCfgGet: () => invoke<AppCfg>("app_cfg_get"),
    appCfgSet: (cfg) => invoke<AppCfg>("app_cfg_set", { cfg }),
    secretaryToolsDefault: () => invoke<string[]>("secretary_tools_default"),
    toolCatalog: () => invoke<ToolEntry[]>("tool_catalog"),
    win: {
      minimize: () => invoke<void>("win_minimize"),
      toggleMaximize: () => invoke<void>("win_toggle_maximize"),
      hideToTray: () => invoke<void>("win_hide"),
    },
    floatOpen: () => invoke<void>("float_open"),
    floatClose: () => invoke<void>("float_close"),
    floatState: () => invoke<boolean>("float_state"),
    floatSetMode: (mode) => invoke<void>("float_set_mode", { mode }),
    phoneStatus: () => invoke<PhoneStatus>("phone_status"),
    phoneOffer: () => invoke<PhoneOffer>("phone_offer"),
    phoneDevices: () => invoke<PhoneDevice[]>("phone_devices"),
    phoneRevoke: (deviceId) => invoke<boolean>("phone_revoke", { deviceId }),
    phoneRevokeOffer: () => invoke<boolean>("phone_revoke_offer"),
    phoneRegenerateCert: () => invoke<string>("phone_regenerate_cert"),
  };
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ── Мок-хранилище задачи 41226: todo/notes/секретарь в памяти, семантика
// очереди как в Rust (лимит 1, автозапуск после complete) ──
const nowIso = () => new Date().toISOString();
let mockTaskSeq = 10;
const mockTasks: Task[] = [
  {
    id: 1, title: "Починить парсер CSV", description: "падает на пустых строках", prompt: "почини парсер CSV, добавь тест",
    workspace_path: null, task_type_id: 1, task_type_name: "Баг", model_id: null, status: "todo", priority: "high",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
  },
  {
    id: 2, title: "Экспорт отчётов", description: null, prompt: "сделай экспорт отчётов в PDF",
    workspace_path: null, task_type_id: 2, task_type_name: "Доработка", model_id: null, status: "todo", priority: "normal",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
  },
  {
    id: 3, title: "Страница логина", description: null, prompt: "сверстай страницу логина",
    workspace_path: null, task_type_id: 3, task_type_name: "Новая функция", model_id: null, status: "done", priority: "normal",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: nowIso(), finished_at: nowIso(),
  },
  // демо-задачи проекта oh_my_harness: экран проекта показывает их как в мокапе ProcessHub
  {
    id: 4, title: "Редизайн UI по мокапам", description: "тёмная тема, карточки, код-карточки", prompt: "продолжить редизайн",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 2, task_type_name: "Доработка", model_id: "qwen3.8-flash-next-gyro", status: "doing", priority: "high",
    // session_id намеренно пусто: привязка к открытой сессии включает режим «остановить» в композере
    session_id: null, queued_at: null, queue_position: null, current_stage: "Реализация интерфейса", plan_progress: "4/7",
    created_at: nowIso(), updated_at: nowIso(), started_at: nowIso(), finished_at: null,
  },
  {
    id: 5, title: "Добавить экспорт конфигурации", description: null, prompt: "сделай экспорт cfg",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 2, task_type_name: "Доработка", model_id: null, status: "todo", priority: "normal",
    session_id: null, queued_at: nowIso(), queue_position: 1, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
  },
  {
    id: 6, title: "Реализовать уведомления о статусе", description: null, prompt: "уведомления",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 3, task_type_name: "Новая функция", model_id: null, status: "todo", priority: "normal",
    session_id: null, queued_at: nowIso(), queue_position: 2, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
  },
  {
    id: 7, title: "Доработать систему логирования", description: null, prompt: "логи",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 2, task_type_name: "Доработка", model_id: null, status: "todo", priority: "normal",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
  },
  {
    id: 8, title: "Настроить базовую структуру проекта", description: null, prompt: "структура",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 3, task_type_name: "Новая функция", model_id: null, status: "done", priority: "normal",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: nowIso(), finished_at: nowIso(),
  },
  {
    id: 9, title: "Реализовать основные команды", description: null, prompt: "команды",
    workspace_path: "D:\\AI\\Documents\\oh_my_harness", task_type_id: 3, task_type_name: "Новая функция", model_id: null, status: "done", priority: "normal",
    session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
    created_at: nowIso(), updated_at: nowIso(), started_at: nowIso(), finished_at: nowIso(),
  },
];
const mockTypes: TaskType[] = [
  { id: 1, name: "Баг", created_at: nowIso() },
  { id: 2, name: "Доработка", created_at: nowIso() },
  { id: 3, name: "Новая функция", created_at: nowIso() },
];
let mockNotes: Note[] = [
  { id: "mock-note-1", title: "Идея: тёмная тема", content: "панели полупрозрачные, акцент янтарный", tags: ["ui"], created_at: nowIso(), updated_at: nowIso() },
];
let mockSecretaryMsgs: SecretaryMessage[] = [];
let mockSecretarySeq = 1;
/** мок-«стоп» секретаря: обрывает имитацию стрима до done */
let mockSecStopped = false;
/** каталог ядра с описаниями — зеркало harness::tools::catalog() (схемы инструментов) */
const MOCK_TOOL_CATALOG: ToolEntry[] = [
  { name: "read_file", description: "Читает текстовый файл построчно: offset/limit." },
  { name: "write_file", description: "Создаёт или перезаписывает файл." },
  { name: "edit_file", description: "Заменяет точный фрагмент old_text на new_text в файле." },
  { name: "exec", description: "Выполняет shell-команду в корне workspace." },
  { name: "list_dir", description: "Список файлов проекта." },
  { name: "search", description: "Подстрочный поиск по файлам (glob + контекст)." },
  { name: "web_search", description: "Поиск в сети." },
  { name: "web_fetch", description: "Загружает web-страницу как текст." },
  { name: "screenshot", description: "Снимок экрана." },
  { name: "transcribe", description: "Расшифровывает аудио-запись STT-сервером." },
  { name: "self_test_browser", description: "Самопроверка агента headless-браузером." },
  { name: "preview_html", description: "Показ HTML во вкладке встроенного браузера." },
  { name: "ask_user", description: "Задаёт пользователю вопрос и ждёт ответа." },
  { name: "project_list", description: "Список зарегистрированных проектов (имя и путь)." },
  { name: "todo_list", description: "Список задач глобального Todo." },
  { name: "todo_get", description: "Задача по id." },
  { name: "todo_add", description: "Создать задачу." },
  { name: "todo_update", description: "Обновить поля задачи." },
  { name: "todo_delete", description: "Удалить задачу." },
  { name: "todo_start", description: "Запустить задачу в сессии проекта." },
  { name: "todo_stop", description: "Остановить запущенную задачу." },
  { name: "todo_complete", description: "Отметить задачу выполненной." },
  { name: "todo_queue_list", description: "Задачи в очереди автовыполнения." },
  { name: "todo_remove_from_queue", description: "Убрать задачу из очереди." },
  { name: "note_list", description: "Список заметок." },
  { name: "note_get", description: "Заметка по id." },
  { name: "note_create", description: "Создать заметку." },
  { name: "note_update", description: "Обновить заметку." },
  { name: "note_delete", description: "Удалить заметку." },
  { name: "plan_set", description: "Задать план сессии: шаги со статусами." },
  { name: "plan_update_step", description: "Отметить статус шага плана." },
  { name: "plan_get", description: "Текущий план сессии." },
  { name: "list_skills", description: "Список доступных скилов." },
  { name: "load_skill", description: "Загрузить скил в контекст." },
];

/** дефолтные инструменты секретаря — зеркало harness::appcfg::DEFAULT_SECRETARY_TOOLS */
const MOCK_SEC_TOOLS_DEFAULT = [
  "project_list",
  "todo_list", "todo_get", "todo_add", "todo_update", "todo_delete",
  "todo_start", "todo_stop", "todo_complete", "todo_queue_list", "todo_remove_from_queue",
  "note_list", "note_get", "note_create", "note_update", "note_delete",
  "transcribe",
];
let mockCfg: AppCfg = {
  max_concurrent_tasks: 1, tts_enabled: true, tts_muted: false, stt_auto_stop_ms: 700,
  tts_base_url: "http://127.0.0.1:8080", tts_model: null, tts_voice: null,
  secretary_model: null,
  secretary_stt_mode: "auto",
  secretary_auto_send_voice: false,
  secretary_tools: null,
  auto_run_tasks: false,
  subagents: { max_concurrent: 3, reasoning_effort: null, model: null },
};
const mockPlans = new Map<string, PlanStep[]>();
/** мок-суб-агенты: один готовый, один в работе — панель «Саб-агенты» живёт на них */
let mockSubagents: Subagent[] = [
  {
    id: "sub-mock-done",
    name: "Собрать сведения о проекте",
    task: "Прочитай README.md и запиши краткое сводку в файл.",
    status: "done",
    chat_file: "sub-mock-done.jsonl",
    created_at: new Date(Date.now() - 600_000).toISOString(),
    finished_at: new Date(Date.now() - 540_000).toISOString(),
    result: "Сводка записана в summary.md: проект — Rust-ядро с агентным циклом и GUI на Tauri.",
    error: null,
    rounds: 2,
    prompt_tokens: 512,
    completion_tokens: 128,
    messages: 4,
    parent_session: null,
  },
  {
    id: "sub-mock-run",
    name: "Проверить зависимости",
    task: "Проверь Cargo.toml на устаревшие зависимости и доложи.",
    status: "running",
    chat_file: "sub-mock-run.jsonl",
    created_at: new Date(Date.now() - 60_000).toISOString(),
    finished_at: null,
    result: null,
    error: null,
    rounds: 1,
    prompt_tokens: 256,
    completion_tokens: 64,
    messages: 2,
    parent_session: "s-1001",
  },
];
const mockSubagentChats = new Map<string, SubagentLine[]>([
  [
    "sub-mock-done",
    [
      { kind: "user", text: "[Задача от главной модели]\nПрочитай README.md и запиши сводку." },
      { kind: "toolcall", name: "read_file", ok: true, text: "инструмент read_file ✓" },
      { kind: "tool", text: "содержимое README.md…" },
      { kind: "assistant", text: "Задача выполнена: сводка записана в summary.md." },
    ],
  ],
  [
    "sub-mock-run",
    [{ kind: "user", text: "[Задача от главной модели]\nПроверь Cargo.toml на устаревшие зависимости." }],
  ],
]);
/** мок-фоновые задачи: один сервер в работе, одна сборка завершена — полоска
 *  «фоновые задачи» в шапке сессии живёт на них */
let mockBgJobs: BgJob[] = [
  {
    id: "bg-mock-server",
    command: "npm run dev -- --port 5199",
    status: "running",
    pid: 12345,
    started_at: new Date(Date.now() - 185_000).toISOString(),
    finished_at: null,
    exit_code: null,
    log_path: "<temp>/bg/bg-mock-server.log",
    source: { session_id: "s-mock-dev", task_id: 42 },
  },
  {
    id: "bg-mock-build",
    command: "cargo build --release",
    status: "done",
    pid: 999,
    started_at: new Date(Date.now() - 900_000).toISOString(),
    finished_at: new Date(Date.now() - 720_000).toISOString(),
    exit_code: 0,
    log_path: "<temp>/bg/bg-mock-build.log",
    source: { session_id: null, task_id: null },
  },
];
const mockBgLogs = new Map<string, string>([
  [
    "bg-mock-server",
    "VITE v5.4.0  ready in 412 ms\n➜  Local:   http://localhost:5199/\n➜  press h + enter to show help",
  ],
  [
    "bg-mock-build",
    "Compiling harness v0.1.0\nCompiling moh-shell v0.1.0\nFinished `release` profile [optimized] target(s) in 3m 01s",
  ],
]);
/** мок-устройства вкладки «Телефон»: два фейковых телефона, revoke фильтрует список */
const MOCK_PHONE_FP = "62817ffd1234567890abcdef0123456789abcdef0123456789abcdef01";
let mockPhones: PhoneDevice[] = [
  { id: "mock-dev-1", name: "CPH2841", created_at: Date.now() - 86_400_000, last_seen_at: Date.now() - 60_000 },
  { id: "mock-dev-2", name: "Phone B", created_at: Date.now() - 3_600_000, last_seen_at: Date.now() - 3_600_000 },
];
const namedBus = new Map<string, Set<(p: any) => void>>();
function emitNamedMock(name: string, payload: any) {
  namedBus.get(name)?.forEach((cb) => cb(payload));
}
/** Тест-хук: разослать mock-событие подписчикам named-шины. */
export function mockEmitNamed(name: string, payload: any) {
  emitNamedMock(name, payload);
}
/** Тест-хук: ответы, ушедшие в мок `answer_question`. */
export const mockAsked: { id: string; answer: string }[] = [];
function mockTaskEvent(t: Task) {
  emitNamedMock("task_updated", { task_id: t.id, status: t.status, current_stage: t.current_stage, plan_progress: t.plan_progress });
}
function mockQueueEvent() {
  emitNamedMock("queue_updated", {
    queue: mockTasks.filter((t) => t.status === "todo" && t.queue_position != null).sort((a, b) => (a.queue_position ?? 0) - (b.queue_position ?? 0)),
  });
}
const MOCK_PRIO_RANK: Record<string, number> = { high: 0, normal: 1, low: 2 };
/** кандидат на запуск как в Rust: при «автовыполнении» — весь список
 *  (pinned → приоритет → время), иначе — очередь (мин. queue_position) */
function mockNextCandidate(): Task | null {
  const todo = mockTasks.filter((t) => t.status === "todo");
  if (mockCfg.auto_run_tasks) {
    return (
      [...todo].sort((a, b) => {
        const pa = a.pinned ? 1 : 0;
        const pb = b.pinned ? 1 : 0;
        if (pa !== pb) return pb - pa;
        if (pa) return (b.pinned_at ?? "").localeCompare(a.pinned_at ?? "");
        const ra = MOCK_PRIO_RANK[a.priority ?? "normal"] ?? 1;
        const rb = MOCK_PRIO_RANK[b.priority ?? "normal"] ?? 1;
        if (ra !== rb) return ra - rb;
        return a.created_at.localeCompare(b.created_at) || a.id - b.id;
      })[0] ?? null
    );
  }
  return (
    todo
      .filter((t) => t.queue_position != null)
      .sort((a, b) => (a.queue_position ?? 0) - (b.queue_position ?? 0))[0] ?? null
  );
}
function mockStartTaskMock(id: number): unknown {
  const t = mockTasks.find((x) => x.id === id);
  if (!t) return { error: "нет задачи" };
  if (t.status === "doing") return { started: true, session_id: t.session_id };
  const doing = mockTasks.filter((x) => x.status === "doing").length;
  if (doing >= mockCfg.max_concurrent_tasks) {
    const maxPos = Math.max(0, ...mockTasks.filter((x) => x.status === "todo" && x.queue_position != null).map((x) => x.queue_position ?? 0));
    t.status = "todo";
    t.queued_at = nowIso();
    t.queue_position = maxPos + 1;
    t.updated_at = nowIso();
    mockTaskEvent(t);
    mockQueueEvent();
    return { queued: true, position: maxPos + 1 };
  }
  t.status = "doing";
  t.started_at = nowIso();
  t.session_id = `mock-task-${t.id}`;
  t.queued_at = null;
  t.queue_position = null;
  t.pinned = false;
  t.pinned_at = null;
  t.updated_at = nowIso();
  if (!mockPlans.has(t.session_id)) {
    mockPlans.set(t.session_id, [
      { position: 1, title: "Изучить код", status: "doing" },
      { position: 2, title: "Написать изменение", status: "pending" },
      { position: 3, title: "Тесты", status: "pending" },
    ]);
    emitNamedMock("plan_updated", {
      session_id: t.session_id,
      steps: mockPlans.get(t.session_id),
      summary: { doing: 1, pending: 2, done: 0 },
    });
  }
  mockTaskEvent(t);
  mockQueueEvent();
  emitNamedMock("task_started", { task_id: t.id, session_id: t.session_id, workspace_path: t.workspace_path });
  return { started: true, session_id: t.session_id };
}

/** метрики scripted-хода — их отдаёт sessionStats в mock */
const MOCK_TURN: TurnStats = {
  rounds: 3,
  reasoning_ms: 4000,
  answer_ms: 2600,
  tools_ms: 2320,
  ttft_ms: 700,
  total_ms: 9700,
  prompt_tokens: 5622,
  completion_tokens: 348,
  reasoning_tokens: 154,
  tool_calls: 2,
  tool_errors: 0,
  provider_tok_per_sec: 32.6,
  provider_prompt_tok_per_sec: 18.3,
  cached_tokens: 5120,
  finish: "stop",
  context_tokens: 5622,
  compacted: false,
};

const LEVELS = ["off", "low", "medium", "high"].map((l) => ({ level: l, api_value: l }));

/** mock-хранилище скилов: ключ `scope|name` (scope = `global` или id проекта) → тело SKILL.md */
const MOCK_SKILLS = new Map<string, string>([
  [
    "global|git-workflow",
    "---\nname: git-workflow\ndescription: как вести ветки и коммиты в этом проекте\nrequires_tools:\n- exec\n---\n\n# git-workflow\n\nВсегда отдельная ветка `feat/<кратко>`; коммит атомарный.\n",
  ],
  [
    "mock|rust-style",
    "---\nname: rust-style\ndescription: стиль кода для Rust-ядра oh_my_harness\n---\n\n# rust-style\n\nОшибки — через `anyhow`, публичные API — с доками.\n",
  ],
]);

/** открытые вопросы mock-хода: id → функция, которая завершает ожидание */
const pendingAnswers = new Map<string, (answer: string) => void>();
const pendingApprovalAnswers = new Map<string, (allow: boolean) => void>();
/** Тест-хук: решения, ушедшие в мок `answer_approval`. */
export const mockApprovals: { id: string; allow: boolean; scope?: string }[] = [];

function model(
  id: string,
  display: string,
  context: number,
  max_output: number,
  images: boolean | null,
  reasoning = true,
  audio: boolean | null = null,
): ModelInfo {
  return {
    id,
    display,
    context,
    max_output,
    images,
    audio,
    reasoning_enabled: reasoning,
    reasoning_levels: LEVELS,
  };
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
      model("inking-2-mini-gsq-rco-iq3_s", "inking-2-mini-gsq-rco", 131072, 65536, true, true, true),
    ],
    selected_model: "qwen3.8-flash-next-gyro-gyro-m",
    send_images: null,
    protocol: "openai",
    kind: null,
  };
}

export function mockBackend(): Backend {
  const listeners = new Set<(e: MohEvent) => void>();
  let micT0 = 0;
  const archives: ArchivedWorkspace[] = [];
  /** сессии архивированных проектов: вернуть = поставить их обратно */
  const archivedSessions: Record<string, SessionMeta[]> = {};
  /** архив отдельных сессий (не проекта): mirror <data>/projects/…/archive_sessions */
  const sessionArchive: Record<string, SessionMeta[]> = {};
  // «собрать информацию о проекте» в mock: записанная Project_Docs появляется в панели
  const projectDocs: Record<string, DocFile[]> = {};
  // каталог ядра — зеркало harness::tools::all_names() (схемы инструментов)
  const TOOLS = [
    "read_file", "write_file", "edit_file", "exec", "list_dir", "search",
    "web_search", "web_fetch", "screenshot", "transcribe", "self_test_browser",
    "preview_html", "ask_user", "project_list",
    "todo_list", "todo_get", "todo_add", "todo_update", "todo_delete",
    "todo_start", "todo_stop", "todo_complete", "todo_queue_list", "todo_remove_from_queue",
    "note_list", "note_get", "note_create", "note_update", "note_delete",
    "plan_set", "plan_update_step", "plan_get",
    "list_skills", "load_skill",
  ];
  /* MCP: mock-сервер не поднимается, но показывает, как выглядит реестр и что
     в контекст попадают только серверы, включённые в профиль */
  const MOCK_MCP: McpServer[] = [
    {
      id: "filesystem",
      name: "Файлы",
      command: "npx",
      args: ["-y", "@modelcontextprotocol/server-filesystem", "."],
      env: [],
      tools: [
        {
          server: "filesystem",
          name: "read_file",
          description: "прочитать файл целиком",
          schema: { type: "object", properties: { path: { type: "string" } }, required: ["path"] },
        },
        {
          server: "filesystem",
          name: "list_directory",
          description: "список папок",
          schema: { type: "object", properties: { path: { type: "string" } } },
        },
      ],
    },
    {
      id: "memory",
      name: "Память",
      command: "node",
      args: ["server.js"],
      env: ["TOKEN=xxx"],
      tools: [],
    },
  ];
  let profiles: Profile[] = [
    { id: "codex", name: "Кодер", description: "Полный доступ: читает, пишет, исполняет, снимает экран", prompt: null, tools: [], builtin: true },
    {
      id: "chat",
      name: "Собеседник",
      description: "Отвечает и смотрит экран, но ничего не меняет в проекте",
      prompt:
        "Ты — собеседник. Отвечай по делу, без лишних рассуждений вслух.\nПроект не редактируй: читай файлы и снимай экран, если это нужно для ответа.\nЕсли задача требует правок — скажи, какой профиль для этого нужен.",
      tools: ["read_file", "list_dir", "screenshot"],
      builtin: true,
    },
    {
      id: "review",
      name: "Ревьюер",
      description: "Только чтение: аудит кода, никаких изменений и команд",
      prompt:
        "Ты — ревьюер. Ищи баги, чтение только. Не предлагай патчи без просьбы;\nформатируй замечания списком: файл:строка — что не так — чем это грозит.",
      tools: ["read_file", "list_dir"],
      builtin: true,
    },
    {
      id: "ops",
      name: "Оператор",
      description: "Сборка, тесты, снимки окна — без правки файлов",
      prompt: "Ты — оператор: запускай команды, следи за выводом, снимай интерфейс после запуска.\nФайлы не меняй; результат описывай кратко, списком.",
      tools: ["exec", "list_dir", "read_file", "screenshot"],
      builtin: false,
    },
  ];
  const ws: Workspace[] = [
    { id: "ws-demo1", name: "oh_my_harness", path: "D:\\AI\\Documents\\oh_my_harness", icon: "⧉", added_at: "2026-11-29T05:20:00Z" },
    { id: "ws-demo2", name: "pet-project", path: "D:\\AI\\pet-project", icon: "✦", added_at: "2026-11-28T21:10:00Z" },
  ];
  const sessions: Record<string, SessionMeta[]> = {
    "ws-demo1": [
      { id: "s-1001", path: ".moh/sessions/s-1001.jsonl", title: "Собрать GUI по UI_Plan", messages: 14, est_tokens: 3120, updated_at: "2026-11-29T05:58:00Z", profile: "codex" },
      { id: "s-1002", path: ".moh/sessions/s-1002.jsonl", title: "Парсер размышлений", messages: 8, est_tokens: 1740, updated_at: "2026-11-29T05:35:00Z", profile: "codex" },
      { id: "s-1003", path: ".moh/sessions/s-1003.jsonl", title: "новая сессия", messages: 0, est_tokens: 0, updated_at: "2026-11-29T04:50:00Z", profile: "chat", model: "inking-2-mini-gsq-rco-iq3_s" },
    ],
    "ws-demo2": [
      { id: "s-2001", path: ".moh/sessions/s-2001.jsonl", title: "Тест API", messages: 4, est_tokens: 900, updated_at: "2026-11-28T20:00:00Z", profile: "ops" },
    ],
  };
  let settings: GuiSettings = {
    // mock-дефолт повторяет ядро: «Локальный (v1)» больше не сеется первым
    providers: [{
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
    active_provider: "llm",
    selected_model: null,
    context_budget_tokens: 16000,
    auto_compact: true,
    compact_trigger_percent: 72,
    max_tool_rounds: 24,
    loop_repeats: 3,
    show_reasoning: true,
    pretty: true,
    reasoning_mode: "on",
    projects_dir: null,
    fake: true,
    stt: {
      enabled: false,
      base_url: "http://127.0.0.1:8888",
      timeout_s: 60,
      mode: "insert",
      language: "ru",
      text_mode: "e2e",
      auto_send: false,
    },
    web: {
      enabled: true,
      engines: ["duckduckgo", "bing", "mojeek", "searxng"],
      searxng_url: "",
      timeout_s: 15,
      max_results: 5,
      fetch_max_chars: 20000,
      blocked_domains: [],
      allow_private: false,
    },
    genui: {
      cards: true,
      charts: true,
      media: true,
      interactive: true,
      actions: false,
      mermaid: false,
      scene3d: false,
    },
    ui: { veil: 0.24, panel: 0.28, bg: "#2a2a2e" },
    profile_id: "codex",
    language: null,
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
    archiveWorkspace: async (id) => {
      const i = ws.findIndex((w) => w.id === id);
      if (i < 0) throw new Error(`проект не найден: ${id}`);
      const w = ws[i];
      const list = sessions[id] ?? [];
      archivedSessions[id] = list;
      ws.splice(i, 1);
      delete sessions[id];
      const rec: ArchivedWorkspace = {
        id: w.id,
        name: w.name,
        path: w.path,
        archive_dir: `archive/mock_${w.id}`,
        archived_at: new Date().toISOString(),
        sessions: list.length,
      };
      archives.push(rec);
      return rec;
    },
    listArchives: async () => archives.slice(),
    restoreWorkspace: async (id) => {
      const i = archives.findIndex((a) => a.id === id);
      if (i < 0) throw new Error(`в архиве нет проекта: ${id}`);
      const rec = archives[i];
      archives.splice(i, 1);
      const w: Workspace = {
        id: rec.id,
        name: rec.name,
        path: rec.path,
        icon: "⧉",
        added_at: new Date().toISOString(),
      };
      if (!ws.some((x) => x.id === w.id)) ws.push(w);
      sessions[w.id] = archivedSessions[w.id] ?? [];
      return w;
    },
    listSessions: async (workspaceId) => (sessions[workspaceId] ?? []).map((x) => ({ ...x })),
    createSession: async (workspaceId, title, profile, providerId, modelId) => {
      const meta: SessionMeta = {
        id: `s-${Date.now()}`,
        path: `.moh/sessions/s-${Date.now()}.jsonl`,
        title: title?.trim() || "новая сессия",
        messages: 0,
        est_tokens: 0,
        updated_at: new Date().toISOString(),
        profile: profile ?? settings.profile_id,
        provider: providerId ?? null,
        model: modelId ?? null,
      };
      (sessions[workspaceId] ??= []).unshift(meta);
      return meta;
    },
    deleteSession: async (workspaceId, sessionId) => {
      const list = sessions[workspaceId] ?? [];
      const i = list.findIndex((s) => s.id === sessionId);
      if (i < 0) throw new Error(`сессия не найдена: ${sessionId}`);
      list.splice(i, 1);
      return true;
    },
    archiveSession: async (workspaceId, sessionId) => {
      const list = sessions[workspaceId] ?? [];
      const i = list.findIndex((s) => s.id === sessionId);
      if (i < 0) throw new Error(`сессия не найдена: ${sessionId}`);
      (sessionArchive[workspaceId] ??= []).unshift(list.splice(i, 1)[0]);
      return true;
    },
    listArchivedSessions: async (workspaceId) => (sessionArchive[workspaceId] ?? []).slice(),
    restoreSession: async (workspaceId, sessionId) => {
      const arch = sessionArchive[workspaceId] ?? [];
      const i = arch.findIndex((s) => s.id === sessionId);
      if (i < 0) throw new Error(`в архиве нет сессии: ${sessionId}`);
      (sessions[workspaceId] ??= []).unshift(arch.splice(i, 1)[0]);
      return true;
    },
    getSettings: async () => settings,
    saveSettings: async (s) => {
      settings = s;
    },
    listProfiles: async () => profiles,
    saveProfile: async (p) => {
      const i = profiles.findIndex((x) => x.id === p.id);
      if (i >= 0) profiles[i] = p;
      else profiles.push(p);
      return p;
    },
    deleteProfile: async (id) => {
      const i = profiles.findIndex((x) => x.id === id);
      if (i < 0) return false;
      if (profiles[i].builtin) throw new Error("встроенный профиль удалить нельзя");
      profiles.splice(i, 1);
      return true;
    },
    setSessionProfile: async (workspaceId, sessionId, profile) => {
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      if (!s) throw new Error("сессия не найдена");
      if (s.messages > 0) throw new Error("в этом чате уже есть сообщения — профиль не меняется");
      s.profile = profile;
      return true;
    },
    setSessionModel: async (workspaceId, sessionId, providerId, modelId) => {
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      if (!s) throw new Error("сессия не найдена");
      s.provider = providerId;
      s.model = modelId;
      return true;
    },
    setSessionSubagents: async (workspaceId, sessionId, enabled) => {
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      if (!s) throw new Error("сессия не найдена");
      s.subagents = enabled;
      return true;
    },
    setSessionApprovalMode: async (workspaceId, sessionId, mode) => {
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      if (!s) throw new Error("сессия не найдена");
      s.approval_mode = mode;
      return true;
    },
    listTools: async () => TOOLS,
    listMcp: async () => MOCK_MCP,
    saveMcp: async (server) => {
      const i = MOCK_MCP.findIndex((x) => x.id === server.id);
      if (i >= 0) MOCK_MCP[i] = server;
      else MOCK_MCP.push(server);
      return server;
    },
    deleteMcp: async (id) => {
      const i = MOCK_MCP.findIndex((x) => x.id === id);
      if (i < 0) return false;
      MOCK_MCP.splice(i, 1);
      return true;
    },
    mcpTools: async (id) => {
      const s = MOCK_MCP.find((x) => x.id === id);
      if (!s) throw new Error("сервер не найден");
      await sleep(60);
      if (s.tools.length === 0) throw new Error("mok: mock-сервер не поднимается — tools/list только в живом приложении");
      return s.tools;
    },
    contextReport: async (workspaceId, sessionId) => {
      await sleep(40);
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      const used = s?.messages ?? 0;
      const history = used * 900 + 1200;
      // модель сессии: привязанная важнее глобально активной
      const mm =
        s?.provider && s?.model
          ? settings.providers.find((x) => x.id === s.provider)?.models.find((m) => m.id === s.model) ?? null
          : activeModel(settings);
      return {
        system: 3700,
        tools: 12300,
        messages: history,
        history_total: history,
        summary: 0,
        covered: 0,
        count: 0,
        compacted: false,
        budget: contextBudget(mm, settings.context_budget_tokens),
        budgetSource: contextSource(mm),
        model: s?.model ?? settings.selected_model ?? "scripted-model",
        messages_total: used,
      };
    },
    sessionStats: async (workspaceId, sessionId) => {
      await sleep(30);
      const s = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId);
      const used = s?.messages ?? 0;
      const turns = used > 0 ? Math.max(1, Math.floor(used / 3)) : 0;
      const mm =
        s?.provider && s?.model
          ? settings.providers.find((x) => x.id === s.provider)?.models.find((m) => m.id === s.model) ?? null
          : activeModel(settings);
      return {
        turns,
        steps: turns * 2,
        promptTokens: turns * 5622,
        completionTokens: turns * 348,
        cachedTokens: turns * 5120,
        llmMs: turns * 6600,
        toolsMs: turns * 2320,
        contextBudget: contextBudget(mm, settings.context_budget_tokens),
        budgetSource: contextSource(mm),
        hasStats: turns > 0,
        contextTokens: turns * 5622,
        lastTurn: turns > 0 ? MOCK_TURN : null,
      };
    },
    compactNow: async (workspaceId, sessionId) => {
      await sleep(120);
      const used = (sessions[workspaceId] ?? []).find((x) => x.id === sessionId)?.messages ?? 0;
      if (used < 6) throw new Error("сжимать нечего: история короткая");
      return { covered: used - 2, count: used - 2, summaryTokens: 120 };
    },
    skillsList: async (workspaceId) => {
      await sleep(40);
      const out: SkillEntry[] = [];
      for (const [key, content] of MOCK_SKILLS) {
        const [scope, name] = key.split("|");
        const inProject = scope !== "global";
        // в mock проектные скилы показываем только у активного проекта — как в ядре
        if (inProject && !workspaceId) continue;
        const fm = parseSkillFrontmatter(content);
        out.push({
          name,
          description: fm.description ?? "",
          requiresTools: fm.requires_tools ?? [],
          requiresMcp: fm.requires_mcp ?? [],
          scope: inProject ? workspaceId! : "global",
          scopeLabel: inProject ? "проект «mock»" : "глобальный",
          trusted: !inProject,
          superseded: false,
          path: `mock://${key.replace("|", "/")}/SKILL.md`,
          ...(fm.error ? { error: fm.error } : {}),
        });
      }
      return out;
    },
    skillRead: async (name, scope, workspaceId) => {
      await sleep(30);
      const key = `${scope === "global" ? "global" : workspaceId ?? "mock"}|${name}`;
      const v = MOCK_SKILLS.get(key);
      if (!v) throw new Error(`скил «${name}» не найден в mock`);
      return v;
    },
    skillSave: async (name, scope, workspaceId, content) => {
      await sleep(30);
      MOCK_SKILLS.set(`${scope === "global" ? "global" : workspaceId ?? "mock"}|${name}`, content);
      return true;
    },
    skillCreate: async (name, scope, workspaceId) => {
      await sleep(30);
      const key = `${scope === "global" ? "global" : workspaceId ?? "mock"}|${name}`;
      MOCK_SKILLS.set(key, `---\nname: ${name}\ndescription: черновик скила «${name}»\n---\n\n# ${name}\n\nОпиши скил.\n`);
      return true;
    },
    skillDelete: async (name, scope, workspaceId) => {
      await sleep(30);
      MOCK_SKILLS.delete(`${scope === "global" ? "global" : workspaceId ?? "mock"}|${name}`);
      return true;
    },
    skillValidate: async (content) => {
      await sleep(30);
      const fm = parseSkillFrontmatter(content);
      const issues: ValidationIssue[] = [];
      if (fm.error) issues.push({ field: "frontmatter", message: fm.error });
      if (!fm.name) issues.push({ field: "name", message: "нет поля name" });
      if (!fm.description) issues.push({ field: "description", message: "нет поля description" });
      if (fm.name && !/^[a-z0-9][a-z0-9._-]*$/.test(fm.name))
        issues.push({ field: "name", message: `недопустимое имя: «${fm.name}»` });
      return issues;
    },
    filesSearch: async (query) => {
      await sleep(20);
      // mock-дерево с «мусором»: target/node_modules/локи/бинарники не должны находиться
      const tree = [
        "src/session.rs", "src/agent.rs", "src/tools.rs", "src/skills.rs",
        "src-tauri/src/main.rs", "ui/src/App.tsx", "ui/src/components/Chat.tsx",
        "ui/src/lib/bridge.ts", "docs/guide.md", "README.md", "Cargo.toml",
        "target/debug/app.exe", "node_modules/pkg/index.js", "Cargo.lock",
        "ui/src/logo.png",
      ];
      const visible = tree.filter(
        (p) =>
          !p.startsWith("target/") &&
          !p.startsWith("node_modules/") &&
          !p.endsWith(".lock") &&
          !p.endsWith(".png"),
      );
      const q = query.trim().toLowerCase();
      if (!q) {
        return visible
          .slice()
          .sort()
          .slice(0, 30)
          .map((path) => ({ path, score: 0, is_dir: false }));
      }
      const hits: FileHit[] = [];
      for (const path of visible) {
        const pl = path.toLowerCase();
        let at = 0;
        let ok = true;
        for (const c of q) {
          const i = pl.indexOf(c, at);
          if (i < 0) {
            ok = false;
            break;
          }
          at = i + 1;
        }
        if (ok) hits.push({ path, score: 10, is_dir: false });
      }
      // короткие пути выше, при равенстве — по алфавиту (как в Rust-индексе)
      hits.sort((a, b) => a.path.length - b.path.length || a.path.localeCompare(b.path));
      return hits.slice(0, 30);
    },
    projectInfo: async (workspaceId) => {
      await sleep(60);
      const w = ws.find((x) => x.id === workspaceId);
      return {
        path: w?.path ?? "D:\\AI\\Documents\\oh_my_harness",
        readme:
          "# oh_my_harness\n\nРучной агент на Rust: цикл, размышления по SSE, JSONL-сессии,\nинструменты (файлы, exec, скриншоты) и Tauri-GUI поверх того же ядра.\n\nЗапуск:\n\n```\nnpm run tauri dev\n```\n",
        readme_name: "README.md",
        stack: ["Rust", "TypeScript", "React", "Vite", "Tauri", "Vitest"],
        tree: [
          { path: "src/", kind: "dir" },
          { path: "src/agent.rs", kind: "file" },
          { path: "src/llm.rs", kind: "file" },
          { path: "src/session.rs", kind: "file" },
          { path: "src-tauri/", kind: "dir" },
          { path: "src-tauri/src/main.rs", kind: "file" },
          { path: "ui/", kind: "dir" },
          { path: "ui/src/App.tsx", kind: "file" },
          { path: "Cargo.toml", kind: "file" },
          { path: "README.md", kind: "file" },
        ],
        run: ["npm run tauri dev", "cargo test", "cd ui && npx vitest run"],
        screenshots: [],
        docs: projectDocs[workspaceId] ?? [],
        has_any: true,
      };
    },
    buildProjectDocs: async (workspaceId, sessionId, providerId, modelId) => {
      const meta = (sessions[workspaceId] ?? []).find((s) => s.id === sessionId);
      if (meta) meta.messages += 2;
      const model = modelId ?? settings.selected_model ?? "scripted-model";
      emit({ type: "notice", text: `сборка документации проекта · модель: ${providerId ? `${providerId}/` : ""}${model}` });
      const cap = settings.max_tool_rounds;
      const snap = (_round: number, rounds: number, calls: number, prompt: number, completion: number, ctx: number, finish: string): TurnStats => ({
        ...MOCK_TURN,
        rounds,
        tool_calls: calls,
        prompt_tokens: prompt,
        completion_tokens: completion,
        context_tokens: ctx,
        finish,
        capped: false,
        turn_id: 1,
        partial: true,
      });
      emit({ type: "round", round: 1, max: cap });
      emit({ type: "tool_start", name: "list_dir", arguments: '{"path":"."}' });
      await sleep(140);
      emit({ type: "tool_end", name: "list_dir", ok: true, ms: 140, output: "src/\nsrc-tauri/\nui/\nCargo.toml\nREADME.md" });
      emit({ type: "round_end", round: 1, stats: snap(1, 1, 1, 4200, 60, 4200, "tool_calls") });
      emit({ type: "round", round: 2, max: cap });
      const files = ["01_obzor.md", "02_stek.md", "03_karta.md", "04_zapusk.md"];
      for (const f of files) {
        emit({ type: "tool_start", name: "write_file", arguments: `{"path":"Project_Docs/${f}"}` });
        await sleep(90);
        emit({ type: "tool_end", name: "write_file", ok: true, ms: 40, output: "записано" });
      }
      emit({ type: "round_end", round: 2, stats: snap(2, 2, 5, 9400, 180, 5200, "tool_calls") });
      emit({ type: "round", round: 3, max: cap });
      projectDocs[workspaceId] = [
        { name: "01_obzor.md", preview: "# Обзор\n\nЯдро агента на Rust: цикл, SSE-размышления, JSONL-сессии." },
        { name: "02_stek.md", preview: "# Стек\n\nRust, Tauri 2, React, Vite, Vitest." },
        { name: "03_karta.md", preview: "# Карта\n\nsrc/ — ядро, src-tauri/ — IPC-оболочка, ui/ — GUI." },
        { name: "04_zapusk.md", preview: "# Запуск\n\nnpm run tauri dev, cargo test, npx vitest run." },
      ];
      for (const part of ["Собрал информацию о проекте.\n\nЗаписано: ", files.map((f) => `\`Project_Docs/${f}\``).join(", ") + "."]) {
        emit({ type: "delta", text: part });
        await sleep(60);
      }
      emit({ type: "round_end", round: 3, stats: snap(3, 3, 5, 14700, 348, 5300, "stop") });
      emit({ type: "turn_end", stats: { ...MOCK_TURN, tool_calls: 5, partial: false, turn_id: 1 } });
      emit({ type: "done", error: null });
    },
    fetchModels: async (providerId) => {
      await sleep(350);
      const p = settings.providers.find((x) => x.id === providerId) ?? fakeProvider();
      const fresh: ModelInfo[] = [
        {
          id: p.models[0]?.id ?? "scripted-model",
          context: 262144,
          images: false,
          audio: false,
          reasoning_enabled: true,
          reasoning_levels: LEVELS,
        },
        {
          id: "llama-3.3-70b-instruct",
          context: 131072,
          images: false,
          audio: false,
          reasoning_enabled: true,
          reasoning_levels: LEVELS,
          reasoning_selected: "low",
        },
        {
          id: "qwen3-vl-8b-instruct",
          context: 32768,
          images: true,
          audio: true,
          reasoning_enabled: false,
          reasoning_levels: [],
        },
      ];
      p.models = fresh;
      p.selected_model = fresh[0].id;
      return fresh;
    },
    runTurn: async (workspaceId, sessionId, text, attachments = []) => {
      const list = sessions[workspaceId] ?? [];
      const meta = list.find((s) => s.id === sessionId);
      if (meta) meta.messages += 2 + attachments.length;
      // демо-сжатие: в «длинном» чате ядро сначала сворачивает старую часть
      if ((meta?.messages ?? 0) > 8) {
        emit({ type: "compact_start", messages: (meta?.messages ?? 0) - 2 });
        await sleep(260);
        emit({
          type: "compact_end",
          messages: (meta?.messages ?? 0) - 2,
          freed_tokens: ((meta?.messages ?? 0) - 2) * 900,
          summary_tokens: 120,
          ms: 260,
        });
      }
      if (attachments.length) {
        emit({
          type: "notice",
          text: `вложений: ${attachments.length} — ${attachments.map((a) => `${a.name} (${a.kind})`).join(", ")}`,
        });
      }
      // живой учёт: после каждого раунда — partial-метрики, как в ядре (round_end)
      const cap = settings.max_tool_rounds;
      let acc = { rounds: 0, prompt: 0, completion: 0, reasoning: 0, cached: 0, rms: 0, ams: 0, tms: 0, calls: 0 };
      const live = (finish: string, ctx: number, extraMs: number): TurnStats => ({
        ...MOCK_TURN,
        rounds: acc.rounds,
        prompt_tokens: acc.prompt,
        completion_tokens: acc.completion,
        reasoning_tokens: acc.reasoning,
        cached_tokens: acc.cached,
        reasoning_ms: acc.rms,
        answer_ms: acc.ams,
        tools_ms: acc.tms,
        tool_calls: acc.calls,
        finish,
        context_tokens: ctx,
        total_ms: extraMs,
        capped: false,
        turn_id: 1,
        partial: true,
      });
      emit({ type: "round", round: 1, max: cap });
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
      // scripted questions: если просят — модель задаёт сразу два уточнения и ждёт ответов
      if (/спроси|вопрос|ask/i.test(text)) {
        const items = [
          { id: "q1", question: "Какой вариант?", options: ["первый", "второй"], multi: true },
          { id: "q2", question: "Что доработать?", options: ["карточку", "сайдбар"], multi: false },
        ];
        emit({
          type: "tool_start",
          name: "ask_user",
          arguments: "{\"questions\":[{\"question\":\"Какой вариант?\",\"options\":[\"первый\",\"второй\"],\"multi\":true},{\"question\":\"Что доработать?\",\"options\":[\"карточку\",\"сайдбар\"]}]}",
        });
        emit({ type: "question", id: "a1", items });
        const answers: Record<string, string> = {};
        for (const it of items) {
          answers[it.id] = await new Promise<string>((resolve) => pendingAnswers.set(it.id, resolve));
        }
        const out = items
          .map((it, i) => (answers[it.id] ? `${i + 1}. ${it.question}\n   ответ: ${answers[it.id]}` : null))
          .filter(Boolean)
          .join("\n");
        emit({ type: "tool_end", name: "ask_user", ok: true, ms: 1200, output: out });
      }
      // scripted approval: если просят выполнить команду — policy-движок просит
      // подтверждение, ход стоит до явного решения пользователя (этап 6)
      if (/подтвержд|выполни|запусти/i.test(text)) {
        emit({ type: "tool_start", name: "exec", arguments: "{\"command\":\"echo hi\"}" });
        emit({
          type: "approval",
          id: "ap1",
          tool: "exec",
          args: { command: "echo hi" },
          reason: "exec вне always-allow — нужно подтверждение",
        });
        const allow = await new Promise<boolean>((resolve) =>
          pendingApprovalAnswers.set("ap1", resolve),
        );
        emit({ type: "approval_answered", aid: "ap1", approved: allow });
        emit({
          type: "tool_end",
          name: "exec",
          ok: allow,
          ms: 120,
          output: allow ? "hi" : "ERROR: DENIED: отклонено пользователем",
        });
      }
      acc = { rounds: 1, prompt: 4200, completion: 110, reasoning: 96, cached: 3900, rms: 2400, ams: 0, tms: 180, calls: 1 };
      emit({ type: "round_end", round: 1, stats: live("tool_calls", 4200, 3200) });
      emit({ type: "round", round: 2, max: cap });
      emit({ type: "tool_start", name: "exec", arguments: '{"command":"cargo test","shell":"powershell"}' });
      await sleep(260);
      emit({
        type: "tool_end",
        name: "exec",
        ok: true,
        ms: 2140,
        output: [
          "running 36 tests",
          "test agent::tests::parses_tool_calls ... ok",
          "test llm::tests::sse_splits_reasoning_and_delta ... ok",
          "test metrics::tests::shares_sum_to_one ... ok",
          "test profiles::tests::defaults_are_present_and_custom_roundtrips ... ok",
          "test providers::tests::settings_roundtrip_and_effective_config ... ok",
          "test render::tests::keeps_gutter_on_wrap ... ok",
          "test screenshots::tests::slug_keeps_filename_safe ... ok",
          "test session::tests::window_keeps_tool_groups_intact ... ok",
          "test tools::tests::resolve_blocks_escape ... ok",
          "test workspaces::tests::ids_are_stable_and_unique ... ok",
          "",
          "test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out",
          "",
          "running 1 test",
          "test fake_turn_runs_end_to_end ... ok",
          "",
          "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out",
        ].join("\n"),
      });
      acc = { rounds: 2, prompt: 8600, completion: 190, reasoning: 150, cached: 8300, rms: 4000, ams: 0, tms: 2320, calls: 2 };
      emit({ type: "round_end", round: 2, stats: live("tool_calls", 5622, 6800) });
      emit({ type: "round", round: 3, max: cap });
      for (const part of ["Файлы прочитаны. ", "Соберу ответ: ", "ядро на Rust, GUI на Tauri."] as string[]) {
        emit({ type: "reasoning", text: part });
        await sleep(50);
      }
      emit({ type: "reasoning_end", chars: 58, ms: 1600 });
      for (const part of [
        "В `src/` лежит ядро: агентный цикл, ",
        "SSE-парсер размышлений и вызовов, ",
        "JSONL-сессии с окном под бюджет, инструменты и рендер.\n\nGUI подключается к тому же ядру через IPC Tauri.\n\nУпрощённо цикл ходов выглядит так:\n\n```python\nasync def run_turn(messages):\n    # стримим SSE: размышления и вызовы инструментов\n    async for ev in sse_stream(messages):\n        if ev.kind == \"tool_call\":\n            await run_tool(ev.call)\n```\n",
      ]) {
        emit({ type: "delta", text: part });
        await sleep(90);
      }
      acc = { rounds: 3, prompt: 12900, completion: 348, reasoning: 154, cached: 12500, rms: 4000, ams: 2600, tms: 2320, calls: 2 };
      emit({ type: "round_end", round: 3, stats: live("stop", 5622, 9400) });
      emit({
        type: "turn_end",
        stats: {
          rounds: 3,
          reasoning_ms: 4000,
          answer_ms: 2600,
          tools_ms: 2320,
          ttft_ms: 700,
          total_ms: 9700,
          prompt_tokens: 5622,
          completion_tokens: 348,
          reasoning_tokens: 154,
          tool_calls: 2,
          tool_errors: 0,
          provider_tok_per_sec: 32.6,
          provider_prompt_tok_per_sec: 18.3,
          cached_tokens: 5120,
          finish: "stop",
          context_tokens: 5622,
          compacted: false,
          capped: false,
          turn_id: 1,
          partial: false,
        },
      });
      emit({ type: "done", error: null });
    },
    loadSession: async (_workspaceId, sessionId) => {
      await sleep(60);
      return [
        { kind: "user", text: "покажи структуру проекта" },
        { kind: "reasoning", text: "смотрю src: там ядро, парсер и сессии…" },
        {
          kind: "tool",
          meta: {
            name: "list_dir",
            arguments: '{"path":"src"}',
            done: true,
            ok: true,
            ms: 180,
            output: "agent.rs\nattachments.rs\nllm.rs\nmic.rs\nsession.rs",
          },
        },
        {
          kind: "answer",
          text: `В src/ лежит ядро; сессия ${sessionId} открыта.\n\n\`\`\`rust\nfn main() {\n    let core = agent::run_turn(&cfg);\n    println!("ядро работает: {core}");\n}\n\`\`\`\n`,
        },
      ];
    },
    readImage: async (_workspaceId, rel) => {
      await sleep(40);
      // данные проекта рядом с exe: temp/…; исторические — shots/…, вложения — media/…
      if (!/^(temp|shots|media)\//.test(rel)) return null;
      // в mock файловой системы нет: крохотный PNG для проверки предпросмотра
      return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAYAAACp8Z5+AAAAFUlEQVR42mP8z8AAQzj4/z8EwIAAA08A/QxLQAAAAABJRU5ErkJggg==";
    },
    projectFiles: async (_workspaceId, limit) => {
      await sleep(40);
      // порядок как в ядре: обход в глубину — папка, затем её содержимое
      const files: FileEntry[] = [
        { rel: "src", size: 0, kind: "dir" },
        { rel: "src/agent.rs", size: 21000, kind: "text" },
        { rel: "src/stt.rs", size: 11000, kind: "text" },
        { rel: "ui", size: 0, kind: "dir" },
        { rel: "ui/src", size: 0, kind: "dir" },
        { rel: "ui/src/styles.css", size: 62000, kind: "text" },
        { rel: "README.md", size: 900, kind: "text" },
        { rel: "run.bat", size: 120, kind: "other" },
      ];
      return files.slice(0, limit ?? files.length);
    },
    readTextFile: async (_workspaceId, rel) => {
      await sleep(40);
      if (!/^(src|ui|tests|Project_Docs)\//.test(rel) && !rel.endsWith(".md")) return null;
      return { rel, text: `fn main() {\n    // mock-файл ${rel}\n    let x = "text";\n}`, truncated: false, kind: "text" };
    },
    browserNavigate: async () => {
      await sleep(20);
    },
    browserBack: async () => {
      await sleep(20);
    },
    browserForward: async () => {
      await sleep(20);
    },
    browserReload: async () => {
      await sleep(20);
    },
    browserCurrentUrl: async () => "about:blank",
    browserSlot: async () => {},
    micStart: async () => {
      micT0 = Date.now();
      await sleep(80);
    },
    micStop: async () => {
      const ms = micT0 ? Date.now() - micT0 : 1200;
      micT0 = 0;
      return { wav_b64: silentWav(Math.max(0.5, ms / 1000), 8000), ms, sample_rate: 8000 };
    },
    sttStatus: async () => {
      await sleep(60);
      if (!settings.stt.enabled) return null;
      return { ok: true, engine: "mock-stt", provider: "cpu", model: "mock-model", loaded: true };
    },
    sttTranscribe: async (_wavB64) => {
      await sleep(120);
      if (!settings.stt.enabled) throw new Error("STT выключен: включи его в Settings → STT");
      return {
        text: "мок-транскрипт: запись получена",
        ms: 42,
        device: "cpu",
        engine: "mock-stt",
        segments: [{ start: 0, end: 1.2, text: "мок-транскрипт" }],
      };
    },
    stopTurn: async () => true,
    answerQuestion: async (id, answer) => {
      mockAsked.push({ id, answer });
      const resolve = pendingAnswers.get(id);
      if (!resolve) return false;
      pendingAnswers.delete(id);
      resolve(answer);
      return true;
    },
    pendingQuestions: async () => [],
    answerApproval: async (id, allow, scope) => {
      mockApprovals.push({ id, allow, scope });
      const resolve = pendingApprovalAnswers.get(id);
      if (!resolve) return false;
      pendingApprovalAnswers.delete(id);
      resolve(allow);
      return true;
    },
    pendingApprovals: async () => [],
    computerControlStop: async () => true,
    auditEvents: async () => [
      {
        event: "exec_end",
        ts: Date.now() - 55_000,
        session_id: "s1",
        actor: "chat:s1",
        action: "exec",
        target: "echo hi",
        result: "ok",
        ms: 123,
      },
      {
        event: "policy_decision",
        ts: Date.now() - 60_000,
        session_id: "s1",
        actor: "chat:s1",
        action: "exec",
        target: "echo hi",
        result: "allow",
        reason: "",
      },
    ],
    onEvent: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    onNamed: (name, cb) => {
      let set = namedBus.get(name);
      if (!set) {
        set = new Set();
        namedBus.set(name, set);
      }
      set.add(cb);
      return () => set?.delete(cb);
    },
    todoList: async (workspacePath) => {
      await sleep(40);
      const list = workspacePath ? mockTasks.filter((t) => t.workspace_path === workspacePath) : [...mockTasks];
      return list.sort((a, b) => b.id - a.id);
    },
    todoAdd: async (input) => {
      const type = input.task_type ? mockTypes.find((x) => x.name === input.task_type) ?? null : null;
      const t: Task = {
        id: mockTaskSeq++, title: input.title, description: input.description ?? null, prompt: input.prompt ?? null,
        workspace_path: input.workspace_path ?? null, task_type_id: type?.id ?? null, task_type_name: type?.name ?? null,
        model_id: input.model_id ?? null, status: "todo", priority: input.priority ?? "normal",
        session_id: null, queued_at: null, queue_position: null, current_stage: null, plan_progress: null,
        created_at: nowIso(), updated_at: nowIso(), started_at: null, finished_at: null,
      };
      mockTasks.push(t);
      mockTaskEvent(t);
      return t;
    },
    todoUpdate: async (id, patch) => {
      const t = mockTasks.find((x) => x.id === id);
      if (!t) return null;
      if (patch.title !== undefined) t.title = patch.title;
      if (patch.description !== undefined) t.description = patch.description ?? null;
      if (patch.prompt !== undefined) t.prompt = patch.prompt ?? null;
      if (patch.workspace_path !== undefined) t.workspace_path = patch.workspace_path ?? null;
      if (patch.task_type !== undefined) {
        const type = mockTypes.find((x) => x.name === patch.task_type) ?? null;
        t.task_type_id = type?.id ?? null;
        t.task_type_name = type?.name ?? null;
      }
      if (patch.model_id !== undefined) t.model_id = patch.model_id ?? null;
      if (patch.priority !== undefined) t.priority = patch.priority;
      if (patch.status) {
        t.status = patch.status;
        if (patch.status === "done") {
          t.finished_at = nowIso();
          t.current_stage = null;
          t.plan_progress = null;
          t.queue_position = null;
          t.queued_at = null;
        } else if (patch.status === "todo") {
          t.started_at = null;
          t.session_id = null;
          t.current_stage = null;
          t.plan_progress = null;
        }
      }
      t.updated_at = nowIso();
      mockTaskEvent(t);
      mockQueueEvent();
      return t;
    },
    todoDelete: async (id) => {
      const i = mockTasks.findIndex((x) => x.id === id);
      if (i < 0) return false;
      mockTasks.splice(i, 1);
      mockQueueEvent();
      return true;
    },
    todoStart: async (id) => {
      await sleep(30);
      return mockStartTaskMock(id);
    },
    todoStop: async (id) => {
      const t = mockTasks.find((x) => x.id === id);
      if (!t) return { stopped: false };
      t.status = "todo";
      t.started_at = null;
      t.session_id = null;
      t.current_stage = null;
      t.plan_progress = null;
      t.queued_at = null;
      t.queue_position = null;
      t.updated_at = nowIso();
      mockTaskEvent(t);
      mockQueueEvent();
      return { stopped: true };
    },
    todoComplete: async (id) => {
      const t = mockTasks.find((x) => x.id === id);
      if (!t) return { completed: false };
      t.status = "done";
      t.finished_at = nowIso();
      t.current_stage = null;
      t.plan_progress = null;
      t.queue_position = null;
      t.queued_at = null;
      t.updated_at = nowIso();
      mockTaskEvent(t);
      mockQueueEvent();
      const next = mockNextCandidate();
      let auto = null;
      if (next) {
        const r = mockStartTaskMock(next.id) as { started?: boolean; session_id?: string };
        if (r.started) auto = { task_id: next.id, session_id: r.session_id };
      }
      return { completed: true, auto_started: auto };
    },
    todoQueueList: async () =>
      mockTasks.filter((t) => t.status === "todo" && t.queue_position != null).sort((a, b) => (a.queue_position ?? 0) - (b.queue_position ?? 0)),
    todoReorderQueue: async (ids) => {
      ids.forEach((id, i) => {
        const t = mockTasks.find((x) => x.id === id && x.status === "todo");
        if (t) t.queue_position = i + 1;
      });
      mockQueueEvent();
    },
    todoStartNext: async () => {
      const next = mockNextCandidate();
      if (!next) return { queued: false, error: "нет задач для запуска" };
      return { task_id: next.id, result: mockStartTaskMock(next.id) };
    },
    todoRemoveFromQueue: async (id) => {
      const t = mockTasks.find((x) => x.id === id && x.status === "todo");
      if (!t || t.queue_position == null) return false;
      t.queue_position = null;
      t.queued_at = null;
      mockQueueEvent();
      return true;
    },
    todoPin: async (id, pinned) => {
      const t = mockTasks.find((x) => x.id === id && x.status === "todo");
      if (!t) return null;
      t.pinned = pinned;
      t.pinned_at = pinned ? nowIso() : null;
      t.updated_at = nowIso();
      mockTaskEvent(t);
      return t;
    },
    taskTypesList: async () => [...mockTypes],
    taskTypesUpsert: async (name) => {
      const exist = mockTypes.find((x) => x.name === name);
      if (exist) return exist;
      const t = { id: mockTypes.length + 1, name, created_at: nowIso() };
      mockTypes.push(t);
      return t;
    },
    taskTypesDelete: async (id) => {
      const i = mockTypes.findIndex((x) => x.id === id);
      if (i < 0) return false;
      mockTypes.splice(i, 1);
      mockTasks.forEach((t) => {
        if (t.task_type_id === id) {
          t.task_type_id = null;
          t.task_type_name = null;
        }
      });
      return true;
    },
    notesList: async (query) => {
      await sleep(30);
      const q = query?.trim().toLowerCase();
      const list = q
        ? mockNotes.filter((n) => n.title.toLowerCase().includes(q) || n.content.toLowerCase().includes(q) || n.tags.some((t) => t.toLowerCase().includes(q)))
        : [...mockNotes];
      return list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    },
    notesCreate: async (title, content, tags) => {
      const n: Note = { id: `mock-note-${Date.now()}`, title, content, tags: tags ?? [], created_at: nowIso(), updated_at: nowIso() };
      mockNotes.push(n);
      return n;
    },
    notesUpdate: async (id, patch) => {
      const n = mockNotes.find((x) => x.id === id);
      if (!n) return null;
      if (patch.title !== undefined) n.title = patch.title;
      if (patch.content !== undefined) n.content = patch.content;
      if (patch.tags !== undefined) n.tags = patch.tags;
      n.updated_at = nowIso();
      return n;
    },
    notesDelete: async (id) => {
      const i = mockNotes.findIndex((x) => x.id === id);
      if (i < 0) return false;
      mockNotes.splice(i, 1);
      return true;
    },
    planGet: async (sessionId) => {
      const steps = mockPlans.get(sessionId);
      return steps ? { plan: { id: 1, title: "План задачи", steps } } : { plan: null };
    },
    subagentsList: async () => {
      await sleep(20);
      return [...mockSubagents].sort((a, b) => b.created_at.localeCompare(a.created_at));
    },
    subagentsChat: async (_workspaceId, id, tail) => {
      await sleep(20);
      const lines = mockSubagentChats.get(id) ?? [];
      if (tail && lines.length > tail) return { id, lines: lines.slice(lines.length - tail) };
      return { id, lines: [...lines] };
    },
    subagentsStop: async (_workspaceId, id) => {
      await sleep(20);
      const s = mockSubagents.find((x) => x.id === id);
      if (!s || s.status !== "running") return false;
      s.status = "stopped";
      s.finished_at = new Date().toISOString();
      emit({ type: "subagent", event: "stopped", id: s.id, info: { ...s } });
      return true;
    },
    subagentsOpen: async (_workspaceId, id) => {
      await sleep(20);
      const info = mockSubagents.find((x) => x.id === id);
      if (!info) throw new Error(`суб-агент «${id}» не найден`);
      const blocks: TimelineBlock[] = (mockSubagentChats.get(id) ?? []).map((l) => {
        if (l.kind === "user") return { kind: "user", text: l.text };
        if (l.kind === "assistant") return { kind: "answer", text: l.text };
        return { kind: "notice", text: l.text };
      });
      return { info: { ...info }, blocks };
    },
    subagentsSend: async (_workspaceId, id, text) => {
      await sleep(20);
      const s = mockSubagents.find((x) => x.id === id);
      if (!s) throw new Error(`суб-агент «${id}» не найден`);
      const lines = mockSubagentChats.get(id) ?? [];
      lines.push({ kind: "user", text: `[Сообщение от пользователя] ${text}` });
      mockSubagentChats.set(id, lines);
      if (s.status === "running") return false;
      s.status = "running";
      s.finished_at = null;
      emit({ type: "subagent", event: "updated", id: s.id, info: { ...s } });
      return true;
    },
    readAttachment: async () => null,
    revealInExplorer: async () => true,
    bgList: async () => [...mockBgJobs].sort((a, b) => b.started_at.localeCompare(a.started_at)),
    bgOutput: async (id, tailLines) => {
      await sleep(20);
      const j = mockBgJobs.find((x) => x.id === id);
      if (!j) throw new Error(`фоновая задача «${id}» не найдена`);
      let lines = (mockBgLogs.get(id) ?? "").split("\n");
      const head = `[задача ${j.id}] ${j.status} | pid: ${j.pid ?? "—"} | запущена: ${j.started_at}`;
      if (tailLines && lines.length > tailLines) {
        lines = [`(показаны последние ${tailLines} строк из ${lines.length})`, ...lines.slice(lines.length - tailLines)];
      }
      return `${head}\n${lines.join("\n")}`;
    },
    bgStop: async (id) => {
      await sleep(20);
      const j = mockBgJobs.find((x) => x.id === id);
      if (!j || j.status !== "running") return false;
      j.status = "stopped";
      j.finished_at = new Date().toISOString();
      return true;
    },
    secretaryList: async () => [...mockSecretaryMsgs],
    secretarySend: async (text, attachments) => {
      // формат как у реального бэкенда: вложения — строками «[вложение: имя]»;
      // событие message даёт другим окнам обновить журнал, не дожидаясь ответа
      const attLines = (attachments ?? []).map((a) => `[вложение: ${a.name}]`).join("\n");
      const content = attLines ? (text.trim() ? `${text.trim()}\n${attLines}` : attLines) : text;
      mockSecretaryMsgs.push({ id: mockSecretarySeq++, role: "user", content, created_at: nowIso() });
      emitNamedMock("secretary://event", { type: "message", scope: "desktop", role: "user", text: content });
      const doing = mockTasks.filter((t) => t.status === "doing").length;
      const answer = `Принято. Задач в работе: ${doing}, в очереди: ${mockTasks.filter((t) => t.status === "todo" && t.queue_position != null).length}, заметок: ${mockNotes.length}. (мок-ассистент)`;
      mockSecStopped = false;
      await sleep(120);
      for (const part of answer.match(/.{1,24}/g) ?? []) {
        if (mockSecStopped) break;
        emitNamedMock("secretary://event", { type: "delta", text: part });
        await sleep(24);
      }
      if (!mockSecStopped) {
        mockSecretaryMsgs.push({ id: mockSecretarySeq++, role: "assistant", content: answer, created_at: nowIso() });
      }
      emitNamedMock("secretary://event", { type: "done", error: null });
    },
    secretaryStop: async () => {
      mockSecStopped = true;
      return true;
    },
    secretaryClear: async () => {
      const n = mockSecretaryMsgs.length;
      mockSecretaryMsgs = [];
      return n;
    },
    ttsSpeak: async () => null,
    ttsSetMuted: async (muted) => {
      mockCfg.tts_muted = muted;
      return muted;
    },
    // мок «сервера» VoiceStudio: движки/голоса для отладки UI без реального TTS
    ttsFetchModels: async () => ["tts-1", "kokoro", "edge-tts"],
    ttsFetchVoices: async () => ({
      active: "kokoro",
      engines: [
        { id: "kokoro", display_name: "Kokoro", available: true, preset_voices: ["M1", "M2", "F1", "F3"] },
        { id: "edge-tts", display_name: "Edge TTS", available: false, preset_voices: [] },
      ],
      voices: [
        { id: "alloy", name: "alloy", type: "openai_alias", language: null },
        { id: "nova", name: "nova", type: "openai_alias", language: null },
        { id: "profile-work", name: "Рабочий", type: "profile", language: "ru" },
      ],
    }),
    appCfgGet: async () => ({ ...mockCfg }),
    appCfgSet: async (cfg) => {
      mockCfg = cfg;
      return cfg;
    },
    secretaryToolsDefault: async () => [...MOCK_SEC_TOOLS_DEFAULT],
    toolCatalog: async () => MOCK_TOOL_CATALOG.map((t) => ({ ...t })),
    win: {
      minimize: async () => {},
      toggleMaximize: async () => {},
      hideToTray: async () => {},
    },
    floatOpen: async () => {},
    floatClose: async () => {},
    floatState: async () => false,
    floatSetMode: async () => {},
    phoneStatus: async () => ({
      running: true,
      lan_port: 8787,
      fingerprint: MOCK_PHONE_FP,
      addresses: ["192.168.1.34"],
      devices: mockPhones.length,
    }),
    phoneOffer: async () => {
      const code = String(Math.floor(Math.random() * 1_000_000)).padStart(6, "0");
      return {
        code,
        expires_at: Date.now() + 120_000,
        ttl_s: 120,
        fingerprint: MOCK_PHONE_FP,
        port: 8787,
        addresses: ["192.168.1.34"],
        qr: [`moh://pair?v=1&h=192.168.1.34&p=8787&c=${code}&fp=${MOCK_PHONE_FP}`],
        // мок QR: серая плашка с кодом — настоящей графики в браузере-моке нет
        qr_svg: [
          `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240"><rect width="240" height="240" fill="#e8e8f0"/><text x="120" y="110" text-anchor="middle" font-family="monospace" font-size="20">мок QR</text><text x="120" y="140" text-anchor="middle" font-family="monospace" font-size="18">${code}</text></svg>`,
        ],
      };
    },
    phoneDevices: async () => [...mockPhones],
    phoneRevoke: async (deviceId) => {
      const i = mockPhones.findIndex((d) => d.id === deviceId);
      if (i < 0) return false;
      mockPhones.splice(i, 1);
      return true;
    },
    phoneRevokeOffer: async () => true,
    phoneRegenerateCert: async () => {
      mockPhones = [];
      return MOCK_PHONE_FP;
    },
  };
}

export async function makeBackend(): Promise<Backend> {
  return isTauri() ? tauriBridge() : mockBackend();
}
