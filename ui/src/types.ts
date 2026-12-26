// Shapes mirrored from the Rust core (src-tauri commands + moh://event payloads).

export interface Workspace {
  id: string;
  name: string;
  path: string;
  /** глиф карточки проекта, по умолчанию ⧉ */
  icon?: string;
  added_at: string;
}

// ── Задача 41226: глобальный Todo / Заметки / секретарь / план ──────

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
  /** «вне очереди»: перетащена в верх списка — запускается первой */
  pinned?: boolean;
  /** время последнего перетаскивания в верх */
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

export interface TaskPatch {
  title?: string;
  description?: string | null;
  prompt?: string | null;
  workspace_path?: string | null;
  task_type?: string;
  model_id?: string | null;
  priority?: string;
  status?: TaskStatus;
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

export interface SecretaryMessage {
  id: number;
  role: string;
  content: string;
  created_at: string;
}

export interface AppCfg {
  max_concurrent_tasks: number;
  tts_enabled: boolean;
  tts_muted: boolean;
  stt_auto_stop_ms: number;
  tts_base_url: string;
  tts_model: string | null;
  tts_voice: string | null;
  /** модель секретаря (id из любого провайдера); null — модель по умолчанию */
  secretary_model: string | null;
  /** как секретарь обрабатывает голос: auto | insert | tool | off */
  secretary_stt_mode: string;
  /** после остановки записи сразу отправлять запись без кнопки «отправить» */
  secretary_auto_send_voice?: boolean;
  /** инструменты секретаря; null — дефолтный набор (backend.secretaryToolsDefault) */
  secretary_tools?: string[] | null;
  /** автовыполнение todo-списка: после завершения следующая запускается
   *  из всего списка (вне очереди → приоритет → время создания) */
  auto_run_tasks?: boolean;
  /** флоат-ассистент: true — окно создаётся при старте (правый край:
   *  панель ↔ полоска ↔ иконка-уведомление); false — не создавать */
  float_enabled?: boolean;
  /** настройки суб-агентов (вкладка «Суб-агенты»): лимит одновременных,
   *  уровень рассуждений, своя модель */
  subagents?: SubagentCfg;
}

/** Настройки суб-агентов из config.json (вкладка «Суб-агенты»). */
export interface SubagentCfg {
  /** максимум одновременно исполняющихся суб-агентов (0 — спавн запрещён) */
  max_concurrent: number;
  /** уровень рассуждений: null — как у основной модели */
  reasoning_effort: string | null;
  /** своя модель для суб-агентов; null — та же, что в чате */
  model: { provider_id: string; model_id: string } | null;
}

/** Запись каталога инструментов ядра: имя + описание из схемы. */
export interface ToolEntry {
  name: string;
  description: string;
}

/** Движок TTS с сервера (GET {base}/engines/tts → backends[]). */
export interface TtsEngine {
  id: string;
  display_name?: string | null;
  available?: boolean;
  /** пресеты голосов движка (M1…F5 и т.п.) */
  preset_voices?: string[];
}

/** Голос TTS с сервера (GET {base}/v1/audio/voices → voices[]). */
export interface TtsVoiceInfo {
  id?: string | null;
  voice_id?: string | null;
  name?: string | null;
  /** openai_alias | profile */
  type?: string | null;
  language?: string | null;
}

/** Ответ тоста «движки+голоса с сервера» (команда tts_fetch_voices). */
export interface TtsVoicesResp {
  active: string | null;
  engines: TtsEngine[];
  voices: TtsVoiceInfo[];
}

export type PlanStepStatus = "pending" | "doing" | "done" | "skipped";

export interface PlanStep {
  position: number;
  title: string;
  status: PlanStepStatus;
  note?: string | null;
  started_at?: string | null;
  finished_at?: string | null;
}

export interface PlanSummary {
  doing: number;
  pending: number;
  done: number;
}

/** проект в архиве: сессии лежат в `<archive_dir>/moh/sessions` */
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
  /** профиль заморожен при создании сессии */
  profile?: string | null;
  /** провайдер, привязанный к сессии (пусто = глобально активный) */
  provider?: string | null;
  /** модель, привязанная к сессии (пусто = глобально активная) */
  model?: string | null;
  /** командная работа (суб-агенты) включена для этого чата */
  subagents?: boolean;
  /** режим подтверждений чата: только чтение / запись в папку проекта / фулл */
  approval_mode?: "read" | "project" | "full";
}

/** Профиль агента: свой системный промпт + разрешённые инструменты. */
export interface Profile {
  id: string;
  name: string;
  description: string;
  /** null — базовый промпт ядра */
  prompt: string | null;
  /** пустой массив — все инструменты */
  tools: string[];
  /** MCP-серверы, включённые в этот профиль; пусто — MCP не занимает контекст */
  mcp?: string[];
  builtin: boolean;
}

/** Инструмент MCP-сервера: имя, описание и JSON-схема параметров. */
export interface McpTool {
  server: string;
  name: string;
  description: string;
  schema: unknown;
}

/** MCP-сервер: команда запуска + инструменты последнего tools/list. */
export interface McpServer {
  id: string;
  name: string;
  command: string;
  args: string[];
  env: string[];
  tools: McpTool[];
}

export interface ReasoningLevel {
  /** уровень в UI: off / low / medium / high */
  level: string;
  /** значение, которое уходит в API */
  api_value: string;
}

export interface ModelInfo {
  id: string;
  /** имя для показа; пусто = сам id */
  display?: string | null;
  context: number | null;
  /** лимит генерации (max_tokens) */
  max_output?: number | null;
  images: boolean | null;
  /** модель принимает аудио (input_audio) — галка в настройках модели */
  audio?: boolean | null;
  /** есть ли у модели уровни раздумий */
  reasoning_enabled?: boolean;
  reasoning_levels?: ReasoningLevel[];
  /** выбранный уровень раздумий этой модели: имя уровня, "off" или null — «авто» */
  reasoning_selected?: string | null;
  /** сервер в этот раз её не вернул (остановлена) — в списке она остаётся */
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
  /** openai | anthropic | gemini */
  protocol?: string;
  /** "custom" — добавлен пользователем */
  kind?: string | null;
  /** false — провайдер выключен: не висит в пикере моделей, не берётся по умолчанию */
  enabled?: boolean;
}

export interface TreeItem {
  /** относительный путь от корня проекта */
  path: string;
  kind: "dir" | "file";
}

export interface DocFile {
  name: string;
  /** начало файла, не весь текст */
  preview: string;
}

/** что ядро нашло о проекте для панели «проект открыт, чат не выбран» */
export interface ProjectInfo {
  path: string;
  readme: string | null;
  readme_name: string;
  stack: string[];
  tree: TreeItem[];
  run: string[];
  /** скриншоты проекта: temp/<имя>.png */
  screenshots: string[];
  docs: DocFile[];
  has_any: boolean;
}

export interface UiPrefs {
  /** альфа серой вуали окна под acrylic (0..1) */
  veil: number;
  /** альфа чёрных панелей (0..1) */
  panel: number;
  /** базовый цвет окна */
  bg: string;
}

/** слот панели в CSS px: куда приставить child webview */
export interface SlotRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** файл проекта для обзора в правой панели */export interface FileEntry {
  rel: string;
  size: number;
  /** dir | text | image | other */
  kind: string;
}

/** прочитанный текстовый файл (тронулся по количеству символов) */
export interface FileText {
  rel: string;
  text: string;
  truncated: boolean;
  kind: string;
}

export interface SttSettings {
  enabled: boolean;
  base_url: string;
  timeout_s: number;
  /** off — не трогать аудио; tool — агент зовёт transcribe; insert — текст в композер */
  mode: string;
  language: string;
  /** e2e — с пунктуацией и заглавными; raw — без них */
  text_mode: string;
  /** после остановки записи сразу отправлять запись без кнопки «отправить» */
  auto_send?: boolean;
}

/** что ответил /health: движок и фактический исполнительный провайдер */
export interface SttStatus {
  ok: boolean;
  engine: string;
  provider: string;
  model: string;
  loaded: boolean;
  error?: string;
}

export interface SttTranscript {
  text: string;
  ms: number;
  device: string;
  engine: string;
  segments: { start: number; end: number; text: string }[];
}

/** настройки «Поиск в сети»: keyless-движки с приоритетом и лимитами */
export interface WebSettings {
  enabled: boolean;
  /** порядок приоритета движков: duckduckgo, bing, mojeek, searxng */
  engines: string[];
  /** URL инстанса SearXNG (нужен движку searxng) */
  searxng_url: string;
  timeout_s: number;
  max_results: number;
  fetch_max_chars: number;
  /** домены, которые web_fetch отвергает и которые вычёркиваются из выдачи */
  blocked_domains: string[];
  /** разрешить локальные/приватные адреса в web_fetch */
  allow_private: boolean;
}

/** настройки «Карточки» (GenUI): что модель может рисовать в ответах.
 *  Конвенция Moh: всё есть, всё отключается и настраивается. */
export interface GenUISettings {
  /** главный выключатель: выкл — fence'ы показываются как обычный код */
  cards: boolean;
  /** chart и plot */
  charts: boolean;
  /** image, image-group, audio, video */
  media: boolean;
  /** button, input, select, radio, checkbox, switch, slider, textarea, submit, quiz */
  interactive: boolean;
  /** отправка onAction-событий агенту как сообщения [genui-action] */
  actions: boolean;
  /** mermaid-диаграммы (ленивая зависимость) */
  mermaid: boolean;
  /** 3D-сцены на three.js (ленивая зависимость) */
  scene3d: boolean;
}

export interface GuiSettings {
  providers: Provider[];
  active_provider: string;
  selected_model: string | null;
  context_budget_tokens: number;
  /** автосжатие старой части разговора перед ходом */
  auto_compact: boolean;
  /** процент бюджета контекста, при котором начинается автосжатие */
  compact_trigger_percent: number;
  max_tool_rounds: number;
  /** сколько повторов одного и того же вызова — цикл: ядро предупреждает и останавливает ход */
  loop_repeats: number;
  show_reasoning: boolean;
  pretty: boolean;
  reasoning_mode: string | null;
  /** формат ключа reasoning на проводе: авто | string | object | none */
  reasoning_format?: string | null;
  /** HTTP/2 вместо HTTP/1.1 (выключено по умолчанию — запросы прибиты к 1.1) */
  http2?: boolean;
  /** пул keep-alive, сек: None — дефолт (90), 0 — соединения не переиспользовать */
  http_pool_idle_secs?: number | null;
  /** папка для проектов по умолчанию: задача без проекта при запуске получает проект здесь */
  projects_dir: string | null;
  fake: boolean;
  /** STT-движок: url сервера, режим поведения с аудио */
  stt: SttSettings;
  /** поиск в сети: движки, лимиты, блок-лист */
  web: WebSettings;
  /** карточки GenUI в ответах */
  genui: GenUISettings;
  ui: UiPrefs;
  /** профиль по умолчанию для новых чатов */
  profile_id: string;
  /** язык ответов модели: null/«user» — на языке, на котором к ассистенту
   *  обращаются; «program» — на языке программы (русском). Идёт в системный промпт. */
  language?: string | null;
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
  /** prompt-токены из кеша сервера (0, если не сообщает) */
  cached_tokens?: number;
  tool_calls: number;
  tool_errors: number;
  provider_tok_per_sec: number;
  provider_prompt_tok_per_sec: number;
  /** finish_reason последнего раунда: stop / length / tool_calls … */
  finish?: string;
  /** prompt-токены последнего раунда = сколько контекста реально ушло модели */
  context_tokens?: number;
  /** в этом ходе ядро свернуло старую часть разговора в конспект */
  compacted?: boolean;
  /** ход оборвался на лимите раундов: итог писался без инструментов */
  capped?: boolean;
  /** ход остановила защита от цикла: один и тот же вызов подряд */
  looped?: boolean;
  /** номер хода в сессии */
  turn_id?: number;
  /** метрики написаны посреди хода (живая панель), ход ещё не закрыт */
  partial?: boolean;
  /** скилов загружено в этот ход (тело SKILL.md в контексте) */
  skills_loaded?: number;
  /** сколько токенов занимают тела загруженных скилов */
  skills_tokens?: number;
}

/** Скилл-менеджер: запись из `skills_list` (глобальные + скилы активного проекта). */
export interface SkillEntry {
  name: string;
  description: string;
  requiresTools: string[];
  requiresMcp: string[];
  /** `global` или имя проекта (слаг папки `.moh/projects/<slug>`) */
  scope: "global" | string;
  /** человекочитаемая область: «глобальный» / «проект «X»» */
  scopeLabel: string;
  /** глобальные — доверенные; проектные — нет (метка в UI) */
  trusted: boolean;
  /** проектный скил с тем же именем перекрывает этот глобальный */
  superseded: boolean;
  /** путь к SKILL.md на диске */
  path: string;
  /** ошибка разбора/валидации: в менеджере виден, агенту не виден */
  error?: string;
}

/** Замечание валидатора SKILL.md (поле + сообщение). */
export interface ValidationIssue {
  field: string;
  message: string;
}

/** Результат `@`-автодополнения: запись из `files_search` (индекс в Rust). */
export interface FileHit {
  /** относительный путь от корня workspace, через `/` на всех платформах */
  path: string;
  /** оценка совпадения (пустой запрос — 0); больше = лучше */
  score: number;
  /** каталог */
  is_dir: boolean;
}

/** Что занимает контекст (оценка ядра, ~3 символа на токен). */
export interface ContextReport {
  system: number;
  tools: number;
  messages: number;
  history_total: number;
  summary: number;
  covered: number;
  /** сколько сообщений вошло в конспект */
  count: number;
  compacted: boolean;
  budget: number;
  /** откуда бюджет: окно модели (`model`) или настройка (`settings`) */
  budgetSource?: "model" | "settings";
  model: string;
  messages_total: number;
}

/** Метрики сессии: всё, что показывает нижняя панель. */
export interface SessionMetrics {
  turns: number;
  steps: number;
  promptTokens: number;
  completionTokens: number;
  cachedTokens: number;
  /** время модели и инструментов за сессию */
  llmMs: number;
  toolsMs: number;
  /** бюджет контекста: окно модели или настройка, если модель его не сообщает */
  contextBudget: number;
  /** откуда взят бюджет: `model` — окно активной модели, `settings` — запасное значение */
  budgetSource?: "model" | "settings";
  /** есть ли записанные метрики ходов (в старых сессиях их нет) */
  hasStats: boolean;
  /** токены посчитаны по тексту истории (старые сессии без метрик) */
  estimated?: boolean;
  /** сколько контекста было в последнем запросе (0, если сервер не сообщил) */
  contextTokens: number;
  /** метрики последнего хода — строка под ответом */
  lastTurn: TurnStats | null;
}

export type MohEvent =
  | { type: "round"; round: number; max?: number; last?: boolean; sid?: string }
  | { type: "reasoning"; text: string; sid?: string }
  | { type: "reasoning_end"; chars: number; ms: number; sid?: string }
  | { type: "delta"; text: string; sid?: string }
  | { type: "tool_start"; name: string; arguments: string; sid?: string }
  | { type: "tool_end"; name: string; ok: boolean; ms: number; output: string; sid?: string }
  | { type: "notice"; text: string; sid?: string }
  /** вопрос (или несколько сразу) от инструмента `ask_user`: id вызова и вопросы,
   * по которым приходит ответ; «свой вариант» добавляет интерфейс */
  | { type: "question"; id: string; items: QuestionItem[]; sid?: string }
  /** вопрос закрыт (ответ пришёл из другого клиента): карточка гаснет везде */
  | { type: "question_answered"; qid: string; answer: string; sid?: string }
  /** подтверждение policy-движка (этап 6): ТОЧНЫЕ аргументы вызова инструмента,
   *  которые ждут решения пользователя; id запроса — для answer_approval */
  | {
      type: "approval";
      id: string;
      tool: string;
      args: Record<string, unknown>;
      reason: string;
      ws?: string;
      sid?: string;
    }
  /** подтверждение решено (решение пришло из другого клиента): карточка гаснет везде */
  | { type: "approval_answered"; aid: string; approved: boolean; sid?: string }
  | { type: "compact_start"; messages: number; sid?: string }
  | { type: "compact_end"; messages: number; freed_tokens: number; summary_tokens: number; ms: number; sid?: string }
  /** раунд закрыт: метрики хода на этот момент — панель обновляется сразу */
  | { type: "round_end"; round: number; stats: TurnStats; sid?: string }
  | { type: "turn_end"; stats: TurnStats; sid?: string }
  /** медиа, прикреплённое агентом через attach_file в этом ходу: привязывается
   *  к последнему ответу — живой аналог мета-строки сессии при replay */
  | { type: "agent_media"; media: Attachment[]; sid?: string }
  /** папки скилов изменились на диске: реестр пересканирован, UI можно обновить */
  | { type: "skills_changed"; sid?: string }
  /** событие реестра суб-агентов: spawn/status/chat/send/wait/stop из цикла главной модели */
  | {
      type: "subagent";
      event: "spawned" | "updated" | "done" | "failed" | "stopped";
      id: string;
      info: Subagent;
      ws?: string;
      sid?: string;
    }
  | { type: "done"; error: string | null; sid?: string };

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
  /** id сессии главной модели, запустившей суб-агента (дерево в сайдбаре);
   *  у старых записей реестра — null */
  parent_session: string | null;
}

/** Строка чата суб-агента для панели: kind — реплика/инструмент/заголовок среза. */
export interface SubagentLine {
  kind: "user" | "assistant" | "tool" | "toolcall" | "head";
  text: string;
  name?: string;
  ok?: boolean;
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
  /** происхождение задачи (этап 10): чат/сессия и номер GUI-задачи (tasks.session_id) */
  source: { session_id: string | null; task_id: number | null };
}

export interface ToolCallView {
  kind: "tool";
  id: number;
  name: string;
  arguments: string;
  ok?: boolean;
  ms?: number;
  output?: string;
}

/** Открытый вопрос сессии: id вызова ask_user + сами вопросы с вариантами. */
export interface PendingAsk {
  id: string;
  items: QuestionItem[];
}

/** Открытое подтверждение сессии: id запроса + инструмент, его ТОЧНЫЕ аргументы
 *  и причина, по которой policy-движок запросил решение. */
export interface PendingApproval {
  id: string;
  tool: string;
  args: Record<string, unknown>;
  reason: string;
}

/** Событие журнала решений (этап 7): запись audit.jsonl.
 *  `event`: policy_decision | approval_request | approval_result |
 *  secret_substitution | exec_start | exec_end | file_write |
 *  mcp_server_added | config_changed. */
export interface AuditEvent {
  event: string;
  ts: number;
  session_id: string;
  actor: string;
  action: string;
  target?: string | null;
  args?: unknown;
  result?: string;
  reason?: string;
  /** длительность в мс (exec_end) */
  ms?: number;
}

/** Один вопрос `ask_user` с вариантами; answered — текст ответа, когда он пришёл. */
export interface QuestionItem {
  id: string;
  question: string;
  options: string[];
  multi: boolean;
  answered?: string;
}

export interface Block {
  kind:
    | "user"
    | "answer"
    | "reasoning"
    | "tool"
    | "notice"
    | "round"
    | "turn"
    | "compact"
    | "question"
    | "approval";
  id: number;
  text?: string;
  meta?: Record<string, unknown>;
}

/** Вложение сообщения: файл с диска или запись голоса. */
export interface Attachment {
  kind: "text" | "image" | "audio";
  name: string;
  mime: string;
  size: number;
  /** base64 без префикса `data:` (image/audio) */
  data?: string | null;
  /** содержимое текстового файла */
  text?: string | null;
  /** абсолютный путь на диске (`@путь` в композере, «открыть в проводнике»);
   *  у файловых вложений из проводника — undefined */
  path?: string | null;
}

/** сообщение в очереди композера: ввод во время хода не теряется,
 *  а ждёт его конца (или принудительной отправки кнопкой ➤) */
export interface QueuedMsg {
  id: string;
  text: string;
  attachments: Attachment[];
  /** сессия, в которую уйдёт сообщение */
  sessionId: string | null;
}

// ── Телефон: вкладка «Телефон» в настройках десктопа ──────────────────

/** Статус мобильного моста (команда phone_status). */
export interface PhoneStatus {
  running: boolean;
  /** порт LAN-слушателя (HTTPS, по умолчанию 8787) */
  lan_port: number;
  /** отпечаток текущего сертификата (SHA-256, hex) */
  fingerprint: string;
  /** IPv4-адреса ПК в LAN: phone_offer выдаёт QR на каждый */
  addresses: string[];
  /** число сопряжённых устройств */
  devices: number;
}

/** Новый код сопряжения (команда phone_offer; тот же JSON, что и /admin/offer). */
export interface PhoneOffer {
  code: string;
  /** момент истечения кода, мс от UNIX-эпохи */
  expires_at: number;
  /** срок жизни кода в секундах (120) */
  ttl_s: number;
  fingerprint: string;
  port: number;
  addresses: string[];
  /** moh://-ссылка на каждый LAN-адрес */
  qr: string[];
  /** SVG QR-кода; qr_svg[i] соответствует addresses[i] */
  qr_svg: string[];
}

/** Сопряжённое устройство из devices.json (команда phone_devices). */
export interface PhoneDevice {
  id: string;
  name: string;
  /** время сопряжения, мс от UNIX-эпохи */
  created_at: number;
  /** время последней активности, мс от UNIX-эпохи */
  last_seen_at: number;
}
