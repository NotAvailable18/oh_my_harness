import { FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { invoke, onEvent } from "../lib/api";
import type {
  Block,
  ContextReport,
  GuiSettings,
  MohEvent,
  Profile,
  QuestionItem,
  SessionMeta,
  SessionMetrics,
  TurnStats,
} from "../lib/types";
import BgStrip from "./BgStrip";
import { Sheet } from "./Sheet";
import SubAgentsSheet from "./SubAgentsSheet";

interface LiveTool {
  name: string;
  arguments: string;
  ok?: boolean;
  ms?: number;
  output?: string;
}

interface LiveState {
  reasoning: string;
  answer: string;
  tools: LiveTool[];
  questions: { id: string; items: QuestionItem[] }[];
  notices: string[];
}

const EMPTY_LIVE: LiveState = { reasoning: "", answer: "", tools: [], questions: [], notices: [] };

/** Открытый чат: история + живой ход + композер. */
export default function ChatView({
  workspaceId,
  sessionId,
  onBack,
}: {
  workspaceId: string;
  sessionId: string | null;
  onBack: () => void;
}) {
  // sid — реальная сессия; null значит «черновик»: запись в базе создаётся
  // лениво, при первом отправленном сообщении (как на десктопе).
  const [sid, setSid] = useState<string | null>(sessionId);
  const [pendingProfile, setPendingProfile] = useState<string | null>(null);
  const [pendingModel, setPendingModel] = useState<{ provider: string; model: string } | null>(null);
  const [blocks, setBlocks] = useState<Block[]>([]);
  const [live, setLive] = useState<LiveState>(EMPTY_LIVE);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [input, setInput] = useState("");
  const [modelSheet, setModelSheet] = useState(false);
  const [meta, setMeta] = useState<SessionMeta | null>(null);
  const [profileSheet, setProfileSheet] = useState(false);
  const [showSubs, setShowSubs] = useState(false);
  // «командная работа» (суб-агенты): флаг сессии; в черновике — локально до создания
  const [teamWork, setTeamWork] = useState(false);
  const teamInit = useRef<string | null>(null);
  const [metrics, setMetrics] = useState<SessionMetrics | null>(null);
  const [report, setReport] = useState<ContextReport | null>(null);
  const [tile, setTile] = useState<"ctx" | "tok" | "sess" | "rate" | null>(null);
  const [liveRate, setLiveRate] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const stickBottom = useRef(true);
  const turnDone = useRef(true);
  const turnT0 = useRef(0);
  const liveChars = useRef(0);

  const load = useCallback(async () => {
    if (!sid) return;
    try {
      const list = await invoke<Block[]>("load_session", { workspace_id: workspaceId, session_id: sid });
      setBlocks(list);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, [workspaceId, sid]);

  const loadMeta = useCallback(async () => {
    if (!sid) return;
    try {
      const list = await invoke<SessionMeta[]>("list_sessions", { workspace_id: workspaceId });
      const m = list.find((s) => s.id === sid) ?? null;
      setMeta(m);
      // при открытии сессии один раз подтягиваем её флаг суб-агентов
      if (teamInit.current !== sid) {
        teamInit.current = sid;
        setTeamWork(m?.subagents === true);
      }
    } catch {
      /* мета не критична */
    }
  }, [workspaceId, sid]);

  const loadMetrics = useCallback(async () => {
    if (!sid) return;
    try {
      const [m, r] = await Promise.all([
        invoke<SessionMetrics>("session_stats", { workspace_id: workspaceId, session_id: sid }),
        invoke<ContextReport>("context_report", { workspace_id: workspaceId, session_id: sid }),
      ]);
      setMetrics(m);
      setReport(r);
    } catch {
      /* метрики не критичны */
    }
  }, [workspaceId, sid]);

  useEffect(() => {
    load();
    loadMeta();
    loadMetrics();
  }, [load, loadMeta, loadMetrics]);

  // живой ход: события moh://event с этим же sid
  useEffect(() => {
    return onEvent((evt) => {
      if (evt.name === "moh://lagged") {
        // события потеряны: перечитываем открытую сессию и метрики
        load();
        loadMeta();
        loadMetrics();
        return;
      }
      if (evt.name !== "moh://event") return;
      const p = evt.payload as MohEvent & { sid?: string };
      if (p.sid !== sid) return;
      switch (p.type) {
        case "reasoning":
          setLive((l) => ({ ...l, reasoning: l.reasoning + p.text }));
          break;
        case "delta":
          liveChars.current += p.text.length;
          setLive((l) => ({ ...l, answer: l.answer + p.text }));
          {
            const sec = (Date.now() - turnT0.current) / 1000;
            if (sec > 1.5) setLiveRate(liveChars.current / 4 / sec);
          }
          break;
        case "tool_start":
          setLive((l) => ({ ...l, tools: [...l.tools, { name: p.name, arguments: p.arguments }] }));
          break;
        case "tool_end":
          setLive((l) => {
            const tools = [...l.tools];
            for (let i = tools.length - 1; i >= 0; i--) {
              if (tools[i].name === p.name && tools[i].ok === undefined) {
                tools[i] = { ...tools[i], ok: p.ok, ms: p.ms, output: p.output };
                break;
              }
            }
            return { ...l, tools };
          });
          break;
        case "question":
          setLive((l) => ({ ...l, questions: [...l.questions, { id: p.id, items: p.items }] }));
          break;
        case "question_answered":
          // ответ пришёл с другого клиента — живой карточки больше нет
          setLive((l) => ({
            ...l,
            questions: l.questions.filter((q) => !q.items.some((it) => it.id === p.qid)),
          }));
          break;
        case "notice":
          setLive((l) => ({ ...l, notices: [...l.notices, p.text] }));
          break;
        case "compact_start":
          setLive((l) => ({ ...l, notices: [...l.notices, `сжимаю контекст: ${p.messages} сообщений…`] }));
          break;
        case "compact_end":
          setLive((l) => ({
            ...l,
            notices: [
              ...l.notices.filter((n) => !n.startsWith("сжимаю контекст")),
              `✓ контекст сжат: ${p.messages} → конспект ~${p.summary_tokens} ток.`,
            ],
          }));
          break;
        case "done":
          turnDone.current = true;
          setRunning(false);
          setLive(EMPTY_LIVE);
          setLiveRate(0);
          liveChars.current = 0;
          if (p.error) setError(p.error);
          load();
          loadMeta();
          loadMetrics();
          break;
      }
    });
  }, [sid, load, loadMeta, loadMetrics]);

  // автопрокрутка вниз, если пользователь не уехал наверх
  useEffect(() => {
    const el = scrollRef.current;
    if (el && stickBottom.current) el.scrollTop = el.scrollHeight;
  }, [blocks, live]);

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    stickBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
  };

  const toggleTeam = async (on: boolean) => {
    setTeamWork(on);
    if (!sid) return; // черновик: применится при создании сессии в send()
    try {
      await invoke<boolean>("set_session_subagents", {
        workspace_id: workspaceId,
        session_id: sid,
        enabled: on,
      });
    } catch (e) {
      setError(String((e as Error).message ?? e));
      setTeamWork(!on);
    }
  };

  const send = async (e?: FormEvent) => {
    e?.preventDefault();
    const text = input.trim();
    if (!text || running) return;
    setInput("");
    setError(null);
    setRunning(true);
    turnDone.current = false;
    stickBottom.current = true;
    turnT0.current = Date.now();
    liveChars.current = 0;
    setLiveRate(0);
    setBlocks((b) => [...b, { kind: "user", text }]);
    setLive({ ...EMPTY_LIVE });
    try {
      let target = sid;
      if (!target) {
        // черновик: сессия создаётся здесь — вместе с первым сообщением,
        // с выбранными заранее профилем и моделью
        const created = await invoke<SessionMeta>("create_session", {
          workspace_id: workspaceId,
          profile: pendingProfile ?? undefined,
          provider: pendingModel?.provider ?? undefined,
          model: pendingModel?.model ?? undefined,
        });
        target = created.id;
        // помечаем «уже инициализировано»: loadMeta не должен сбросить галку
        // старой мета-строкой до записи флага суб-агентов
        teamInit.current = target;
        setSid(target);
        if (teamWork) {
          // галка в черновике: включаем командную работу сразу после создания
          await invoke("set_session_subagents", {
            workspace_id: workspaceId,
            session_id: target,
            enabled: true,
          }).catch(() => {});
        }
      }
      await invoke("run_turn", { workspace_id: workspaceId, session_id: target, text, attachments: [] });
    } catch (err) {
      setError(String((err as Error).message ?? err));
    } finally {
      if (!turnDone.current) {
        turnDone.current = true;
        setRunning(false);
        load();
      }
    }
  };

  const stop = () => {
    invoke("stop_turn").catch(() => {});
  };

  const hasLive = live.reasoning || live.answer || live.tools.length > 0 || live.questions.length > 0 || live.notices.length > 0;

  return (
    <div className="chat-view">
      <header className="page-head">
        <button className="icon-btn" onClick={onBack} aria-label="Назад">
          ←
        </button>
        <div className="head-title">{meta?.title || (sid ? "Чат" : "Новый чат")}</div>
        {(!meta || meta.messages === 0) && (
          <button className="chip head-chip" onClick={() => setProfileSheet(true)} title="Профиль чата">
            ⛯ {pendingProfile ?? meta?.profile ?? "профиль"}
          </button>
        )}
        <button className="icon-btn" onClick={() => setModelSheet(true)} aria-label="Модель чата">
          ⚙
        </button>
        <button className="icon-btn" onClick={() => setShowSubs(true)} aria-label="Суб-агенты">
          👥
        </button>
      </header>

      <BgStrip />

      {error && (
        <div className="error-banner">
          {error}
          <button className="icon-btn" onClick={() => setError(null)} aria-label="Скрыть">
            ✕
          </button>
        </div>
      )}

      <div className="chat-scroll" ref={scrollRef} onScroll={onScroll}>
        {blocks.map((b, i) => (
          <BlockView key={`${b.kind}-${i}`} block={b} />
        ))}
        {hasLive && <LiveView live={live} />}
        {running && !hasLive && (
          <div className="notice-row">
            <span className="dot-typing">●</span> думает…
          </div>
        )}
      </div>

      {metrics && metrics.turns > 0 && (
        <StatBar
          m={metrics}
          report={report}
          liveRate={liveRate}
          running={running}
          activeTile={tile}
          onTile={(k) => setTile(tile === k ? null : k)}
        />
      )}

      <label className="team-row">
        <input
          type="checkbox"
          checked={teamWork}
          onChange={(e) => void toggleTeam(e.target.checked)}
        />
        Командная работа (суб-агенты)
      </label>

      <form className="composer" onSubmit={send}>
        <textarea
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
          placeholder="Сообщение…"
          rows={1}
        />
        {running ? (
          <button type="button" className="send-btn stop" onClick={stop} aria-label="Остановить">
            ■
          </button>
        ) : (
          <button type="submit" className="send-btn" disabled={!input.trim()} aria-label="Отправить">
            ➤
          </button>
        )}
      </form>

      {modelSheet && (
        <ModelSheet
          workspaceId={workspaceId}
          sessionId={sid}
          onClose={() => setModelSheet(false)}
          onDraftPick={(provider, model) => setPendingModel({ provider, model })}
        />
      )}

      {tile && metrics && (
        <MetricsSheet
          tile={tile}
          m={metrics}
          report={report}
          liveRate={liveRate}
          running={running}
          workspaceId={workspaceId}
          sessionId={sid ?? ""}
          onClose={() => setTile(null)}
          onRecalc={loadMetrics}
          onCompacted={() => {
            loadMetrics();
            load();
          }}
        />
      )}

      {profileSheet && (
        <ProfileSheet
          workspaceId={workspaceId}
          sessionId={sid}
          current={pendingProfile ?? meta?.profile ?? null}
          onClose={() => setProfileSheet(false)}
          onDone={loadMeta}
          onDraftPick={(id) => setPendingProfile(id)}
        />
      )}

      {showSubs && <SubAgentsSheet workspaceId={workspaceId} onClose={() => setShowSubs(false)} />}
    </div>
  );
}

// ── Блоки истории ──────────────────────────────────────────────────────────────

function BlockView({ block }: { block: Block }) {
  const meta = block.meta ?? {};
  switch (block.kind) {
    case "user":
      return <div className="bubble user">{block.text}</div>;
    case "answer":
      return <div className="bubble answer">{block.text}</div>;
    case "reasoning":
      return (
        <details className="reasoning">
          <summary>раздумье · {block.text?.length ?? 0} симв.</summary>
          <div className="reasoning-text">{block.text}</div>
        </details>
      );
    case "tool": {
      const done = meta.done !== false;
      const ok = meta.ok !== false;
      return (
        <details className={`tool ${done ? (ok ? "ok" : "err") : "run"}`}>
          <summary>
            <span className="tool-name">🔧 {String(meta.name ?? "tool")}</span>
            {done && <span className="tool-ms">{fmtMs(meta.ms)}</span>}
            {!done && <span className="tool-ms">…</span>}
          </summary>
          {meta.arguments ? <pre className="tool-args">{short(String(meta.arguments), 600)}</pre> : null}
          {done && meta.output ? <pre className="tool-out">{short(String(meta.output), 1200)}</pre> : null}
        </details>
      );
    }
    case "notice":
      return <div className="notice-row">{block.text}</div>;
    case "compact":
      return <div className="notice-row compact">⤓ {block.text}</div>;
    case "turn":
      return <TurnLine stats={meta as unknown as TurnStats} />;
    case "question":
      return <QuestionCard items={(meta.items as QuestionItem[]) ?? []} answered />;
    default:
      return null;
  }
}

function TurnLine({ stats }: { stats: TurnStats }) {
  const parts: string[] = [];
  if (stats.total_ms) parts.push(`⏱ ${fmtMs(stats.total_ms)}`);
  if (stats.completion_tokens) parts.push(`▣ ${stats.completion_tokens} ток`);
  if (stats.rounds) parts.push(`↻ ${stats.rounds}`);
  if (stats.tool_calls) parts.push(`🔧 ${stats.tool_calls}`);
  if (!parts.length) return null;
  return <div className="turn-line">{parts.join(" · ")}</div>;
}

// ── Живой ход ──────────────────────────────────────────────────────────────────

function LiveView({ live }: { live: LiveState }) {
  return (
    <>
      {live.reasoning && (
        <details className="reasoning" open>
          <summary>раздумье…</summary>
          <div className="reasoning-text">{live.reasoning}</div>
        </details>
      )}
      {live.tools.map((t, i) => (
        <details key={i} className={`tool ${t.ok === undefined ? "run" : t.ok ? "ok" : "err"}`}>
          <summary>
            <span className="tool-name">🔧 {t.name}</span>
            {t.ok !== undefined && <span className="tool-ms">{fmtMs(t.ms)}</span>}
            {t.ok === undefined && <span className="tool-ms">…</span>}
          </summary>
          {t.arguments ? <pre className="tool-args">{short(t.arguments, 600)}</pre> : null}
          {t.output ? <pre className="tool-out">{short(t.output, 1200)}</pre> : null}
        </details>
      ))}
      {live.answer && <div className="bubble answer">{live.answer}</div>}
      {live.notices.map((n, i) => (
        <div key={i} className="notice-row">
          {n}
        </div>
      ))}
      {live.questions.map((q) => (
        <QuestionCard key={q.id} id={q.id} items={q.items} />
      ))}
    </>
  );
}

// ── Вопросы ask_user ───────────────────────────────────────────────────────────

function QuestionCard({
  id,
  items,
  answered,
}: {
  id?: string;
  items: QuestionItem[];
  answered?: boolean;
}) {
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [custom, setCustom] = useState<Record<string, string>>({});
  const [sent, setSent] = useState(false);

  if (answered || sent) {
    return (
      <div className="qcard answered">
        {items.map((it) => (
          <div key={it.id} className="qgroup">
            <div className="qhead">❓ {it.question}</div>
            {it.answered && <div className="qanswer">→ {it.answered}</div>}
          </div>
        ))}
      </div>
    );
  }

  const toggle = (it: QuestionItem, opt: string) => {
    setPicked((p) => {
      const cur = p[it.id] ?? [];
      if (!it.multi) return { ...p, [it.id]: [opt] };
      return { ...p, [it.id]: cur.includes(opt) ? cur.filter((x) => x !== opt) : [...cur, opt] };
    });
  };

  const answerOne = async (it: QuestionItem) => {
    const parts = [...(picked[it.id] ?? [])];
    const own = (custom[it.id] ?? "").trim();
    if (own) parts.push(own);
    if (!parts.length) return;
    try {
      await invoke("answer_question", { id: it.id, answer: parts.join(", ") });
      setSent(true);
    } catch {
      /* вопрос уже закрыт — не страшно */
    }
  };

  const allFilled = items.every(
    (it) => (picked[it.id]?.length ?? 0) > 0 || (custom[it.id] ?? "").trim(),
  );

  return (
    <div className="qcard">
      {items.map((it) => (
        <div key={it.id} className="qgroup">
          <div className="qhead">❓ {it.question}</div>
          <div className="qopts">
            {it.options.map((o) => (
              <button
                key={o}
                type="button"
                className={`qopt ${(picked[it.id] ?? []).includes(o) ? "picked" : ""}`}
                onClick={() => toggle(it, o)}
              >
                {o}
              </button>
            ))}
          </div>
          <input
            className="qcustom"
            value={custom[it.id] ?? ""}
            onChange={(e) => setCustom((c) => ({ ...c, [it.id]: e.target.value }))}
            placeholder="Свой вариант…"
          />
          {items.length === 1 && (
            <button className="btn tiny" onClick={() => answerOne(it)} disabled={sent}>
              Ответить
            </button>
          )}
        </div>
      ))}
      {items.length > 1 && (
        <button className="btn" onClick={() => items.forEach(answerOne)} disabled={!allFilled || sent}>
          Ответить на всё
        </button>
      )}
      {id && <div className="qhint">ход ждёт ответа (10 мин)</div>}
    </div>
  );
}

// ── Модель и профиль сессии ────────────────────────────────────────────────────

function ModelSheet({
  workspaceId,
  sessionId,
  onClose,
  onDraftPick,
}: {
  workspaceId: string;
  sessionId: string | null;
  onClose: () => void;
  onDraftPick?: (provider: string, model: string) => void;
}) {
  const [settings, setSettings] = useState<GuiSettings | null>(null);
  const [providerId, setProviderId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<GuiSettings>("get_settings")
      .then((s) => {
        setSettings(s);
        setProviderId(s.active_provider);
      })
      .catch((e) => setError(String((e as Error).message ?? e)));
  }, []);

  const provider = settings?.providers.find((p) => p.id === providerId) ?? null;

  const pickModel = async (modelId: string) => {
    if (!provider) return;
    setError(null);
    try {
      if (sessionId) {
        await invoke("set_session_model", {
          workspace_id: workspaceId,
          session_id: sessionId,
          provider_id: provider.id,
          model_id: modelId,
        });
      } else {
        // черновик: выбор применится при создании сессии
        onDraftPick?.(provider.id, modelId);
      }
      onClose();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  return (
    <Sheet title="Модель чата" onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      {!settings && <div className="empty">Загрузка…</div>}
      {settings && (
        <>
          <div className="chip-row">
            {settings.providers.map((p) => (
              <button
                key={p.id}
                className={`chip ${p.id === providerId ? "active" : ""}`}
                onClick={() => setProviderId(p.id)}
              >
                {p.name}
              </button>
            ))}
          </div>
          <div className="list">
            {(provider?.models ?? []).map((m) => (
              <div key={m.id} className="row" onClick={() => pickModel(m.id)}>
                <div className="row-main">
                  <div className="row-title">
                    {m.display || m.id}
                    {m.images ? " 👁" : ""}
                    {m.audio ? " 🎧" : ""}
                  </div>
                  <div className="row-sub">
                    {m.context ? `${Math.round(m.context / 1000)}k контекст` : ""}
                    {m.missing ? " · сервер не вернул" : ""}
                  </div>
                </div>
              </div>
            ))}
            {(provider?.models ?? []).length === 0 && (
              <div className="empty">У провайдера нет моделей — обновите их в настройках.</div>
            )}
          </div>
        </>
      )}
    </Sheet>
  );
}

// ── Мелочи ─────────────────────────────────────────────────────────────────────

function fmtMs(ms?: number): string {
  if (!ms) return "";
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}с` : `${ms}мс`;
}

function short(s: string, n: number): string {
  return s.length > n ? `${s.slice(0, n)}…` : s;
}

// ── Нижняя панель метрик (как на десктопе) ──────────────────────────────────────

function StatBar({
  m,
  report,
  liveRate,
  running,
  activeTile,
  onTile,
}: {
  m: SessionMetrics;
  report: ContextReport | null;
  liveRate: number;
  running: boolean;
  activeTile: "ctx" | "tok" | "sess" | "rate" | null;
  onTile: (k: "ctx" | "tok" | "sess" | "rate") => void;
}) {
  const budget = m.contextBudget || report?.budget || 0;
  const reportTotal = (report?.system ?? 0) + (report?.tools ?? 0) + (report?.messages ?? 0);
  const ctxTok = m.contextTokens || reportTotal;
  const pct = budget > 0 ? Math.min(100, Math.round((ctxTok / budget) * 100)) : 0;
  const total = (m.promptTokens ?? 0) + (m.completionTokens ?? 0);
  const cache =
    m.promptTokens > 0 ? Math.round((Math.min(m.cachedTokens, m.promptTokens) / m.promptTokens) * 100) : 0;
  const lastRate = m.lastTurn ? turnRate(m.lastTurn) : 0;
  const live = running && liveRate > 0;
  return (
    <div className="statbar">
      <button className={`sb-cell ${activeTile === "ctx" ? "on" : ""}`} onClick={() => onTile("ctx")}>
        <span className="sb-l">контекст</span>
        <span className="sb-bar">
          <i style={{ width: `${pct}%` }} />
        </span>
        <span className="sb-v">{pct}%</span>
      </button>
      <button className={`sb-cell ${activeTile === "tok" ? "on" : ""}`} onClick={() => onTile("tok")}>
        <span className="sb-l">токены</span>
        <span className="sb-v">
          {m.estimated ? "~" : ""}
          {fmtTok(total)}
        </span>
        {cache > 0 && <span className="sb-tag">{cache}% cache</span>}
      </button>
      <button className={`sb-cell ${activeTile === "rate" ? "on" : ""}`} onClick={() => onTile("rate")}>
        <span className="sb-l">скорость</span>
        <span className="sb-v">{live ? `${liveRate.toFixed(1)}*` : fmtRate(lastRate)}</span>
      </button>
      <button className={`sb-cell ${activeTile === "sess" ? "on" : ""}`} onClick={() => onTile("sess")}>
        <span className="sb-l">сессия</span>
        <span className="sb-v">
          {m.turns} х. · {m.steps} ш.
        </span>
      </button>
    </div>
  );
}

/** Подробная плитка метрик: контекст / токены / скорость / сессия. */
function MetricsSheet({
  tile,
  m,
  report,
  liveRate,
  running,
  workspaceId,
  sessionId,
  onClose,
  onRecalc,
  onCompacted,
}: {
  tile: "ctx" | "tok" | "sess" | "rate";
  m: SessionMetrics;
  report: ContextReport | null;
  liveRate: number;
  running: boolean;
  workspaceId: string;
  sessionId: string;
  onClose: () => void;
  onRecalc: () => void;
  onCompacted: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const budget = m.contextBudget || report?.budget || 0;
  const reportTotal = (report?.system ?? 0) + (report?.tools ?? 0) + (report?.messages ?? 0);
  const ctxTok = m.contextTokens || reportTotal;
  const pct = budget > 0 ? Math.min(100, Math.round((ctxTok / budget) * 100)) : 0;
  const total = (m.promptTokens ?? 0) + (m.completionTokens ?? 0);
  const cache =
    m.promptTokens > 0 ? Math.round((Math.min(m.cachedTokens, m.promptTokens) / m.promptTokens) * 100) : 0;
  const t = m.lastTurn;
  const rate = t ? turnRate(t) : 0;

  const titles = { ctx: "Контекст запроса", tok: "Токены", sess: "Статистика сессии", rate: "Скорость" };

  const compact = async () => {
    setBusy(true);
    setErr(null);
    try {
      await invoke("compact_now", { workspace_id: workspaceId, session_id: sessionId });
      onCompacted();
      onClose();
    } catch (e) {
      setErr(String((e as Error).message ?? e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Sheet title={titles[tile]} onClose={onClose}>
      {err && <div className="error-banner">{err}</div>}
      {tile === "ctx" && (
        <div className="kv-list">
          <div className="kv"><span>System prompt</span><b>~{fmtTok(report?.system ?? 0)}</b></div>
          <div className="kv"><span>Tool definitions</span><b>~{fmtTok(report?.tools ?? 0)}</b></div>
          <div className="kv"><span>Messages</span><b>~{fmtTok(report?.messages ?? 0)}</b></div>
          {report?.compacted && (
            <div className="kv"><span>из них конспект</span><b>~{fmtTok(report.summary)} · покрыто {report.count}</b></div>
          )}
          <div className="kv"><span>Занято</span><b>~{fmtTok(ctxTok)} из {fmtTok(budget)}</b></div>
          <div className="kv"><span>Бюджет</span><b>{(report?.budgetSource ?? m.budgetSource) === "model" ? "из окна модели" : "из настройки"}</b></div>
          <div className="kv"><span>Модель</span><b>{report?.model ?? "—"}</b></div>
          <div className="sheet-actions wrap">
            <button className="btn tiny ghost" onClick={onRecalc}>пересчитать</button>
            <button className="btn tiny ghost" onClick={compact} disabled={busy}>сжать сейчас (/compact)</button>
          </div>
        </div>
      )}
      {tile === "tok" && (
        <div className="kv-list">
          <div className="kv"><span>Uncached input</span><b>{fmtTok(Math.max(0, (m.promptTokens ?? 0) - (m.cachedTokens ?? 0)))}</b></div>
          <div className="kv"><span>Cached input</span><b>{fmtTok(m.cachedTokens ?? 0)}</b></div>
          <div className="kv"><span>Output</span><b>{fmtTok(m.completionTokens ?? 0)}</b></div>
          <div className="kv"><span>Всего</span><b>{fmtTok(total)}</b></div>
          <div className="kv"><span>Cache hit</span><b>{cache}%</b></div>
          {m.estimated && <div className="hint">токены посчитаны по тексту истории (старая сессия)</div>}
        </div>
      )}
      {tile === "rate" && (
        <div className="kv-list">
          {running && liveRate > 0 && (
            <div className="kv"><span>Сейчас (оценка)</span><b>{liveRate.toFixed(1)} ток/с</b></div>
          )}
          <div className="kv"><span>Последний ход</span><b>{fmtRate(rate)}</b></div>
          {t && (
            <>
              <div className="kv"><span>Первый токен (TTFT)</span><b>{fmtMs(t.ttft_ms)}</b></div>
              <div className="kv"><span>Время хода</span><b>{fmtMs(t.total_ms)}</b></div>
              <div className="kv"><span>Раунды</span><b>{t.rounds}</b></div>
              <div className="kv"><span>Вызовы инструментов</span><b>{t.tool_calls}</b></div>
            </>
          )}
          <div className="hint">* — оценка по символам во время стрима; точные токены приходят в конце хода</div>
        </div>
      )}
      {tile === "sess" && (
        <div className="kv-list">
          <div className="kv"><span>Ходы</span><b>{m.turns}</b></div>
          <div className="kv"><span>Шаги</span><b>{m.steps}</b></div>
          <div className="kv"><span>Prompt токены</span><b>{fmtTok(m.promptTokens ?? 0)}</b></div>
          <div className="kv"><span>Completion токены</span><b>{fmtTok(m.completionTokens ?? 0)}</b></div>
          <div className="kv"><span>Время модели</span><b>{fmtMs(m.llmMs)}</b></div>
          <div className="kv"><span>Время инструментов</span><b>{fmtMs(m.toolsMs)}</b></div>
          <div className="kv"><span>Бюджет контекста</span><b>{fmtTok(budget)}</b></div>
        </div>
      )}
      {tile === "ctx" && (
        <div className="sb-bar wide">
          <i style={{ width: `${pct}%` }} />
        </div>
      )}
    </Sheet>
  );
}

/** Выбор профиля чата — пока в сессии нет сообщений (как пикер на десктопе). */
function ProfileSheet({
  workspaceId,
  sessionId,
  current,
  onClose,
  onDone,
  onDraftPick,
}: {
  workspaceId: string;
  sessionId: string | null;
  current: string | null;
  onClose: () => void;
  onDone: () => void;
  onDraftPick?: (id: string) => void;
}) {
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<Profile[]>("list_profiles")
      .then(setProfiles)
      .catch((e) => setError(String((e as Error).message ?? e)));
  }, []);

  const pick = async (id: string) => {
    setError(null);
    try {
      if (sessionId) {
        await invoke("set_session_profile", { workspace_id: workspaceId, session_id: sessionId, profile: id });
      } else {
        // черновик: профиль применится при создании сессии
        onDraftPick?.(id);
      }
      onDone();
      onClose();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  return (
    <Sheet title="Профиль чата" onClose={onClose}>
      {error && <div className="error-banner">{error}</div>}
      {!profiles && <div className="empty">Загрузка…</div>}
      <div className="list">
        {(profiles ?? []).map((p) => (
          <div
            key={p.id}
            className={`row selectable ${p.id === current ? "active" : ""}`}
            onClick={() => pick(p.id)}
          >
            <div className="row-main">
              <div className="row-title">
                {p.name} {p.id === current ? "✓" : ""}
              </div>
              {p.description && <div className="row-sub">{p.description}</div>}
            </div>
          </div>
        ))}
      </div>
      <div className="hint">Профиль можно менять, пока в чате нет сообщений.</div>
    </Sheet>
  );
}

// ── Форматирование метрик (как в ui/src/lib/format.ts) ─────────────────────────

function fmtTok(n: number): string {
  if (!n || n <= 0) return "0";
  if (n < 1000) return `${n}`;
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 2 : 1)}M`;
}

function fmtRate(tokPerSec: number): string {
  if (!tokPerSec || tokPerSec <= 0) return "—";
  return `${tokPerSec.toFixed(1)} ток/с`;
}

/** токены ответа/сек: серверные тайминги, иначе локальная оценка по печати */
function turnRate(t: TurnStats): number {
  if ((t.provider_tok_per_sec ?? 0) > 0) return t.provider_tok_per_sec!;
  const ans = (t.completion_tokens ?? 0) - (t.reasoning_tokens ?? 0);
  return (t.answer_ms ?? 0) > 0 ? (ans * 1000) / t.answer_ms! : 0;
}
