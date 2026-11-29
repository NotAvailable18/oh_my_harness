import { useEffect, useMemo, useRef, useState } from "react";
import type { Attachment, Block, GuiSettings, Profile, Workspace } from "../types";
import { fmtBytes, fmtMs, oneLine } from "../lib/format";
import { acceptedBy, activeModel, fromBlob, fromFile, stamp } from "../lib/attachments";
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
    const data = tinyWav();
    return { kind: "audio", name: "voice-demo.wav", mime: "audio/wav", size: data.length, data };
  }, []);
  const [voice, setVoice] = useState<{ att: Attachment; ms: number } | null>(
    demoVoice ? { att: demoVoice, ms: 4300 } : null
  );
  const [recMs, setRecMs] = useState<number | null>(null);
  const [asking, setAsking] = useState(false);
  const askingRef = useRef(false);
  const [note, setNote] = useState<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const recorder = useRef<{ mr: MediaRecorder; chunks: Blob[]; t0: number; timer: number; dur: number } | null>(null);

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
        if (r.mr.state !== "inactive") r.mr.stop();
        recorder.current = null;
      }
    };
  }, []);

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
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

  function startRec() {
    if (recorder.current || askingRef.current) return;
    const md = navigator.mediaDevices as MediaDevices | undefined;
    if (!md?.getUserMedia || typeof MediaRecorder === "undefined") {
      setNote("микрофон недоступен в этом окружении");
      return;
    }
    askingRef.current = true;
    setAsking(true);
    setNote(null);
    window.setTimeout(() => {
      if (askingRef.current && !recorder.current) {
        askingRef.current = false;
        setAsking(false);
        setNote("микрофон не ответил — разреши доступ в браузере и повтори");
      }
    }, 4000);
    md
      .getUserMedia({ audio: true })
      .then((stream) => {
        askingRef.current = false;
        setAsking(false);
        const mr = new MediaRecorder(stream);
        const chunks: Blob[] = [];
        mr.ondataavailable = (e) => {
          if (e.data.size) chunks.push(e.data);
        };
        mr.onstop = async () => {
          stream.getTracks().forEach((t) => t.stop());
          const r = recorder.current;
          recorder.current = null;
          const mime = mr.mimeType || "audio/webm";
          const ext = mime.includes("mp4") ? "m4a" : mime.includes("ogg") ? "ogg" : "webm";
          const blob = new Blob(chunks, { type: mime });
          const name = `voice-${stamp()}.${ext}`;
          const a = await fromBlob(blob, name);
          // запись — не файл в списке: отдельная строка с «удалить» и «отправить»
          setVoice({ att: a, ms: r?.dur ?? 0 });
          setNote(null);
        };
        mr.start();
        recorder.current = {
          mr,
          chunks,
          t0: Date.now(),
          dur: 0,
          timer: window.setInterval(() => setRecMs(Date.now() - (recorder.current?.t0 ?? Date.now())), 200),
        };
        setRecMs(0);
      })
      .catch((e: Error) => {
        askingRef.current = false;
        setAsking(false);
        setNote(`микрофон: ${e.message}`);
      });
  }

  function stopRec() {
    const r = recorder.current;
    if (!r) return;
    clearInterval(r.timer);
    r.dur = Date.now() - r.t0;
    if (r.mr.state !== "inactive") r.mr.stop();
    setRecMs(null);
  }

  const mode = p.settings?.reasoning_mode ?? "auto";

  return (
    <section className="main">
      <header className="head" data-tauri-drag-region>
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
        </div>
      ) : (
        <div className="tl" ref={scroller}>
          {p.blocks.map((b) => (
            <BlockView key={b.id} block={b} running={p.running} showReasoning={p.settings?.show_reasoning ?? true} />
          ))}
          {p.error && <div className="warn-note">⚠ {p.error}</div>}
        </div>
      )}

      <footer className="composer">
        <div className="pill-box">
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
      </footer>
    </section>
  );
}

function BlockView({ block, running, showReasoning }: { block: Block; running: boolean; showReasoning: boolean }) {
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
    return (
      <div className="tcard">
        <div className="r">
          <span className={`chip ${done ? (ok ? "ok" : "err") : ""}`}>{done ? (ok ? "✓" : "✗") : "…"}</span>
          <b style={{ fontFamily: "var(--mono)" }}>{name}</b>
          {done && ms !== undefined && <span style={{ color: "var(--text-3)" }}>{fmtMs(ms)}</span>}
          {done && output && <span style={{ color: "var(--text-3)" }}>{fmtBytes(output.length)}</span>}
        </div>
        {args && <div style={{ color: "var(--text-3)", font: "11px var(--mono)" }}>{oneLine(args)}</div>}
        {output && (
          <details className="toutput" open>
            <summary>вывод · {fmtBytes(output.length)}</summary>
            <pre>{output}</pre>
          </details>
        )}
      </div>
    );
  }
  return <div className="turn answer">{block.text}</div>;
}

/** Tiny PNG (1×1) для демо-скриншота предпросмотра: `?img=1`. */
function demoImages(): Attachment[] {
  const q = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
  if (q.get("img") !== "1") return [];
  const data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  return [{ kind: "image", name: "shot-demo.png", mime: "image/png", size: data.length, data }];
}

function dataUrl(a: Attachment): string {
  const mime = a.mime || (a.kind === "audio" ? "audio/webm" : "image/png");
  return `data:${mime};base64,${a.data ?? ""}`;
}

/** Полсекунды тонкого WAV (8 бит, 8 кГц) — для демо-строки записи. */
function tinyWav(): string {
  const sr = 8000;
  const n = sr / 2;
  const bytes = new Uint8Array(44 + n);
  const put = (o: number, s: string) => {
    for (let i = 0; i < s.length; i++) bytes[o + i] = s.charCodeAt(i);
  };
  const u32 = (o: number, v: number) => {
    bytes[o] = v & 255;
    bytes[o + 1] = (v >> 8) & 255;
    bytes[o + 2] = (v >> 16) & 255;
    bytes[o + 3] = (v >> 24) & 255;
  };
  const u16 = (o: number, v: number) => {
    bytes[o] = v & 255;
    bytes[o + 1] = (v >> 8) & 255;
  };
  put(0, "RIFF");
  u32(4, 36 + n);
  put(8, "WAVE");
  put(12, "fmt ");
  u32(16, 16);
  u16(20, 1);
  u16(22, 1);
  u32(24, sr);
  u32(28, sr);
  u16(32, 1);
  u16(34, 8);
  put(36, "data");
  u32(40, n);
  for (let i = 0; i < n; i++) bytes[44 + i] = 128 + Math.round(60 * Math.sin(i / 12));
  let s = "";
  for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
  return btoa(s);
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
