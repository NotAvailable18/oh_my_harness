import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import type { Backend, MicRecording } from "../lib/bridge";
import { composerInsert, voiceGoesAsAttachment } from "../lib/stt";
import type { AppCfg, Attachment, GuiSettings, SecretaryMessage, Task } from "../types";
import MessageNav from "./MessageNav";
import { useChatWidth } from "../lib/chatWide";
import { flashPetError, getPetState, setPetState } from "../lib/pet";
import { playSpeech, stopSpeech } from "../lib/petRuntime";
import { FencedText } from "./Chat";
import { MicIcon, SendIcon, StopIcon } from "./ComposerIcons";
import brandUrl from "../assets/brand.png";

/** время сообщения ЧЧ:ММ (пусто, если дата не читается) */
function msgTime(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toTimeString().slice(0, 5);
}

/** Линия «[вложение: имя]» — чип закреплённого файла; остальное — текст (транскрипт). */
function renderSecBody(content: string) {
  const chips: string[] = [];
  const lines = content.split("\n").filter((l) => {
    const m = l.match(/^\[вложение: (.+)\]$/);
    if (m) {
      chips.push(m[1]);
      return false;
    }
    return true;
  });
  return (
    <>
      {/* trim: старые записи журнала начинались с «\n» — пустая строка в bubble */}
      {lines.join("\n").trim() && <FencedText text={lines.join("\n").trim()} />}
      {chips.map((c) => (
        <span key={c} className="msg-att" title="закреплённый аудиофайл">
          🎙 {c}
        </span>
      ))}
    </>
  );
}

/**
 * Агент-секретарь: единый чат без сессий. STT-ввод (микр. + VAD-авто-стоп),
 * автоматическая озвучка ответов (event `tts_audio`, mute-переключатель в шапке),
 * «Очистить чат» с подтверждением. Инструменты секретаря — только Todo и Заметки
 * (на стороне ядра). Модель секретаря и подключение TTS настраиваются в
 * Настройках («Секретарь», «TTS»), здесь только чат.
 */
export default function SecretaryPanel({
  backend,
  settings,
  onOpenSettings,
  tasks,
  activity,
  onOpenSession,
}: {
  backend: Backend;
  settings: GuiSettings | null;
  onOpenSettings?: () => void;
  /** активные задачи: карточка «сейчас работает над…» с прогрессом плана */
  tasks?: Task[];
  /** живой ход сессий (sid → фаза): бейдж «🧠 думает» на карточке задачи */
  activity?: Record<string, { phase: string; at: number }>;
  onOpenSession?: (t: Task) => void;
}) {
  const [msgs, setMsgs] = useState<SecretaryMessage[]>([]);
  const [stream, setStream] = useState("");
  const [running, setRunning] = useState(false);
  const [text, setText] = useState("");
  const [cfg, setCfg] = useState<AppCfg | null>(null);
  const [recording, setRecording] = useState(false);
  /** запись, готовая к отправке вложением (режимы tool/off/авто-с-audio) */
  const [voice, setVoice] = useState<MicRecording | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const width = useChatWidth("moh.assistWidth");
  const scroller = useRef<HTMLDivElement>(null);
  /** навигация по сообщениям журнала ассистента (единый чат без сессий) */
  const navEntries = useMemo(
    () => msgs.map((m) => ({ id: String(m.id), role: m.role, text: m.content })),
    [msgs],
  );
  const recordingRef = useRef(false);
  const runT0 = useRef(0);
  const scrollBottom = () => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  };

  function reload() {
    backend.secretaryList().then(setMsgs).catch((e) => setErr(String(e)));
  }
  useEffect(() => {
    reload();
    backend.appCfgGet().then(setCfg).catch(() => {});
    const offSec = backend.onNamed("secretary://event", (e: any) => {
      // события секретаря помечены областью: мобильный сайт — отдельно
      if (e?.scope && e.scope !== "desktop") return;
      // сообщение отправлено (в т.ч. из другого окна) — журнал обновляем сразу,
      // не дожидаясь конца ответа
      if (e?.type === "message") { reload(); return; }
      if (e?.type === "delta") {
        setStream((s) => s + (e.text ?? ""));
        // ответ пошёл: персонаж перестал читать и начал писать
        if (getPetState() === "thinking") setPetState("writing");
      }
      if (e?.type === "done") {
        // ответ готов: ошибка — 2 с «ошибка»; иначе idle (озвучка перехватит состояние сама)
        if (e.error) flashPetError();
        else if (getPetState() === "thinking" || getPetState() === "writing") setPetState("idle");
        setRunning(false);
        setStream("");
        reload();
        if (e.error) setErr(e.error);
      }
    });
    const offTts = backend.onNamed("tts_audio", (e: any) => {
      // озвучка помечена областью: мобильный сайт играет только свой звук
      if (e?.scope && e.scope !== "desktop") return;
      if (e?.error) {
        setErr(`TTS: ${e.error}`);
        return;
      }
      if (e?.data) {
        try {
          const audio = new Audio(`data:audio/wav;base64,${e.data}`);
          // озвучка: предыдущая останавливается, рот в такт аудио, play() без старта — не зависаем
          playSpeech(audio);
        } catch {
          /* webview без audio-кодека: озвучка пропускается */
        }
      }
    });
    const offMic = backend.onNamed("mic_auto_stopped", () => {
      if (recordingRef.current) void stopMic();
    });
    return () => {
      offSec();
      offTts();
      offMic();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  // перемотка вниз при новых сообщениях
  useEffect(scrollBottom, [msgs, stream]);

  /** ov — перезапись голоса/текста для автоотправки (state ещё не обновлён) */
  async function send(ov?: { voice?: MicRecording | null; text?: string }) {
    const t = (ov?.text ?? text).trim();
    const v = ov && "voice" in ov ? ov.voice : voice;
    if ((!t && !v) || running) return;
    const atts: Attachment[] = v
      ? [
          {
            kind: "audio",
            name: `voice-${new Date().toISOString().replace(/[:.]/g, "-")}.wav`,
            mime: "audio/wav",
            size: Math.floor((v.wav_b64.length * 3) / 4),
            data: v.wav_b64,
            text: null,
          },
        ]
      : [];
    setText("");
    setVoice(null);
    setErr(null);
    setRunning(true);
    runT0.current = Date.now();
    setStream("");
    setMsgs((m) => [
      ...m,
      { id: Date.now(), role: "user", content: t + (atts.length ? " 🎙 голосовая запись" : ""), created_at: new Date().toISOString() },
    ]);
    scrollBottom();
    try {
      // новый запрос: старый ответ больше не говорит — иначе два голоса одновременно
      stopSpeech();
      setPetState("thinking");
      await backend.secretarySend(t, atts.length ? atts : undefined);
    } catch (e) {
      setErr(String(e));
      setRunning(false);
    }
  }

  async function toggleMic() {
    if (recording) {
      await stopMic();
      return;
    }
    try {
      // пользователь начал говорить — озвучка прошлого ответа замолкает
      stopSpeech();
      await backend.micStart(cfg?.stt_auto_stop_ms ?? 700);
      setPetState("listening");
      setRecording(true);
      recordingRef.current = true;
    } catch (e) {
      setErr(String(e));
    }
  }

  async function stopMic() {
    recordingRef.current = false;
    setRecording(false);
    try {
      const rec = await backend.micStop();
      setPetState("idle");
      // cfg мог устареть (правили в настройках, не перезапуская панель) — берём свежий
      const fresh = (await backend.appCfgGet().catch(() => null)) ?? cfg;
      if (fresh) setCfg(fresh);
      const autoSend = fresh?.secretary_auto_send_voice === true;
      // insert: расшифровать сервером и положить текст в поле ввода.
      // auto/tool/off: всегда вложением — слышащая модель получит запись как есть,
      // иначе бэкенд расшифрует её (auto) или агент через инструмент transcribe.
      const asAttachment = voiceGoesAsAttachment(fresh?.secretary_stt_mode);
      if (asAttachment) {
        setVoice(rec);
        if (autoSend) void send({ voice: rec });
        return;
      }
      const tr = await backend.sttTranscribe(rec.wav_b64);
      const next = composerInsert(text, tr.text);
      setText(next);
      if (autoSend) void send({ text: next });
    } catch (e) {
      setErr(String(e));
    }
  }

  async function clear() {
    setConfirmClear(false);
    try {
      await backend.secretaryClear();
      setMsgs([]);
    } catch (e) {
      setErr(String(e));
    }
  }

  const ttsOn = !!cfg && cfg.tts_enabled && !cfg.tts_muted;
  const secMode = cfg?.secretary_stt_mode ?? "auto";

  return (
    <section className="main sec-panel" style={width.style}>
      <div
        className="col-grip"
        role="separator"
        aria-orientation="vertical"
        title="потяни, чтобы расширить колонку ассистента"
        onPointerDown={width.grab}
      />
      <header className="head">
        <h1>Ассистент</h1>
        <div className="right">
          <button
            className={`pill ${ttsOn ? "on" : ""}`}
            title={ttsOn ? "озвучка ответов включена — выключить" : "включить озвучку ответов"}
            onClick={async () => {
              const next = !(cfg?.tts_muted ?? false);
              await backend.ttsSetMuted(next);
              setCfg((c) => (c ? { ...c, tts_muted: next } : c));
            }}
          >
            {ttsOn ? "🔊 озвучка" : "🔇 озвучка"}
          </button>
          {onOpenSettings && (
            <button className="pill" title="Настройки ассистента: модель, голос и режимы — откроются во вкладке «Ассистент»" onClick={onOpenSettings}>
              ⚙ настройки ассистента
            </button>
          )}
          <button className="pill" onClick={() => setConfirmClear(true)}>Очистить чат</button>
        </div>
      </header>

      {err && <div className="warn-note">⚠ {err}</div>}

      {/* активные задачи: следить за ходом задачи можно, не заходя в Todo */}
      {!!tasks?.some((t) => t.status === "doing") && (
        <div className="sec-tasks">
          {tasks
            .filter((t) => t.status === "doing")
            .map((t) => {
              const m = t.plan_progress?.match(/^(\d+)\/(\d+)$/);
              const total = m ? Number(m[2]) : 0;
              const pct = total ? Math.round((Number(m![1]) / total) * 100) : 0;
              const a = t.session_id ? activity?.[t.session_id] : undefined;
              const live = a && Date.now() - a.at <= 30000 ? a : null;
              return (
                <div
                  key={t.id}
                  className="sec-task"
                  title="перейти в сессию задачи"
                  onClick={() => onOpenSession?.(t)}
                >
                  <div className="sec-task-title">
                    ⚙ сейчас работает: {t.title}
                    {live && (
                      <span className="badge live" title="ход задачи идёт: модель сейчас делает это">
                        🧠 {live.phase}
                      </span>
                    )}
                  </div>
                  {t.current_stage && <div className="sec-task-stage">▸ {t.current_stage}</div>}
                  {m && (
                    <>
                      <div className="task-prog" title={`план: ${m[1]} из ${m[2]} шагов`}>
                        <i style={{ width: `${pct}%` }} />
                      </div>
                      <div className="sec-task-prog">
                        {m[1]}/{m[2]} шагов
                      </div>
                    </>
                  )}
                </div>
              );
            })}
        </div>
      )}

      {/* обёртка области сообщений: навигатор позиционируется относительно неё, а не шапки */}
      <div className="sec-area">
        <MessageNav entries={navEntries} scroller={scroller} />
      <div className="sec-log" ref={scroller}>
        {msgs.length === 0 && !stream && (
          <div className="notes-empty">Единый чат без сессий: попроси завести задачу, заметку или запустить что-нибудь.</div>
        )}
        {msgs.map((m) => (
          <Fragment key={m.id}>
            {/* якорь для навигатора: нулевая высота, скролл идёт к нему */}
            <div className="nav-a" id={`nav-a-${m.id}`} aria-hidden="true" />
            <div className={`sec-msg ${m.role}`}>
              {m.role !== "user" && <img className="sec-ava" src={brandUrl} alt="" />}
              <div className="sec-col">
                {m.role !== "user" && <div className="sec-role">Moh</div>}
                <div className="sec-bubble">
                  <div className="sec-body">{renderSecBody(m.content)}</div>
                  <div className="sec-meta">
                    <span className="sec-time">{msgTime(m.created_at)}</span>
                    {m.role === "user" && <span className="sec-ticks" aria-hidden="true">✓✓</span>}
                  </div>
                </div>
              </div>
            </div>
          </Fragment>
        ))}
        {stream && (
          <div className="sec-msg assistant">
            <img className="sec-ava" src={brandUrl} alt="" />
            <div className="sec-col">
              <div className="sec-role">Moh</div>
              <div className="sec-bubble">
                <div className="sec-body">{stream}<span className="sec-cursor">▌</span></div>
              </div>
            </div>
          </div>
        )}
      </div>

      </div>
      <footer className="composer">
        <div className="pill-box">
          {running && (
          <div className="runbar" title="ход ассистента">
              <span className="spin">⏳</span>
              <span>ассистент думает…</span>
            </div>
          )}
          {voice && (
            <div className="att-row">
              <span className="att-media audio" title="запись уйдёт вложением вместе с сообщением">
                🎙 запись ≈{Math.max(1, Math.round(voice.ms / 1000))} с
              </span>
              <button className="btn mini danger" title="убрать запись" onClick={() => setVoice(null)}>
                ✕
              </button>
            </div>
          )}
          <textarea
            value={text}
            placeholder="Ассистенту: «создай задачу … и запусти в проекте …» — Enter"
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void send();
              }
            }}
          />
          <div className="row2">
            <button
              className={`icon mic ${recording ? "rec" : ""}`}
              title={
                recording
                  ? "остановить запись"
                  : secMode === "insert"
                    ? "говорить — текст расшифруется и вставится в поле"
                    : "говорить — запись уйдёт вложением (расшифровка в чате)"
              }
              onClick={() => void toggleMic()}
            >
              {recording ? <StopIcon /> : <MicIcon />}
            </button>
            {running && (
              <button
                className="icon stopsec"
                title="остановить ход ассистента"
                onClick={() => {
                  void backend.secretaryStop();
                  setRunning(false);
                }}
              >
                <StopIcon />
              </button>
            )}
            <button className="send" disabled={running || (!text.trim() && !voice)} onClick={() => void send()}>
              <SendIcon />
            </button>
          </div>
        </div>
      </footer>

      {confirmClear && (
        <div className="dlg-back" onClick={() => setConfirmClear(false)}>
          <div className="dlg" onClick={(e) => e.stopPropagation()}>
            <h2>Очистить чат ассистента?</h2>
            <p className="note-del-body">Журнал сообщений будет удалён (задачи и заметки — не тронуты).</p>
            <div className="modal-foot">
              <button className="pill" onClick={() => setConfirmClear(false)}>Отмена</button>
              <button className="pill danger" onClick={() => void clear()}>Очистить</button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
