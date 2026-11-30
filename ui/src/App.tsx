import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";
import { isTauri, makeBackend, type Backend } from "./lib/bridge";
import { applyUiPrefs } from "./lib/ui";
import type { ArchivedWorkspace, Attachment, Block, ContextReport, GuiSettings, MohEvent, Profile, ProjectInfo, SessionMeta, SessionMetrics, TurnStats, Workspace } from "./types";
import { answerRate, fmtTok } from "./lib/format";
import ProjectDialog from "./components/ProjectDialog";
import ProjectPanel from "./components/ProjectPanel";
import ConfirmModal from "./components/ConfirmModal";
import Sidebar from "./components/Sidebar";
import Chat from "./components/Chat";
import Inspector from "./components/Inspector";
import Settings from "./components/Settings";

let nextId = 1;
const nid = () => nextId++;
const demoWanted = new URLSearchParams(window.location.search).get("demo") === "1";

/** пределы ручек: правая панель раскрывается широко (там статистика, инструменты, файлы) */
const SID = { min: 220, max: 520, dflt: 268 };
const INSP = { min: 240, max: 900, dflt: 320 };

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

export default function App() {
  const [backend, setBackend] = useState<Backend | null>(null);
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [wsId, setWsId] = useState<string | null>(null);
  const [sessions, setSessions] = useState<SessionMeta[]>([]);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [blocks, setBlocks] = useState<Block[]>([]);
  const [running, setRunning] = useState(false);
  const [stats, setStats] = useState<TurnStats | null>(null);
  /** сводка по сессии для нижней панели метрик */
  const [metrics, setMetrics] = useState<SessionMetrics | null>(null);
  /** структура контекста (системный промпт / тулы / история / конспект) от ядра */
  const [ctxReport, setCtxReport] = useState<ContextReport | null>(null);
  /** панель проекта: инфо о папке, когда сессия ещё не открыта */
  const [projInfo, setProjInfo] = useState<ProjectInfo | null>(null);
  const [projLoading, setProjLoading] = useState(false);
  const [buildingDocs, setBuildingDocs] = useState(false);
  const [settings, setSettings] = useState<GuiSettings | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  /** профиль для ещё не начатых чатов (после первого сообщения берётся из сессии) */
  const [profileId, setProfileId] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [showProject, setShowProject] = useState(false);
  const [panelOpen, setPanelOpen] = useState(false);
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
  /** проект, для которого открыто окно подтверждения архивации */
  const [confirmArchive, setConfirmArchive] = useState<Workspace | null>(null);

  // live streaming counters for the inspector
  const live = useRef({ startedAt: 0, answerChars: 0, reasoningChars: 0, phase: "" });
  /** история уже подтянута для этой сессии — чтобы не перечитывать диск на каждый чих */
  const loadedRef = useRef<string | null>(null);
  /** сессия, в которой сейчас идёт ход: её историю не перечитываем */
  const runSidRef = useRef<string | null>(null);
  /** подписка на события живёт один рендер — проект и сборку читаем через refs */
  const wsIdRef = useRef<string | null>(null);
  wsIdRef.current = wsId;
  const docsRef = useRef(false);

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

  useEffect(() => {
    if (!backend) return;
    return backend.onEvent((e) => applyEvent(e));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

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
    setWsId(null);
    setSessions([]);
    setSessionId(null);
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

  /** что известно о проекте с диска: README, стек, карта, команды, скриншоты, Project_Docs */
  function refreshProject(w: string | null) {
    if (!backend || !w) {
      setProjInfo(null);
      return;
    }
    setProjLoading(true);
    backend
      .projectInfo(w)
      .then(setProjInfo)
      .catch(() => setProjInfo(null))
      .finally(() => setProjLoading(false));
  }

  /** «собрать информацию о проекте»: ход агента под выбранной моделью, прогресс в чате */
  async function buildDocs(providerId: string | null, modelId: string | null) {
    if (!backend || !wsId || buildingDocs) return;
    let sid: string;
    try {
      const created = await backend.createSession(wsId, "документация проекта", profileId ?? settings?.profile_id);
      setSessions(await backend.listSessions(wsId));
      setSessionId(created.id);
      sid = created.id;
    } catch (err) {
      setError(String(err));
      return;
    }
    loadedRef.current = sid;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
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
    setWsId(id);
    setSessionId(null);
    loadedRef.current = null;
    setBlocks([]);
    setStats(null);
    setMetrics(null);
    setCtxReport(null);
    setError(null);
    if (!backend) return;
    // список сессий показываем, но саму сессию НЕ открываем: чат пустой до выбора
    setSessions(await backend.listSessions(id));
    refreshProject(id);
  }

  /** клик по сессии открывает её историю; повторный клик по уже открытой — ничего не делает */
  async function selectSession(id: string) {
    if (!backend || !wsId) return;
    if (id === sessionId) return; // уже открыта: не перезагружаем и не моргаем пустым чатом
    if (running && runSidRef.current === id) return; // активный ход не перезаписываем
    loadedRef.current = id;
    setSessionId(id);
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
    } catch (e) {
      setError(`сессия не загрузилась: ${String(e)}`);
    }
  }

  // выбор сессии = загрузка её истории с диска (иначе чат выглядит пустым)
  useEffect(() => {
    if (!backend || !wsId || !sessionId) return;
    if (loadedRef.current === sessionId) return;
    loadedRef.current = sessionId;
    if (running && runSidRef.current === sessionId) return; // ход идёт: блоки уже собираются из событий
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
        setBlocks(raw.map((b) => ({ ...b, id: nid() })));
      })
      .catch((e) => {
        if (alive) setError(`сессия не загрузилась: ${String(e)}`);
        if (alive) setBlocks([]);
      });
    return () => {
      alive = false;
    };
  }, [backend, wsId, sessionId, running]);

  function applyEvent(e: MohEvent) {
    setError(null);
    switch (e.type) {
      case "round":
        setBlocks((b) => [...b, { kind: "round", id: nid(), meta: { round: e.round } }]);
        break;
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
      case "compact_start":
        setBlocks((b) => [
          ...b,
          { kind: "compact", id: nid(), text: `сжимаю контекст: ${e.messages} сообщений…`, meta: { done: false } },
        ]);
        break;
      case "compact_end": {
        const line = `контекст сжат: ${e.messages} сообщений → конспект ~${fmtTok(e.summary_tokens)} ток., освобождено ~${fmtTok(Math.max(0, e.freed_tokens - e.summary_tokens))} ток. · ${(e.ms / 1000).toFixed(1)} с`;
        setBlocks((b) => {
          const idx = [...b].reverse().findIndex((x) => x.kind === "compact" && !x.meta?.done);
          if (idx < 0) return [...b, { kind: "compact", id: nid(), text: line, meta: { done: true } }];
          const i = b.length - 1 - idx;
          const copy = [...b];
          copy[i] = { ...copy[i], text: line, meta: { done: true } };
          return copy;
        });
        refreshReport(wsId, sessionId);
        break;
      }
      case "turn_end": {
        const s = e.stats;
        setStats(s);
        setBlocks((b) => [
          ...b,
          {
            kind: "turn",
            id: nid(),
            meta: {
              total_ms: s.total_ms,
              ttft_ms: s.ttft_ms,
              tok_per_sec: s.provider_tok_per_sec > 0 ? s.provider_tok_per_sec : answerRate(s),
              answer_tokens: s.completion_tokens - s.reasoning_tokens,
              completion_tokens: s.completion_tokens,
              prompt_tokens: s.prompt_tokens,
              cached_tokens: s.cached_tokens ?? 0,
              context_tokens: s.context_tokens ?? 0,
              finish: s.finish ?? "",
              rounds: s.rounds,
              steps: s.tool_calls,
              compacted: Boolean(s.compacted),
            },
          },
        ]);
        setMetrics((m) => {
          const budget = settings?.context_budget_tokens ?? 0;
          const base =
            m ?? {
              turns: 0,
              steps: 0,
              promptTokens: 0,
              completionTokens: 0,
              cachedTokens: 0,
              llmMs: 0,
              toolsMs: 0,
              contextBudget: budget,
              hasStats: true,
              contextTokens: 0,
              lastTurn: null,
            };
          return {
            turns: base.turns + 1,
            steps: base.steps + s.tool_calls,
            promptTokens: base.promptTokens + s.prompt_tokens,
            completionTokens: base.completionTokens + s.completion_tokens,
            cachedTokens: base.cachedTokens + (s.cached_tokens ?? 0),
            llmMs: base.llmMs + s.reasoning_ms + s.answer_ms,
            toolsMs: base.toolsMs + s.tools_ms,
            contextBudget: budget,
            contextTokens: s.context_tokens ?? s.prompt_tokens,
            hasStats: true,
            lastTurn: s,
          };
        });
        refreshReport(wsId, sessionId);
        break;
      }
      case "done": {
        setRunning(false);
        runSidRef.current = null;
        if (e.error) setError(e.error);
        const w = wsIdRef.current;
        if (w && backend) backend.listSessions(w).then(setSessions);
        if (docsRef.current) {
          docsRef.current = false;
          setBuildingDocs(false);
          refreshProject(w);
        }
        break;
      }
    }
  }

  /** локальная остановка: разблокирует композер, ядро может ещё дописывать ход */
  function stop() {
    if (!running) return;
    setRunning(false);
    runSidRef.current = null;
    setError("ход остановлен локально — ядро может ещё дописывать ответ в сессию");
  }

  /** ручное сжатие контекста: `/compact` в поле ввода */
  async function manualCompact() {
    if (!backend || !wsId || !sessionId) {
      setError("нечего сжимать: чат ещё не начат");
      return;
    }
    try {
      setBlocks((b) => [...b, { kind: "compact", id: nid(), text: "сжимаю контекст по команде…", meta: { done: false } }]);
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
    } catch (e) {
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

  async function send(text: string, attachments: Attachment[] = []) {
    if (!backend) {
      setError("нет соединения с ядром — перезапусти npm run tauri dev");
      return;
    }
    if (!wsId) {
      setError("не выбран проект");
      return;
    }
    if (!text.trim() && attachments.length === 0) return;
    if (running) return;

    // `/compact` — служебная команда: сжимает контекст, ход не запускается
    if (text.trim() === "/compact" && attachments.length === 0) {
      await manualCompact();
      return;
    }

    // в пустом проекте первое сообщение само создаёт сессию
    let sid = sessionId;
    if (!sid) {
      try {
        const created = await backend.createSession(wsId, undefined, profileId ?? settings?.profile_id);
        setSessions(await backend.listSessions(wsId));
        setSessionId(created.id);
        sid = created.id;
      } catch (err) {
        setError(String(err));
        return;
      }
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
    runSidRef.current = sid;
    setStats(null);
    setMetrics(null);
    live.current = { startedAt: 0, answerChars: 0, reasoningChars: 0, phase: "" };
    try {
      await backend.runTurn(wsId, sid, text, attachments);
    } catch (err) {
      setError(String(err));
      setRunning(false);
      runSidRef.current = null;
    }
  }

  const liveRate = useMemo(() => {
    if (!running || !live.current.startedAt) return 0;
    const ms = Date.now() - live.current.startedAt;
    const tokens = (live.current.phase === "answer" ? live.current.answerChars : live.current.reasoningChars) / 4;
    return ms > 200 ? (tokens * 1000) / ms : 0;
  }, [running, blocks]);

  // активная модель: уровень раздумий выбирается у каждой модели свой
  const activeProviderId = useMemo(() => {
    if (!settings) return null;
    return settings.providers.find((p) => p.id === settings.active_provider)?.id ?? settings.providers[0]?.id ?? null;
  }, [settings]);
  const activeModelId = useMemo(() => {
    if (!settings) return null;
    const p = settings.providers.find((x) => x.id === activeProviderId);
    return settings.selected_model ?? p?.selected_model ?? p?.models[0]?.id ?? null;
  }, [settings, activeProviderId]);

  async function newSession() {
    if (!backend || !wsId) return;
    const s = await backend.createSession(wsId, undefined, profileId ?? settings?.profile_id);
    setSessions(await backend.listSessions(wsId));
    setSessionId(s.id);
    setBlocks([]);
    setStats(null);
    setMetrics(null);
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

  async function patchSettings(mut: (s: GuiSettings) => GuiSettings) {
    if (!backend || !settings) return;
    const next = mut(structuredClone(settings));
    setSettings(next);
    await backend.saveSettings(next);
  }

  /** правая панель подгоняется под окно: не больше 30% ширины и не больше места,
      оставшегося чату (минимум 460 px ленты) — иначе в не maximized окне она съедает чат */
  const inspRoom = Math.max(INSP.min, Math.min(Math.round(viewportW * 0.3), viewportW - sidebarW - 460));
  const inspShown = Math.min(inspW, inspRoom);

  return (
    <div
      className={panelOpen ? "app panel" : "app"}
      style={{ "--sidebar": `${sidebarW}px`, "--inspector": `${inspShown}px` } as CSSProperties}
    >
      <Sidebar
        workspaces={workspaces}
        activeId={wsId}
        sessions={sessions}
        activeSessionId={sessionId}
        model={settings?.selected_model ?? "—"}
        onSelect={selectWorkspace}
        onAdd={() => setShowProject(true)}
        onArchive={(id) => setConfirmArchive(workspaces.find((w) => w.id === id) ?? null)}
        archives={archives}
        onRestoreArchive={restoreArch}
        onSelectSession={selectSession}
        onNewSession={newSession}
        onBackToProjects={backToProjects}
        onOpenSettings={() => setShowSettings(true)}
        fake={settings?.fake ?? false}
        tauri={isTauri()}
      />
      <div
        className="rz"
        title="тяни: сайдбар шире — чат уже, и наоборот"
        onPointerDown={(e) => resizeColumn(e, sidebarW, SID.min, SID.max, 1, setSidebarW, "moh.sidebar")}
      />
      {wsId && !sessionId ? (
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
        />
      ) : (
        <Chat
          blocks={blocks}
        running={running}
        settings={settings}
        error={error}
        workspaceName={workspaces.find((w) => w.id === wsId)?.name ?? null}
        sessionTitle={sessions.find((s) => s.id === sessionId)?.title ?? null}
        profiles={profiles}
        profileId={sessions.find((s) => s.id === sessionId)?.profile ?? profileId ?? settings?.profile_id ?? null}
        profileLocked={Boolean(running || (blocks.length > 0) || (sessions.find((s) => s.id === sessionId)?.messages ?? 0) > 0)}
        panelOpen={panelOpen}
        workspaces={workspaces}
        activeWorkspaceId={wsId}
        onSend={send}
        onAbort={stop}
        mic={backend ? { start: backend.micStart, stop: backend.micStop } : null}
        readImage={
          backend && wsId
            ? (rel) => backend.readImage(wsId, rel).catch(() => null)
            : null
        }
        metrics={metrics}
        report={ctxReport}
        onReport={() => refreshReport(wsId, sessionId)}
        onCompact={() => void manualCompact()}
        onOpenSettings={() => setShowSettings(true)}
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
          onPickModel={(providerId, modelId) =>
            void patchSettings((s) => ({ ...s, active_provider: providerId, selected_model: modelId }))
          }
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
        settings={settings}
        workspace={workspaces.find((w) => w.id === wsId) ?? null}
        session={sessions.find((s) => s.id === sessionId) ?? null}
        profiles={profiles}
        open={panelOpen}
      />
      {showSettings && settings && backend && (
        <Settings
          settings={settings}
          backend={backend}
          onClose={() => setShowSettings(false)}
          onSaved={(s) => setSettings(s)}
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
    </div>
  );
}
