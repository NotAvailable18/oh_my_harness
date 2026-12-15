import { useEffect, useRef, useState } from "react";
import type { Backend, MicRecording } from "../lib/bridge";
import { composerInsert, voiceGoesAsAttachment } from "../lib/stt";
import { notifyIcon, onNotify, type NotifyPayload, type NotifyQuestion } from "../lib/notify";
import type { AppCfg, Attachment, SecretaryMessage, Task } from "../types";

/** Линия «[вложение: имя]» — чип закреплённого файла; остальное — текст. */
function renderFloatBody(content: string) {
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
      {lines.join("\n").trim()}
      {chips.map((c) => (
        <span key={c} className="float-att" title="закреплённый аудиофайл">
          🎙 {c}
        </span>
      ))}
    </>
  );
}

/**
 * Флоат-ассистент: маленькое always-on-top окно поверх всех окон Windows
 * (отдельное Tauri-окно label `float`, открывается со страницы Ассистента).
 * Тот же секретарь, что и в главной панели: общий журнал и события
 * `secretary://event`. Минимализм: история + поле ввода, без тулов и TTS.
 * Голосовой ввод как у секретаря: микр + VAD-авто-стоп (`mic_auto_stopped`),
 * режимы из cfg секретаря (insert — транскрипт в поле, иначе запись —
 * вложением) и автоотправка `secretary_auto_send_voice`.
 * Шапка — перетаскиваемая зона окна (data-tauri-drag-region).
 */
/** состояние окна у правого края (мокап): панель / свёрнутая полоска /
 *  иконка-уведомление. Верх и высота состояний совпадают — без прыжков. */
/** «blank» — переходное состояние: ничего не рисуем, пока ядро перестраивает
 *  окно; иначе виден обрезанный кадр панели в старом размере окна (читается
 *  как зеркало/мусс у края). Порядок: сначала убираем видимое, потом окно,
 *  потом показываем новое состояние. */
type FloatMode = "open" | "collapsed" | "notify" | "blank";

export default function FloatAssistant({ backend }: { backend: Backend }) {
  // старт свёрнутым: флоат всегда на экране, но спрятан в полоску (как задумано)
  const [mode, setModeState] = useState<FloatMode>("collapsed");
  const modeRef = useRef<FloatMode>("collapsed");
  const [notifyGlyph, setNotifyGlyph] = useState("✅");
  const notifyTimer = useRef(0);
  const [msgs, setMsgs] = useState<SecretaryMessage[]>([]);
  const [stream, setStream] = useState("");
  const [running, setRunning] = useState(false);
  const [text, setText] = useState("");
  const [cfg, setCfg] = useState<AppCfg | null>(null);
  const [recording, setRecording] = useState(false);
  /** запись, готовая к отправке вложением (режимы tool/off/авто-с-audio) */
  const [voice, setVoice] = useState<MicRecording | null>(null);
  const [err, setErr] = useState<string | null>(null);
  /** баннер уведомления: «секретарь ждёт ответа», «ответ готов»… */
  const [toast, setToast] = useState<NotifyPayload | null>(null);
  /** вопрос из сессии: отвечаем прямо здесь, не заходя в чат */
  const [ask, setAsk] = useState<{ ws?: string; items: NotifyQuestion[] } | null>(null);
  const [askAnswers, setAskAnswers] = useState<Record<string, string>>({});
  const scroller = useRef<HTMLDivElement>(null);
  const recordingRef = useRef(false);
  /** момент конца хода секретаря: свой ответ уже в журнале — дубль-плашку не показываем */
  const lastDone = useRef(0);
  /** активные задачи: статус хода виден и во флоате, не только в Todo/секретаре */
  const [tasks, setTasks] = useState<Task[]>([]);

  const reload = () => {
    backend.secretaryList().then(setMsgs).catch((e) => setErr(String(e)));
  };

  /** смена состояния: сначала прячем текущий кадр, потом ядро перестраивает
   *  окно, потом показываем новое состояние — без промежуточных обрезанных кадров */
  async function setMode(m: Exclude<FloatMode, "blank">) {
    modeRef.current = m;
    setModeState("blank");
    await backend.floatSetMode(m).catch(() => {});
    setModeState(m);
  }
  /** свёрнутый флоат на уведомление: выдвигает иконку на ~4 с и прячется обратно */
  function flashNotify(icon: string) {
    setNotifyGlyph(icon);
    setMode("notify");
    window.clearTimeout(notifyTimer.current);
    notifyTimer.current = window.setTimeout(() => {
      if (modeRef.current === "notify") setMode("collapsed");
    }, 4000);
  }

  useEffect(() => {
    reload();
    backend.appCfgGet().then(setCfg).catch(() => {});
    const off = backend.onNamed("secretary://event", (e: any) => {
      // события секретаря помечены областью: мобильный сайт — отдельно
      if (e?.scope && e.scope !== "desktop") return;
      // сообщение отправлено (в т.ч. из другого окна) — журнал обновляем сразу,
      // не дожидаясь конца ответа
      if (e?.type === "message") { reload(); return; }
      if (e?.type === "delta") setStream((s) => s + (e.text ?? ""));
      if (e?.type === "done") {
        setRunning(false);
        setStream("");
        lastDone.current = Date.now();
        reload();
        if (e.error) setErr(e.error);
      }
    });
    // VAD-авто-стоп: микрофон сам закрылся — забираем запись
    const offMic = backend.onNamed("mic_auto_stopped", () => {
      if (recordingRef.current) void stopMic();
    });
    // вопрос закрыли в чате или на телефоне — карточку здесь гасим
    const offAnswered = backend.onNamed("moh://event", (e: any) => {
      if (e?.type !== "question_answered") return;
      setAsk((cur) => (cur && cur.items.some((it) => it.id === e.qid) ? null : cur));
    });
    // уведомления ядра (moh://notify): свёрнутый флоат выдвигает иконку на время;
    // открытый — показывает карточку вопроса/баннер прямо в нём
    let toastTimer = 0;
    const offNotify = onNotify(backend, (p) => {
      if (modeRef.current !== "open") {
        flashNotify(notifyIcon(p.kind));
        return;
      }
      // вопрос сессии — карточка с ответом; остальное — короткий баннер
      if (p.kind === "question" && p.ask?.length) {
        setToast(null);
        window.clearTimeout(toastTimer);
        setAsk({ ws: p.ws, items: p.ask });
        return;
      }
      // ответ на свой же ход секретаря уже в журнале ниже — плашка-дубль шумит
      if (p.kind === "answer" && Date.now() - lastDone.current < 5000) return;
      setToast(p);
      window.clearTimeout(toastTimer);
      toastTimer = window.setTimeout(() => setToast(null), 9000);
    });
    return () => {
      off();
      offMic();
      offAnswered();
      offNotify();
      window.clearTimeout(toastTimer);
      window.clearTimeout(notifyTimer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  // активные задачи: только в работе (status=doing) — как в панели секретаря.
  // Раньше сюда попадали все задачи (todo/done), поэтому во флоате висели
  // чужие «2 задачи», хотя следит программа только за одной
  useEffect(() => {
    const refresh = () => {
      backend.todoList().then((list) => setTasks(list.filter((t) => t.status === "doing"))).catch(() => {});
    };
    refresh();
    const off1 = backend.onNamed("task_updated", refresh);
    const off2 = backend.onNamed("task_started", refresh);
    const off3 = backend.onNamed("queue_updated", refresh);
    return () => {
      off1();
      off2();
      off3();
    };
  }, [backend]);

  // новая строка — вниз (как в основном чате)
  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [msgs, stream, voice]);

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
    setStream("");
    setMsgs((m) => [
      ...m,
      {
        id: Date.now(),
        role: "user",
        content: t + (atts.length ? " 🎙 голосовая запись" : ""),
        created_at: new Date().toISOString(),
      },
    ]);
    try {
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
      await backend.micStart(cfg?.stt_auto_stop_ms ?? 700);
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
      // cfg мог устареть (правили в настройках, не перезапуская окно) — берём свежий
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

  /** ответ на вопрос сессии из флоата: закрыли вопрос — убрали карточку */
  async function answerAsk(it: NotifyQuestion, text: string) {
    if (!text.trim()) return;
    await backend.answerQuestion(it.id, text.trim());
    // вопрос закрыт в любом случае: ход мог остановиться, а ядро — ответить false;
    // карточку всё равно убираем, иначе она висит с уже мёртвым вопросом
    setAsk((a) => {
      if (!a) return a;
      const items = a.items.filter((x) => x.id !== it.id);
      return items.length ? { ...a, items } : null;
    });
  }

  const secMode = cfg?.secretary_stt_mode ?? "auto";

  // переходное состояние: пока ядро перестраивает окно, не рисуем ничего —
  // ни обрезанной панели в старом размере, ни полоски не на своём месте
  if (mode === "blank") return null;

  // свёрнут: тонкая полоска-ручка у края; уведомление: та же полоска,
  // выдвинутая в иконку (окно соответствующего размера ставит ядро)
  if (mode !== "open") {
    return (
      <div
        className={`float-mini${mode === "notify" ? " notify" : ""}`}
        title="Развернуть ассистента"
        onClick={() => setMode("open")}
      >
        {/* стили обязательны и здесь: без них полоска рисуется дефолтной
            (широкая тёмная и неактивная), а не тонкой полупрозрачной */}
        <style>{FLOAT_CSS}</style>
        <span className="float-rail">{mode === "notify" ? notifyGlyph : null}</span>
      </div>
    );
  }

  return (
    <div className="float-root">
      <style>{FLOAT_CSS}</style>
      <header className="float-head" data-tauri-drag-region>
        <span className="float-title" data-tauri-drag-region>Ассистент</span>
        <button
          className="float-x"
          title="Свернуть к краю (окно не закрывается)"
          onClick={() => setMode("collapsed")}
        >
          ×
        </button>
      </header>
      {!!tasks.length && (
        <div className="float-tasks">
          {tasks.map((t) => {
            const m = t.plan_progress?.match(/^(\d+)\/(\d+)$/);
            return (
              <div key={t.id} className="float-task" title={t.prompt ?? t.title}>
                <span className="float-task-title">⚙ {t.title}</span>
                {t.current_stage && <span className="float-task-stage">▸ {t.current_stage}</span>}
                {m && <span className="float-task-prog">{m[1]}/{m[2]}</span>}
              </div>
            );
          })}
        </div>
      )}
      <div className="float-body" ref={scroller}>
        {!msgs.length && !stream && !err && (
          <div className="float-empty">Спроси ассистента что-нибудь…</div>
        )}
        {msgs.map((m) => (
          <div key={m.id} className={`float-msg ${m.role === "user" ? "float-user" : "float-assistant"}`}>
            {renderFloatBody(m.content)}
          </div>
        ))}
        {running && stream && <div className="float-msg float-assistant">{stream}</div>}
        {err && <div className="float-err">{err}</div>}
      </div>
      {ask && (
        <div className="float-ask">
          <div className="float-ask-head">
            <span>❓ {ask.ws ? `проект «${ask.ws}» ждёт ответа` : "агент ждёт ответа"}</span>
            <button title="скрыть" onClick={() => setAsk(null)}>
              ×
            </button>
          </div>
          {ask.items.map((it) => (
            <div key={it.id} className="float-ask-item">
              <div className="float-ask-q">{it.question}</div>
              {!!it.options?.length && (
                <div className="float-ask-opts">
                  {it.options.map((o) => (
                    <button key={o} onClick={() => void answerAsk(it, o)}>
                      {o}
                    </button>
                  ))}
                </div>
              )}
              <div className="float-ask-row">
                <input
                  value={askAnswers[it.id] ?? ""}
                  placeholder={it.multi ? "несколько — через запятую" : "свой ответ…"}
                  onChange={(e) => setAskAnswers((m) => ({ ...m, [it.id]: e.target.value }))}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void answerAsk(it, askAnswers[it.id] ?? "");
                  }}
                />
                <button onClick={() => void answerAsk(it, askAnswers[it.id] ?? "")}>↑</button>
              </div>
            </div>
          ))}
        </div>
      )}
      {toast && (
        <div
          className={`float-toast toast-${toast.kind}`}
          title="убрать"
          onClick={() => setToast(null)}
        >
          <span className="float-toast-icon" aria-hidden>
            {notifyIcon(toast.kind)}
          </span>
          <div className="float-toast-text">
            <div className="float-toast-title">{toast.title}</div>
            <div className="float-toast-body">{toast.body}</div>
          </div>
        </div>
      )}
      <footer className="float-foot">
        {voice && (
          <div className="float-voicechip" title="запись уйдёт вложением вместе с сообщением">
            <span>🎙 запись ≈{Math.max(1, Math.round(voice.ms / 1000))} с</span>
            <button title="убрать запись" onClick={() => setVoice(null)}>
              ✕
            </button>
          </div>
        )}
        <div className="float-inputrow">
          <textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void send();
              }
            }}
            rows={2}
            placeholder="Сообщение… (Enter — отправить)"
          />
          <button
            className={`float-mic ${recording ? "rec" : ""}`}
            title={
              recording
                ? "остановить запись"
                : secMode === "insert"
                  ? "говорить — текст расшифруется и вставится в поле"
                  : "говорить — запись уйдёт вложением (расшифровка в чате)"
            }
            onClick={() => void toggleMic()}
          >
            {recording ? "⏹" : "🎙"}
          </button>
          {running && (
            <button
              className="float-stop"
              title="остановить ход ассистента"
              onClick={() => {
                void backend.secretaryStop();
                setRunning(false);
              }}
            >
              ⏹
            </button>
          )}
          <button
            className="float-send"
            disabled={running || (!text.trim() && !voice)}
            onClick={() => void send()}
          >
            {running ? "…" : "↑"}
          </button>
        </div>
      </footer>
    </div>
  );
}

/** Стили изолированы префиксом `float-` и не зависят от styles.css основного UI. */
const FLOAT_CSS = `
  /* тело окна должно быть полностью прозрачным: иначе square-углы body-veil
     торчат из-под скруглённой карточки и видны как «углы бэкграунда».
     margin/overflow: дефолтные margin body и скроллбар рисуются у края окна
     как серая «таблетка» поверх полоски */
  html, body { background: transparent !important; margin: 0; overflow: hidden; }
  /* радиус 0: окно непрозрачное, скругление делает DWM на уровне окна —
     один силуэт на весь флоат, без расхождения «фон vs панель» */
.float-root{position:fixed;inset:0;display:flex;flex-direction:column;
  background:rgba(18,20,28,.94);color:#e8eaf2;border-radius:14px 0 0 14px;
  border:1px solid rgba(255,255,255,.12);overflow:hidden;
  font:13px/1.45 system-ui,Segoe UI,sans-serif}
/* свёрнутые состояния: прозрачное окно (полоска или иконка); система может
   не ужать окно ниже своего минимума — ядро прижимает правый край окна к
   краю экрана, поэтому полоска у самого края и видна */
.float-mini{position:fixed;inset:0;display:flex;align-items:flex-end;
  justify-content:flex-end;background:transparent;cursor:pointer}
.float-rail{width:5px;height:56px;background:rgba(232,234,242,.92);
  border-radius:8px 0 0 8px;transition:background .15s}
.float-mini:hover .float-rail{background:#fff}
.float-mini.notify .float-rail{width:100%;height:100%;border-radius:14px 0 0 14px;
  background:rgba(232,234,242,.85);display:flex;align-items:center;
  justify-content:center;font-size:22px;color:#16324f}
.float-head{display:flex;align-items:center;justify-content:space-between;
  padding:6px 10px;background:rgba(255,255,255,.05);border-bottom:1px solid rgba(255,255,255,.08);
  user-select:none;flex:0 0 auto}
.float-title{font-weight:600;font-size:12px;letter-spacing:.4px;opacity:.85}
.float-x{border:0;background:transparent;color:#aab;font-size:18px;line-height:1;
  cursor:pointer;padding:2px 8px;border-radius:8px}
.float-x:hover{background:rgba(255,255,255,.1);color:#fff}
.float-body{flex:1 1 auto;overflow-y:auto;padding:10px;display:flex;flex-direction:column;gap:8px}
.float-msg{white-space:pre-wrap;word-break:break-word;padding:7px 10px;border-radius:10px;max-width:92%}
.float-user{align-self:flex-end;background:#2f6feb33;border:1px solid #2f6feb66}
.float-assistant{align-self:flex-start;background:rgba(255,255,255,.06);border:1px solid rgba(255,255,255,.09)}
.float-empty{opacity:.5;text-align:center;margin-top:40%}
.float-err{color:#f87171;font-size:12px;white-space:pre-wrap}
/* чип вложения: всегда отдельной строкой под текстом, вплотную */
.float-att{display:flex;width:fit-content;align-items:center;gap:.3rem;margin:.25rem 0 0;
  padding:1px 8px;border-radius:999px;font-size:12px;
  background:#2f6feb22;border:1px solid #2f6feb55}
.float-foot{flex:0 0 auto;display:flex;flex-direction:column;gap:6px;padding:8px;
  border-top:1px solid rgba(255,255,255,.08);background:rgba(255,255,255,.03)}
.float-voicechip{display:flex;align-items:center;gap:6px;align-self:flex-start;font-size:12px;
  padding:2px 8px;border-radius:8px;background:#2f6feb22;border:1px solid #2f6feb55}
.float-voicechip button{border:0;background:transparent;color:#f87171;cursor:pointer;font-size:12px;padding:0 2px}
.float-inputrow{display:flex;gap:6px;align-items:flex-end}
.float-inputrow textarea{flex:1;resize:none;background:rgba(255,255,255,.06);color:inherit;
  border:1px solid rgba(255,255,255,.12);border-radius:8px;padding:6px 8px;font:inherit;outline:none}
.float-inputrow textarea:focus{border-color:#2f6feb}
.float-mic{flex:0 0 auto;width:34px;height:34px;border:1px solid rgba(255,255,255,.12);border-radius:8px;
  background:rgba(255,255,255,.06);color:inherit;font-size:15px;cursor:pointer}
.float-mic:hover{background:rgba(255,255,255,.12)}
.float-mic.rec{background:#b91c1c;border-color:#b91c1c;color:#fff;animation:float-pulse 1.2s ease-in-out infinite}
@keyframes float-pulse{0%,100%{opacity:1}50%{opacity:.55}}
.float-send{flex:0 0 auto;width:34px;height:34px;border:0;border-radius:8px;background:#2f6feb;color:#fff;
  font-size:16px;cursor:pointer}
 .float-stop{flex:0 0 auto;width:34px;height:34px;border:1px solid rgba(239,106,106,.5);border-radius:8px;
  background:rgba(239,106,106,.15);color:#f87171;font-size:14px;cursor:pointer}
 .float-stop:hover{background:rgba(239,106,106,.25)}
.float-send:disabled{opacity:.4;cursor:default}
.float-body::-webkit-scrollbar{width:8px}
.float-body::-webkit-scrollbar-thumb{background:rgba(255,255,255,.15);border-radius:4px}
 /* карточка вопроса сессии: ответ прямо во флоате, без захода в чат */
.float-ask{flex:0 0 auto;margin:8px 8px 0;padding:8px 9px;border-radius:10px;
  background:rgba(234,179,8,.12);border:1px solid rgba(234,179,8,.5);
  display:flex;flex-direction:column;gap:6px}
.float-ask-head{display:flex;align-items:center;justify-content:space-between;gap:6px;
  font-size:12px;font-weight:600}
.float-ask-head button{border:0;background:transparent;color:inherit;font-size:14px;cursor:pointer}
.float-ask-item{display:flex;flex-direction:column;gap:5px}
.float-ask-q{font-size:12px;white-space:pre-wrap;word-break:break-word}
.float-ask-opts{display:flex;flex-wrap:wrap;gap:4px}
.float-ask-opts button{border:1px solid rgba(255,255,255,.18);border-radius:999px;
  background:rgba(255,255,255,.06);color:inherit;font-size:12px;padding:2px 9px;cursor:pointer}
.float-ask-opts button:hover{background:rgba(255,255,255,.14)}
.float-ask-row{display:flex;gap:5px}
.float-ask-row input{flex:1;background:rgba(255,255,255,.06);color:inherit;
  border:1px solid rgba(255,255,255,.12);border-radius:8px;padding:4px 8px;font:inherit;font-size:12px;outline:none}
.float-ask-row input:focus{border-color:#2f6feb}
.float-ask-row button{flex:0 0 auto;width:30px;border:0;border-radius:8px;background:#2f6feb;color:#fff;cursor:pointer}
 /* баннер уведомления над полем ввода: «ждёт ответа» / «ответ готов» */
.float-toast{flex:0 0 auto;display:flex;gap:8px;align-items:flex-start;margin:8px 8px 0;
  padding:7px 9px;border-radius:10px;background:rgba(47,111,235,.18);
  border:1px solid rgba(47,111,235,.5);cursor:pointer}
.float-toast.toast-question{background:rgba(234,179,8,.14);border-color:rgba(234,179,8,.5)}
.float-toast.toast-answer{background:rgba(89,217,140,.14);border-color:rgba(89,217,140,.5)}
.float-toast.toast-error{background:rgba(239,106,106,.16);border-color:rgba(239,106,106,.55)}
.float-toast-icon{flex:0 0 auto}
.float-toast-text{min-width:0}
.float-toast-title{font-weight:600;font-size:12px}
.float-toast-body{font-size:12px;opacity:.85;white-space:pre-wrap;word-break:break-word;
  max-height:4.4em;overflow:hidden}
 /* активные задачи: ход задачи виден и во флоате, не только в Todo/секретаре */
.float-tasks{flex:0 0 auto;display:flex;flex-direction:column;gap:4px;margin:8px 8px 0;
  max-height:9.5em;overflow-y:auto}
.float-tasks::-webkit-scrollbar{width:6px}
.float-tasks::-webkit-scrollbar-thumb{background:rgba(255,255,255,.15);border-radius:4px}
.float-task{display:flex;align-items:center;gap:6px;padding:5px 8px;border-radius:8px;
  background:rgba(255,255,255,.05);border:1px solid rgba(255,255,255,.1);font-size:12px}
.float-task-title{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.float-task-stage{opacity:.8;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:45%}
.float-task-prog{flex:0 0 auto;font-variant-numeric:tabular-nums;opacity:.9}
`;
