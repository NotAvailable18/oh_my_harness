import { useEffect, useMemo, useRef, useState } from "react";
import type { Attachment, Block, GuiSettings, Profile, SessionMetrics, Workspace } from "../types";
import { fmtBytes, fmtMs, fmtTok, oneLine } from "../lib/format";
import { acceptedBy, activeModel, fromFile, silentWav, stamp } from "../lib/attachments";
import type { MicApi } from "../lib/bridge";
import ModelPicker from "./ModelPicker";

interface Props {
  blocks: Block[];
  running: boolean;
  settings: GuiSettings | null;
  error: string | null;
  workspaceName: string | null;
  sessionTitle: string | null;
  panelOpen: boolean;
  workspaces: Workspace[];
  activeWorkspaceId: string | null;
  profiles: Profile[];
  profileId: string | null;
  /** профиль меняется только до первого сообщения чата */
  profileLocked: boolean;
  onSend: (text: string, attachments: Attachment[]) => void;
  /** остановка текущего хода (локально: ядро может ещё дописывать) */
  onAbort: () => void;
  onOpenSettings: () => void;
  onTogglePanel: () => void;
  onReasoningMode: (mode: string | null) => void;
  onToggleShowReasoning: () => void;
  onPickWorkspace: (id: string | null) => void;
  onPickProfile: (id: string) => void;
  /** выбор модели: делает провайдера активным и ставит модель */
  onPickModel: (providerId: string, modelId: string) => void;
  /** нативная запись микрофона (cpal); null — микрофон недоступен */
  mic: MicApi | null;
  /** превью PNG из папки проекта (screenshot-инструмент пишет shots/*.png) */
  readImage: ((rel: string) => Promise<string | null>) | null;
  /** сводка за сессию для строки метрик под композером */
  metrics: SessionMetrics | null;
}

const HINTS = [
  "Объясни разницу между mutex и rwlock в Rust",
  "Напиши обработчик ошибок для async fn",
  "Найди в README места, где нужна проверка",
];

export default function Chat(p: Props) {
  const [draft, setDraft] = useState("");
  const [picker, setPicker] = useState(false);
  const [profilePicker, setProfilePicker] = useState(false);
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
  const [note, setNote] = useState<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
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

  // автоскролл «прилипает» к низу: если пользователь уехал вверх — не тянем обратно
  const stick = useRef(true);
  const [away, setAway] = useState(false);
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const onScroll = () => {
      const gap = el.scrollHeight - el.scrollTop - el.clientHeight;
      const near = gap < 120;
      stick.current = near;
      setAway((v) => (v === !near ? v : !near));
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => el.removeEventListener("scroll", onScroll);
  }, []);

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
  const gate = acceptedBy(model, voice ? [...attachments, voice.att] : attachments);
  const voiceOk = acceptedBy(model, voice ? [voice.att] : []).ok;

  function sendNow(extra: Attachment[] = []) {
    const list = [...attachments, ...extra];
    const text = draft.trim();
    if (p.running) {
      setNote("агент ещё отвечает — дождись ответа или нажми ⏹");
      return;
    }
    if (!text && list.length === 0) {
      setNote("сообщение пустое");
      return;
    }
    const g = acceptedBy(model, list);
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

  async function addFiles(files: FileList | null) {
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
      const att: Attachment = {
        kind: "audio",
        name: `voice-${stamp()}.wav`,
        mime: "audio/wav",
        size: Math.round((rec.wav_b64.length * 3) / 4),
        data: rec.wav_b64,
      };
      // запись — не файл в списке: отдельная строка с «удалить» и «отправить»
      setVoice({ att, ms: rec.ms });
      setNote(null);
    } catch (e) {
      setNote(`запись не получилась: ${(e as Error).message}`);
    }
  }

  const mode = p.settings?.reasoning_mode ?? "auto";

  return (
    <section className="main">
      <header className="head">
        <h1>{p.sessionTitle ?? "Новый чат"}</h1>
        <div className="right">
          <div className="pickwrap">
            <button className="pill" onClick={() => setPicker((v) => !v)}>
              {p.workspaceName ?? "Без проекта"} ⌄
            </button>
            {picker && (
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
            )}
          </div>
          <div className="pickwrap profile">
            <button
              className="pill"
              disabled={p.profileLocked}
              title={
                p.profileLocked
                  ? "Профиль зафиксирован: менять можно только до первого сообщения"
                  : "Профиль: системный промпт и доступные инструменты"
              }
              onClick={() => setProfilePicker((v) => !v)}
            >
              ⛁ {p.profiles.find((f) => f.id === p.profileId)?.name ?? "профиль"} ⌄
            </button>
            {profilePicker && !p.profileLocked && (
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
            )}
          </div>
          <button
            className={`pill ${p.settings?.show_reasoning ? "on" : ""}`}
            title="Показывать блок раздумий"
            onClick={p.onToggleShowReasoning}
          >
            раздумья
          </button>
          <button className={`pill ${p.panelOpen ? "on" : ""}`} onClick={p.onTogglePanel}>
            ⧈ панель
          </button>
        </div>
      </header>

      {p.blocks.length === 0 ? (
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
        <>
          <div className="tl" ref={scroller}>
          <div className="tl-inner">
            {p.blocks.map((b) => (
              <BlockView
                key={b.id}
                block={b}
                running={p.running}
                showReasoning={p.settings?.show_reasoning ?? true}
                readImage={p.readImage}
              />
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
        </>
      )}

      <footer className="composer">
        <div className="pill-box">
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
                <span key={`${a.name}#${i}`} className={`att ${a.kind}`} title={`${a.name} · ${a.mime}`}>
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
                disabled={p.running || !voiceOk}
                title={voiceOk ? "отправить голосовое" : "модель не принимает аудио — включи галку «Аудио»"}
              >
                ↑
              </button>
            </div>
          )}
          {(note || !gate.ok) && <div className={`att-note ${gate.ok ? "" : "bad"}`}>⚠ {note ?? gate.why}</div>}
          <textarea
            value={draft}
            placeholder="Написать сообщение… — Enter"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }}
          />
          <div className="row2">
            <button className="icon" title="прикрепить файл (текст, картинка, аудио)" onClick={() => fileInput.current?.click()}>
              📎
            </button>
            <div className="seg" role="group" aria-label="режим раздумий">
              {(["off", "auto", "on"] as const).map((m) => (
                <button
                  key={m}
                  className={mode === m ? "on" : ""}
                  onClick={() => p.onReasoningMode(m === "auto" ? null : m)}
                >
                  {m === "off" ? "без мыслей" : m === "auto" ? "авто" : "раздумья"}
                </button>
              ))}
            </div>
            <ModelPicker settings={p.settings} onPick={p.onPickModel} />
            <button
              className={`icon mic ${recMs !== null ? "rec" : ""}`}
              title={recMs !== null ? "остановить запись" : asking ? "запрашиваю доступ к микрофону…" : "записать голос"}
              onClick={() => (recMs !== null ? stopRec() : startRec())}
            >
              {recMs !== null ? `⏹ ${(recMs / 1000).toFixed(1)}` : asking ? "…" : "🎙"}
            </button>
            {p.running ? (
              <button className="send stop" onClick={p.onAbort} title="остановить ход (локально)">
                ⏹
              </button>
            ) : (
              <button
                className="send"
                onClick={send}
                disabled={(!draft.trim() && attachments.length === 0) || !gate.ok}
                title={gate.ok ? (attachments.length ? "отправить с вложениями" : "отправить") : gate.why ?? ""}
              >
                ↑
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
        {p.metrics && <MetricsBar m={p.metrics} />}
      </footer>
    </section>
  );
}

function BlockView({
  block,
  running,
  showReasoning,
  readImage,
}: {
  block: Block;
  running: boolean;
  showReasoning: boolean;
  readImage: ((rel: string) => Promise<string | null>) | null;
}) {
  if (block.kind === "round") {
    return <div className="round-tag">раунд {(block.meta?.round as number) ?? "?"}</div>;
  }
  if (block.kind === "user") {
    const atts = (block.meta?.attachments as Attachment[] | undefined) ?? [];
    return (
      <div className="msg-user">
        {block.text ? block.text : null}
        {atts.length > 0 && (
          <div className="msg-media">
            {atts.map((a, i) => (
              <AttView key={`${a.name}#${i}`} a={a} />
            ))}
          </div>
        )}
      </div>
    );
  }
  if (block.kind === "notice") {
    return <div className="warn-note">⚠ {block.text}</div>;
  }
  if (block.kind === "reasoning") {
    const closed = Boolean(block.meta?.closed);
    const chars = (block.meta?.chars as number) ?? (block.text?.length ?? 0);
    const ms = block.meta?.ms as number | undefined;
    if (!showReasoning && closed) return null;
    return (
      <details className="turn think" open={!closed || running}>
        <summary>
          Думал… {chars} симв.{ms ? ` · ${fmtMs(ms)}` : ""}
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
    return (
      <div className="tcard">
        <div className="r">
          <span className={`chip ${done ? (ok ? "ok" : "err") : ""}`}>{done ? (ok ? "✓" : "✗") : "…"}</span>
          <b style={{ fontFamily: "var(--mono)" }}>{name}</b>
          {done && ms !== undefined && <span style={{ color: "var(--text-3)" }}>{fmtMs(ms)}</span>}
          {done && output && <span style={{ color: "var(--text-3)" }}>{fmtBytes(output.length)}</span>}
        </div>
        {args && <div style={{ color: "var(--text-3)", font: "11px var(--mono)" }}>{oneLine(args)}</div>}
        {shot && readImage && <ShotPreview readImage={readImage} rel={shot} />}
        {output && (
          <details className="toutput" open={name !== "screenshot"}>
            <summary>
              вывод · {output.split("\n").length} строк · {fmtBytes(output.length)}
            </summary>
            <OutputView text={output} />
          </details>
        )}
      </div>
    );
  }
  return <div className="turn answer">{block.text}</div>;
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

/** строка метрик под композером — как в DSH */
function MetricsBar({ m }: { m: SessionMetrics }) {
  const total = m.promptTokens + m.completionTokens;
  const cache =
    m.promptTokens > 0 ? Math.round((Math.min(m.cachedTokens, m.promptTokens) / m.promptTokens) * 100) : 0;
  const ctx = m.contextBudget > 0 ? Math.min(100, Math.round((m.promptTokens / m.contextBudget) * 100)) : 0;
  return (
    <div className="metabar" title="метрики сессии">
      <span>
        <b>{m.turns}</b> ход.
      </span>
      <span>
        <b>{m.steps}</b> шагов
      </span>
      {m.tokPerSec > 0 && (
        <span>
          <b>{m.tokPerSec.toFixed(1)}</b> tok/s
        </span>
      )}
      <span>
        <b>{fmtTok(total)}</b> tok
      </span>
      {cache > 0 && (
        <span>
          <b>{cache}%</b> cache hit
        </span>
      )}
      <span>
        <b>{ctx}%</b> контекст
      </span>
    </div>
  );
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
  if (b.kind === "tool") return b.meta?.done ? "жду продолжение…" : `выполняю ${String(b.meta?.name ?? "инструмент")}…`;
  if (b.kind === "answer") return "пишу ответ…";
  if (b.kind === "round") return `раунд ${b.meta?.round ?? "?"}…`;
  if (b.kind === "user") return "отправляю…";
  return "работает…";
}

function dataUrl(a: Attachment): string {
  const mime = a.mime || (a.kind === "audio" ? "audio/wav" : "image/png");
  return `data:${mime};base64,${a.data ?? ""}`;
}

/** Вложение в таймлайне: картинка с предпросмотром, голос с воспроизведением, текст файлом. */
function AttView({ a }: { a: Attachment }) {
  if (a.kind === "image" && a.data) {
    const url = dataUrl(a);
    return (
      <span className="att-media image">
        <a href={url} target="_blank" rel="noreferrer" title="открыть в новой вкладке">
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
      <span className="att-media audio">
        <audio controls src={url} />
        <a className="dl" href={url} download={a.name} title="сохранить запись">
          ⤓ {fmtBytes(a.size)}
        </a>
      </span>
    );
  }
  return (
    <span className="att-media file" title={`${a.name} · ${a.mime}`}>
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
