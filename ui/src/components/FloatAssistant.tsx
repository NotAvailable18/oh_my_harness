import { useEffect, useRef, useState } from "react";
import type { Backend, MicRecording } from "../lib/bridge";
import { composerInsert, voiceGoesAsAttachment } from "../lib/stt";
import { notifyIcon, onNotify, type NotifyPayload, type NotifyQuestion } from "../lib/notify";
import type { AppCfg, Attachment, SecretaryMessage, Task } from "../types";
import brandUrl from "../assets/brand.png";
import { FencedText } from "./Chat";

/** время сообщения ЧЧ:ММ (пусто, если дата не читается) */
function msgTime(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toTimeString().slice(0, 5);
}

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
      {lines.join("\n").trim() && <FencedText text={lines.join("\n").trim()} />}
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
 * `secretary://event`.
 * Открытое окно имеет два вида (Material 3, мокап UI_Plan): «Голос» — большой
 * микрофон с волной и последний ответ; «Чат» — лента и поле ввода.
 * Скрывается к краю (полоска) и раскрывается обратно — как и раньше.
 * Голосовой ввод: микрофон + VAD-авто-стоп (`mic_auto_stopped`), режимы из cfg
 * секретаря (insert — транскрипт в поле, иначе запись — вложением) и
 * автоотправка `secretary_auto_send_voice`.
 * Шапка — перетаскиваемая зона окна (data-tauri-drag-region).
 */
/** состояние окна у правого края: панель / свёрнутая полоска / иконка-уведомление.
 *  Верх и высота состояний совпадают — без прыжков. */
/** «blank» — переходное состояние: ничего не рисуем, пока ядро перестраивает
 *  окно; иначе виден обрезанный кадр панели в старом размере окна (читается
 *  как зеркало/мусс у края). Порядок: сначала убираем видимое, потом окно,
 *  потом показываем новое состояние. */
type FloatMode = "open" | "collapsed" | "notify" | "cc" | "blank";
/** вид открытой панели: голос или чат */
type FloatView = "voice" | "chat";

/** пять столбиков волны слева и справа от микрофона */
const WAVE_BARS = [0, 1, 2, 3, 4];

export default function FloatAssistant({ backend }: { backend: Backend }) {
  // старт свёрнутым: флоат всегда на экране, но спрятан в полоску (как задумано)
  const [mode, setModeState] = useState<FloatMode>("collapsed");
  const modeRef = useRef<FloatMode>("collapsed");
  /** вид открытой панели; по умолчанию — чат (там история и поле ввода) */
  const [view, setView] = useState<FloatView>("chat");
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
  /** computer use: цель окна под управлением агента или null. Оверлей мелкий
   *  и полупрозрачный: спрятан, когда агент ничего не делает, всплывает над
   *  дергалкой во время его работы. */
  const [cc, setCc] = useState<string | null>(null);
  /** app-cast: последний кадр целевого окна (превью над чипом, только в открытом флоате) */
  const [castFrame, setCastFrame] = useState<{ target: string | null; data: string } | null>(null);

  /** остановить управление компьютером с оверлея флоата */
  function stopCc() {
    void backend.computerControlStop().catch(() => {});
    setCc(null);
    setCastFrame(null);
  }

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
  // computer use: чип над дергалкой живёт только пока агент управляет мышью/клавиатурой
  const offCc = backend.onNamed("computer_control", (e: any) => {
    setCc(e?.active ? (e?.target ?? null) : null);
    if (!e?.active) setCastFrame(null);
  });
    const offCast = backend.onNamed("appcast_frame", (e: any) => {
      if (e?.data) setCastFrame({ target: e?.target ?? null, data: e.data });
    });
    return () => {
      off();
      offMic();
      offAnswered();
      offNotify();
      offCc();
      offCast();
      window.clearTimeout(toastTimer);
      window.clearTimeout(notifyTimer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend]);

  // computer use: свёрнутый флоат расширяется под чип, а когда агент перестаёт
  // трогать мышь/клавиатуру — снова складывается в полоску
  useEffect(() => {
    if (cc !== null && modeRef.current === "collapsed") void setMode("cc");
    if (cc === null && modeRef.current === "cc") void setMode("collapsed");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cc]);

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

  /** остановить ход секретаря (кнопка доступна в обоих видах) */
  function stopRun() {
    void backend.secretaryStop();
    setRunning(false);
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
        // запись ждёт в виде чипа: в виде «Голос» он виден там же, в «Чате» — в футере
        setVoice(rec);
        if (autoSend) void send({ voice: rec });
        return;
      }
      const tr = await backend.sttTranscribe(rec.wav_b64);
      const next = composerInsert(text, tr.text);
      setText(next);
      if (autoSend) {
        void send({ text: next });
      } else {
        // текст лежит в поле ввода — это поле только в виде «Чат»
        setView("chat");
      }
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
        className={`float-mini${mode === "notify" ? " notify" : ""}${mode === "cc" ? " cc" : ""}`}
        title="Развернуть ассистента"
        onClick={() => setMode("open")}
      >
        {/* стили обязательны и здесь: без них полоска рисуется дефолтной
            (широкая тёмная и неактивная), а не тонкой полупрозрачной */}
        <style>{FLOAT_CSS}</style>
        {cc !== null && (
          <span className="float-cc float-cc-abs" title={`Moh управляет компьютером — ${cc}`}>
            🖱 <span className="float-cc-t">{cc}</span>
            <button
              title="остановить управление"
              onClick={(e) => {
                e.stopPropagation();
                stopCc();
              }}
            >
              ■
            </button>
          </span>
        )}
        <span className="float-rail">{mode === "notify" ? notifyGlyph : null}</span>
      </div>
    );
  }

  /** последний ответ ассистента — для вида «Голос» (во время хода показываем поток) */
  const lastAnswer = [...msgs].reverse().find((m) => m.role === "assistant")?.content ?? "";
  const voiceLabel = recording ? "Слушаю…" : running ? "Думаю…" : "Нажмите, чтобы говорить";
  const micTitle = recording
    ? "остановить запись"
    : secMode === "insert"
      ? "говорить — текст расшифруется и вставится в поле"
      : "говорить — запись уйдёт вложением (расшифровка в чате)";

  const voiceBody = (
    <div className="float-voice">
      <div className="float-stage">
        {/* персонаж слева, как в мокапе: в проекте капибары нет — логотип Moh */}
        <img className="float-cap" src={brandUrl} alt="" />
        <span className={`float-wave${recording ? " live" : ""}`} aria-hidden="true">
          {WAVE_BARS.map((i) => (
            <i key={i} style={{ animationDelay: `${i * 0.12}s` }} />
          ))}
        </span>
        <button className={`float-mic-big${recording ? " rec" : ""}`} title={micTitle} onClick={() => void toggleMic()}>
          {recording ? "⏹" : "🎙"}
        </button>
        <span className={`float-wave${recording ? " live" : ""}`} aria-hidden="true">
          {WAVE_BARS.map((i) => (
            <i key={i} style={{ animationDelay: `${i * 0.12 + 0.06}s` }} />
          ))}
        </span>
      </div>
      <div className="float-voice-label">{voiceLabel}</div>
      {running && stream ? (
        <div className="float-voice-answer">{stream}</div>
      ) : (
        lastAnswer && <div className="float-voice-answer">{lastAnswer}</div>
      )}
      {voice && (
        <div className="float-voicechip" title="запись уйдёт вложением вместе с сообщением">
          <span>🎙 запись ≈{Math.max(1, Math.round(voice.ms / 1000))} с</span>
          <button className="float-btn primary" disabled={running} onClick={() => void send()}>
            Отправить
          </button>
          <button title="убрать запись" onClick={() => setVoice(null)}>
            ✕
          </button>
        </div>
      )}
      <div className="float-voice-foot">
        {running && (
          <button className="float-btn" title="остановить ход ассистента" onClick={stopRun}>
            ⏹ остановить
          </button>
        )}
        <button className="float-btn" onClick={() => setView("chat")}>
          💬 открыть чат
        </button>
      </div>
    </div>
  );

  const chatBody = (
    <>
      <div className="float-body" ref={scroller}>
        {!msgs.length && !stream && !err && (
          <div className="float-empty">Спроси ассистента что-нибудь…</div>
        )}
        {msgs.map((m) => (
          <div key={m.id} className={`float-msg ${m.role === "user" ? "float-user" : "float-assistant"}`}>
            {m.role !== "user" && <img className="float-ava" src={brandUrl} alt="" />}
            <div className="float-col">
              {m.role !== "user" && <div className="float-role">Moh</div>}
              <div className="float-bubble">
                <div className="float-text">{renderFloatBody(m.content)}</div>
                <div className="float-meta">
                  <span>{msgTime(m.created_at)}</span>
                  {m.role === "user" && <span className="float-ticks" aria-hidden="true">✓✓</span>}
                </div>
              </div>
            </div>
          </div>
        ))}
        {running && stream && (
          <div className="float-msg float-assistant">
            <img className="float-ava" src={brandUrl} alt="" />
            <div className="float-col">
              <div className="float-role">Moh</div>
              <div className="float-bubble">
                <div className="float-text">{stream}</div>
              </div>
            </div>
          </div>
        )}
        {err && <div className="float-err">{err}</div>}
      </div>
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
          <button className={`float-mic ${recording ? "rec" : ""}`} title={micTitle} onClick={() => void toggleMic()}>
            {recording ? "⏹" : "🎙"}
          </button>
          {running && (
            <button className="float-stop" title="остановить ход ассистента" onClick={stopRun}>
              ⏹
            </button>
          )}
          <button className="float-send" disabled={running || (!text.trim() && !voice)} onClick={() => void send()}>
            {running ? "…" : "↑"}
          </button>
        </div>
      </footer>
    </>
  );

  return (
    <div className="float-root">
      <style>{FLOAT_CSS}</style>
      <header className="float-head" data-tauri-drag-region>
        <img className="float-mark" src={brandUrl} alt="" data-tauri-drag-region />
        <div className="float-tabs" role="tablist" aria-label="вид ассистента">
          <button
            role="tab"
            aria-selected={view === "voice"}
            className={`float-tab${view === "voice" ? " on" : ""}`}
            onClick={() => setView("voice")}
          >
            🎙 Голос
          </button>
          <button
            role="tab"
            aria-selected={view === "chat"}
            className={`float-tab${view === "chat" ? " on" : ""}`}
            onClick={() => setView("chat")}
          >
            💬 Чат
          </button>
        </div>
        {cc !== null && (
          <span className="float-cc" title={`Moh управляет компьютером — ${cc}`}>
            🖱 {cc}
            <button title="остановить управление" onClick={stopCc}>
              ■
            </button>
          </span>
        )}
        <button className="float-x" title="Свернуть к краю (окно не закрывается)" onClick={() => setMode("collapsed")}>
          –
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
        <div className={`float-toast toast-${toast.kind}`} title="убрать" onClick={() => setToast(null)}>
          <span className="float-toast-icon" aria-hidden>
            {notifyIcon(toast.kind)}
          </span>
          <div className="float-toast-text">
            <div className="float-toast-title">{toast.title}</div>
            <div className="float-toast-body">{toast.body}</div>
          </div>
        </div>
      )}
      {cc !== null && castFrame && (
        <img
          className="float-cc-cast"
          src={`data:image/png;base64,${castFrame.data}`}
          alt={`превью: ${castFrame.target ?? "экран"}`}
        />
      )}
      <div className="float-view">{view === "voice" ? voiceBody : chatBody}</div>
    </div>
  );
}

/** Стили изолированы префиксом `float-` и не зависят от styles.css основного UI.
 *  Палитра — Material 3 dark, как в основном окне (индиго из мокапа). */
const FLOAT_CSS = `
  /* тело окна должно быть полностью прозрачным: иначе square-углы body-veil
     торчат из-под скруглённой карточки и видны как «углы бэкграунда».
     margin/overflow: дефолтные margin body и скроллбар рисуются у края окна
     как серая «таблетка» поверх полоски */
  html, body { background: transparent !important; margin: 0; overflow: hidden; }
  /* радиус 0: окно непрозрачное, скругление делает DWM на уровне окна —
     один силуэт на весь флоат, без расхождения «фон vs панель» */
.float-root{position:fixed;inset:0;display:flex;flex-direction:column;
  background:#1d1b24;color:#e7e1ea;border-radius:16px 0 0 16px;
  border:1px solid rgba(199,191,255,.14);overflow:hidden;
  box-shadow:0 8px 24px rgba(6,4,14,.5);
  font:13px/1.45 "Roboto Flex",Roboto,"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
/* свёрнутые состояния: прозрачное окно (полоска или иконка); система может
   не ужать окно ниже своего минимума — ядро прижимает правый край окна к
   краю экрана, поэтому полоска у самого края и видна */
.float-mini{position:fixed;inset:0;display:flex;align-items:flex-end;
  justify-content:flex-end;background:transparent;cursor:pointer}
.float-rail{width:5px;height:56px;background:rgba(199,191,255,.85);
  border-radius:8px 0 0 8px;transition:background .15s}
.float-mini:hover .float-rail{background:#e6e0ff}
.float-mini.notify .float-rail{width:100%;height:100%;border-radius:16px 0 0 16px;
  background:rgba(199,191,255,.85);display:flex;align-items:center;
  justify-content:center;font-size:22px;color:#2a1d74}
/* чип computer use: мелкий и полупрозрачный; над дергалкой (свёрнутый) и в шапке (открытый) */
.float-cc{display:inline-flex;align-items:center;gap:4px;padding:2px 7px;border-radius:9px;
  background:rgba(29,27,36,.42);color:rgba(231,225,234,.7);font-size:10.5px;line-height:1.3;
  max-width:150px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
  border:1px solid rgba(199,191,255,.10);flex:0 0 auto}
.float-cc button{border:0;background:transparent;color:rgba(231,225,234,.7);cursor:pointer;
  padding:0 2px;font-size:10px;flex:0 0 auto}
.float-cc button:hover{color:#fff}
.float-cc-abs{position:fixed;right:6px;bottom:62px;z-index:5}
.float-cc-cast{position:fixed;right:8px;top:42px;z-index:5;width:180px;border-radius:10px;
  border:1px solid rgba(199,191,255,.14);box-shadow:0 6px 18px rgba(6,4,14,.4);opacity:.9}
/* свёрнутый режим cc: чип над полоской — заметный, но полупрозрачный */
.float-mini.cc .float-cc-abs{right:4px;bottom:60px;max-width:148px;padding:3px 8px;gap:5px;
  background:rgba(29,27,36,.55);color:rgba(231,225,234,.85);font-size:11.5px;
  border:1px solid rgba(199,191,255,.22)}
.float-head{display:flex;align-items:center;gap:6px;padding:4px 8px;
  background:#211f29;user-select:none;flex:0 0 auto}
.float-mark{width:20px;height:20px;border-radius:6px;flex:0 0 auto}
.float-tabs{display:flex;gap:2px;padding:3px;border-radius:999px;background:#2b2935;margin:0 auto}
.float-tab{border:0;background:transparent;color:#c9c3d0;border-radius:999px;padding:2px 9px;
  font-size:12px;font-weight:500;cursor:pointer;white-space:nowrap}
.float-tab:hover{color:#e7e1ea}
.float-tab.on{background:#4b40b3;color:#e6e0ff}
.float-x{border:0;background:transparent;color:#c9c3d0;font-size:16px;line-height:1;
  cursor:pointer;width:24px;height:24px;border-radius:50%}
.float-x:hover{background:rgba(199,191,255,.12);color:#fff}
.float-view{flex:1 1 auto;min-height:0;display:flex;flex-direction:column}
/* вид «Голос» */
.float-voice{flex:1 1 auto;min-height:0;display:flex;flex-direction:column;gap:8px;padding:10px 12px 12px}
.float-stage{display:flex;align-items:center;justify-content:center;gap:16px;flex:0 1 150px;min-height:96px;
  border-radius:20px;background:radial-gradient(90% 80% at 50% 0%,rgba(75,64,179,.35),transparent 70%),#211f29}
.float-cap{width:64px;height:64px;border-radius:20px;flex:0 0 auto;box-shadow:0 6px 16px rgba(6,4,14,.4)}
.float-wave{display:flex;align-items:center;gap:3px;height:36px}
.float-wave i{width:3px;height:10px;border-radius:2px;background:#c7bfff;opacity:.55}
.float-wave.live i{opacity:1;animation:float-bar .9s ease-in-out infinite}
@keyframes float-bar{0%,100%{height:8px}50%{height:32px}}
.float-mic-big{width:68px;height:68px;border-radius:50%;border:0;background:#4b40b3;color:#fff;
  font-size:24px;cursor:pointer;box-shadow:0 0 0 6px rgba(75,64,179,.22);transition:background .15s}
.float-mic-big:hover{background:#5a4fc4}
.float-mic-big.rec{background:#b3261e;box-shadow:0 0 0 6px rgba(179,38,30,.22);animation:float-pulse 1.2s ease-in-out infinite}
.float-voice-label{text-align:center;color:#c9c3d0;font-size:13px}
.float-voice-answer{flex:1 1 0;min-height:48px;overflow-y:auto;white-space:pre-wrap;
  word-break:break-word;padding:8px 10px;border-radius:14px;background:#2b2935;font-size:12.5px;color:#e7e1ea}
.float-voice-foot{display:flex;gap:6px;justify-content:center;margin-top:auto;flex-wrap:wrap}
.float-btn{border:1px solid rgba(199,191,255,.3);background:transparent;color:#e6e0ff;border-radius:999px;
  padding:5px 12px;font-size:12px;font-weight:500;cursor:pointer}
.float-btn:hover{background:rgba(199,191,255,.12)}
.float-btn.primary{background:#c7bfff;color:#2a1d74;border-color:transparent}
.float-btn.primary:disabled{opacity:.4;cursor:default}
/* вид «Чат» */
.float-body{flex:1 1 auto;overflow-y:auto;padding:10px;display:flex;flex-direction:column;gap:8px}
/* сообщения: аватар ассистента, пузырь, время; у пользователя — пузырь primary-контейнера с галочками.
   Ширина строки сообщения фиксирована (width:100%), а не shrink-to-fit через align-self:
   процентные max-width у .float-col внутри fit-content родителя Blink считал от
   неопределённой ширины и короткое сообщение у пользователя сжималось в «по букве в строке».
   Ограничение под аватар (24+7=31px) — только у ассистента; у пользователя строка во всю ширину. */
.float-msg{display:flex;gap:7px;align-items:flex-start;width:100%}
.float-col{display:flex;flex-direction:column;gap:3px;min-width:0;max-width:100%}
.float-assistant .float-col{max-width:calc(100% - 31px)}
.float-user .float-col{align-items:flex-end}
.float-role{align-self:flex-start;padding:1px 9px;border-radius:999px;background:#4b40b3;color:#e6e0ff;font-size:10px;font-weight:500}
.float-user{justify-content:flex-end}
.float-ava{width:24px;height:24px;border-radius:8px;flex:0 0 auto;margin-top:1px;box-shadow:0 2px 6px rgba(6,4,14,.35)}
.float-bubble{min-width:0;padding:7px 11px 5px;font-size:13px;line-height:1.5;word-break:break-word}
.float-user .float-bubble{background:#4b40b3;color:#e6e0ff;border-radius:16px}
.float-assistant .float-bubble{background:#2b2935;color:#e7e1ea;border-radius:16px}
.float-text{white-space:pre-wrap}
.float-text .codecard{margin:.35rem 0;font-size:11.5px}
.float-meta{display:flex;justify-content:flex-end;align-items:center;gap:4px;font-size:10px;opacity:.7;margin-top:2px}
.float-ticks{color:#c7bfff;letter-spacing:-.1em}
.float-empty{opacity:.55;text-align:center;margin-top:40%}
.float-err{color:#ffb4ab;font-size:12px;white-space:pre-wrap}
/* чип вложения: всегда отдельной строкой под текстом, вплотную */
.float-att{display:flex;width:fit-content;align-items:center;gap:.3rem;margin:.25rem 0 0;
  padding:1px 8px;border-radius:999px;font-size:12px;background:rgba(199,191,255,.14);border:1px solid rgba(199,191,255,.3)}
.float-foot{flex:0 0 auto;display:flex;flex-direction:column;gap:6px;padding:8px 10px 10px;
  background:#211f29;border-top:1px solid rgba(199,191,255,.08)}
.float-voicechip{display:flex;align-items:center;gap:6px;align-self:flex-start;font-size:12px;
  padding:3px 6px 3px 10px;border-radius:999px;background:#3b3572;color:#e4ddff}
.float-voicechip button{border:0;background:transparent;color:#ffb4ab;cursor:pointer;font-size:12px;padding:0 4px}
.float-inputrow{display:flex;gap:6px;align-items:flex-end}
.float-inputrow textarea{flex:1;resize:none;background:#2b2935;color:inherit;
  border:1px solid transparent;border-radius:22px;padding:8px 14px;font:inherit;outline:none}
.float-inputrow textarea:focus{border-color:#c7bfff}
.float-mic{flex:0 0 auto;width:36px;height:36px;border:0;border-radius:50%;
  background:#2b2935;color:inherit;font-size:15px;cursor:pointer}
.float-mic:hover{background:#3b3572}
.float-mic.rec{background:#b3261e;color:#fff;animation:float-pulse 1.2s ease-in-out infinite}
@keyframes float-pulse{0%,100%{opacity:1}50%{opacity:.55}}
.float-send{flex:0 0 auto;width:36px;height:36px;border:0;border-radius:50%;
  background:#c7bfff;color:#2a1d74;font-size:16px;cursor:pointer}
.float-send:disabled{opacity:.4;cursor:default}
.float-stop{flex:0 0 auto;width:36px;height:36px;border:1px solid rgba(255,180,171,.5);border-radius:50%;
  background:rgba(255,180,171,.12);color:#ffb4ab;font-size:13px;cursor:pointer}
.float-stop:hover{background:rgba(255,180,171,.22)}
.float-body::-webkit-scrollbar{width:8px}
.float-body::-webkit-scrollbar-thumb{background:rgba(199,191,255,.2);border-radius:4px}
/* карточка вопроса сессии: ответ прямо во флоате, без захода в чат */
.float-ask{flex:0 0 auto;margin:8px 8px 0;padding:8px 10px;border-radius:14px;
  background:rgba(224,182,80,.14);border:1px solid rgba(224,182,80,.45);
  display:flex;flex-direction:column;gap:6px}
.float-ask-head{display:flex;align-items:center;justify-content:space-between;gap:6px;font-size:12px;font-weight:600}
.float-ask-head button{border:0;background:transparent;color:inherit;font-size:14px;cursor:pointer}
.float-ask-item{display:flex;flex-direction:column;gap:5px}
.float-ask-q{font-size:12px;white-space:pre-wrap;word-break:break-word}
.float-ask-opts{display:flex;flex-wrap:wrap;gap:4px}
.float-ask-opts button{border:1px solid rgba(199,191,255,.4);border-radius:999px;
  background:rgba(199,191,255,.12);color:inherit;font-size:12px;padding:2px 9px;cursor:pointer}
.float-ask-opts button:hover{background:rgba(199,191,255,.24)}
.float-ask-row{display:flex;gap:5px}
.float-ask-row input{flex:1;background:#2b2935;color:inherit;border:1px solid transparent;
  border-radius:12px;padding:4px 9px;font:inherit;font-size:12px;outline:none}
.float-ask-row input:focus{border-color:#c7bfff}
.float-ask-row button{flex:0 0 auto;width:30px;border:0;border-radius:12px;background:#c7bfff;color:#2a1d74;cursor:pointer}
/* баннер уведомления над видами: «ждёт ответа» / «ответ готов» */
.float-toast{flex:0 0 auto;display:flex;gap:8px;align-items:flex-start;margin:8px 8px 0;
  padding:8px 10px;border-radius:14px;background:rgba(199,191,255,.16);
  border:1px solid rgba(199,191,255,.4);cursor:pointer}
.float-toast.toast-question{background:rgba(224,182,80,.14);border-color:rgba(224,182,80,.45)}
.float-toast.toast-answer{background:rgba(143,217,168,.14);border-color:rgba(143,217,168,.45)}
.float-toast.toast-error{background:rgba(255,180,171,.16);border-color:rgba(255,180,171,.5)}
.float-toast-icon{flex:0 0 auto}
.float-toast-text{min-width:0}
.float-toast-title{font-weight:600;font-size:12px}
.float-toast-body{font-size:12px;opacity:.85;white-space:pre-wrap;word-break:break-word;
  max-height:4.4em;overflow:hidden}
/* активные задачи: ход задачи виден и во флоате */
.float-tasks{flex:0 0 auto;display:flex;flex-direction:column;gap:4px;margin:8px 8px 0;
  max-height:9.5em;overflow-y:auto}
.float-tasks::-webkit-scrollbar{width:6px}
.float-tasks::-webkit-scrollbar-thumb{background:rgba(199,191,255,.2);border-radius:4px}
.float-task{display:flex;align-items:center;gap:6px;padding:5px 9px;border-radius:12px;
  background:#2b2935;font-size:12px}
.float-task-title{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.float-task-stage{opacity:.8;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:45%}
.float-task-prog{flex:0 0 auto;font-variant-numeric:tabular-nums;opacity:.9}
`;
