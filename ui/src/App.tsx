import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";
import { isTauri, makeBackend, type Backend } from "./lib/bridge";
import type { BgApi } from "./components/BgJobs";
import { applyUiPrefs } from "./lib/ui";
import type { AppCfg, ArchivedWorkspace, Attachment, Block, ContextReport, FileEntry, GuiSettings, MohEvent, PlanStep, PlanSummary, Profile, ProjectInfo, QueuedMsg, QuestionItem, SessionMeta, SessionMetrics, SkillEntry, SttStatus, Subagent, Task, TurnStats, Workspace } from "./types";
import { sttDot, sttTitle } from "./lib/stt";
import { answerRate, answerTokens, fmtTok } from "./lib/format";
import { contextBudget, contextSource } from "./lib/context";
import { activeModel } from "./lib/attachments";
import ProjectDialog from "./components/ProjectDialog";
import ProjectPanel from "./components/ProjectPanel";
import ProjectsGrid from "./components/ProjectsGrid";
import Dashboard from "./components/Dashboard";
import ConfirmModal from "./components/ConfirmModal";
import Sidebar from "./components/Sidebar";
import Chat from "./components/Chat";
import Inspector from "./components/Inspector";
import Settings, { type SettingsTab } from "./components/Settings";
import TodoPanel from "./components/TodoPanel";
import NotesPanel from "./components/NotesPanel";
import SecretaryPanel from "./components/SecretaryPanel";
import SubAgentsPanel from "./components/SubAgents";
import SubAgentChat from "./components/SubAgentChat";
import SkillsPanel from "./components/SkillsPanel";
import McpSkillsPanel from "./components/McpSkillsPanel";
import Toasts from "./components/Toasts";
import PetOverlay from "./components/PetOverlay";
import { flashPetError, getPetState, setPetState } from "./lib/pet";

let nextId = 1;
const nid = () => nextId++;

/** человекочитаемая фаза хода для индикаторов «что делает модель» (карточки задач, runbar) */
function phaseOf(e: MohEvent): string | null {
  switch (e.type) {
    case "round":
      return `раунд ${e.round}${e.max ? `/${e.max}` : ""}`;
    case "reasoning":
      return "думает";
    case "delta":
      return "пишет ответ";
    case "tool_start":
      return `инструмент: ${e.name}`;
    case "tool_end":
      return `инструмент «${e.name}» готов`;
    case "question":
      return "ждёт ответа";
    case "approval":
      return "ждёт подтверждения";
    case "compact_start":
      return "сжимает контекст";
    default:
      return null;
  }
}
const demoWanted = new URLSearchParams(window.location.search).get("demo") === "1";

/** пределы ручек: правая панель раскрывается широко (там статистика, инструменты, файлы) */
const SID = { min: 220, max: 520, dflt: 268 };
const INSP = { min: 240, max: 1600, dflt: 320 };

/** ширина колонки из localStorage (иначе дефолт, в пределах min/max) */
function savedWidth(key: string, dflt: number, min: number, max: number): number {
  try {
    const raw = Number(localStorage.getItem(key));
    return Number.isFinite(raw) && raw >= min && raw <= max ? raw : dflt;
  } catch {
    return dflt;
  }
}

/** тянуть колонку: dir=1 для левой (растёт вправо), dir=-1 для правой */
function resizeColumn(
  e: ReactPointerEvent,
  current: number,
  min: number,
  max: number,
  dir: 1 | -1,
  apply: (px: number) => void,
  key: string,
) {
  e.preventDefault();
  document.documentElement.classList.add("resizing");
  const startX = e.clientX;
  const next = (x: number) => Math.round(Math.min(max, Math.max(min, current + dir * (x - startX))));
  const move = (ev: PointerEvent) => apply(next(ev.clientX));
  const up = (ev: PointerEvent) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    document.documentElement.classList.remove("resizing");
    try {
      localStorage.setItem(key, String(next(ev.clientX)));
    } catch {
      /* приватный режим / тест-среда: просто не запоминаем */
    }
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

/** сводка сессии до начала хода: живой ход прибавляется к ней, а не заменяет её */
function emptyMetrics(budget: number): SessionMetrics {
  return {
    turns: 0,
    steps: 0,
    promptTokens: 0,
    completionTokens: 0,
    cachedTokens: 0,
    llmMs: 0,
    toolsMs: 0,
    contextBudget: budget,
    hasStats: false,
    contextTokens: 0,
    lastTurn: null,
  };
}

/** строка метрик хода из TurnStats (живая — пока ход не закрыт) */
function turnMeta(s: TurnStats) {
  return {
    total_ms: s.total_ms,
    ttft_ms: s.ttft_ms,
    tok_per_sec: s.provider_tok_per_sec > 0 ? s.provider_tok_per_sec : answerRate(s),
    answer_tokens: answerTokens(s),
    completion_tokens: s.completion_tokens,
    prompt_tokens: s.prompt_tokens,
    cached_tokens: s.cached_tokens ?? 0,
    context_tokens: s.context_tokens ?? 0,
    finish: s.finish ?? "",
    rounds: s.rounds,
    steps: s.tool_calls,
    compacted: Boolean(s.compacted),
    capped: Boolean(s.capped),
    partial: Boolean(s.partial),
    turn_id: s.turn_id ?? 0,
    skills_loaded: s.skills_loaded ?? 0,
    skills_tokens: s.skills_tokens ?? 0,
  };
}

/** обновить строку этого же хода, а не добавлять новую на каждый раунд */
function upsertTurnBlock(b: Block[], s: TurnStats): Block[] {
  const meta = turnMeta(s);
  const tid = s.turn_id ?? 0;
  const idx = [...b].reverse().findIndex((x) => x.kind === "turn" && (x.meta?.turn_id ?? 0) === tid);
  if (idx < 0) return [...b, { kind: "turn", id: nid(), meta }];
  const i = b.length - 1 - idx;
  const copy = [...b];
  copy[i] = { ...copy[i], meta };
  return copy;
}

export default function App() {
  const [backend, setBackend] = useState<Backend | null>(null);
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [wsId, setWsId] = useState<string | null>(null);
  const [sessions, setSessions] = useState<SessionMeta[]>([]);
  const [sessionId, setSessionId] = useState<string | null>(null);
  /** суб-агенты активного проекта: дерево в сайдбаре, полоска в чате, чат суб-агента */
  const [subagents, setSubagents] = useState<Subagent[]>([]);
  /** открытый чат суб-агента: id заменяет чат; null — обычный чат */
  const [subChatId, setSubChatId] = useState<string | null>(null);
  /** черновик: кнопка «создать сессию» ничего не создаёт — сессия появится только при первом сообщении */
  const [draft, setDraft] = useState(false);
  /** командная работа в черновике: при первом сообщении флаг уедет в новую сессию */
  const [draftTeam, setDraftTeam] = useState(false);
  /** режим подтверждений черновика «Новый чат» (сессии ещё нет) */
  const [draftMode, setDraftMode] = useState<"read" | "project" | "full">("project");
  const [blocks, setBlocks] = useState<Block[]>([]);
  const [running, setRunning] = useState(false);
  const [stats, setStats] = useState<TurnStats | null>(null);
  /** скилы для автодополнения `/` в композере (менеджер грузит свой список сам) */
  const [skills, setSkills] = useState<SkillEntry[]>([]);
  const [skillsOpen, setSkillsOpen] = useState(false);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => {
    void refreshSkills();
  }, [backend, wsId]);
  /** сводка по сессии для нижней панели метрик */
  const [metrics, setMetrics] = useState<SessionMetrics | null>(null);
  /** структура контекста (системный промпт / тулы / история / конспект) от ядра */
  const [ctxReport, setCtxReport] = useState<ContextReport | null>(null);
  /** панель проекта: инфо о папке, когда сессия ещё не открыта */
  const [projInfo, setProjInfo] = useState<ProjectInfo | null>(null);
  const [projLoading, setProjLoading] = useState(false);
  const [buildingDocs, setBuildingDocs] = useState(false);
  const [settings, setSettings] = useState<GuiSettings | null>(null);
  /** data/config.json: секретарь (модель) + TTS-подключение */
  const [appCfg, setAppCfg] = useState<AppCfg | null>(null);
  const [sttStatus, setSttStatus] = useState<SttStatus | null>(null);
  const [files, setFiles] = useState<FileEntry[] | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  /** профиль для ещё не начатых чатов (после первого сообщения берётся из сессии) */
  const [profileId, setProfileId] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  /** вкладка, с которой откроются настройки; undefined — обычные «Провайдеры» */
  const [settingsTab, setSettingsTab] = useState<SettingsTab | undefined>(undefined);
  const [showProject, setShowProject] = useState(false);
  // мокап: правая колонка-инспектор открыта по умолчанию
  /** правая панель при запуске закрыта: открывается кнопкой в шапке чата */
  const [panelOpen, setPanelOpen] = useState(false);
  /** превью текстового вложения: Inspector открывает свою вкладку «Вложение» */
  const [attPreview, setAttPreview] = useState<Attachment | null>(null);
  /** ширины колонок, тянутся мышью и запоминаются в localStorage */
  const [sidebarW, setSidebarW] = useState(() => savedWidth("moh.sidebar", SID.dflt, SID.min, SID.max));
  const [inspW, setInspW] = useState(() => savedWidth("moh.inspector", INSP.dflt, INSP.min, INSP.max));
  /** ширина окна: правая панель подгоняется под неё, чтобы чат не сдавливался */
  const [viewportW, setViewportW] = useState(() => window.innerWidth);

  useEffect(() => {
    const onResize = () => setViewportW(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  const [error, setError] = useState<string | null>(null);
  /** проекты в архиве (сессии переехали в <root>/archive/…) */
  const [archives, setArchives] = useState<ArchivedWorkspace[]>([]);
  /** архив отдельных сессий текущего проекта */
  const [sessArchives, setSessArchives] = useState<SessionMeta[]>([]);
  /** проект, для которого открыто окно подтверждения архивации */
  const [confirmArchive, setConfirmArchive] = useState<Workspace | null>(null);
  /** сессия, которую подтверждают на удаление */
  const [confirmDel, setConfirmDel] = useState<SessionMeta | null>(null);
  // ── задача 41226: глобальные вкладки и план-события ──
  const [globalView, setGlobalView] = useState<"todo" | "notes" | "secretary" | "subagents" | "mcp" | null>(null);
  /** мокап «Главная»: дашборд показывается поверх остальных вкладок */
  const [dash, setDash] = useState(true);
  const [tasks, setTasks] = useState<Task[]>([]);
  /** живая активность по сессиям: sid → фаза хода. Обновляется из moh://event
   *  даже когда пользователь на другом экране — карточки задач показывают,
   *  что именно сейчас делает модель; на `done` запись снимается */
  const [activity, setActivity] = useState<Record<string, { phase: string; at: number }>>({});
  const [, setActivityTick] = useState(0);
  useEffect(() => {
    // раз в 5 секунд перерисовываем, чтобы протухшие индикаторы гаслись сами
    const t = window.setInterval(() => setActivityTick((x) => x + 1), 5000);
    return () => window.clearInterval(t);
  }, []);
  /** ошибка хода задачи Todo — баннер сверху, чтобы не терять её в консоли */
  const [taskError, setTaskError] = useState<{ title: string; error: string } | null>(null);
  /** очередь сообщений чата: ввод во время хода становится в очередь, а не блокировкой */
  const [queue, setQueue] = useState<QueuedMsg[]>([]);
  const queueRef = useRef<QueuedMsg[]>([]);
  queueRef.current = queue;
  /** сообщение для немедленной отправки после конца текущего хода (кнопка ➤ в очереди) */
  const forcePendingRef = useRef<QueuedMsg | null>(null);
  /** свежая ссылка на send: обработчик событий подписан один раз и иначе замкнёт старую */
  const sendRef = useRef<(text: string, attachments?: Attachment[], force?: boolean) => Promise<void>>(async () => {});
  /** план по session_id: приходит событием `plan_updated`, подтягивается planGet при открытии */
  const [planMap, setPlanMap] = useState<Record<string, { steps: PlanStep[]; summary: PlanSummary }>>({});
  const backendRef = useRef<Backend | null>(null);
  backendRef.current = backend;
  const refreshTasks = (b: Backend | null = backendRef.current) => {
    if (!b) return;
    b.todoList().then(setTasks).catch(() => {});
  };

  // live streaming counters for the inspector
  const live = useRef({ startedAt: 0, answerChars: 0, reasoningChars: 0, phase: "" });
  /** история уже подтянута для этой сессии — чтобы не перечитывать диск на каждый чих */
  const loadedRef = useRef<string | null>(null);
  /** сессия, в которой сейчас идёт ход: её историю не перечитываем */
  const runSidRef = useRef<string | null>(null);
  /** подписка на события живёт один рендер — проект и сборку читаем через refs */
  const wsIdRef = useRef<string | null>(null);
  wsIdRef.current = wsId;
  /** имя активного проекта: события суб-агентов несут `ws` — сверяем здесь */
  const wsNameRef = useRef<string | null>(null);
  wsNameRef.current = workspaces.find((w) => w.id === wsId)?.name ?? null;
  // открытая сессия для обработчика событий: он подписан один раз и иначе замкнёт
  // устаревший sessionId — события хода льлись бы в чужой/пустой таймлайн
  const openSidRef = useRef<string | null>(null);
  openSidRef.current = sessionId;
  /** токен последнего выбора проекта: медленный ответ projectInfo/listSessions
    // от предыдущего проекта не должен ложиться в панель уже выбранного */
  const wsReqRef = useRef(0);
  const docsRef = useRef(false);
  /** сводка сессии ДО этого хода: живой ход прибавляется к ней, а не перезаписывает */
  const turnBaseRef = useRef<SessionMetrics | null>(null);

  function effectiveBudget(): number {
    return viewSettings ? contextBudget(activeModel(viewSettings), viewSettings.context_budget_tokens) : 0;
  }

  /** прибавить к сводке текущий ход: метрики раундов кумулятивны, поэтому берём целиком */
  function mergeTurn(s: TurnStats) {
    const base = turnBaseRef.current ?? emptyMetrics(effectiveBudget());
    setMetrics({
      ...base,
      turns: base.turns + 1,
      steps: base.steps + s.tool_calls,
      promptTokens: base.promptTokens + s.prompt_tokens,
      completionTokens: base.completionTokens + s.completion_tokens,
      cachedTokens: base.cachedTokens + (s.cached_tokens ?? 0),
      llmMs: base.llmMs + s.reasoning_ms + s.answer_ms,
      toolsMs: base.toolsMs + s.tools_ms,
      contextBudget: effectiveBudget(),
      budgetSource: viewSettings ? contextSource(activeModel(viewSettings)) : undefined,
      hasStats: true,
      contextTokens: s.context_tokens ?? s.prompt_tokens,
      lastTurn: s,
    });
  }

  useEffect(() => {
    let cancelled = false;
    makeBackend().then(async (b) => {
      if (cancelled) return;
      setBackend(b);
      const ws = await b.listWorkspaces();
      if (cancelled) return;
      setWorkspaces(ws);
      const st = await b.getSettings();
      if (cancelled) return;
      setSettings(st);
      setProfileId((cur) => cur ?? st.profile_id);
      setProfiles(await b.listProfiles());
      setArchives(await b.listArchives().catch(() => []));
      setAppCfg(await b.appCfgGet().catch(() => null));
      // задача 41226: глобальный Todo + события плана/очереди
      setTasks(await b.todoList().catch(() => []));
      b.onNamed("plan_updated", (e: any) => {
        if (!e?.session_id) return;
        setPlanMap((m) => ({
          ...m,
          [e.session_id]: {
            steps: e.steps ?? [],
            summary: e.summary ?? { doing: 0, pending: 0, done: 0 },
          },
        }));
      });
      b.onNamed("task_updated", () => refreshTasks(b));
      b.onNamed("task_started", () => refreshTasks(b));
      b.onNamed("queue_updated", () => refreshTasks(b));
      // новая сессия с другого клиента (телефон): обновить список текущего проекта
      b.onNamed("sessions_changed", (e: any) => {
        const w = wsIdRef.current;
        if (w && (!e?.workspace_id || e.workspace_id === w)) {
          b.listSessions(w).then(setSessions).catch(() => {});
        }
      });
      // бэкенд мог создать проект сам (задача без workspace): перечитываем список
      b.onNamed("workspaces_changed", () => {
        b.listWorkspaces().then(setWorkspaces).catch(() => {});
      });
      b.onNamed("task_error", (e: any) =>
        setTaskError({ title: e?.title ?? "задача", error: e?.error ?? "неизвестная ошибка" }),
      );
      // пункт трея «Подключить телефон…»: открыть настройки на вкладке «Телефон»
      b.onNamed("moh://open_phone_settings", () => openSettingsAt("phone"));
      // старт: показываем список проектов; в демо-режиме сразу заходим в первый
      if (demoWanted && ws[0]) {
        setWsId(ws[0].id);
        const list = await b.listSessions(ws[0].id);
        setSessions(list);
        if (list[0]) setSessionId(list[0].id);
      }
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // прозрачность/цвет окна из настроек UI
  useEffect(() => {
    applyUiPrefs(settings?.ui);
  }, [settings]);

  // файлы проекта для обзора в правой панели: перечисляем при выборе проекта
  useEffect(() => {
    if (!backend || !wsId) {
      setFiles(null);
      return;
    }
    refreshFiles(wsId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, wsId]);

  // суб-агенты активного проекта: грузим при выборе проекта (дерево сайдбара,
  // полоска чата); без проекта список пустеет
  useEffect(() => {
    if (!backend || !wsId) {
      setSubagents([]);
      return;
    }
    refreshSubagents();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, wsId]);

  // живой список суб-агентов: пока кто-то исполняется, опрос ~2.5 с
  // (событие реестра могло прийти раньше подписки или потеряться)
  const anyRunningSub = subagents.some((s) => s.status === "running");
  useEffect(() => {
    if (!backend || !wsId || !anyRunningSub) return;
    const t = window.setInterval(() => refreshSubagents(), 2500);
    return () => window.clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, wsId, anyRunningSub]);

  /** перечислить заново: кнопка ⟳ в дереве файлов */
  function refreshFiles(w: string | null) {
    if (!backend || !w) {
      setFiles(null);
      return;
    }
    backend.projectFiles(w).then(setFiles).catch(() => setFiles(null));
  }

  /** суб-агенты активного проекта: список для дерева сайдбара и полоски чата.
   *  req — токен выбора проекта: устаревший ответ не перетирает список нового */
  function refreshSubagents(req = wsReqRef.current, w?: string | null) {
    const b = backendRef.current;
    const target = w ?? wsIdRef.current;
    if (!b || !target) {
      setSubagents([]);
      return;
    }
    b.subagentsList(target)
      .then((list) => {
        if (req !== wsReqRef.current) return;
        setSubagents(list);
      })
      .catch(() => {});
  }

  useEffect(() => {
    if (!backend) return;
    return backend.onEvent((e) => applyEvent(e));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  // индикатор STT в сайдбаре: сервер проверяем, когда движок включён;
  // при выключенном — точка off, без запросов
  useEffect(() => {
    if (!backend || !settings?.stt?.enabled) {
      setSttStatus(null);
      return;
    }
    let cancelled = false;
    backend
      .sttStatus()
      .then((s) => !cancelled && setSttStatus(s))
      .catch(() => !cancelled && setSttStatus(null));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, settings]);

  // ?demo=1 — один скриптовый ход, как только есть проект и сессия (скриншоты, смоук)
  const demoPending = useRef(demoWanted);
  useEffect(() => {
    if (demoPending.current && wsId && sessionId && !running) {
      demoPending.current = false;
      send("Покажи структуру проекта и посчитай 12*13");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wsId, sessionId, running, backend]);

  function backToProjects() {
    setGlobalView(null);
    setWsId(null);
    setSessions([]);
    setSessionId(null);
    setSubChatId(null);
    setSubagents([]);
    setDraft(false);
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    setProjInfo(null);
    setError(null);
  }

  /** оценка структуры контекста: ядро считает системный промпт, схемы тулов и историю */
  function refreshReport(w: string | null, s: string | null) {
    if (!backend || !w || !s) {
      setCtxReport(null);
      return;
    }
    backend
      .contextReport(w, s)
      .then(setCtxReport)
      .catch(() => setCtxReport(null));
  }

  /** что известно о проекте с диска: README, стек, карта, команды, скриншоты, Project_Docs.
    // req — токен выбора проекта: устаревший ответ не перетирает панель актуального */
  function refreshProject(w: string | null, req = ++wsReqRef.current) {
    if (!backend || !w) {
      setProjInfo(null);
      return;
    }
    setProjLoading(true);
    backend
      .projectInfo(w)
      .then((info) => {
        if (req !== wsReqRef.current) return;
        setProjInfo(info);
      })
      .catch(() => {
        if (req === wsReqRef.current) setProjInfo(null);
      })
      .finally(() => {
        if (req === wsReqRef.current) setProjLoading(false);
      });
  }

  /** «собрать информацию о проекте»: ход агента под выбранной моделью, прогресс в чате */
  async function buildDocs(providerId: string | null, modelId: string | null) {
    if (!backend || !wsId || buildingDocs) return;
    let sid: string;
    try {
      const created = await backend.createSession(
        wsId,
        "документация проекта",
        profileId ?? settings?.profile_id,
        providerId ?? activeProviderId,
        modelId ?? activeModelId,
      );
      setSessions(await backend.listSessions(wsId));
      setSessionId(created.id);
      sid = created.id;
    } catch (err) {
      setError(String(err));
      return;
    }
    loadedRef.current = sid;
    // первое сообщение сборки — то же, что отправляет ядро: показываем сразу,
    // иначе чат пустой до перезахода в сессию
    setBlocks([
      {
        kind: "user",
        id: nid(),
        text:
          "Собери информацию о проекте и запиши её в папку Project_Docs (создай её, если её нет).\n" +
          "Файлы: 01_obzor.md (о чём проект и зачем), 02_stek.md (языки, фреймворки, библиотеки — как понял по файлам), " +
          "03_karta.md (структура: ключевые папки и файлы, что в них), 04_zapusk.md (как собирать, запускать, тестировать — точные команды), " +
          "05_zametki.md (остальное: особенности, чего не хватает).\n" +
          "Пиши по-русски, коротко и по делу, без воды. Сначала изучи проект (list_dir, read_file), потом запиши файлы write_file. " +
          "В ответе перечисли созданные файлы.",
      },
    ]);
    setStats(null);
    setMetrics(null);
    turnBaseRef.current = emptyMetrics(effectiveBudget());
    setError(null);
    setRunning(true);
    setBuildingDocs(true);
    docsRef.current = true;
    runSidRef.current = sid;
    live.current = { startedAt: 0, answerChars: 0, reasoningChars: 0, phase: "" };
    try {
      await backend.buildProjectDocs(wsId, sid, providerId, modelId);
    } catch (err) {
      setError(String(err));
      setRunning(false);
      setBuildingDocs(false);
      docsRef.current = false;
      runSidRef.current = null;
    }
  }

  async function selectWorkspace(id: string) {
    // выбор проекта выводит на экран проекта: глобальные вкладки (задачи, заметки, ассистент) закрываются
    setGlobalView(null);
    const req = ++wsReqRef.current;
    setWsId(id);
    setSessionId(null);
    setSubChatId(null);
    setSubagents([]);
    setDraft(false);
    loadedRef.current = null;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    setError(null);
    // чистим панель предыдущего проекта, иначе его README/стек/дерево
    // «просвечивают» в новом проекте, пока грузится projectInfo
    setProjInfo(null);
    if (!backend) return;
    // список сессий показываем, но саму сессию НЕ открываем: чат пустой до выбора
    const list = await backend.listSessions(id).catch(() => [] as SessionMeta[]);
    const arch = await backend.listArchivedSessions(id).catch(() => [] as SessionMeta[]);
    if (req !== wsReqRef.current) return; // пользователь уже переключился на другой проект
    setSessions(list);
    setSessArchives(arch);
    refreshProject(id, req);
  }

  /** выход из чата к панели проекта: клик по закреплённому проекту или повторный клик по сессии.
      Можно выйти и во время хода — он продолжится в фоне, его события не льются в другие чаты */
  function exitSession() {
    setGlobalView(null);
    setSessionId(null);
    setSubChatId(null);
    setDraft(false);
    loadedRef.current = null;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    setError(null);
    refreshProject(wsId);
  }

  /** «Открыть сессию» из Todo/экрана проекта: перейти в проект задачи и открыть её чат */
  function openTaskSession(task: Task) {
    if (!task.session_id || !task.workspace_path) {
      setError("у задачи нет сессии или проекта");
      return;
    }
    const sid = task.session_id;
    const norm = (s: string) => s.replace(/[\\/]+$/, "").replace(/\//g, "\\").toLowerCase();
    const ws = workspaces.find((w) => norm(w.path) === norm(task.workspace_path ?? ""));
    if (!ws) {
      setError(`проект «${task.workspace_path}» не найден в списке`);
      return;
    }
    setGlobalView(null);
    setWsId(ws.id);
    setSubChatId(null);
    setDraft(false);
    // историю грузим сами (как в selectSession): эффект загрузки ниже в StrictMode
    // дважды дёргался и первый прогон отменялся — чат оставался пустым
    loadedRef.current = sid;
    setSessionId(sid);
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    setError(null);
    if (backend) {
      void backend.listSessions(ws.id).then(setSessions).catch(() => {});
      refreshReport(ws.id, sid);
      void backend
        .sessionStats(ws.id, sid)
        .then(setMetrics)
        .catch(() => setMetrics(null));
      void backend
        .loadSession(ws.id, sid)
        .then((raw) => {
          if (loadedRef.current !== sid) return;
          setBlocks(raw.map((b) => ({ ...b, id: nid() })));
          appendPending(sid, () => loadedRef.current === sid);
          appendPendingApprovals(sid, () => loadedRef.current === sid);
        })
        .catch((e) => setError(`сессия не загрузилась: ${String(e)}`));
    }
    refreshProject(ws.id);
  }

  // подтянуть план сессии при открытии (событие `plan_updated` могло не прийти)
  useEffect(() => {
    if (!backend || !sessionId || planMap[sessionId]) return;
    backend
      .planGet(sessionId)
      .then((r) => {
        const steps = r?.plan?.steps;
        if (!steps?.length) return;
        setPlanMap((m) => ({
          ...m,
          [sessionId]: {
            steps,
            summary: {
              doing: steps.filter((s) => s.status === "doing").length,
              pending: steps.filter((s) => s.status === "pending").length,
              done: steps.filter((s) => s.status === "done").length,
            },
          },
        }));
      })
      .catch(() => {});
  }, [backend, sessionId, planMap]);

  /** клик по сессии открывает её историю; повторный клик по открытой — выход к панели проекта */
  async function selectSession(id: string) {
    // открыть сессию — значит вернуться к чату: глобальная вкладка закрывается
    setGlobalView(null);
    if (!backend || !wsId) return;
    if (id === sessionId) {
      exitSession(); // уже открыта: второй клик — назад, к панели проекта
      return;
    }
    // можно открыть и сессию с идущим ходом: подтягиваем записанную с диска часть,
    // живые события продолжат (guard в applyEvent льёт их только в открытую сессию)
    loadedRef.current = id;
    setSessionId(id);
    setSubChatId(null);
    setDraft(false);
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setError(null);
    refreshReport(wsId, id);
    backend
      .sessionStats(wsId, id)
      .then(setMetrics)
      .catch(() => setMetrics(null));
    try {
      const raw = await backend.loadSession(wsId, id);
      setBlocks(raw.map((b) => ({ ...b, id: nid() })));
      appendPending(id, () => loadedRef.current === id);
      appendPendingApprovals(id, () => loadedRef.current === id);
    } catch (e) {
      setError(`сессия не загрузилась: ${String(e)}`);
    }
  }

  // выбор сессии = загрузка её истории с диска (иначе чат выглядит пустым)
  useEffect(() => {
    if (!backend || !wsId || !sessionId) return;
    if (loadedRef.current === sessionId) return;
    if (running && runSidRef.current === sessionId) return; // ход идёт: блоки уже собираются из событий
    // loadedRef ставим только после успешной загрузки: в StrictMode эффект дважды
    // дёргается, первый прогон отменяется — синхронная метка «загружено» навсегда
    // оставляла чат пустым (второй прогон делал early return)
    refreshReport(wsId, sessionId);
    backend
      .sessionStats(wsId, sessionId)
      .then(setMetrics)
      .catch(() => setMetrics(null));
    let alive = true;
    backend
      .loadSession(wsId, sessionId)
      .then((raw) => {
        if (!alive) return;
        loadedRef.current = sessionId;
        setBlocks(raw.map((b) => ({ ...b, id: nid() })));
        appendPending(sessionId, () => alive && loadedRef.current === sessionId);
        appendPendingApprovals(sessionId, () => alive && loadedRef.current === sessionId);
      })
      .catch((e) => {
        if (!alive) return;
        loadedRef.current = sessionId;
        setError(`сессия не загрузилась: ${String(e)}`);
        setBlocks([]);
      });
    return () => {
      alive = false;
    };
  }, [backend, wsId, sessionId, running]);

  async function answerQuestion(askId: string, answers: Record<string, string>) {
    if (!backend) return;
    const done: Record<string, string> = {};
    // отвечаем по каждому вопросу, включая пустые: пропущенный вопрос тоже должен закрыться,
    // иначе ход висит и ждёт то, что пользователь уже не будет отвечать
    for (const [qid, answer] of Object.entries(answers)) {
      if (await backend.answerQuestion(qid, answer)) done[qid] = answer;
    }
    if (!Object.keys(done).length) return; // вопросы уже закрыты (ход остановлен или отвечен)
    setBlocks((b) =>
      b.map((bl) =>
        bl.kind === "question" && bl.meta?.id === askId ? { ...bl, meta: { ...bl.meta, answers: done } } : bl,
      ),
    );
  }

  /** Решение по подтверждению policy-движка (этап 6): true — разрешить,
   *  false — отклонить. Карточка гаснет только если бэкенд принял решение
   *  (ход мог уже остановиться или решение пришло с другого клиента).
   *  scope — запомнить авто-одобрение: "session" (весь инструмент) /
   *  "turn" (только текущий запрос; после ответа слетает). */
  async function answerApproval(aid: string, allow: boolean, scope?: "session" | "turn") {
    if (!backend) return;
    if (!(await backend.answerApproval(aid, allow, scope))) return;
    setBlocks((b) =>
      b.map((bl) =>
        bl.kind === "approval" && bl.meta?.id === aid
          ? { ...bl, meta: { ...bl.meta, decided: allow } }
          : bl,
      ),
    );
  }

  /** Перерисовка открытых карточек вопросов: история на диске карточку не хранит,
   *  при входе в сессию берём её из реестра открытых вопросов бэкенда */
  function appendPending(id: string, alive: () => boolean) {
    if (!backend) return;
    backend
      .pendingQuestions(id)
      .then((list) => {
        if (!alive() || !list.length) return;
        setBlocks((b) => [
          ...b,
          ...list
            .filter((q) => !b.some((x) => x.kind === "question" && x.meta?.id === q.id))
            .map((q) => ({
              kind: "question" as const,
              id: nid(),
              meta: { id: q.id, items: q.items, answers: {} },
            })),
        ]);
      })
      .catch(() => {});
  }

  /** То же для подтверждений policy-движка (этап 6): открытые карточки approvals */
  function appendPendingApprovals(id: string, alive: () => boolean) {
    if (!backend) return;
    backend
      .pendingApprovals(id)
      .then((list) => {
        if (!alive() || !list.length) return;
        setBlocks((b) => [
          ...b,
          ...list
            .filter((q) => !b.some((x) => x.kind === "approval" && x.meta?.id === q.id))
            .map((q) => ({
              kind: "approval" as const,
              id: nid(),
              meta: { id: q.id, tool: q.tool, args: q.args, reason: q.reason },
            })),
        ]);
      })
      .catch(() => {});
  }

  function applyEvent(e: MohEvent) {
    // живая активность сессии: sid есть у всех событий хода (ядро кладёт его в payload);
    // обновляем и когда открыт другой экран — индикатор «что делает модель» живёт в карточках
    if (e.sid) {
      const sid = e.sid;
      if (e.type === "done") {
        setActivity((a) => {
          if (!(sid in a)) return a;
          const n = { ...a };
          delete n[sid];
          return n;
        });
      } else {
        const phase = phaseOf(e);
        if (phase) setActivity((a) => ({ ...a, [sid]: { phase, at: Date.now() } }));
      }
    }
    // события относятся к ходу в ОДНОЙ сессии. Чужой sid (ход с телефона,
    // фоновая задача, второй экран) — не льём ответ/метрики/ошибки в открытый чат:
    // раньше фильтр срабатывал только когда ход запустил сам десктоп, и телефонный
    // стрим лился в любую открытую сессию
    if (e.sid && e.sid !== openSidRef.current) {
      if (e.type === "done" && runSidRef.current === e.sid) {
        // свой ход в другой сессии закончился: гасим running и дроби очередь
        setRunning(false);
        const endedSid = runSidRef.current;
        runSidRef.current = null;
        if (e.error) setError(e.error);
        const w = wsIdRef.current;
        if (w && backend) backend.listSessions(w).then(setSessions);
        if (docsRef.current) {
          docsRef.current = false;
          setBuildingDocs(false);
          refreshProject(w);
        }
        flushQueue(endedSid);
      } else if (e.type === "done") {
        // чужой ход (телефон/задача) закончился: только обновить список сессий —
        // там могла появиться новая (созданная с телефона)
        const w = wsIdRef.current;
        if (w && backend) backend.listSessions(w).then(setSessions);
      }
      return;
    }
    setError(null);
    switch (e.type) {
      case "round":
        setBlocks((b) => [
          ...b,
          { kind: "round", id: nid(), meta: { round: e.round, max: e.max, last: e.last } },
        ]);
        break;
      case "round_end": {
        // живой учёт хода: плитки и строка метрик обновляются после каждого раунда,
        // не дожидаясь конца хода
        const s = e.stats;
        setStats(s);
        mergeTurn(s);
        setBlocks((b) => upsertTurnBlock(b, s));
        break;
      }
      case "reasoning": {
        live.current.reasoningChars += e.text.length;
        live.current.phase = "reasoning";
        if (!live.current.startedAt) live.current.startedAt = Date.now();
        setBlocks((b) => {
          const last = b[b.length - 1];
          if (last && last.kind === "reasoning" && !last.meta?.closed) {
            const copy = [...b];
            copy[copy.length - 1] = { ...last, text: (last.text ?? "") + e.text };
            return copy;
          }
          return [...b, { kind: "reasoning", id: nid(), text: e.text }];
        });
        break;
      }
      case "reasoning_end":
        setBlocks((b) => {
          const last = b[b.length - 1];
          if (last?.kind === "reasoning") {
            const copy = [...b];
            copy[copy.length - 1] = { ...last, meta: { closed: true, chars: e.chars, ms: e.ms } };
            return copy;
          }
          return b;
        });
        break;
      case "delta": {
        live.current.answerChars += e.text.length;
        // ответ пошёл: персонаж перестал читать и начал писать (признак хода — runSidRef, не состояние:
        // сжатие могло перебить «думает», а ход продолжается)
        if (runSidRef.current && getPetState() !== "writing") setPetState("writing");
        live.current.phase = "answer";
        if (!live.current.startedAt) live.current.startedAt = Date.now();
        setBlocks((b) => {
          const last = b[b.length - 1];
          if (last && last.kind === "answer") {
            const copy = [...b];
            copy[copy.length - 1] = { ...last, text: (last.text ?? "") + e.text };
            return copy;
          }
          return [...b, { kind: "answer", id: nid(), text: e.text }];
        });
        break;
      }
      case "tool_start":
        setBlocks((b) => [
          ...b,
          { kind: "tool", id: nid(), meta: { name: e.name, arguments: e.arguments } },
        ]);
        break;
      case "tool_end":
        setBlocks((b) => {
          const idx = [...b].reverse().findIndex((x) => x.kind === "tool" && !x.meta?.done);
          if (idx < 0) return b;
          const i = b.length - 1 - idx;
          const copy = [...b];
          copy[i] = { ...copy[i], meta: { ...copy[i].meta, done: true, ok: e.ok, ms: e.ms, output: e.output } };
          return copy;
        });
        break;
      case "notice":
        setBlocks((b) => [...b, { kind: "notice", id: nid(), text: e.text }]);
        break;
      case "question":
        setBlocks((b) => [
          ...b,
          {
            kind: "question",
            id: nid(),
            meta: { id: e.id, items: e.items, answers: {} },
          },
        ]);
        break;
      case "question_answered":
        // ответ пришёл из другого клиента (флоат/телефон): карточка гаснет и здесь
        setBlocks((b) =>
          b.map((bl) => {
            if (bl.kind !== "question") return bl;
            const items = (bl.meta?.items ?? []) as QuestionItem[];
            if (!items.some((it) => it.id === e.qid)) return bl;
            const answers = {
              ...((bl.meta?.answers ?? {}) as Record<string, string>),
              [e.qid]: e.answer,
            };
            return { ...bl, meta: { ...bl.meta, answers } };
          }),
        );
        break;
      case "approval":
        // подтверждение policy-движка (этап 6): показываем ТОЧНЫЕ аргументы
        setBlocks((b) => [
          ...b,
          {
            kind: "approval",
            id: nid(),
            meta: { id: e.id, tool: e.tool, args: e.args, reason: e.reason },
          },
        ]);
        break;
      case "approval_answered":
        // решение пришло из другого клиента (флоат/телефон): карточка гаснет и здесь
        setBlocks((b) =>
          b.map((bl) =>
            bl.kind === "approval" && bl.meta?.id === e.aid
              ? { ...bl, meta: { ...bl.meta, decided: e.approved } }
              : bl,
          ),
        );
        break;
      case "compact_start":
        // контекст сжимается: персонаж выдвигает печь и жжёт бумаги
        setPetState("compacting");
        setBlocks((b) => [
          ...b,
          { kind: "compact", id: nid(), text: `сжимаю контекст: ${e.messages} сообщений…`, meta: { done: false } },
        ]);
        break;
      case "compact_end": {
        // сжатие кончилось, а ход продолжается — персонаж снова «думает», иначе — покой
        if (getPetState() === "compacting") setPetState(runSidRef.current ? "thinking" : "idle");
        const line = `контекст сжат: ${e.messages} сообщений → конспект ~${fmtTok(e.summary_tokens)} ток., освобождено ~${fmtTok(Math.max(0, e.freed_tokens - e.summary_tokens))} ток. · ${(e.ms / 1000).toFixed(1)} с`;
        setBlocks((b) => {
          const idx = [...b].reverse().findIndex((x) => x.kind === "compact" && !x.meta?.done);
          if (idx < 0) return [...b, { kind: "compact", id: nid(), text: line, meta: { done: true } }];
          const i = b.length - 1 - idx;
          const copy = [...b];
          copy[i] = { ...copy[i], text: line, meta: { done: true } };
          return copy;
        });
        refreshReport(wsIdRef.current, openSidRef.current);
        break;
      }
      case "turn_end": {
        const s = e.stats;
        setStats(s);
        mergeTurn(s);
        setBlocks((b) => upsertTurnBlock(b, s));
        refreshReport(wsIdRef.current, openSidRef.current);
        break;
      }
      case "skills_changed": {
        // ядро пересканировало папки скилов (watcher): обновить список для автодополнения
        void refreshSkills();
        break;
      }
      case "subagent": {
        // реестр суб-агентов: обновляем список активного проекта (событие несёт
        // имя workspace — сверяем с именем активного, чужие не трогаем)
        const curName = wsNameRef.current;
        if (e.ws && curName && e.ws !== curName) break;
        refreshSubagents();
        break;
      }
      case "agent_media": {
        // вложение агента под ответ, не дожидаясь повторного открытия сессии:
        // как timeline_blocks при replay — к последнему ответу хода; если хода
        // без ответа не было (остановили) — к последнему сообщению пользователя
        const atts = e.media;
        setBlocks((b) => {
          let i = -1;
          for (let j = b.length - 1; j >= 0; j--) {
            if (b[j].kind === "answer") {
              i = j;
              break;
            }
          }
          if (i < 0) {
            for (let j = b.length - 1; j >= 0; j--) {
              if (b[j].kind === "user") {
                i = j;
                break;
              }
            }
          }
          if (i < 0) return b;
          const prev = (b[i].meta?.attachments as Attachment[] | undefined) ?? [];
          const copy = [...b];
          copy[i] = { ...copy[i], meta: { ...copy[i].meta, attachments: [...prev, ...atts] } };
          return copy;
        });
        break;
      }
      case "done": {
        setRunning(false);
        // ход закончился: ошибка — на 2 с, иначе персонаж возвращается в покой (сжатие не трогаем)
        if (getPetState() !== "compacting") {
          if (e.error) flashPetError();
          else setPetState("idle");
        }
        const endedSid = runSidRef.current;
        runSidRef.current = null;
        if (e.error) setError(e.error);
        const w = wsIdRef.current;
        if (w && backend) backend.listSessions(w).then(setSessions);
        if (docsRef.current) {
          docsRef.current = false;
          setBuildingDocs(false);
          refreshProject(w);
        }
        flushQueue(endedSid);
        break;
      }
    }
  }

  /** открыть чат суб-агента: вместо чата (сессия остаётся открытой под ним,
   *  кнопка «← назад» в чате суб-агента возвращает обратно) */
  function openSubAgent(id: string) {
    setDash(false);
    setSubChatId(id);
  }

  /** остановка суб-агента из сайдбара, полоски чата или его чата */
  function stopSubagent(id: string) {
    if (!backend || !wsId) return;
    void backend
      .subagentsStop(wsId, id)
      .then(() => refreshSubagents())
      .catch(() => {});
  }

  /** ход задачи (status=doing + session_id) идёт в этой сессии: чат обязан
   *  показывать «сессия активна» и кнопку остановки, иначе из GUI его не отменить */
  const taskRun = !!sessionId && tasks.some((t) => t.status === "doing" && t.session_id === sessionId);

  /** кнопка «стоп»: в сессии задачи гасим именно её ход (бэкенд поднимает её флаг
   *  и возвращает задачу в «Задачи»), в обычном чате — текущий ход */
  function abort() {
    const t = tasks.find((x) => x.status === "doing" && x.session_id === sessionId);
    if (t && backend) {
      void backend.todoStop(t.id);
      return;
    }
    stop();
  }

  /** остановка хода: поднимаем флаг в ядре, оно прекращает чтение потока
      на ближайшем фрагменте; композер разблокируется сразу */
  function stop() {
    if (!running) return;
    void backend?.stopTurn();
    setRunning(false);
    if (getPetState() === "thinking" || getPetState() === "writing") setPetState("idle");
    runSidRef.current = null;
    setError("ход остановлен: ядро прекращает чтение потока (то, что уже пришло, остаётся в сессии)");
  }

  /** список скилов для автодополнения: при смене проекта и событии skills_changed */
  async function refreshSkills() {
    if (!backend || !wsId) {
      setSkills([]);
      return;
    }
    try {
      setSkills(await backend.skillsList(wsId));
    } catch {
      setSkills([]);
    }
  }

  /** ручное сжатие контекста: `/compact` в поле ввода */
  async function manualCompact() {
    if (!backend || !wsId || !sessionId) {
      setError("нечего сжимать: чат ещё не начат");
      return;
    }
    try {
      setBlocks((b) => [...b, { kind: "compact", id: nid(), text: "сжимаю контекст по команде…", meta: { done: false } }]);
      setPetState("compacting");
      const r = await backend.compactNow(wsId, sessionId);
      const line = r
        ? `контекст сжат: ${r.count} сообщений → конспект ~${fmtTok(r.summaryTokens)} ток. (чат полный)`
        : "сжатие не потребовалось";
      setBlocks((b) => {
        const idx = [...b].reverse().findIndex((x) => x.kind === "compact" && !x.meta?.done);
        if (idx < 0) return [...b, { kind: "compact", id: nid(), text: line, meta: { done: true } }];
        const i = b.length - 1 - idx;
        const copy = [...b];
        copy[i] = { ...copy[i], text: line, meta: { done: true } };
        return copy;
      });
      refreshReport(wsId, sessionId);
      if (getPetState() === "compacting") setPetState("idle");
    } catch (e) {
      if (getPetState() === "compacting") setPetState("idle");
      setBlocks((b) => {
        const idx = [...b].reverse().findIndex((x) => x.kind === "compact" && !x.meta?.done);
        if (idx < 0) return b;
        const i = b.length - 1 - idx;
        const copy = [...b];
        copy[i] = { ...copy[i], text: `сжатие не удалось: ${String(e)}`, meta: { done: true, failed: true } };
        return copy;
      });
    }
  }

  async function send(text: string, attachments: Attachment[] = [], force = false) {
    if (!backend) {
      setError("нет соединения с ядром — перезапусти npm run tauri dev");
      return;
    }
    if (!wsId) {
      setError("не выбран проект");
      return;
    }
    if (!text.trim() && attachments.length === 0) return;
    if (running && !force) return;

    // `/compact` — служебная команда: сжимает контекст, ход не запускается
    if (text.trim() === "/compact" && attachments.length === 0) {
      await manualCompact();
      return;
    }

    // `/skills` — менеджер скилов: открываем панель, ход не запускается
    if (text.trim() === "/skills" && attachments.length === 0) {
      setSkillsOpen(true);
      return;
    }

    // `/help` — список слэш-команд (фронтенд)
    if (text.trim() === "/help" && attachments.length === 0) {
      setBlocks((b) => [
        ...b,
        {
          kind: "notice",
          id: nid(),
          text: "/compact — сжать контекст · /clear — очистить чат · /help — этот список · /skill NAME — загрузить скил · /skills — менеджер скилов",
        },
      ]);
      return;
    }

    // `/clear` — очистить ленту (сессия остаётся)
    if (text.trim() === "/clear" && attachments.length === 0) {
      setBlocks([]);
      setMetrics(null);
      setStats(null);
      return;
    }

    // в пустом проекте первое сообщение само создаёт сессию
    let sid = sessionId;
    if (!sid) {
      try {
        const created = await backend.createSession(
          wsId,
          undefined,
          profileId ?? settings?.profile_id,
          activeProviderId,
          activeModelId,
        );
        setDraft(false);
        // «командная работа» была включена в черновике — пишем флаг в новую сессию
        if (draftTeam) {
          await backend.setSessionSubagents(wsId, created.id, true).catch(() => {});
          setDraftTeam(false);
        }
        // режим подтверждений, выбранный в черновике, — тоже в новую сессию
        if (draftMode !== "project") {
          await backend
            .setSessionApprovalMode(wsId, created.id, draftMode)
            .catch(() => {});
          setDraftMode("project");
        }
        setSessions(await backend.listSessions(wsId));
        setSessionId(created.id);
        sid = created.id;
        setMetrics(null);
        turnBaseRef.current = emptyMetrics(effectiveBudget());
      } catch (err) {
        setError(String(err));
        return;
      }
    } else {
      // панель не обнуляем: база для живой сводки — метрики до этого хода
      turnBaseRef.current = metrics ?? emptyMetrics(effectiveBudget());
    }
    setBlocks((b) => [
      ...b,
      {
        kind: "user",
        id: nid(),
        text,
        meta: attachments.length ? { attachments } : undefined,
      },
    ]);
    setRunning(true);
    // ход пошёл: персонаж читает книжку, пока модель думает
    setPetState("thinking");
    runSidRef.current = sid;
    setStats(null);
    live.current = { startedAt: 0, answerChars: 0, reasoningChars: 0, phase: "" };
    try {
      await backend.runTurn(wsId, sid, text, attachments);
    } catch (err) {
      setError(String(err));
      setRunning(false);
      runSidRef.current = null;
      flashPetError();
    }
  }
  sendRef.current = send;

  /** ввод во время хода: сообщение становится в очередь (уедет после хода или принудительно) */
  function enqueue(text: string, attachments: Attachment[]) {
    if (!text.trim() && attachments.length === 0) return;
    const item: QueuedMsg = { id: String(nid()), text, attachments, sessionId: sessionId ?? runSidRef.current };
    const next = [...queueRef.current, item];
    queueRef.current = next;
    setQueue(next);
  }

  function queueRemove(id: string) {
    const next = queueRef.current.filter((x) => x.id !== id);
    queueRef.current = next;
    setQueue(next);
  }

  /** принудительная отправка из очереди: остановить текущий ход и отправить выбранное сообщение */
  function queueForce(id: string) {
    const item = queueRef.current.find((x) => x.id === id);
    if (!item) return;
    queueRemove(id);
    if (running) {
      forcePendingRef.current = item;
      void backend?.stopTurn();
      setError("останавливаю текущий ход — выбранное сообщение уйдёт сразу после его конца");
    } else {
      void sendRef.current(item.text, item.attachments, true);
    }
  }

  /** конец хода: разгребаем очередь — принудительное сообщение или первое, если оно для этой сессии */
  function flushQueue(endedSid: string | null) {
    const pend = forcePendingRef.current;
    forcePendingRef.current = null;
    const q = queueRef.current;
    const head = pend ?? (q[0]?.sessionId === endedSid ? q[0] : undefined);
    if (!head) return;
    const rest = pend ? q : q.slice(1);
    queueRef.current = rest;
    setQueue(rest);
    void sendRef.current(head.text, head.attachments, true);
  }

  const liveRate = useMemo(() => {
    if (!running || !live.current.startedAt) return 0;
    const ms = Date.now() - live.current.startedAt;
    const tokens = (live.current.phase === "answer" ? live.current.answerChars : live.current.reasoningChars) / 4;
    return ms > 200 ? (tokens * 1000) / ms : 0;
  }, [running, blocks]);

  // активная модель: уровень раздумий выбирается у каждой модели свой;
  // если в сессии модель привязана — она важнее глобально активной
  const currentSession = useMemo(() => sessions.find((s) => s.id === sessionId) ?? null, [sessions, sessionId]);
  const activeProviderId = useMemo(() => {
    if (!settings) return null;
    if (currentSession?.provider) return currentSession.provider;
    return settings.providers.find((p) => p.id === settings.active_provider)?.id ?? settings.providers[0]?.id ?? null;
  }, [settings, currentSession]);
  const activeModelId = useMemo(() => {
    if (!settings) return null;
    if (currentSession?.model) return currentSession.model;
    const p = settings.providers.find((x) => x.id === activeProviderId);
    return settings.selected_model ?? p?.selected_model ?? p?.models[0]?.id ?? null;
  }, [settings, activeProviderId, currentSession]);
  /** глобальная модель для строк сессий: открытая сессия не должна перекрашивать чужие строки */
  const globalModel = useMemo(() => {
    if (!settings) return "—";
    const p = settings.providers.find((x) => x.id === settings.active_provider);
    return settings.selected_model ?? p?.selected_model ?? p?.models[0]?.id ?? "—";
  }, [settings]);

  /** настройки для открытой сессии: показ (шапка/инспектор/бюджет) по её модели */
  const viewSettings = useMemo<GuiSettings | null>(() => {
    if (!settings) return null;
    if (!currentSession) return settings;
    return {
      ...settings,
      active_provider: activeProviderId ?? settings.active_provider,
      selected_model: activeModelId ?? settings.selected_model,
    };
  }, [settings, currentSession, activeProviderId, activeModelId]);

  /** кнопка в шапке «Сессии»: открывает пустой черновик. Сессия создаётся только когда
      пользователь реально пишет первое сообщение — иначе её нет ни на диске, ни в списке */
  function newSession() {
    setGlobalView(null);
    if (!wsId) return;
    setDraft(true);
    setSessionId(null);
    setSubChatId(null);
    loadedRef.current = null;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setError(null);
  }

  /** смена профиля: допустима, пока в чате нет сообщений */
  async function pickProfile(id: string) {
    setProfileId(id);
    if (backend && wsId && sessionId) {
      try {
        await backend.setSessionProfile(wsId, sessionId, id);
        setSessions(await backend.listSessions(wsId));
      } catch (e) {
        setError(String(e));
        return;
      }
    }
    await patchSettings((s) => ({ ...s, profile_id: id }));
  }

  async function createdProject(ws: Workspace) {
    setShowProject(false);
    if (!backend) return;
    setWorkspaces(await backend.listWorkspaces());
    await selectWorkspace(ws.id);
  }

  /** проект в архив: сессии переезжают, папка остаётся; окно подтверждения — своё */
  async function archiveWs(id: string) {
    if (!backend) return;
    try {
      await backend.archiveWorkspace(id);
    } catch (e) {
      setError(String(e));
      return;
    }
    setWorkspaces(await backend.listWorkspaces());
    setArchives(await backend.listArchives().catch(() => []));
    if (wsId === id) {
      setWsId(null);
      setSessions([]);
      setSessionId(null);
      setBlocks([]);
      loadedRef.current = null;
    }
  }

  async function restoreArch(id: string) {
    if (!backend) return;
    try {
      const wsBack = await backend.restoreWorkspace(id);
      setWorkspaces(await backend.listWorkspaces());
      setArchives(await backend.listArchives().catch(() => []));
      await selectWorkspace(wsBack.id);
    } catch (e) {
      setError(String(e));
    }
  }

  /** если удаляемая/архивируемая сессия открыта — выходим к панели проекта */
  function closeIfOpen(id: string) {
    if (sessionId !== id) return;
    setSessionId(null);
    setDraft(false);
    loadedRef.current = null;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    refreshProject(wsId);
  }

  async function archiveSessionNow(id: string) {
    if (!backend || !wsId) return;
    try {
      await backend.archiveSession(wsId, id);
    } catch (e) {
      setError(String(e));
      return;
    }
    closeIfOpen(id);
    setSessions(await backend.listSessions(wsId));
    setSessArchives(await backend.listArchivedSessions(wsId).catch(() => []));
  }

  async function deleteSessionNow(id: string) {
    if (!backend || !wsId) return;
    try {
      await backend.deleteSession(wsId, id);
    } catch (e) {
      setError(String(e));
      return;
    }
    closeIfOpen(id);
    setSessions(await backend.listSessions(wsId));
    setSessArchives(await backend.listArchivedSessions(wsId).catch(() => []));
  }

  async function restoreSessionNow(id: string) {
    if (!backend || !wsId) return;
    try {
      await backend.restoreSession(wsId, id);
    } catch (e) {
      setError(String(e));
      return;
    }
    setSessions(await backend.listSessions(wsId));
    setSessArchives(await backend.listArchivedSessions(wsId).catch(() => []));
  }

  async function patchSettings(mut: (s: GuiSettings) => GuiSettings) {
    if (!backend || !settings) return;
    const next = mut(structuredClone(settings));
    setSettings(next);
    await backend.saveSettings(next);
  }

  /** выбор модели в шапке чата: привязать к ТЕКУЩЕЙ сессии, а не ко всем сразу.
      Сессии ещё нет (черновик «Новый чат») — переключаем глобальную модель:
      первое сообщение создаст сессию уже с ней */
  async function bindSessionModel(providerId: string, modelId: string) {
    if (!backend || !wsId) return;
    if (!sessionId) {
      await patchSettings((s) => ({
        ...s,
        active_provider: providerId,
        selected_model: modelId,
        providers: s.providers.map((pr) => (pr.id === providerId ? { ...pr, selected_model: modelId } : pr)),
      }));
      return;
    }
    try {
      await backend.setSessionModel(wsId, sessionId, providerId, modelId);
      setSessions(await backend.listSessions(wsId));
    } catch (e) {
      setError(String(e));
    }
  }

  /** командная работа (суб-агенты) текущего чата: флаг в мета-строке сессии.
      Черновик «Новый чат» (сессии ещё нет) — локальное состояние: первое
      сообщение создаст сессию, и флаг сразу запишется в неё */
  async function toggleSessionSubagents(on: boolean) {
    if (!backend || !wsId) return;
    if (!sessionId) {
      setDraftTeam(on);
      return;
    }
    try {
      await backend.setSessionSubagents(wsId, sessionId, on);
      setSessions(await backend.listSessions(wsId));
    } catch (e) {
      setError(String(e));
    }
  }

  /** режим подтверждений текущего чата (щит у композера): флаг в мета-строке
      сессии, действует со следующего хода. Черновик — локальное состояние */
  async function setSessionApprovalMode(mode: "read" | "project" | "full") {
    if (!backend || !wsId) return;
    if (!sessionId) {
      setDraftMode(mode);
      return;
    }
    try {
      await backend.setSessionApprovalMode(wsId, sessionId, mode);
      setSessions(await backend.listSessions(wsId));
    } catch (e) {
      setError(String(e));
    }
  }

  /** подпись модели суб-агентов для строки композера: null — «та же, что в чате» */
  function subagentModelLabel(): string | null {
    const m = appCfg?.subagents?.model;
    if (!m || !settings) return null;
    const pr = settings.providers.find((p) => p.id === m.provider_id);
    const md = pr?.models.find((x) => x.id === m.model_id);
    if (!pr || !md) return null;
    return `${pr.name} · ${md.display || md.id}`;
  }

  /** API фоновых задач для полоски в шапке чата: стабилен, собран из backend */
  const bgApi = useMemo<BgApi | null>(
    () =>
      backend
        ? {
            list: () => backend.bgList(),
            stop: (id: string) => backend.bgStop(id),
            output: (id: string, tailLines?: number) => backend.bgOutput(id, tailLines),
          }
        : null,
    [backend],
  );

  /** открытие настроек: подтягиваем диск — `fetch_models` в ядре сам пишет
      слитые модели в settings.json, App без этого остался бы со старым списком */
  function openSettings() {
    setSettingsTab(undefined);
    setShowSettings(true);
    if (backend) backend.getSettings().then(setSettings).catch(() => {});
  }

  /** настройки сразу на нужной вкладке (например, «Ассистент» из панели ассистента) */
  function openSettingsAt(tab: SettingsTab) {
    setSettingsTab(tab);
    setShowSettings(true);
    if (backend) backend.getSettings().then(setSettings).catch(() => {});
  }

  /** правая панель подгоняется под окно: не больше 30% ширины и не больше места,
      оставшегося чату (минимум 460 px ленты) — иначе в не maximized окне она съедает чат */
  // потолок панели — остаток окна после сайдбара и минимальной ширины чата (460px);
  // чат колонка minmax(0, 1fr) — сжимается без поломки раскладки
  const inspRoom = Math.max(INSP.min, viewportW - sidebarW - 460);
  const inspShown = Math.min(inspW, inspRoom);

  return (
    <div
      className={panelOpen ? "app panel" : "app"}
      style={{ "--sidebar": `${sidebarW}px`, "--inspector": `${inspShown}px` } as CSSProperties}
    >
      {taskError && (
        <div
          className="warn-note"
          role="alert"
          style={{
            position: "fixed",
            top: 10,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 60,
            display: "flex",
            alignItems: "center",
            gap: 10,
            maxWidth: "82vw",
          }}
        >
          <span>
            ⚠ Задача «{taskError.title}» не выполнена: {taskError.error}
          </span>
          <button className="btn" onClick={() => setTaskError(null)}>
            скрыть
          </button>
        </div>
      )}
      <Sidebar
        workspaces={workspaces}
        activeId={wsId}
        sessions={sessions}
        activeSessionId={sessionId}
        subagents={subagents}
        onOpenSubagent={openSubAgent}
        onStopSubagent={stopSubagent}
        liveSessionId={running ? runSidRef.current : null}
        globalModel={globalModel}
        onSelect={(id) => {
          setDash(false);
          selectWorkspace(id);
        }}
        onAdd={() => setShowProject(true)}
        onArchive={(id) => setConfirmArchive(workspaces.find((w) => w.id === id) ?? null)}
        archives={archives}
        onRestoreArchive={restoreArch}
        onSelectSession={(id) => {
          setDash(false);
          selectSession(id);
        }}
        onNewSession={newSession}
        onBackToProjects={backToProjects}
        onExitSession={exitSession}
        sessionArchives={sessArchives}
        onArchiveSession={(id) => void archiveSessionNow(id)}
        onDeleteSession={(id) => setConfirmDel(sessions.find((s) => s.id === id) ?? null)}
        onRestoreSession={(id) => void restoreSessionNow(id)}
        onOpenSettings={openSettings}
        fake={settings?.fake ?? false}
        tauri={isTauri()}
        stt={sttDot(settings, sttStatus)}
        sttTitle={sttTitle(settings, sttStatus)}
        globalView={globalView}
        onOpenGlobal={(v) => {
          setDash(false);
          setGlobalView(v);
        }}
        dash={dash}
        onDash={() => {
          // «Главная» открывает дашборд и закрывает глобальную вкладку (это не переключатель)
          setDash(true);
          setGlobalView(null);
        }}
        onProjects={() => {
          setDash(false);
          backToProjects();
        }}
      />
      <div
        className="rz"
        title="тяни: сайдбар шире — чат уже, и наоборот"
        onPointerDown={(e) => resizeColumn(e, sidebarW, SID.min, SID.max, 1, setSidebarW, "moh.sidebar")}
      />
      {dash ? (
        /* мокап «Главная»: дашборд с hero, действиями, процессами, моделями и событиями */
        <Dashboard
          workspaces={workspaces}
          tasks={tasks}
          sessions={sessions}
          settings={settings}
          backend={backend}
          onNewProject={() => setShowProject(true)}
          onOpenSettings={openSettings}
          onOpenGlobal={(v) => {
            setDash(false);
            setGlobalView(v);
          }}
          onOpenWorkspace={(id) => {
            setDash(false);
            void selectWorkspace(id);
          }}
          onOpenSession={(id) => {
            setDash(false);
            void selectSession(id);
          }}
        />
      ) : globalView === "todo" && backend ? (
        <TodoPanel
          backend={backend}
          workspaces={workspaces}
          settings={settings}
          appCfg={appCfg}
          tasks={tasks}
          onChanged={() => refreshTasks()}
          onOpenSession={openTaskSession}
          onAppCfg={setAppCfg}
          activity={activity}
        />
      ) : globalView === "notes" && backend ? (
        <NotesPanel backend={backend} />
      ) : globalView === "secretary" && backend ? (
        <SecretaryPanel
          backend={backend}
          settings={settings}
          tasks={tasks}
          activity={activity}
          onOpenSession={openTaskSession}
          onOpenSettings={() => openSettingsAt("secretary")}
        />
      ) : globalView === "subagents" && backend ? (
        <SubAgentsPanel backend={backend} workspaces={workspaces} defaultWsId={wsId} onOpen={openSubAgent} />
      ) : globalView === "mcp" && backend ? (
        <McpSkillsPanel backend={backend} workspaceId={wsId} onOpenSkills={() => setSkillsOpen(true)} />
      ) : !wsId ? (
        /* мокап «Проекты»: без выбранного проекта в центре — сетка проектов */
        <ProjectsGrid
          workspaces={workspaces}
          tasks={tasks}
          onOpen={(id) => {
            setDash(false);
            void selectWorkspace(id);
          }}
          onAdd={() => setShowProject(true)}
        />
      ) : wsId && !sessionId && !draft ? (
        <ProjectPanel
          workspace={workspaces.find((w) => w.id === wsId) ?? null}
          settings={settings}
          info={projInfo}
          loading={projLoading}
          building={buildingDocs}
          error={error}
          readImage={backend && wsId ? (rel) => backend.readImage(wsId, rel).catch(() => null) : null}
          onStartChat={() => void newSession()}
          onBuild={(pr, m) => void buildDocs(pr, m)}
          onRefresh={() => refreshProject(wsId)}
          onBack={() => backToProjects()}
          tasks={tasks}
          globalQueueCount={tasks.filter((t) => t.queue_position != null).length}
          plan={sessionId ? planMap[sessionId] ?? null : null}
          onOpenSession={openTaskSession}
          onChanged={() => refreshTasks()}
          backend={backend}
          activity={activity}
        />
      ) : subChatId && backend && wsId ? (
        /* чат суб-агента как обычный: вместо чата, сессия остаётся открытой под ним */
        <SubAgentChat
          backend={backend}
          workspaceId={wsId}
          id={subChatId}
          onBack={() => setSubChatId(null)}
        />
      ) : (
        <Chat
          plan={sessionId ? planMap[sessionId] ?? null : null}
          blocks={blocks}
          newChat={!sessionId}
        running={running || taskRun}
        settings={viewSettings}
        error={error}
        workspaceName={workspaces.find((w) => w.id === wsId)?.name ?? null}
        workspacePath={workspaces.find((w) => w.id === wsId)?.path ?? null}
        workspaceIcon={workspaces.find((w) => w.id === wsId)?.icon ?? null}
        sessionTitle={sessions.find((s) => s.id === sessionId)?.title ?? null}
        profiles={profiles}
        profileId={sessions.find((s) => s.id === sessionId)?.profile ?? profileId ?? settings?.profile_id ?? null}
        profileLocked={Boolean(running || (blocks.length > 0) || (sessions.find((s) => s.id === sessionId)?.messages ?? 0) > 0)}
        panelOpen={panelOpen}
        workspaces={workspaces}
        activeWorkspaceId={wsId}
        onSend={send}
        filesSearch={backend ? (query, workspaceId) => backend.filesSearch(query, workspaceId) : undefined}
        queue={queue.filter((q) => q.sessionId === sessionId)}
        onEnqueue={enqueue}
        onQueueRemove={queueRemove}
        onQueueForce={queueForce}
        onAbort={abort}
        mic={backend ? { start: backend.micStart, stop: backend.micStop } : null}
        stt={backend ? (wavB64: string) => backend.sttTranscribe(wavB64) : null}
        readImage={
          backend && wsId
            ? (rel) => backend.readImage(wsId, rel).catch(() => null)
            : null
        }
        metrics={metrics}
        report={ctxReport}
        onReport={() => refreshReport(wsId, sessionId)}
        onCompact={() => void manualCompact()}
        skills={skills}
        onOpenSkills={() => setSkillsOpen(true)}
        onAnswer={(id, answer) => void answerQuestion(id, answer)}
        onAnswerApproval={(id, allow, scope) => void answerApproval(id, allow, scope)}
        onOpenSettings={openSettings}
        onTogglePanel={() => setPanelOpen((v) => !v)}
        onReasoningMode={(m) => patchSettings((s) => ({ ...s, reasoning_mode: m }))}
        onReasoningLevel={(level) =>
          patchSettings((s) => ({
            ...s,
            providers: s.providers.map((pr) =>
              pr.id !== activeProviderId
                ? pr
                : {
                    ...pr,
                    models: pr.models.map((mm) => (mm.id !== activeModelId ? mm : { ...mm, reasoning_selected: level })),
                  }
            ),
          }))
        }
        onReasoningEnabled={(on) =>
          patchSettings((s) => ({
            ...s,
            providers: s.providers.map((pr) =>
              pr.id !== activeProviderId
                ? pr
                : {
                    ...pr,
                    models: pr.models.map((mm) =>
                      mm.id !== activeModelId ? mm : { ...mm, reasoning_enabled: on, reasoning_selected: on ? null : "off" }
                    ),
                  }
            ),
          }))
        }
        onToggleShowReasoning={() => patchSettings((s) => ({ ...s, show_reasoning: !s.show_reasoning }))}
          onPickWorkspace={(id) => (id ? void selectWorkspace(id) : backToProjects())}
          onPickProfile={(id) => void pickProfile(id)}
          onPickModel={(providerId, modelId) => void bindSessionModel(providerId, modelId)}
          subagentsOn={sessionId ? (sessions.find((s) => s.id === sessionId)?.subagents ?? false) : draftTeam}
          onToggleSubagents={backend ? (on) => void toggleSessionSubagents(on) : undefined}
          approvalMode={
            sessionId
              ? (sessions.find((s) => s.id === sessionId)?.approval_mode ?? "project")
              : draftMode
          }
          onApprovalMode={backend ? (m) => void setSessionApprovalMode(m) : undefined}
          subagentModelLabel={subagentModelLabel()}
          bg={bgApi}
          subagentBar={
            sessionId
              ? {
                  items: subagents
                    .filter((s) => s.parent_session === sessionId)
                    .map((s) => ({ id: s.id, name: s.name, status: s.status })),
                  onOpen: openSubAgent,
                  onStop: stopSubagent,
                }
              : null
          }
          readAttachment={backend ? (path: string) => backend.readAttachment(path, wsId) : undefined}
          onPreviewText={(a) => {
            setAttPreview(a);
            setPanelOpen(true);
          }}
          onReveal={backend ? (path: string) => void backend.revealInExplorer(path, wsId) : undefined}
        />
      )}
      {skillsOpen && backend && (
        <SkillsPanel
          backend={backend}
          workspaceId={wsId}
          workspaceName={workspaces.find((w) => w.id === wsId)?.name ?? null}
          onClose={() => setSkillsOpen(false)}
        />
      )}
      <div
        className={panelOpen ? "rz" : "rz off"}
        title="тяни: панель шире — чат уже (под окно автоматически)"
        onPointerDown={(e) =>
          resizeColumn(e, inspShown, INSP.min, Math.min(INSP.max, inspRoom), -1, setInspW, "moh.inspector")
        }
      />
      <Inspector
        stats={stats}
        running={running}
        liveRate={liveRate}
        blocks={blocks}
        settings={viewSettings}
        workspace={workspaces.find((w) => w.id === wsId) ?? null}
        session={sessions.find((s) => s.id === sessionId) ?? null}
        profiles={profiles}
        tasks={tasks}
        sessions={sessions}
        open={panelOpen}
        files={files}
        onRefresh={() => refreshFiles(wsId)}
        readFileText={backend && wsId ? (rel: string) => backend.readTextFile(wsId, rel) : null}
        readFileImage={backend && wsId ? (rel: string) => backend.readImage(wsId, rel) : null}
        browserNavigate={backend ? (url: string) => backend.browserNavigate(url) : null}
        browserBack={backend ? () => backend.browserBack() : null}
        browserForward={backend ? () => backend.browserForward() : null}
        browserReload={backend ? () => backend.browserReload() : null}
        browserCurrentUrl={backend ? () => backend.browserCurrentUrl() : null}
        browserSlot={backend ? (slot, visible) => backend.browserSlot(slot, visible) : null}
        attPreview={attPreview}
        bg={bgApi}
        onHide={() => setPanelOpen(false)}
      />
      {/* персонаж — оверлей поверх UI; клики проходят мимо, кроме самой модели */}
      <PetOverlay />
      {showSettings && settings && backend && (
        <Settings
          settings={settings}
          backend={backend}
          onClose={() => {
            setShowSettings(false);
            // код сопряжения не должен жить после закрытия настроек
            backend.phoneRevokeOffer().catch(() => {});
          }}
          onSaved={(s) => setSettings(s)}
          appCfg={appCfg}
          onAppCfgSaved={setAppCfg}
          initialTab={settingsTab}
          auditScope={{ workspaceId: wsId, sessionId }}
        />
      )}
      {showProject && backend && (
        <ProjectDialog backend={backend} onClose={() => setShowProject(false)} onCreated={createdProject} />
      )}

      {confirmArchive && (
        <ConfirmModal
          title="Архивировать проект?"
          body={`«${confirmArchive.name}» уйдёт из списка, а его сессии и записи голоса переедут в архив (папка проекта останется на месте). Вернуть можно там же, в разделе «Архив».`}
          confirmLabel="В архив"
          busyLabel="архивирую…"
          danger
          onClose={() => setConfirmArchive(null)}
          onConfirm={async () => {
            await archiveWs(confirmArchive.id);
            setConfirmArchive(null);
          }}
        />
      )}

      {confirmDel && (
        <ConfirmModal
          title="Удалить сессию?"
          body={`«${confirmDel.title}» (${confirmDel.messages} сообщ.) будет удалена безвозвратно. Медиа (голос, картинки) останутся в папке данных. Нужна пауза — лучше «в архив».`}
          confirmLabel="Удалить"
          busyLabel="удаляю…"
          danger
          onClose={() => setConfirmDel(null)}
          onConfirm={async () => {
            await deleteSessionNow(confirmDel.id);
            setConfirmDel(null);
          }}
        />
      )}

      {/* уведомления ядра: «ждёт ответа» / «ответ готов» / «задача выполнена» */}
      <Toasts backend={backend} />
    </div>
  );
}
