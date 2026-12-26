import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent, type ReactNode } from "react";
import type { Attachment, Block, ContextReport, FileHit, GenUISettings, GuiSettings, ModelInfo, PlanStep, PlanSummary, Profile, QueuedMsg, QuestionItem, SessionMetrics, SkillEntry, SttTranscript, TurnStats, Workspace } from "../types";
import { GenuiCard } from "./Genui";
import { splitSegments } from "../lib/genui";
import { composerInsert, modelHears } from "../lib/stt";
import { fmtBytes, fmtMs, fmtRate, fmtTok, oneLine } from "../lib/format";
import { useChatWidth } from "../lib/chatWide";
import BgJobs, { type BgApi } from "./BgJobs";
import { describeCommand } from "../lib/cmd";
import { slashCandidates, slashTail, type SlashCandidate } from "../lib/skills";
import { atTail, midLabel, type AtTail } from "../lib/completion";
import { CompletionPopup } from "./CompletionPopup";
import { acceptedBy, activeModel, attachPath, fromFile, silentWav, stamp } from "../lib/attachments";
import { contextSource } from "../lib/context";
import { diffCounts, diffLines, trimDiff } from "../lib/diff";
import type { MicApi } from "../lib/bridge";
import brandUrl from "../assets/brand.png";

/** Что произойдёт с записью после отправки — подсказка в поле ввода. */
function voiceHint(s: GuiSettings | null, model: ModelInfo | null): string {
  if (modelHears(model)) return "модель слышит аудио — запись уйдёт как есть";
  const m = s?.stt?.mode ?? "off";
  if (!s?.stt?.enabled || m === "off") return "запись уйдёт вложением (STT выключен)";
  return m === "insert"
    ? "транскрипт ляжет в поле ввода — поправь и отправь"
    : "агент расшифрует запись сам инструментом transcribe";
}
import ModelPicker from "./ModelPicker";
import PhotoLightbox from "./PhotoLightbox";
import PlanWidget from "./PlanWidget";
import MessageNav from "./MessageNav";
import { SkillIcon } from "./SkillIcon";
import {
  BrainIcon,
  MicIcon,
  PaperclipIcon,
  SendIcon,
  StopIcon,
  UserGroupIcon,
  ZapIcon,
  ShieldIcon,
} from "./ComposerIcons";
import { ChevronDownIcon } from "./NavIcons";

/** Заголовок сессии в шапке: максимум 20 символов с многоточием. */
function shortTitle(t: string): string {
  return t.length > 20 ? `${t.slice(0, 20)}…` : t;
}

interface Props {
  blocks: Block[];
  running: boolean;
  /** экран «новый чат»: названия чата ещё нет (это не чат), над полем
   *  ввода — выбор проекта и профиля; шапка открытого чата скрыта */
  newChat?: boolean;
  settings: GuiSettings | null;
  error: string | null;
  workspaceName: string | null;
  workspacePath: string | null;
  workspaceIcon: string | null;
  sessionTitle: string | null;
  panelOpen: boolean;
  workspaces: Workspace[];
  activeWorkspaceId: string | null;
  profiles: Profile[];
  profileId: string | null;
  /** профиль меняется только до первого сообщения чата */
  profileLocked: boolean;
  onSend: (text: string, attachments: Attachment[]) => void;
  /** `@`-автодополнение: поиск файлов workspace (обёртка над backend.filesSearch) */
  filesSearch?: (query: string, workspaceId: string) => Promise<FileHit[]>;
  /** очередь сообщений: ввод во время хода становится в очередь, а не блокировкой */
  queue: QueuedMsg[];
  onEnqueue: (text: string, attachments: Attachment[]) => void;
  onQueueRemove: (id: string) => void;
  /** принудительная отправка выбранного из очереди (остановить ход и отправить сейчас) */
  onQueueForce: (id: string) => void;
  /** остановка текущего хода (локально: ядро может ещё дописывать) */
  onAbort: () => void;
  onOpenSettings: () => void;
  onTogglePanel: () => void;
  /** общий уровень размышлений по умолчанию (для моделей без своего выбора) */
  onReasoningMode: (mode: string | null) => void;
  /** уровень размышлений активной модели: имя уровня, "off" или null («авто») */
  onReasoningLevel: (level: string | null) => void;
  /** размышления у модели целиком: включить / выключить */
  onReasoningEnabled: (on: boolean) => void;
  onToggleShowReasoning: () => void;
  onPickWorkspace: (id: string | null) => void;
  onPickProfile: (id: string) => void;
  /** выбор модели: делает провайдера активным и ставит модель */
  onPickModel: (providerId: string, modelId: string) => void;
  /** нативная запись микрофона (cpal); null — микрофон недоступен */
  mic: MicApi | null;
  /** STT-сервер: WAV base64 → текст; нет — движок не подключён */
  stt?: ((wavB64: string) => Promise<SttTranscript>) | null;
  /** превью PNG из папки проекта (screenshot-инструмент пишет shots/*.png) */
  readImage: ((rel: string) => Promise<string | null>) | null;
  /** сводка за сессию для нижней панели метрик */
  metrics: SessionMetrics | null;
  /** структура контекста от ядра (для подробного меню панели) */
  report: ContextReport | null;
  /** пересчитать структуру контекста (кнопка в меню) */
  onReport: () => void;
  /** ручное сжатие контекста (кнопка в меню и `/compact`) */
  onCompact: () => void;
  /** скилы проекта для автодополнения `/` в поле ввода */
  skills?: SkillEntry[];
  /** открыть менеджер скилов (кнопка с иконкой SkillIcon) */
  onOpenSkills?: () => void;
  /** ответ на вопрос `ask_user`: вариант (или несколько) либо свой текст */
  onAnswer?: (id: string, answers: Record<string, string>) => void;
  /** решение по подтверждению policy-движка (этап 6): allow — разрешить вызов;
   *  scope — запомнить авто-одобрение ("session" / "window") */
  onAnswerApproval?: (id: string, allow: boolean, scope?: "session" | "turn") => void;
  /** план сессии (задача 41226): сворачиваемый виджет «To-dos» над лентой */
  plan?: { steps: PlanStep[]; summary: PlanSummary } | null;
  /** командная работа (суб-агенты) этого чата: null — данные ещё не загружены */
  subagentsOn?: boolean | null;
  /** переключить командную работу: флаг пишется в мета-строку сессии */
  onToggleSubagents?: (on: boolean) => void;
  /** режим подтверждений этого чата: "read" | "project" | "full";
   *  по умолчанию — "project" (запись в папку проекта) */
  approvalMode?: "read" | "project" | "full";
  /** сменить режим подтверждений: флаг пишется в мета-строку сессии,
   *  следующий ход пойдёт уже с новым режимом */
  onApprovalMode?: (mode: "read" | "project" | "full") => void;
  /** подпись модели суб-агентов: null — «та же, что в чате» */
  subagentModelLabel?: string | null;
  /** фоновые задачи (bg_exec): полоска в шапке сессии; null — не показывать */
  bg?: BgApi | null;
  /** чипы суб-агентов текущей сессии: onOpen открывает чат суб-агента,
   *  onStop останавливает исполняющегося; пусто/null — полоска не рисуется */
  subagentBar?: {
    items: { id: string; name: string; status: string }[];
    onOpen: (id: string) => void;
    onStop: (id: string) => void;
  } | null;
  /** `@путь` → прочитать файл с диска как вложение (backend.readAttachment);
   *  нет — выбор файла из @-попапа не прикрепляется */
  readAttachment?: (path: string) => Promise<Attachment | null>;
  /** текстовое вложение → превью в правой панели (Inspector): клик по вложению
   *  в таймлайне и в чипах композера, автооткрытие при прикреплении через `@` */
  onPreviewText?: (a: Attachment) => void;
  /** «Открыть в проводнике»: файл с path на диске (backend.revealInExplorer) */
  onReveal?: (path: string) => void;
}

/** очередь сообщений композера: ➤ — отправить принудительно, ✕ — убрать из очереди */
export function QueueList({
  queue,
  onRemove,
  onForce,
}: {
  queue: QueuedMsg[];
  onRemove: (id: string) => void;
  onForce: (id: string) => void;
}) {
  if (!queue.length) return null;
  return (
    <div className="queue-row" title="очередь сообщений: отправятся по порядку после текущего хода">
      {queue.map((q, i) => (
        <div key={q.id} className="queue-item">
          <span className="qi">{i + 1}</span>
          <span className="qt" title={q.text}>{oneLine(q.text)}</span>
          {q.attachments.length > 0 && <span className="qa">📎 {q.attachments.length}</span>}
          <button className="qf" title="отправить принудительно: остановить текущий ход и отправить это сообщение" onClick={() => onForce(q.id)}>
            ➤
          </button>
          <button className="qx" title="убрать из очереди" onClick={() => onRemove(q.id)}>
            ✕
          </button>
        </div>
      ))}
    </div>
  );
}

const HINTS = [
  "Объясни разницу между mutex и rwlock в Rust",
  "Напиши обработчик ошибок для async fn",
  "Найди в README места, где нужна проверка",
];

/** три уровня подтверждений сессии (селектор у композера): флаг `approval_mode`
 *  в мета-строке сессии; режим действует со следующего хода */
const APPROVAL_MODES: { id: "read" | "project" | "full"; label: string; note: string }[] = [
  {
    id: "read",
    label: "Только чтение",
    note: "чтение и списки проходят сами; всё остальное — с подтверждением",
  },
  {
    id: "project",
    label: "Запись в папку проекта",
    note: "чтение и запись внутри проекта — сами; вопросы только про то, что вне рабочей папки",
  },
  {
    id: "full",
    label: "Фулл доступ",
    note: "все инструменты без вопросов",
  },
];

/** оконный рендеринг ленты: сколько последних блоков держим в DOM — остальное
 *  подгружается при прокрутке к верху, чтобы длинная история не тормозила UI */
const BLOCK_WINDOW = 80;
/** порог от верха ленты (px): раньше этого места старые блоки не грузим */
const PRELOAD_TOP = 400;

export default function Chat(p: Props) {
  const width = useChatWidth("moh.chatWidth");
  const [draft, setDraft] = useState("");
  /** автодополнение `/`: текущий токен + позиция `/` в строке, и индекс выбранного */
  const [slash, setSlash] = useState<{ token: string; start: number } | null>(null);
  const [slashIdx, setSlashIdx] = useState(0);
  const slashCands = useMemo(
    () => (slash ? slashCandidates(slash.token, p.skills ?? []) : []),
    [slash, p.skills],
  );
  /** вставка выбранного кандидата: заменяем `/токен` на команду + пробел */
  const applySlash = (c: SlashCandidate) => {
    const t = slash;
    setSlash(null);
    setSlashIdx(0);
    if (!t) return;
    const before = draft.slice(0, t.start);
    const after = draft.slice(t.start + t.token.length + 1);
    setDraft(`${before}${c.cmd} ${after}`);
  };
  // ── `@`-автодополнение файлов: попап с тем же механическим набором, что и у `/` ──
  const [fileTok, setFileTok] = useState<AtTail | null>(null);
  const [fileHits, setFileHits] = useState<FileHit[]>([]);
  const [fileIdx, setFileIdx] = useState(0);
  const [fileLoading, setFileLoading] = useState(false);
  /** requestId: ответ устаревших запросов (быстрый набор) отбрасывается */
  const fileReq = useRef(0);
  /** кеш последних запросов (до 50, LRU): повторный тот же токен не дёргает бэкенд */
  const fileCache = useRef<Map<string, FileHit[]>>(new Map());

  /** убрать `@токен` из черновика: `start` — позиция `@`, `token` — текст после `@`.
   *  Соседние пробелы схлопываются, чтобы не осталось двойных пробелов. */
  function dropAtToken(start: number, token: string) {
    const before = draft.slice(0, start).replace(/\s+$/, "");
    const after = draft.slice(start + token.length + 1).replace(/^\s+/, "");
    setDraft(before && after ? `${before} ${after}` : before || after);
  }

  /** `@путь` → вложение: ядро читает файл с диска (backend.readAttachment),
   *  чип встаёт в список вложений; не подошёл тип/размер — понятная подсказка.
   *  Текстовое вложение сразу открывается превью в правой панели. */
  async function attachFromPath(path: string) {
    if (!p.readAttachment) return;
    let att: Attachment | null = null;
    try {
      att = await p.readAttachment(path);
    } catch {
      att = null;
    }
    if (!att) {
      setNote(`«${path}» не прикреплён: тип не поддерживается или крупнее лимита (картинки/аудио 4 МБ, текст 200 КБ)`);
      return;
    }
    setAttachments((x) => [...x, att]);
    if (att.kind === "text") p.onPreviewText?.(att);
  }

  /** Enter/Tab при открытом @-попапе с пустым списком: прикреплён набранный
   *  полностью `@путь` (токен убирается из черновика) */
  function attachTypedPath() {
    if (!fileTok?.token) return;
    const tok = fileTok;
    setFileTok(null);
    setFileHits([]);
    dropAtToken(tok.start, tok.token);
    void attachFromPath(attachPath(tok.token, p.workspacePath));
  }

  /** выбор файла из @-попапа: `@токен` становится вложением, а не путём в тексте */
  const applyFile = (hit: FileHit) => {
    const t = fileTok;
    setFileTok(null);
    setFileHits([]);
    setFileIdx(0);
    if (!t) return;
    dropAtToken(t.start, t.token);
    void attachFromPath(attachPath(hit.path, p.workspacePath));
  };

  useEffect(() => {
    if (!fileTok) return;
    const wsId = p.activeWorkspaceId;
    if (!wsId || !p.filesSearch) {
      setFileHits([]);
      return;
    }
    const key = `${wsId}|${fileTok.token.toLowerCase()}`;
    const cached = fileCache.current.get(key);
    if (cached) {
      setFileHits(cached);
      setFileIdx(0);
      return;
    }
    const req = ++fileReq.current;
    const timer = window.setTimeout(async () => {
      setFileLoading(true);
      try {
        const hits = await p.filesSearch!(fileTok.token, wsId);
        if (req !== fileReq.current) return; // пришёл устаревший ответ — не трогаем UI
        fileCache.current.delete(key); // LRU: свежие — в конце
        fileCache.current.set(key, hits);
        if (fileCache.current.size > 50) {
          const oldest = fileCache.current.keys().next().value;
          if (oldest !== undefined) fileCache.current.delete(oldest);
        }
        setFileHits(hits);
        setFileIdx(0);
      } catch {
        if (req === fileReq.current) setFileHits([]);
      } finally {
        if (req === fileReq.current) setFileLoading(false);
      }
    }, 120); // дебаунс: не дёргаем бэкенд на каждый символ
    return () => window.clearTimeout(timer);
  }, [fileTok, p.activeWorkspaceId, p.filesSearch]);

  // смена workspace: попап закрывается, кеш сбрасывается (индекс пересоберётся в Rust)
  useEffect(() => {
    setFileTok(null);
    setFileHits([]);
    fileCache.current.clear();
  }, [p.activeWorkspaceId]);

  // ── ПКМ-меню вложения: absolutely-positioned список, закрывается кликом мимо ──
  /** `composer` — индекс вложения в композере (там есть «Удалить»); null — вложение таймлайна */
  const [attMenu, setAttMenu] = useState<{ x: number; y: number; a: Attachment; composer: number | null } | null>(null);
  useEffect(() => {
    if (!attMenu) return;
    const close = () => setAttMenu(null);
    const t = setTimeout(() => document.addEventListener("click", close), 0);
    return () => {
      clearTimeout(t);
      document.removeEventListener("click", close);
    };
  }, [attMenu]);
  const [picker, setPicker] = useState(false);
  const [profilePicker, setProfilePicker] = useState(false);
  /** текущий профиль — чип в шапке после названия и подпись пикера */
  const profileName = p.profiles.find((f) => f.id === p.profileId)?.name ?? "профиль";
  const [attachments, setAttachments] = useState<Attachment[]>(() => demoImages());
  const demoVoice = useMemo<Attachment | null>(() => {
    // ?voice=1 — демо-скриншот строки записи без реального микрофона (проигрываемый WAV)
    const q = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
    if (q.get("voice") !== "1") return null;
    const data = silentWav(0.5);
    return { kind: "audio", name: "voice-demo.wav", mime: "audio/wav", size: data.length, data };
  }, []);
  const [voice, setVoice] = useState<{ att: Attachment; ms: number } | null>(
    demoVoice ? { att: demoVoice, ms: 4300 } : null
  );
  const [recMs, setRecMs] = useState<number | null>(null);
  const [asking, setAsking] = useState(false);
  /** просмотр фото в чате: лайтбокс поверх окна (клик по картинке) */
  const [photo, setPhoto] = useState<{ url: string; name: string } | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  /** навигация по сообщениям сессии: сообщения пользователя и ответы модели */
  const navEntries = useMemo(
    () =>
      p.blocks
        .filter((b) => b.kind === "user" || b.kind === "answer" || b.kind === "question")
        .map((b) => ({ id: String(b.id), role: b.kind, text: b.text ?? "" })),
    [p.blocks],
  );
  const navIds = useMemo(() => new Set(navEntries.map((e) => Number(e.id))), [navEntries]);
  const fileInput = useRef<HTMLInputElement>(null);
  const recorder = useRef<{ t0: number; timer: number } | null>(null);
  const runT0 = useRef<number | null>(null);
  const [, setTick] = useState(0);

  // статус «что делает агент» живёт на тике, чтобы счётчик времени шевелился
  useEffect(() => {
    if (!p.running) {
      runT0.current = null;
      return;
    }
    runT0.current = Date.now();
    const t = window.setInterval(() => setTick((n) => n + 1), 400);
    return () => clearInterval(t);
  }, [p.running]);

  // при смене чата вложения не должны переезжать в новую сессию
  useEffect(() => {
    setAttachments(demoImages());
    setVoice(demoVoice ? { att: demoVoice, ms: 4300 } : null);
    setNote(null);
  }, [p.sessionTitle, demoVoice]);

  useEffect(() => {
    return () => {
      const r = recorder.current;
      if (r) {
        clearInterval(r.timer);
        recorder.current = null;
      }
    };
  }, []);

  // автоскролл «прилипает» к низу: если пользователь уехал вверх — не тянем обратно.
  // слушатель навешивается через callback-ref: `.tl` существует только когда есть
  // блоки, а mount-эффект ловил null-ref и никогда не подписывался → стриминг тянул
  // ленту вниз даже при листании вверх.
  const stick = useRef(true);
  const [away, setAway] = useState(false);
  const onScroll = useRef(() => {
    const el = scroller.current;
    if (!el) return;
    const near = el.scrollHeight - el.scrollTop - el.clientHeight < 120;
    stick.current = near;
    setAway((v) => (v === !near ? v : !near));
    // без IntersectionObserver (jsdom/старые браузеры) порог scrollTop грузит
    // старые блоки задолго до самого верха ленты
    if (typeof IntersectionObserver === "undefined" && el.scrollTop < PRELOAD_TOP) {
      loadOlderRef.current();
    }
  });
  const bindScroller = (el: HTMLDivElement | null) => {
    if (scroller.current === el) return;
    if (scroller.current) scroller.current.removeEventListener("scroll", onScroll.current);
    scroller.current = el;
    if (el) el.addEventListener("scroll", onScroll.current, { passive: true });
  };

  // ── Оконный рендеринг длинной истории ──
  // В DOM живёт только «хвост» ленты: последние BLOCK_WINDOW блоков. Старые
  // подгружаются, когда пользователь прокручивает к верху: сентинель в начале
  // ленты + IntersectionObserver, а без IO — порог scrollTop (см. onScroll).
  // MessageNav может попросить расширить окно под конкретный блок (navTarget).
  const [winCount, setWinCount] = useState(BLOCK_WINDOW);
  /** id блока, к которому попросил перейти MessageNav (блока нет в DOM) */
  const [navTarget, setNavTarget] = useState<string | null>(null);
  /** высота ленты до подстановки старых блоков: компенсируем scrollTop потом */
  const pendingScroll = useRef<number | null>(null);
  const blocksLen = p.blocks.length;
  const blocksLenRef = useRef(blocksLen);
  blocksLenRef.current = blocksLen;
  const winStart = Math.max(0, blocksLen - winCount);
  const hiddenOlder = winStart > 0;

  /** подставить старые блоки: сначала запоминаем высоту, потом расширяем окно */
  function loadOlder() {
    const el = scroller.current;
    if (el) pendingScroll.current = el.scrollHeight;
    setWinCount((n) => Math.min(blocksLenRef.current, n + BLOCK_WINDOW));
  }
  // onScroll — ref с функцией от первого рендера: loadOlder берём через ref,
  // чтобы обработчик всегда звал свежую версию с актуальной длиной блоков
  const loadOlderRef = useRef(loadOlder);
  loadOlderRef.current = loadOlder;

  // сентинель в начале ленты: попал в поле зрения (с запасом) — грузим старые блоки
  const topSentinel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!hiddenOlder || typeof IntersectionObserver === "undefined") return;
    const root = scroller.current;
    const node = topSentinel.current;
    if (!root || !node) return;
    const io = new IntersectionObserver(
      (ents) => {
        if (ents.some((e) => e.isIntersecting)) loadOlderRef.current();
      },
      { root, rootMargin: "300px 0px" },
    );
    io.observe(node);
    return () => io.disconnect();
  }, [hiddenOlder, winCount]);

  // старые блоки встали в начало: scrollTop += разница высот — вьюпорт
  // остаётся на том же сообщении, лента не прыгает
  useLayoutEffect(() => {
    const el = scroller.current;
    const prev = pendingScroll.current;
    if (el && prev !== null) {
      pendingScroll.current = null;
      const delta = el.scrollHeight - prev;
      if (delta > 0) el.scrollTop += delta;
    }
  });

  // MessageNav попросил перейти к блоку вне окна: окно расширено, якорь
  // отрендерился — скроллим к нему и отпускаем «прилипание» к низу
  useLayoutEffect(() => {
    if (navTarget === null) return;
    const anchor = scroller.current ? document.getElementById(`nav-a-${navTarget}`) : null;
    if (anchor) {
      anchor.scrollIntoView?.({ block: "start" });
      stick.current = false;
    }
    setNavTarget(null);
  }, [navTarget]);

  // смена сессии / новый чат: окно возвращается на хвост ленты
  useEffect(() => {
    setWinCount(BLOCK_WINDOW);
    setNavTarget(null);
    pendingScroll.current = null;
  }, [p.sessionTitle]);

  // новый чат / новый ход — снова внизу
  useEffect(() => {
    stick.current = true;
    setAway(false);
  }, [p.sessionTitle, p.running]);

  useEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [p.blocks]);

  useEffect(() => {
    if (!picker && !profilePicker) return;
    const close = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (!t.closest?.(".pickwrap")) setPicker(false);
      if (!t.closest?.(".pickwrap.profile")) setProfilePicker(false);
    };
    const t = setTimeout(() => document.addEventListener("click", close), 0);
    return () => {
      clearTimeout(t);
      document.removeEventListener("click", close);
    };
  }, [picker, profilePicker]);

  const model = activeModel(p.settings);
  const stt = p.settings?.stt ?? null;
  const gate = acceptedBy(model, voice ? [...attachments, voice.att] : attachments, stt);
  const voiceOk = acceptedBy(model, voice ? [voice.att] : [], stt).ok;

  function sendNow(extra: Attachment[] = [], textOverride?: string) {
    const list = [...attachments, ...extra];
    const text = (textOverride ?? draft).trim();
    if (p.running) {
      // очередь: сообщение ждёт конца хода; принудительно — кнопкой ➤ в очереди
      if (!text && list.length === 0) {
        setNote("сообщение пустое");
        return;
      }
      const g = acceptedBy(model, list, stt);
      if (!g.ok) {
        setNote(g.why ?? "модель не принимает эти вложения");
        return;
      }
      p.onEnqueue(text, list);
      setDraft("");
      setNote("в очереди — отправлю после текущего хода (➤ — принудительно)");
      setAttachments([]);
      setVoice(null);
      return;
    }
    if (!text && list.length === 0) {
      setNote("сообщение пустое");
      return;
    }
    const g = acceptedBy(model, list, stt);
    if (!g.ok) {
      setNote(g.why ?? "модель не принимает эти вложения");
      return;
    }
    setDraft("");
    setNote(null);
    setAttachments([]);
    setVoice(null);
    p.onSend(text, list);
  }

  function send() {
    // обычная отправка включает записанный голос, если он ещё не отправлен
    sendNow(voice ? [voice.att] : []);
  }

  async function addFiles(files: FileList | File[] | null) {
    if (!files || !files.length) return;
    const added: Attachment[] = [];
    const skipped: string[] = [];
    for (const f of Array.from(files)) {
      const a = await fromFile(f);
      if (a) added.push(a);
      else skipped.push(f.name);
    }
    if (added.length) setAttachments((x) => [...x, ...added]);
    if (skipped.length) setNote(`пропущено: ${skipped.join(", ")} — тип не поддерживается или больше 4 МБ`);
  }

  async function startRec() {
    if (recorder.current || asking) return;
    if (!p.mic) {
      setNote("микрофон недоступен: нет нативного захвата");
      return;
    }
    setNote(null);
    setAsking(true);
    try {
      await p.mic.start();
    } catch (e) {
      setAsking(false);
      setNote(`микрофон: ${(e as Error).message}`);
      return;
    }
    setAsking(false);
    const t0 = Date.now();
    recorder.current = { t0, timer: window.setInterval(() => setRecMs(Date.now() - t0), 200) };
    setRecMs(0);
  }

  async function stopRec() {
    const r = recorder.current;
    if (!r || !p.mic) return;
    clearInterval(r.timer);
    recorder.current = null;
    setRecMs(null);
    try {
      const rec = await p.mic.stop();
      // «в поле ввода»: сервер расшифровывает запись, текст ложится в композер
      // для правки перед отправкой (как у ассистента); сама запись в вложение
      // не уходит
      if (p.settings?.stt?.mode === "insert" && p.stt) {
        try {
          const tr = await p.stt(rec.wav_b64);
          const ins = composerInsert(draft, tr.text);
          setDraft(ins);
          setNote("транскрипт в поле ввода — поправь и отправь");
          if (p.settings?.stt?.auto_send && ins.trim()) sendNow([], ins);
        } catch (e) {
          setNote(`расшифровка: ${(e as Error).message}`);
        }
        return;
      }
      const att: Attachment = {
        kind: "audio",
        name: `voice-${stamp()}.wav`,
        mime: "audio/wav",
        size: Math.round((rec.wav_b64.length * 3) / 4),
        data: rec.wav_b64,
      };
      // Режимы tool/off: запись уходит вложением — модель, слышащая аудио,
      // получает её как есть; в tool расшифровку сделает агент инструментом
      // transcribe (файл сохраняется в media/ и остаётся в истории).
      setVoice({ att, ms: rec.ms });
      setNote(voiceHint(p.settings, model));
      if (p.settings?.stt?.auto_send) void sendNow([att]);
    } catch (e) {
      setNote(`запись не получилась: ${(e as Error).message}`);
    }
  }

  // уровень размышлений — у каждой модели свой, список берётся из её таблицы уровней
  const [lvlPick, setLvlPick] = useState(false);
  // меню режима подтверждений (щит): открыто/закрыто
  const [modePick, setModePick] = useState(false);
  const levels = (model?.reasoning_levels ?? []).filter((l) => l.level !== "off");
  const sel = model?.reasoning_selected ?? null;
  const enabled = model?.reasoning_enabled !== false;
  const fallback = p.settings?.reasoning_mode ?? null;
  // Радио «без раздумий / раздумья»: молния = off, мозг = включено (любой уровень
  // или авто). Повторный клик по мозгу открывает панель выбора уровня. Буква на
  // мозге — первая буква выбранного уровня (авто — «D»), чтобы уровень видно сразу.
  const boltOn = enabled && (sel === "off" || (sel === null && fallback === "off"));
  const brainOn = enabled && !boltOn;
  const prevLevel = useRef<string | null>(sel && sel !== "off" ? sel : null);
  if (brainOn && sel) prevLevel.current = sel;
  const brainLetter = !sel ? "D" : (sel[0] ?? "").toUpperCase();
  const lvlNote = !model
    ? "выбери модель в пикере рядом"
    : !enabled
      ? "у этой модели размышления выключены целиком"
      : sel
        ? "уровень выбран для этой модели"
        : fallback
          ? `по общей настройке: ${fallback}`
          : "ничего не слать — решает модель";

  /** меню выбора проекта и меню выбора профиля: общие для шапки открытого
   *  чата и экрана «новый чат» (выбор над полем ввода) */
  const wsMenu = (
    <div className="menu">
      <button
        className={p.activeWorkspaceId === null ? "on" : ""}
        onClick={() => {
          setPicker(false);
          p.onPickWorkspace(null);
        }}
      >
        Без проекта
      </button>
      {p.workspaces.map((w) => (
        <button
          key={w.id}
          className={w.id === p.activeWorkspaceId ? "on" : ""}
          onClick={() => {
            setPicker(false);
            p.onPickWorkspace(w.id);
          }}
        >
          <span className="gi">{w.icon ?? "⧉"}</span>
          {w.name}
        </button>
      ))}
    </div>
  );
  const profileMenu = (
    <div className="menu">
      {p.profiles.map((f) => (
        <button
          key={f.id}
          className={f.id === p.profileId ? "on" : ""}
          onClick={() => {
            setProfilePicker(false);
            p.onPickProfile(f.id);
          }}
        >
          <b>{f.name}</b>
          <span className="sub">{f.description}</span>
          <span className="ptl">{f.tools.length ? f.tools.join(" · ") : "все инструменты"}</span>
        </button>
      ))}
    </div>
  );

  return (
    <section className={p.newChat ? "main newchat" : "main"} style={width.style}>
      <div
        className="col-grip"
        role="separator"
        aria-orientation="vertical"
        title="потяни, чтобы расширить колонку чата"
        onPointerDown={width.grab}
      />
      {p.subagentBar && p.subagentBar.items.length > 0 && (
        <div className="subbar">
          <span className="subbar-title" title="суб-агенты этой сессии">
            <span aria-hidden="true">⑂</span> Субагенты
          </span>
          {p.subagentBar.items.map((it) => (
            <span key={it.id} className={`subchip ${it.status}`} title={`${it.name} — открыть чат`}>
              <button className="subchip-main" onClick={() => p.subagentBar?.onOpen(it.id)}>
                <span className={`subdot ${it.status}`} aria-hidden="true" />
                <span className="subchip-name">{it.name}</span>
              </button>
              {it.status === "running" && (
                <button
                  className="subchip-stop"
                  title="остановить суб-агента"
                  onClick={() => p.subagentBar?.onStop(it.id)}
                >
                  ✕
                </button>
              )}
            </span>
          ))}
        </div>
      )}
      {!p.newChat && (
      <header className="head">
        {/* мокап: плитка проекта + имя + путь под заголовком */}
        <span className="head-tile" aria-hidden="true">
          {p.workspaceIcon ?? "⧉"}
        </span>
        <div className="head-titles">
          <h1>
            {shortTitle(p.sessionTitle ?? "Новый чат")}
            <span className="head-chip" title={`текущий профиль: ${profileName}`}>
              {profileName}
            </span>
          </h1>
          <span className="head-sub">{p.workspacePath ?? "без проекта"}</span>
        </div>
        <div className="right">
          {/* выбор модели живёт в шапке: рядом с кнопками сессии, а не в композере */}
          <ModelPicker settings={p.settings} onPick={p.onPickModel} />
          {/* кнопка «Фон» живёт среди кнопок шапки: раскрывает флоат-список
              исполняющихся фоновых задач */}
          <BgJobs bg={p.bg ?? null} />
          <button
            className={`pill ${p.settings?.show_reasoning ? "on" : ""}`}
            title="Показывать блок размышлений в чате (не влияет на то, что уходит модели)"
            onClick={p.onToggleShowReasoning}
          >
            👁 размышления
          </button>
          <button
            className={`pill iconpill ${p.panelOpen ? "on" : ""}`}
            title="панель"
            onClick={p.onTogglePanel}
          >
            <span className="picon" aria-hidden="true" />
          </button>
        </div>
      </header>
      )}

      {p.plan && p.plan.steps.length > 0 && (
        <div className="plan-wrap">
          <PlanWidget steps={p.plan.steps} summary={p.plan.summary} />
        </div>
      )}

      {!p.newChat && (p.blocks.length === 0 ? (
        <div className="blank">
          <h2>О чём поговорим?</h2>
          <p>Открытый чат с проектом. Выбери проект и профиль слева/вверху — профиль задаёт системный промпт и инструменты, потом его не сменить.</p>
          <div className="hints">
            {HINTS.map((h) => (
              <button key={h} className="hint" onClick={() => setDraft(h)}>
                {h}
              </button>
            ))}
          </div>
          {p.error && <div className="warn-note">⚠ {p.error}</div>}
        </div>
      ) : (
          <div className="tlwrap">
          <div className="tl" ref={bindScroller}>
          <div className="tl-inner">
            {/* оконный рендеринг: в DOM только хвост ленты; сентинель в начале
                подгружает старые блоки при прокрутке к верху */}
            {hiddenOlder && <div className="tl-sentinel" ref={topSentinel} aria-hidden="true" />}
            {p.blocks.slice(winStart).map((b) => (
              <Fragment key={b.id}>
                {/* якорь для навигатора: нулевая высота, скролл идёт к нему */}
                {navIds.has(b.id) && <div className="nav-a" id={`nav-a-${b.id}`} aria-hidden="true" />}
                <BlockView
                  block={b}
                  running={p.running}
                  showReasoning={p.settings?.show_reasoning ?? true}
                  readImage={p.readImage}
                  wsPath={p.workspaces.find((w) => w.id === p.activeWorkspaceId)?.path ?? null}
                  onAnswer={p.onAnswer}
                  onAnswerApproval={p.onAnswerApproval}
                  onPreviewText={p.onPreviewText}
                  onReveal={p.onReveal}
                  onAttMenu={(a, e) => setAttMenu({ x: e.clientX, y: e.clientY, a, composer: null })}
                  onOpenPhoto={(url, name) => setPhoto({ url, name })}
                  genui={p.settings?.genui ?? null}
                  onGenuiAction={
                    p.settings?.genui?.actions
                      ? (name: string, data: Record<string, unknown>) =>
                          p.onSend(`[genui-action] ${name} ${JSON.stringify(data)}`, [])
                      : null
                  }
                />
              </Fragment>
            ))}
            {p.error && <div className="warn-note">⚠ {p.error}</div>}
          </div>
        </div>
        {away && (
          <button
            className="jump"
            onClick={() => {
              stick.current = true;
              setAway(false);
              const el = scroller.current;
              if (el) el.scrollTop = el.scrollHeight;
            }}
            title="к последнему сообщению"
          >
            ↓ ниже
          </button>
        )}
        {/* навигатор по сообщениям: если якорь блока вне окна — просим Чат
            расширить окно под целевой блок, потом он сам проскроллит к якорю */}
        <MessageNav
          entries={navEntries}
          scroller={scroller}
          onRequest={(id) => {
            const idx = p.blocks.findIndex((b) => String(b.id) === id);
            if (idx < 0) return;
            setWinCount((n) => Math.max(n, blocksLen - idx));
            setNavTarget(id);
          }}
        />
        </div>
      ))}

      <footer className="composer">
        {/* экран «новый чат»: выбор проекта и профиля прямо над полем ввода */}
        {p.newChat && (
          <div className="newchat-pick">
            <div className="pickwrap">
              <button
                className={`pill ${picker ? "open" : ""}`}
                title="выбор проекта"
                onClick={() => {
                  setProfilePicker(false);
                  setPicker((v) => !v);
                }}
              >
                {p.workspaceName ?? "выбор проекта"}
                <span className="chev" aria-hidden="true">
                  <ChevronDownIcon />
                </span>
              </button>
              {picker && wsMenu}
            </div>
            <div className="pickwrap profile">
              <button
                className={`pill ${profilePicker ? "open" : ""}`}
                title="выбор профиля: системный промпт и доступные инструменты"
                onClick={() => {
                  setPicker(false);
                  setProfilePicker((v) => !v);
                }}
              >
                ⛁ {profileName}
                <span className="chev" aria-hidden="true">
                  <ChevronDownIcon />
                </span>
              </button>
              {profilePicker && profileMenu}
            </div>
            {/* модель выбирается до первого сообщения: на черновике она рядом
                с выбором проекта и профиля (в открытой сессии — в шапке) */}
            <ModelPicker settings={p.settings} onPick={p.onPickModel} />
          </div>
        )}
        <div className="pill-box">
          <QueueList queue={p.queue} onRemove={p.onQueueRemove} onForce={p.onQueueForce} />
          {p.running && (
            <div className="runbar" title="ход агента">
              <span className="spin">⏳</span>
              <span>{statusOf(p.blocks)}</span>
              <span className="t">{fmtMs(runT0.current ? Date.now() - runT0.current : 0)}</span>
            </div>
          )}
          {attachments.length > 0 && (
            <div className="att-row">
              {attachments.map((a, i) => (
                <span
                  key={`${a.name}#${i}`}
                  className={`att ${a.kind}${a.kind === "text" && p.onPreviewText ? " clickable" : ""}`}
                  title={`${a.name} · ${a.mime}`}
                  onClick={a.kind === "text" && p.onPreviewText ? () => p.onPreviewText?.(a) : undefined}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setAttMenu({ x: e.clientX, y: e.clientY, a, composer: i });
                  }}
                >
                  <i>{a.kind === "audio" ? "🎙" : a.kind === "image" ? "🖼" : "📎"}</i>
                  <b>{a.name}</b>
                  <span>{fmtBytes(a.size)}</span>
                  <button title="убрать вложение" onClick={() => setAttachments((x) => x.filter((_, j) => j !== i))}>
                    ✕
                  </button>
                </span>
              ))}
            </div>
          )}
          {voice && (
            <div className="voice-row">
              <span className="vd">🎙</span>
              <b>{fmtMs(voice.ms)}</b>
              <span>{fmtBytes(voice.att.size)}</span>
              <button className="ghost" onClick={() => setVoice(null)} title="удалить запись">
                ✕ удалить
              </button>
              <button
                className="send"
                onClick={() => sendNow([voice.att])}
                // во время хода не блокируем: sendNow ставит голосовое в очередь
                // (➤ в очереди — отправить принудительно), как обычное сообщение
                disabled={!voiceOk}
                title={
                  !voiceOk
                    ? "модель не принимает аудио — включи STT или галку «Аудио» у модели"
                    : p.running
                      ? "голосовое встанет в очередь — отправлю после текущего хода (➤ — принудительно)"
                      : "отправить голосовое"
                }
              >
                <SendIcon />
              </button>
            </div>
          )}
          {(note || !gate.ok) && <div className={`att-note ${gate.ok ? "" : "bad"}`}>⚠ {note ?? gate.why}</div>}
          <div className="composer-wrap">
            {slash && slashCands.length > 0 && (
              <CompletionPopup
                ariaLabel="слэш-команды"
                idx={slashIdx}
                onHover={setSlashIdx}
                onPick={(i) => applySlash(slashCands[i])}
                items={slashCands.slice(0, 9).map((c, i) => ({
                  key: `${c.cmd}#${i}`,
                  label: c.cmd,
                  detail: c.desc,
                  badge: c.kind === "skill" ? "скил" : "команда",
                }))}
              />
            )}
            {fileTok && (
              <CompletionPopup
                ariaLabel="файлы проекта"
                idx={fileIdx}
                onHover={setFileIdx}
                onPick={(i) => applyFile(fileHits[Math.min(i, fileHits.length - 1)])}
                empty={
                  <div className="slash-empty">
                    {fileLoading ? "индекс ещё строится…" : "ничего не найдено"}
                  </div>
                }
                items={fileHits.slice(0, 9).map((h, i) => ({
                  key: `${h.path}#${i}`,
                  label: midLabel(h.path),
                  detail: h.is_dir ? "папка" : "файл",
                  title: h.path,
                }))}
              />
            )}
            <textarea
              value={draft}
              placeholder="Написать сообщение… — Enter"
              onChange={(e) => {
                const v = e.target.value;
                setDraft(v);
                const t = slashTail(v);
                setSlash(t);
                setSlashIdx(0);
                // `@`-триггер: внутри слов и e-mail не срабатывает (см. atTail)
                const ft = atTail(v);
                setFileTok(ft);
                if (ft) setFileIdx(0);
              }}
              onBlur={() => {
                // клик вне попапа закрывает его; кнопки попапа не теряют фокус
                // благодаря preventDefault на mousedown
                setSlash(null);
                setFileTok(null);
                setFileHits([]);
              }}
              onPaste={(e) => {
                const items = Array.from(e.clipboardData?.items ?? []);
                const files = Array.from(e.clipboardData?.files ?? []);
                // картинка из буфера приходит как item без files — берём её оттуда
                const imgs = items
                  .filter((i) => i.kind === "file" && i.type.startsWith("image/"))
                  .map((i) => i.getAsFile())
                  .filter((f): f is File => !!f);
                const targets = files.length ? files : imgs;
                if (!targets.length) return;   // просто текст — обычная вставка
                void addFiles(targets);
                if (!e.clipboardData?.getData("text")) e.preventDefault();
              }}
              onKeyDown={(e) => {
                if (fileTok) {
                  // попап `@` открыт: Esc закрывает, Enter/Tab при непустом
                  // списке выбирают файл и НЕ отправляют сообщение
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setFileTok(null);
                    setFileHits([]);
                    return;
                  }
                  if (fileHits.length > 0) {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      setFileIdx((i) => (i + 1) % fileHits.length);
                      return;
                    }
                    if (e.key === "ArrowUp") {
                      e.preventDefault();
                      setFileIdx((i) => (i - 1 + fileHits.length) % fileHits.length);
                      return;
                    }
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      applyFile(fileHits[Math.min(fileIdx, fileHits.length - 1)]);
                      return;
                    }
                    if (e.key === "Tab") {
                      e.preventDefault();
                      applyFile(fileHits[Math.min(fileIdx, fileHits.length - 1)]);
                      return;
                    }
                  }
                  // попап открыт, но список пуст: Enter/Tab прикрепляют полностью
                  // набранный `@путь` (не отправляют сообщение)
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    attachTypedPath();
                    return;
                  }
                  if (e.key === "Tab") {
                    e.preventDefault();
                    attachTypedPath();
                    return;
                  }
                }
                if (slash && slashCands.length > 0) {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setSlashIdx((i) => (i + 1) % slashCands.length);
                    return;
                  }
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setSlashIdx((i) => (i - 1 + slashCands.length) % slashCands.length);
                    return;
                  }
                  if (e.key === "Enter" && !e.shiftKey) {
                    // при открытом попапе Enter выбирает кандидата, а не отправляет
                    e.preventDefault();
                    applySlash(slashCands[Math.min(slashIdx, slashCands.length - 1)]);
                    return;
                  }
                  if (e.key === "Tab") {
                    e.preventDefault();
                    applySlash(slashCands[Math.min(slashIdx, slashCands.length - 1)]);
                    return;
                  }
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setSlash(null);
                    return;
                  }
                }
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  send();
                }
              }}
            />
          </div>
          <div className="row2">
            <button className="cbtn" title="прикрепить файл (текст, картинка, аудио)" onClick={() => fileInput.current?.click()}>
              <PaperclipIcon />
            </button>
            <button className="cbtn" title="менеджер скилов (/skills)" onClick={() => p.onOpenSkills?.()}>
              <SkillIcon />
            </button>
            <div className="pickwrap effortwrap">
              <div className="effort-radio" role="radiogroup" aria-label="Раздумья">
                <button
                  role="radio"
                  aria-checked={boltOn}
                  aria-label="Без раздумий"
                  className={`effort-btn bolt ${boltOn ? "on" : ""}`}
                  title={
                    enabled
                      ? "Без раздумий — модель отвечает сразу"
                      : "Раздумья этой модели выключены целиком"
                  }
                  disabled={!enabled}
                  onClick={() => p.onReasoningLevel("off")}
                >
                  <ZapIcon />
                </button>
                <button
                  role="radio"
                  aria-checked={brainOn}
                  aria-label="Раздумья"
                  className={`effort-btn brain ${brainOn ? "on" : ""}`}
                  title={
                    !enabled
                      ? "Включить размышления у этой модели"
                      : brainOn
                        ? "Раздумья включены — нажми ещё раз, чтобы выбрать уровень"
                        : "Включить раздумения"
                  }
                  onClick={() => {
                    if (!enabled) {
                      p.onReasoningEnabled(true);
                      return;
                    }
                    if (!brainOn) {
                      // с выключенного: вернуть прошлый уровень, иначе первый, иначе авто
                      p.onReasoningLevel(prevLevel.current ?? levels[0]?.level ?? null);
                      return;
                    }
                    setLvlPick((v) => !v);
                  }}
                >
                  <BrainIcon />
                  {brainOn && <span className="brain-letter">{brainLetter}</span>}
                </button>
              </div>
              {lvlPick && enabled && (
                <div className="menu">
                  <button
                    className={sel === null ? "on" : ""}
                    onClick={() => {
                      p.onReasoningLevel(null);
                      setLvlPick(false);
                    }}
                  >
                    <b>авто</b>
                    <span className="sub">{lvlNote}</span>
                  </button>
                  {levels.length === 0 && (
                    <div className="menu-note">
                      у модели нет уровней — добавь их в «Провайдеры» → эта модель
                    </div>
                  )}
                  {levels.map((l) => (
                    <button
                      key={l.level}
                      className={sel === l.level ? "on" : ""}
                      onClick={() => {
                        p.onReasoningLevel(l.level);
                        setLvlPick(false);
                      }}
                    >
                      <b>{l.level}</b>
                      <span className="sub">в API: {l.api_value || l.level}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>
            {/* командная работа (суб-агенты): активируемая кнопка в ряду —
                между мозгом раздумий и пикером модели; выкл/вкл — два цвета */}
            {p.onToggleSubagents && (
              <button
                className={`cbtn teamtog ${p.subagentsOn === true ? "on" : ""}`}
                aria-label="Командная работа (суб-агенты)"
                aria-pressed={p.subagentsOn === true}
                title={
                  (p.subagentsOn
                    ? "Командная работа включена: модель делегирует подзадачи суб-агентам (spawn_subagent) и отслеживает итоги"
                    : "Командная работа выключена: нажми, чтобы модель могла делегировать подзадачи суб-агентам") +
                  ` · суб-агенты: ${p.subagentModelLabel ?? "та же, что в чате"}`
                }
                onClick={() => p.onToggleSubagents?.(p.subagentsOn !== true)}
              >
                <UserGroupIcon />
              </button>
            )}
            {/* режим подтверждений: щит в ряду кнопок; меню из трёх уровней —
                флаг пишется в мета-строку сессии, действует со следующего хода */}
            {p.onApprovalMode && (
              <div className="pickwrap modepick">
                <button
                  className={`cbtn shieldtog ${p.approvalMode === "read" ? "read" : p.approvalMode === "full" ? "full" : ""}`}
                  aria-label="Режим подтверждений"
                  title={`Режим подтверждений: ${APPROVAL_MODES.find((m) => m.id === (p.approvalMode ?? "project"))?.label ?? "запись в папку проекта"} — нажми, чтобы сменить`}
                  onClick={() => setModePick((v) => !v)}
                >
                  <ShieldIcon />
                </button>
                {modePick && (
                  <div className="menu">
                    {APPROVAL_MODES.map((m) => (
                      <button
                        key={m.id}
                        className={(p.approvalMode ?? "project") === m.id ? "on" : ""}
                        onClick={() => {
                          p.onApprovalMode?.(m.id);
                          setModePick(false);
                        }}
                      >
                        <b>{m.label}</b>
                        <span className="sub">{m.note}</span>
                      </button>
                    ))}
                    <div className="menu-note">режим действует со следующего хода</div>
                  </div>
                )}
              </div>
            )}
            <button
              className={`cbtn mic ${recMs !== null ? "rec" : ""}`}
              title={
                recMs !== null
                  ? "остановить запись"
                  : asking
                    ? "запрашиваю доступ к микрофону…"
                    : "записать голос"
              }
              onClick={() => (recMs !== null ? stopRec() : startRec())}
            >
              {recMs !== null ? (
                <>
                  <StopIcon size={14} /> {(recMs / 1000).toFixed(1)}
                </>
              ) : asking ? (
                "…"
              ) : (
              <MicIcon />
            )}
          </button>
            {/* отправка физически рядом с микрофоном в ряду кнопок: иконка
                белая, состояние показывает бэк — inactive (пустой черновик)
                против active (есть что слать) */}
            {p.running ? (
              <button className="send stop" onClick={p.onAbort} title="остановить ход: ядро прекратит чтение потока">
                <StopIcon />
              </button>
            ) : (
              <button
                className="send"
                onClick={send}
                disabled={(!draft.trim() && attachments.length === 0) || !gate.ok}
                title={gate.ok ? (attachments.length ? "отправить с вложениями" : "отправить") : gate.why ?? ""}
              >
                <SendIcon />
              </button>
            )}
          </div>
          <input
            ref={fileInput}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              void addFiles(e.target.files);
              e.target.value = "";
            }}
          />
        </div>
        <StatBar m={p.metrics} report={p.report} settings={p.settings} onReport={p.onReport} onCompact={p.onCompact} />
      </footer>
      {attMenu && (
        <div
          className="attmenu"
          style={{ left: attMenu.x, top: attMenu.y }}
          onContextMenu={(e) => e.preventDefault()}
        >
          {attMenu.a.path ? (
            <button
              onClick={() => {
                p.onReveal?.(attMenu.a.path as string);
                setAttMenu(null);
              }}
            >
              Открыть в проводнике
            </button>
          ) : null}
          {attMenu.a.data ? (
            <a href={dataUrl(attMenu.a)} download={attMenu.a.name} onClick={() => setAttMenu(null)}>
              Скачать
            </a>
          ) : null}
          {attMenu.a.kind === "text" && p.onPreviewText ? (
            <button
              onClick={() => {
                p.onPreviewText?.(attMenu.a);
                setAttMenu(null);
              }}
            >
              Превью
            </button>
          ) : null}
          {attMenu.composer !== null ? (
            <button
              onClick={() => {
                setAttachments((x) => x.filter((_, j) => j !== attMenu.composer));
                setAttMenu(null);
              }}
            >
              Удалить
            </button>
          ) : null}
        </div>
      )}
      {photo && (
        <PhotoLightbox url={photo.url} name={photo.name} onClose={() => setPhoto(null)} />
      )}
    </section>
  );
}

/** Карточка вопроса (`ask_user`): один вопрос или несколько сразу. Варианты даёт модель,
 * и всегда последний пункт — свой вариант (его добавляет интерфейс, не модель). Без вариантов —
 * просто поле для ответа. Один выбор или несколько (`multi`). Поле «свой вариант» не внутри
 * label: клик по полю ничего не отмечает, плейсхолдер остаётся плейсхолдером. */
export function QuestionCard({
  block,
  onAnswer,
}: {
  block: Block;
  onAnswer?: (id: string, answers: Record<string, string>) => void;
}) {
  const meta = (block.meta ?? {}) as Record<string, unknown>;
  const askId = String(meta.id ?? "");
  const items = Array.isArray(meta.items) ? (meta.items as QuestionItem[]) : [];
  const recorded = (meta.answers ?? {}) as Record<string, string>;
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [custom, setCustom] = useState<Record<string, string>>({});

  const answers: Record<string, string> = {};
  for (const it of items) {
    const parts = [...(picked[it.id] ?? [])];
    const own = (custom[it.id] ?? "").trim();
    if (own) parts.push(own);
    answers[it.id] = parts.join(", ");
  }
  const filled = Object.values(answers).filter((a) => a).length;

  const pick = (it: QuestionItem, o: string) => {
    setPicked((p) => {
      const cur = p[it.id] ?? [];
      return {
        ...p,
        [it.id]: it.multi
          ? cur.includes(o)
            ? cur.filter((x) => x !== o)
            : [...cur, o]
          : [o],
      };
    });
  };

  // «свой вариант» становится выбором только когда появился текст — пустой выбор ничего не даёт
  const writeCustom = (it: QuestionItem, value: string) => {
    setCustom((c) => ({ ...c, [it.id]: value }));
    if (value.trim() && !it.multi) setPicked((p) => ({ ...p, [it.id]: [] }));
  };

  const number = (n: number) => (items.length > 1 ? `${n + 1}. ` : "");

  if (Object.keys(recorded).length) {
    return (
      <div className="qcard answered">
        {items.map((it, n) => (
          <div className="qgroup" key={it.id}>
            <div className="qhead">
              <span className="qicon" aria-hidden />
              <span>
                {number(n)}
                {it.question}
              </span>
            </div>
            <div className="qans">
              <span>ответ</span>
              <b>{recorded[it.id] || "пропущено"}</b>
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div className="qcard">
      {items.map((it, n) => (
        <div className="qgroup" key={it.id}>
          <div className="qhead">
            <span className="qicon" aria-hidden />
            <span>
              {number(n)}
              {it.question}
            </span>
          </div>
          {it.options.length > 0 ? (
            <div className="qopts">
              {it.options.map((o, i) => (
                <label key={o} className="qopt">
                  <input
                    type={it.multi ? "checkbox" : "radio"}
                    name={`q-${it.id}`}
                    aria-label={o}
                    checked={(picked[it.id] ?? []).includes(o)}
                    onChange={() => pick(it, o)}
                  />
                  <span className="qnum">{i + 1}</span>
                  <span>{o}</span>
                </label>
              ))}
              <div className="qopt custom">
                <input
                  type={it.multi ? "checkbox" : "radio"}
                  name={`q-${it.id}`}
                  aria-label="свой вариант"
                  checked={Boolean((custom[it.id] ?? "").trim())}
                  onChange={() => setCustom((c) => ({ ...c, [it.id]: "" }))}
                />
                <span className="qnum">{it.options.length + 1}</span>
                <input
                  className="qinput"
                  value={custom[it.id] ?? ""}
                  onChange={(e) => writeCustom(it, e.target.value)}
                  placeholder="свой вариант"
                  aria-label="свой вариант"
                />
              </div>
            </div>
          ) : (
            <input
              className="qinput"
              value={custom[it.id] ?? ""}
              onChange={(e) => writeCustom(it, e.target.value)}
              placeholder="твой ответ"
              aria-label="твой ответ"
            />
          )}
        </div>
      ))}
      <div className="qfoot">
        <button className="btn primary" disabled={!filled || !onAnswer} onClick={() => onAnswer?.(askId, answers)}>
          ответить
        </button>
        <span className="qhint">
          {items.length > 1 ? `${filled} из ${items.length}` : filled ? "готово" : "можно несколько"}
        </span>
      </div>
    </div>
  );
}

/** ТОЧНЫЕ аргументы вызова для карточки подтверждения: exec → команда,
 *  файловые инструменты → путь (+ фрагмент old_text у edit_file), web_fetch → URL,
 *  остальное — весь JSON аргументов. */
function approvalDetail(tool: string, args: Record<string, unknown>): string {
  const str = (k: string): string | null => (typeof args[k] === "string" ? (args[k] as string) : null);
  if (tool === "exec" || tool === "bg_exec") {
    const cmd = str("command");
    return cmd ? `$ ${cmd}` : JSON.stringify(args, null, 2);
  }
  if (tool === "write_file" || tool === "read_file" || tool === "edit_file") {
    const p = str("path");
    if (!p) return JSON.stringify(args, null, 2);
    const old = str("old_text");
    return tool === "edit_file" && old ? `${p}\n→ ${old.slice(0, 300)}` : p;
  }
  if (tool === "web_fetch" || tool === "self_test_browser") {
    const u = str("url");
    return u ?? JSON.stringify(args, null, 2);
  }
  return JSON.stringify(args, null, 2);
}

/** Карточка подтверждения policy-движка (этап 6): инструмент + ТОЧНЫЕ аргументы,
 *  явное «разрешить/отклонить»; после решения карточка гаснет («разрешено/отклонено»).
 *  Ход стоит до решения: таймаут = отклонено (ядро).
 *  Кнопки запоминания: «на ход» (scope=turn — разрешение живёт до конца этого
 *  запроса, после ответа слетает) и «на сессию» (scope=session — до выхода из
 *  Moh). */
export function ApprovalCard({
  block,
  onAnswerApproval,
}: {
  block: Block;
  onAnswerApproval?: (id: string, allow: boolean, scope?: "session" | "turn") => void;
}) {
  const meta = (block.meta ?? {}) as Record<string, unknown>;
  const aid = String(meta.id ?? "");
  const tool = String(meta.tool ?? "tool");
  const args = (meta.args ?? {}) as Record<string, unknown>;
  const reason = String(meta.reason ?? "");
  const decided = meta.decided;
  const decidedNow = decided === true || decided === false;

  if (decidedNow) {
    return (
      <div className={`qcard approval answered ${decided ? "ok" : "denied"}`}>
        <div className="qgroup">
          <div className="qhead">
            <span className="qicon" aria-hidden />
            <span>Подтверждение: {tool}</span>
          </div>
          <div className="qans">
            <span>решение</span>
            <b>{decided ? "разрешено ✓" : "отклонено ✗"}</b>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="qcard approval">
      <div className="qgroup">
        <div className="qhead">
          <span className="qicon" aria-hidden />
          <span>
            Подтверждение: {tool}
            {reason ? ` — ${reason}` : ""}
          </span>
        </div>
        <pre className="approval-args">{approvalDetail(tool, args)}</pre>
      </div>
      <div className="qfoot">
        <button className="btn primary" disabled={!onAnswerApproval} onClick={() => onAnswerApproval?.(aid, true)}>
          разрешить
        </button>
        <button
          className="btn"
          disabled={!onAnswerApproval}
          onClick={() => onAnswerApproval?.(aid, true, "session")}
          title={`Запомнить: все вызовы «${tool}» до выхода из Moh — без подтверждения`}
        >
          на сессию
        </button>
        <button
          className="btn"
          disabled={!onAnswerApproval}
          onClick={() => onAnswerApproval?.(aid, true, "turn")}
          title="Запомнить: остальные вызовы этого запроса — без подтверждения; после ответа разрешение слетает"
        >
          на ход
        </button>
        <button className="btn" disabled={!onAnswerApproval} onClick={() => onAnswerApproval?.(aid, false)}>
          отклонить
        </button>
      </div>
    </div>
  );
}

export function BlockView({
  block,
  running,
  showReasoning,
  readImage,
  wsPath,
  onAnswer,
  onAnswerApproval,
  onPreviewText,
  onReveal,
  onAttMenu,
  onOpenPhoto,
  genui,
  onGenuiAction,
}: {
  block: Block;
  running: boolean;
  showReasoning: boolean;
  readImage: ((rel: string) => Promise<string | null>) | null;
  /** корень проекта — чтобы под заголовком тулкарточки показать полный путь */
  wsPath: string | null;
  onAnswer?: (id: string, answers: Record<string, string>) => void;
  onAnswerApproval?: (id: string, allow: boolean, scope?: "session" | "turn") => void;
  /** текстовое вложение → превью в правой панели (клик по вложению) */
  onPreviewText?: (a: Attachment) => void;
  /** «Открыть в проводнике» из ПКМ-меню вложения (пункт только если есть path) */
  onReveal?: (path: string) => void;
  /** ПКМ по вложению таймлайна: открыть контекстное меню (рисуется в Chat) */
  onAttMenu?: (a: Attachment, e: ReactMouseEvent) => void;
  /** клик по картинке вложения: просмотр фото поверх окна (лайтбокс в Chat) */
  onOpenPhoto?: (url: string, name: string) => void;
  /** настройки «Карточки» (GenUI): null — дефолты */
  genui?: GenUISettings | null;
  /** отправка действия карточки агенту; null — действия выключены */
  onGenuiAction?: ((name: string, data: Record<string, unknown>) => void) | null;
}) {
  if (block.kind === "round") {
    const n = Number(block.meta?.round ?? 0);
    const max = Number(block.meta?.max ?? 0);
    const label = block.meta?.last
      ? `финальный раунд ${n} · без инструментов`
      : max > 0
        ? `раунд ${n} из ${max}`
        : `раунд ${n}`;
    return <div className="round-tag">{label}</div>;
  }
  if (block.kind === "turn") {
    const mm = block.meta ?? {};
    const tok = Number(mm.answer_tokens ?? 0);
    const rate = Number(mm.tok_per_sec ?? 0);
    const partial = Boolean(mm.partial);
    return (
      <div
        className={`turnline${partial ? " partial" : ""}`}
        title={`раундов ${Number(mm.rounds ?? 0)}, шагов ${Number(mm.steps ?? 0)}`}
      >
        <span>⏱ {fmtMs(Number(mm.total_ms ?? 0))}</span>
        {rate > 0 && <span>⚡ {rate.toFixed(2)} ток/с</span>}
        <span>▣ {tok} токенов</span>
        {Number(mm.skills_loaded ?? 0) > 0 && (
          <span className="sb-skills" title="скилы, загруженные в этот ход (тела SKILL.md)">
            <SkillIcon size={12} /> {Number(mm.skills_loaded)} загр. · {Number(mm.skills_tokens ?? 0)} ток.
          </span>
        )}
        {Number(mm.context_tokens) > 0 && <span>контекст {fmtTok(Number(mm.context_tokens))}</span>}
        <span>остановка: {stopText(String(mm.finish ?? ""), Boolean(mm.capped), Boolean(mm.looped))}</span>
        {Boolean(mm.compacted) && <span className="sb-compact">контекст сжат</span>}
        {partial && <span className="sb-compact">счёт идёт…</span>}
      </div>
    );
  }
  if (block.kind === "user") {
    const atts = (block.meta?.attachments as Attachment[] | undefined) ?? [];
    // мокап: время внутри пузыря справа внизу
    const tsRaw = block.meta?.ts;
    const ts = typeof tsRaw === "number" ? new Date(tsRaw) : null;
    return (
      <div className="msg-user">
        {block.text ? block.text : null}
        {ts && <span className="msg-ts">{ts.toTimeString().slice(0, 5)}</span>}
        {atts.length > 0 && (
          <div className="msg-media">
            {atts.map((a, i) => (
              <AttView
                key={`${a.name}#${i}`}
                a={a}
                onPreviewText={onPreviewText}
                onMenu={onAttMenu}
                onOpenPhoto={onOpenPhoto}
              />
            ))}
          </div>
        )}
      </div>
    );
  }
  if (block.kind === "compact") {
    const done = Boolean(block.meta?.done);
    const failed = Boolean(block.meta?.failed);
    return (
      <div className={`compactline ${done ? "done" : "busy"} ${failed ? "failed" : ""}`}>
        <span className="ci">{done ? "✓" : <span className="spin">…</span>}</span>
        <span>{block.text}</span>
      </div>
    );
  }
  if (block.kind === "notice") {
    return <div className="warn-note">⚠ {block.text}</div>;
  }
  if (block.kind === "question") {
    return <QuestionCard block={block} onAnswer={onAnswer} />;
  }
  if (block.kind === "approval") {
    return <ApprovalCard block={block} onAnswerApproval={onAnswerApproval} />;
  }
  if (block.kind === "reasoning") {
    const closed = Boolean(block.meta?.closed);
    const chars = (block.meta?.chars as number) ?? (block.text?.length ?? 0);
    const ms = block.meta?.ms as number | undefined;
    if (!showReasoning && closed) return null;
    return (
      <details className="turn think" open={!closed || running}>
        <summary>
          <span className="ticon" data-tool="think" />
          <span className="ti">Размышления… {chars} симв.{ms ? ` · ${fmtMs(ms)}` : ""}</span>
        </summary>
        <div className="txt">{block.text}</div>
      </details>
    );
  }
  if (block.kind === "tool") {
    const name = (block.meta?.name as string) ?? "tool";
    const args = (block.meta?.arguments as string) ?? "";
    const done = Boolean(block.meta?.done);
    const ok = block.meta?.ok as boolean | undefined;
    const ms = block.meta?.ms as number | undefined;
    const output = (block.meta?.output as string) ?? "";
    const shot = shotRel(output);
    const t = toolTitle(name, args);
    // та же структура, что у блока размышлений: summary-строка + коробка содержимого
    return (
      <details className="turn think" open={!done || running}>
        <summary>
          <span className="ticon" data-tool={toolIcon(name)} />
          <span className="ti">
            {t.title}
            {done && ms !== undefined && ` · ${fmtMs(ms)}`}
            {done && output && ` · ${fmtBytes(output.length)}`}
          </span>
          <span className={`st ${done ? (ok ? "ok" : "err") : ""}`}>{done ? (ok ? "✓" : "✗") : "…"}</span>
        </summary>
        <div className="txt">
          {t.detail && <div className="tcard-sub">{t.detail}</div>}
          {t.path && (
            <div className="tcard-path" title={absPath(wsPath, t.path)}>
              {absPath(wsPath, t.path)}
            </div>
          )}
          {name === "edit_file" && <EditDiff args={args} />}
          {name === "write_file" && <ContentPreview args={args} />}
          {shot && readImage && <ShotPreview readImage={readImage} rel={shot} />}
          {output && <OutputView text={output} />}
        </div>
      </details>
    );
  }
  // Вложения под ответом: агент прикрепил файл через attach_file — мета-строка
  // привязана к answer-блоку (session.rs timeline_blocks); рисуем тем же AttView.
  const atts = (block.meta?.attachments as Attachment[] | undefined) ?? [];
  return (
    <>
      <RichAnswer text={block.text ?? ""} genui={genui ?? null} onAction={onGenuiAction ?? null} readImage={readImage} />
      {atts.length > 0 && (
        <div className="msg-media">
          {atts.map((a, i) => (
            <AttView
              key={`${a.name}#${i}`}
              a={a}
              onPreviewText={onPreviewText}
              onMenu={onAttMenu}
              onOpenPhoto={onOpenPhoto}
            />
          ))}
        </div>
      )}
    </>
  );
}

/** Ответ модели: текст и fence-карточки GenUI чередуются в потоке.
 *  Незакрытый fence (стрим) — плейсхолдер, битый JSON — код-блок с причинами. */
function RichAnswer({
  text,
  genui,
  onAction,
  readImage,
}: {
  text: string;
  genui: GenUISettings | null;
  onAction: ((name: string, data: Record<string, unknown>) => void) | null;
  readImage: ((rel: string) => Promise<string | null>) | null;
}) {
  const cards = genui?.cards !== false;
  const segs = useMemo(() => (cards ? splitSegments(text) : [{ kind: "text" as const, text }]), [text, cards]);
  const settings: GenUISettings = genui ?? {
    cards: true,
    charts: true,
    media: true,
    interactive: true,
    actions: false,
    mermaid: false,
    scene3d: false,
  };
  return (
    <div className="turn answer">
      {/* мокап: аватар и имя ассистента над ответом */}
      <div className="turn-who">
        <img className="who-mark" src={brandUrl} alt="" />
        <span className="who-name">Moh</span>
      </div>
      {segs.map((s, i) => {
        if (s.kind === "text") return <FencedText key={i} text={s.text} />;
        if (!s.complete) return <div key={i} className="g-off">карточка собирается…</div>;
        if (!s.spec)
          return (
            <div key={i} className="g-stack">
              {s.warnings.map((w, j) => (
                <div key={j} className="g-off">{w}</div>
              ))}
              <pre className="g-code">{s.raw}</pre>
            </div>
          );
        return <GenuiCard key={i} spec={s.spec} settings={settings} onAction={onAction} readImage={readImage} />;
      })}
    </div>
  );
}

/** Подсветка кода для карточки: комментарии, строки, ключевые слова, числа. */
function highlightCode(code: string): ReactNode[] {
  const re =
    /(\/\*[\s\S]*?\*\/|\/\/[^\n]*|#[^\n]*)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|\b(def|class|return|if|elif|else|for|while|import|from|as|with|try|except|finally|lambda|yield|async|await|True|False|None|true|false|null|undefined|function|const|let|var|new|typeof|interface|type|enum|public|private|static|void|struct|impl|fn|match|case|when|then|do|end|not|and|or|in|is|pass|raise|break|continue|export|default|throw|catch|switch|delete|instanceof|require|module|self|this|super|extends|implements|print|global)\b|(\b\d[\d_]*(?:\.\d+)?\b)/g;
  const out: ReactNode[] = [];
  let pos = 0;
  let k = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(code))) {
    if (m.index > pos) out.push(code.slice(pos, m.index));
    const cls = m[1] ? "hl-c" : m[2] ? "hl-s" : m[3] ? "hl-k" : "hl-n";
    out.push(
      <span key={k++} className={cls}>
        {m[0]}
      </span>,
    );
    pos = m.index + m[0].length;
  }
  if (pos < code.length) out.push(code.slice(pos));
  return out;
}

/** Карточка кода из мокапа: тёмная панель, язык и «Копировать» справа, подсветка. */
function CodeCard({ lang, code }: { lang: string; code: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard?.writeText(code).then(
      () => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1200);
      },
      () => undefined,
    );
  };
  return (
    <div className="codecard">
      <div className="cc-head">
        <span className="cc-lang">{lang || "код"}</span>
        <button className="cc-copy" onClick={copy} title="скопировать код">
          {copied ? "✓ скопировано" : "⧉ Копировать"}
        </button>
      </div>
      <pre className="cc-body">{highlightCode(code)}</pre>
    </div>
  );
}

/** Текст ответа: абзацы и ```-fence → карточки кода (мокап), а не сырые бэктики. */
export function FencedText({ text }: { text: string }) {
  const re = /```([a-zA-Z0-9_+-]*)[^\n]*\n([\s\S]*?)```/g;
  const parts: ReactNode[] = [];
  let pos = 0;
  let k = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (m.index > pos)
      parts.push(
        <div key={`t${k++}`} className="ra-text">
          {text.slice(pos, m.index)}
        </div>,
      );
    parts.push(<CodeCard key={`c${k++}`} lang={m[1] ?? ""} code={m[2]} />);
    pos = m.index + m[0].length;
  }
  if (pos < text.length)
    parts.push(
      <div key={`t${k++}`} className="ra-text">
        {text.slice(pos)}
      </div>,
    );
  if (!parts.length)
    parts.push(
      <div key="t0" className="ra-text">
        {text}
      </div>,
    );
  return <>{parts}</>;
}

/** Человекочитаемое имя вызова: «Чтение файла …» вместо read_file + сырой JSON.
    `path` — путь аргумента (для файловых инструментов), чтобы под заголовком
    показать полный абсолютный путь мелким шрифтом. */
/** Значок инструмента в summary-строке: CSS красит SVG-маску цветом строки.
   Неизвестный инструмент — общий значок, чтобы строка не разъезжалась. */
export function toolIcon(name: string): string {
  // фоновый запуск — тот же значок, что у exec: разница лишь в режиме ожидания
  if (name === "bg_exec") return "exec";
  const known = ["read_file", "write_file", "edit_file", "exec", "list_dir", "screenshot", "ask_user"];
  return known.includes(name) ? name : "other";
}

function toolTitle(name: string, args: string): { title: string; detail: string; path: string } {
  let a: Record<string, unknown> = {};
  try {
    a = JSON.parse(args) as Record<string, unknown>;
  } catch {
    // аргументы бывают обрезаны на полслове посреди стриминга — не беда
  }
  const str = (k: string) => (typeof a[k] === "string" ? (a[k] as string) : "");
  switch (name) {
    case "read_file": {
      const bits = [a.offset ? `с строки ${a.offset}` : "", a.limit ? `${a.limit} строк` : ""].filter(Boolean).join(", ");
      return { title: `Чтение файла «${str("path")}»`, detail: bits, path: str("path") };
    }
    case "write_file":
      return {
        title: `Запись файла «${str("path")}»`,
        detail: "",
        path: str("path"),
      };
    case "edit_file":
      return { title: `Правка файла «${str("path")}»`, detail: "", path: str("path") };
    case "bg_exec":
      return { title: `Фоновый запуск «${str("command")}»`, detail: "ход не ждёт завершения", path: "" };
    case "bg_output":
      return { title: `Лог фоновой задачи ${str("id")}`, detail: "", path: "" };
    case "bg_list":
      return { title: "Список фоновых задач", detail: "", path: "" };
    case "bg_stop":
      return { title: `Останов фоновой задачи ${str("id")}`, detail: "", path: "" };
    case "list_dir": {
      const p = str("path");
      return { title: p && p !== "." ? `Просмотр папки «${p}»` : "Просмотр папки проекта", detail: "", path: p };
    }
    case "exec": {
      const cmd = str("command");
      // в ядре exec — это PowerShell (pwsh -Command), а не «exec». Заголовок — суть
      // команды, чтобы было понятно без раскрытия; сама команда остаётся в деталях.
      return { title: describeCommand(cmd), detail: clip(oneLine(cmd), 140), path: "" };
    }
    case "screenshot":
      return { title: "Снимок экрана", detail: "", path: "" };
    case "attach_file":
      return { title: `Прикрепить файл «${str("path")}»`, detail: "", path: str("path") };
    case "ask_user":
      return { title: "Вопрос пользователю", detail: clip(oneLine(str("question")), 120), path: "" };
    default:
      return { title: name, detail: clip(oneLine(args), 120), path: "" };
  }
}

/** полный путь для подзаголовка: относительный от корня проекта → абсолютный (windows) */
function absPath(wsPath: string | null, p: string): string {
  if (!p) return "";
  if (/^[a-zA-Z]:[\\/]/.test(p) || p.startsWith("\\\\") || p.startsWith("/")) return p;
  if (!wsPath) return p;
  return `${wsPath.replace(/[\\/]+$/, "")}\\${p.replace(/^[\\/]+/, "").replace(/\//g, "\\")}`;
}

function clip(s: string, n: number): string {
  return s.length > n ? `${s.slice(0, n - 1)}…` : s;
}

/** вывод инструмента: длинное не показываем целиком — начало, «ещё N строк», конец */
export function OutputView({ text }: { text: string }) {
  const [full, setFull] = useState(false);
  const lines = text.split("\n");
  const HEAD = 3;
  const TAIL = 2;
  if (full || lines.length <= HEAD + TAIL + 1) return <pre>{text}</pre>;
  const hidden = lines.length - HEAD - TAIL;
  return (
    <>
      <pre>{lines.slice(0, HEAD).join("\n")}</pre>
      <button className="out-more" onClick={() => setFull(true)} title="показать весь вывод">
        … ещё {hidden} строк · показать всё
      </button>
      <pre className="tail">{lines.slice(lines.length - TAIL).join("\n")}</pre>
    </>
  );
}

/** правка файла: построчный дифф old_text → new_text, чтобы было видно «что на что» */
export function EditDiff({ args }: { args: string }) {
  const a = parseArgs(args);
  const old = typeof a.old_text === "string" ? a.old_text : "";
  const nw = typeof a.new_text === "string" ? a.new_text : "";
  if (!old && !nw) return null;
  const dl = diffLines(old, nw);
  if (!dl) {
    return (
      <details className="tdiff" open>
        <summary>замена · фрагмент слишком большой для построчного диффа</summary>
        <div className="tdiff-body">
          <div className="dl dl-del">
            <span className="dl-sign">−</span>
            <span className="dl-text">было: {clip(oneLine(old), 200)}</span>
          </div>
          <div className="dl dl-add">
            <span className="dl-sign">+</span>
            <span className="dl-text">стало: {clip(oneLine(nw), 200)}</span>
          </div>
        </div>
      </details>
    );
  }
  const { del, add } = diffCounts(dl);
  const shown = trimDiff(dl);
  return (
    <details className="tdiff" open>
      <summary>
        замена · −{del} +{add} строк
      </summary>
      <div className="tdiff-body">
        {shown.map((l, i) => (
          <div key={i} className={`dl dl-${l.kind}`}>
            <span className="dl-sign">{l.kind === "add" ? "+" : l.kind === "del" ? "−" : " "}</span>
            <span className="dl-text">{l.text || "\u00A0"}</span>
          </div>
        ))}
      </div>
    </details>
  );
}

/** запись файла: показываем САМО содержимое (зелёными строками), а не только размер */
export function ContentPreview({ args }: { args: string }) {
  const [full, setFull] = useState(false);
  const content = typeof parseArgs(args).content === "string" ? (parseArgs(args).content as string) : "";
  if (!content) return null;
  const lines = content.split("\n");
  const HEAD = 24;
  const shownLines = full ? lines : lines.slice(0, HEAD);
  const hidden = lines.length - shownLines.length;
  return (
    <details className="tdiff" open>
      <summary>
        записано · {lines.length} строк · {fmtBytes(content.length)}
      </summary>
      <div className="tdiff-body">
        {shownLines.map((ln, i) => (
          <div key={i} className="dl dl-add">
            <span className="dl-sign">+</span>
            <span className="dl-text">{ln || "\u00A0"}</span>
          </div>
        ))}
        {hidden > 0 && (
          <button className="out-more" onClick={() => setFull(true)} title="показать всё содержимое">
            … ещё {hidden} строк · показать всё
          </button>
        )}
      </div>
    </details>
  );
}

function parseArgs(args: string): Record<string, unknown> {
  try {
    return JSON.parse(args) as Record<string, unknown>;
  } catch {
    return {};
  }
}

/** относительный путь PNG: temp/… (рядом с exe) или исторический shots/… */
function shotRel(output: string): string | null {
  const m = output.match(/(?:temp|shots|media)\/[^\s"'()]+\.png/);
  return m ? m[0] : null;
}

/** превью скриншота из папки проекта (читает Rust, size-кап 4 МБ) */
function ShotPreview({ readImage, rel }: { readImage: (rel: string) => Promise<string | null>; rel: string }) {
  const [url, setUrl] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    let live = true;
    readImage(rel)
      .then((u) => live && setUrl(u))
      .catch(() => live && setUrl(null));
    return () => {
      live = false;
    };
  }, [rel, readImage]);
  if (url === undefined) return <div className="shot-loading">грузим превью…</div>;
  if (!url) return null;
  return (
    <a className="shot" href={url} target="_blank" rel="noreferrer" title={`открыть ${rel}`}>
      <img src={url} alt={rel} />
    </a>
  );
}

/** нижняя панель метрик: три отдельные плитки (контекст / токены / сессия),
    каждая кликабельна и раскрывает своё меню — как отдельные панели в DSH. */
function StatBar({
  m,
  report,
  settings,
  onReport,
  onCompact,
}: {
  m: SessionMetrics | null;
  report: ContextReport | null;
  settings: GuiSettings | null;
  onReport: () => void;
  onCompact: () => void;
}) {
  const [open, setOpen] = useState<"ctx" | "tok" | "sess" | "rate" | null>(null);
  const toggle = (k: "ctx" | "tok" | "sess" | "rate") => {
    const next = open === k ? null : k;
    setOpen(next);
    if (next) onReport();
  };
  // в новом диалоге метрик нет — строку не показываем, пока не придут данные
  if (!m || m.turns === 0) return null;
  const budget = m?.contextBudget || report?.budget || 0;
  // откуда бюджет: окно модели (как в ядре) или настройка — если окно не известно
  const budgetSrc =
    m?.budgetSource ?? report?.budgetSource ?? (settings ? contextSource(activeModel(settings)) : undefined);
  // в старых сессиях метрик нет (contextTokens = 0) — берём разбивку от ядра
  const reportTotal = (report?.system ?? 0) + (report?.tools ?? 0) + (report?.messages ?? 0);
  const ctx = m?.contextTokens || reportTotal;
  const pct = budget > 0 ? Math.min(100, Math.round((ctx / budget) * 100)) : 0;
  const cache =
    m && m.promptTokens > 0 ? Math.round((Math.min(m.cachedTokens, m.promptTokens) / m.promptTokens) * 100) : 0;
  const t = m?.lastTurn ?? null;
  const rate = t ? turnRate(t) : 0;
  const sessRate = m && (m.llmMs ?? 0) > 0 ? ((m.completionTokens ?? 0) / (m.llmMs / 1000)) : 0;
  const total = (m?.promptTokens ?? 0) + (m?.completionTokens ?? 0);
  const sessLabel = !m || m.turns === 0 ? "ходов не было" : m.hasStats ? `${m.turns} ход. · ${m.steps} шагов` : `${m.turns} ход. · метрик нет`;
  return (
    <div className="statbar">
      <div className="sb-cells">
        <button className={`sb-cell ${open === "ctx" ? "on" : ""}`} onClick={() => toggle("ctx")} title="занятый контекст — клик для разбивки">
          <span className="sb-l">контекст</span>
          <span className="sb-bar" title={`${fmtTok(ctx)} из ${fmtTok(budget)}`}>
            <i style={{ width: `${pct}%` }} />
          </span>
          <span className="sb-v">{pct}%</span>
        </button>
        <button className={`sb-cell ${open === "tok" ? "on" : ""}`} onClick={() => toggle("tok")} title="токены за сессию — клик для разбивки">
          <span className="sb-l">токены</span>
          <span className="sb-v">{m?.estimated ? "~" : ""}{fmtTok(total)}</span>
          {cache > 0 && <span className="sb-tag">{cache}% cache</span>}
        </button>
        <button className={`sb-cell ${open === "sess" ? "on" : ""}`} onClick={() => toggle("sess")} title="статистика сессии — клик для подробностей">
          <span className="sb-l">сессия</span>
          <span className="sb-v">{sessLabel}</span>
        </button>
        <button className={`sb-cell ${open === "rate" ? "on" : ""}`} onClick={() => toggle("rate")} title="скорость генерации в токенах/сек — клик для подробностей">
          <span className="sb-l">скорость</span>
          <span className="sb-v">{fmtRate(rate)}</span>
        </button>
      </div>

      {open === "ctx" && (
        <div className="sb-pop">
          <div className="sb-pop-h">
            <b>Контекст запроса</b>
            <span className="k">плавающее окно</span>
            <button className="sb-x" onClick={() => setOpen(null)} title="закрыть">✕</button>
          </div>
          <div className="sb-row"><span>System prompt</span><b>~{fmtTok(report?.system ?? 0)}</b></div>
          <div className="sb-row"><span>Tool definitions</span><b>~{fmtTok(report?.tools ?? 0)}</b></div>
          <div className="sb-row"><span>Messages</span><b>~{fmtTok(report?.messages ?? 0)}</b></div>
          {report?.compacted && (
            <div className="sb-row"><span>из них конспект</span><b>~{fmtTok(report.summary)} · покрыто {report.count}</b></div>
          )}
          <div className="sb-div" />
          <div className="sb-row">
            <span>Занято</span>
            <b>
              ~{fmtTok(ctx)} из {fmtTok(budget)}
            </b>
          </div>
          <div className="sb-row"><span>Бюджет</span><b>{budgetSrc === "model" ? "из окна модели" : "из настройки"}</b></div>
          <div className="sb-bar wide">
            <i style={{ width: `${pct}%` }} />
          </div>
          {report?.model && <div className="sb-row"><span>Модель</span><b>{report.model}</b></div>}
          <div className="sb-actions">
            <button className="sb-btn" onClick={onReport}>пересчитать</button>
            <button className="sb-btn" onClick={onCompact}>сжать сейчас (/compact)</button>
          </div>
        </div>
      )}

      {open === "tok" && (
        <div className="sb-pop">
          <div className="sb-pop-h">
            <b>Токены</b>
            <span className="k">{m?.estimated ? "оценка по тексту истории" : "за всю сессию"}</span>
            <button className="sb-x" onClick={() => setOpen(null)} title="закрыть">✕</button>
          </div>
          <div className="sb-row"><span>Uncached input</span><b>{fmtTok(Math.max(0, (m?.promptTokens ?? 0) - (m?.cachedTokens ?? 0)))}</b></div>
          <div className="sb-row"><span>Cached input</span><b>{fmtTok(m?.cachedTokens ?? 0)}</b></div>
          <div className="sb-row"><span>Output</span><b>{fmtTok(m?.completionTokens ?? 0)}</b></div>
          <div className="sb-div" />
          <div className="sb-row"><span>Всего</span><b>{fmtTok(total)}</b></div>
          <div className="sb-row"><span>Cache hit</span><b>{cache}%</b></div>
          <div className="sb-row"><span>Скорость последнего хода</span><b>{rate > 0 ? `${rate.toFixed(1)} tok/s` : "—"}</b></div>
        </div>
      )}

      {open === "sess" && (
        <div className="sb-pop">
          <div className="sb-pop-h">
            <b>Статистика сессии</b>
            <span className="k">{m?.hasStats ? "из метрик ходов" : "ходы по истории, токены — оценка"}</span>
            <button className="sb-x" onClick={() => setOpen(null)} title="закрыть">✕</button>
          </div>
          <div className="sb-row"><span>Ходы</span><b>{m?.turns ?? 0}</b></div>
          <div className="sb-row"><span>Шаги (вызовы инструментов)</span><b>{m?.steps ?? 0}</b></div>
          <div className="sb-row"><span>Время модели</span><b>{fmtMs(m?.llmMs ?? 0)}</b></div>
          <div className="sb-row"><span>Время инструментов</span><b>{fmtMs(m?.toolsMs ?? 0)}</b></div>
          <div className="sb-div" />
          <div className="sb-row"><span>Последний ход</span><b>{t ? fmtMs(Number(t.total_ms)) : "—"}</b></div>
          <div className="sb-row"><span>Первый символ (TTFT)</span><b>{t ? fmtMs(Number(t.ttft_ms)) : "—"}</b></div>
          <div className="sb-row"><span>Раундов в последнем ходе</span><b>{t ? Number(t.rounds) : "—"}</b></div>
          <div className="sb-row"><span>Причина остановки</span><b>{stopText(t?.finish ?? "", Boolean(t?.capped), Boolean(t?.looped))}</b></div>
        </div>
      )}
      {open === "rate" && (
        <div className="sb-pop">
          <div className="sb-pop-h">
            <b>Скорость</b>
            <span className="k">ход, сессия и флаги провайдера</span>
            <button className="sb-x" onClick={() => setOpen(null)} title="закрыть">✕</button>
          </div>
          <div className="sb-row"><span>Последний ход</span><b>{fmtRate(rate)}</b></div>
          <div className="sb-row"><span>По всей сессии</span><b>{fmtRate(sessRate)}</b></div>
          <div className="sb-div" />
          <div className="sb-row"><span>Генерация (провайдер)</span><b>{fmtRate(t?.provider_tok_per_sec ?? 0)}</b></div>
          <div className="sb-row"><span>Промпт (провайдер)</span><b>{fmtRate(t?.provider_prompt_tok_per_sec ?? 0)}</b></div>
        </div>
      )}
    </div>
  );
}

/** токены ответа/сек: серверные timings, иначе локальные таймеры */
function turnRate(t: TurnStats): number {
  if (t.provider_tok_per_sec > 0) return t.provider_tok_per_sec;
  const ans = t.completion_tokens - t.reasoning_tokens;
  return t.answer_ms > 0 ? (ans * 1000) / t.answer_ms : 0;
}

/** Причина остановки ответа по-русски (то же, что печатает ядро). */
export function stopText(finish: string, capped = false, looped = false): string {
  if (looped) return "цикл: повторяющиеся вызовы";
  if (capped) return "лимит раундов";
  switch (finish) {
    case "":
      return "—";
    case "stop":
      return "EOS / stop";
    case "length":
      return "упёрся в max tokens";
    case "tool_calls":
      return "вызвал инструменты";
    case "content_filter":
      return "фильтр содержимого";
    default:
      return finish;
  }
}

/** Tiny PNG (1×1) для демо-скриншота предпросмотра: `?img=1`. */
function demoImages(): Attachment[] {
  const q = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
  if (q.get("img") !== "1") return [];
  const data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  return [{ kind: "image", name: "shot-demo.png", mime: "image/png", size: data.length, data }];
}

/** Что агент делает прямо сейчас — по последнему блоку таймлайна. */
function statusOf(blocks: Block[]): string {
  const b = [...blocks].reverse().find((x) => x.kind !== "notice");
  if (!b) return "запрос отправлен…";
  if (b.kind === "reasoning") return "думаю…";
  if (b.kind === "tool")
    return b.meta?.done
      ? "жду продолжение…"
      : `выполняю: ${toolTitle(String(b.meta?.name ?? "инструмент"), String(b.meta?.arguments ?? "")).title.toLowerCase()}…`;
  if (b.kind === "answer") return "пишу ответ…";
  if (b.kind === "round") {
    const n = b.meta?.round ?? "?";
    if (b.meta?.last) return "итог без инструментов…";
    const max = Number(b.meta?.max ?? 0);
    return max > 0 ? `раунд ${n} из ${max}…` : `раунд ${n}…`;
  }
  if (b.kind === "user") return "отправляю…";
  return "работает…";
}

function dataUrl(a: Attachment): string {
  const mime = a.mime || (a.kind === "audio" ? "audio/wav" : "image/png");
  return `data:${mime};base64,${a.data ?? ""}`;
}

/** Вложение в таймлайне: картинка с предпросмотром, голос с воспроизведением, текст файлом.
 *  ПКМ — контекстное меню (проводник/скачать); клик по текстовому — превью в панели. */
function AttView({
  a,
  onPreviewText,
  onMenu,
  onOpenPhoto,
}: {
  a: Attachment;
  onPreviewText?: (a: Attachment) => void;
  onMenu?: (a: Attachment, e: ReactMouseEvent) => void;
  onOpenPhoto?: (url: string, name: string) => void;
}) {
  const menu = onMenu ? { onContextMenu: (e: ReactMouseEvent) => onMenu(a, e) } : {};
  if (a.kind === "image" && a.data) {
    const url = dataUrl(a);
    return (
      <span className="att-media image" {...menu}>
        <a
          href={url}
          target="_blank"
          rel="noreferrer"
          title={onOpenPhoto ? "увеличить (клик) · ПКМ — меню" : "открыть в новой вкладке"}
          onClick={
            onOpenPhoto
              ? (e) => {
                  e.preventDefault();
                  onOpenPhoto(url, a.name);
                }
              : undefined
          }
        >
          <img src={url} alt={a.name} />
        </a>
        <a className="dl" href={url} download={a.name} title="сохранить файл">
          ⤓ {fmtBytes(a.size)}
        </a>
      </span>
    );
  }
  if (a.kind === "audio" && a.data) {
    const url = dataUrl(a);
    return (
      <span className="att-media audio" {...menu}>
        <audio controls src={url} />
        <a className="dl" href={url} download={a.name} title="сохранить запись">
          ⤓ {fmtBytes(a.size)}
        </a>
      </span>
    );
  }
  const clickable = a.kind === "text" && onPreviewText;
  return (
    <span
      className={`att-media file${clickable ? " clickable" : ""}`}
      title={`${a.name} · ${a.mime}${clickable ? " · клик — превью в панели" : ""}`}
      {...menu}
      onClick={clickable ? () => onPreviewText?.(a) : undefined}
    >
      <b>📄 {a.name}</b>
      <span>{fmtBytes(a.size)}</span>
      {a.text ? (
        <details>
          <summary>содержимое</summary>
          <pre>{a.text.slice(0, 4000)}</pre>
        </details>
      ) : null}
    </span>
  );
}
