import { FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { invoke, onEvent } from "../lib/api";
import type { Attachment, SecretaryMessage } from "../lib/types";
import { Confirm } from "./Sheet";

/**
 * Вкладка «Ассистент»: чат с секретарём, ОБЩИЙ только с этим сайтом —
 * scope «mobile»: свой журнал (не смешивается с десктопным секретарём) и своя
 * озвучка (тумблер здесь, не общий с десктопом). Голос — запись в браузере;
 * доступна только в безопасном контексте (https или localhost).
 */
export default function AssistantTab() {
  const [msgs, setMsgs] = useState<SecretaryMessage[]>([]);
  const [stream, setStream] = useState("");
  const [running, setRunning] = useState(false);
  const [text, setText] = useState("");
  const [voice, setVoice] = useState<{ b64: string; ms: number; mime: string } | null>(null);
  const [recording, setRecording] = useState(false);
  const [recSec, setRecSec] = useState(0);
  const [ttsOn, setTtsOn] = useState(() => localStorage.getItem("mohm.tts") !== "0");
  const [error, setError] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const recRef = useRef<{ mr: MediaRecorder; t0: number; timer: number } | null>(null);
  const ttsOnRef = useRef(ttsOn);
  ttsOnRef.current = ttsOn;

  const reload = useCallback(() => {
    invoke<SecretaryMessage[]>("secretary_messages_list", { scope: "mobile" })
      .then(setMsgs)
      .catch((e) => setError(String((e as Error).message ?? e)));
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  // события: только своя область (scope=mobile), чужой секретарь не показываем
  useEffect(() => {
    return onEvent((evt) => {
      if (evt.name === "moh://lagged") {
        reload(); // события потеряны: перечитываем журнал
        return;
      }
      const p = evt.payload as Record<string, any> | undefined;
      if (evt.name === "secretary://event" && p?.scope === "mobile") {
        if (p.type === "delta") setStream((s) => s + (p.text ?? ""));
        if (p.type === "done") {
          setRunning(false);
          setStream("");
          reload();
          if (p.error) setError(p.error);
        }
      } else if (evt.name === "tts_audio" && p?.scope === "mobile" && ttsOnRef.current) {
        if (p.error) {
          setError(`TTS: ${p.error}`);
          return;
        }
        if (p.data) {
          try {
            const audio = new Audio(`data:audio/wav;base64,${p.data}`);
            void audio.play().catch(() => {});
          } catch {
            /* нет аудиокодека — озвучка пропускается */
          }
        }
      }
    });
  }, [reload]);

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [msgs, stream]);

  const toggleTts = () => {
    setTtsOn((v) => {
      localStorage.setItem("mohm.tts", v ? "0" : "1");
      return !v;
    });
  };

  const send = async (e?: FormEvent) => {
    e?.preventDefault();
    const t = text.trim();
    if ((!t && !voice) || running) return;
    const ext = (voice?.mime ?? "").includes("mp4") ? "m4a" : "webm";
    const atts: Attachment[] = voice
      ? [
          {
            kind: "audio",
            name: `voice-${new Date().toISOString().replace(/[:.]/g, "-")}.${ext}`,
            mime: voice.mime || "audio/webm",
            size: Math.floor((voice.b64.length * 3) / 4),
            data: voice.b64,
            text: null,
          },
        ]
      : [];
    setText("");
    setVoice(null);
    setError(null);
    setRunning(true);
    setStream("");
    setMsgs((m) => [
      ...m,
      {
        id: Date.now(),
        role: "user",
        content: t + (atts.length ? " 🎙 голосовая запись" : ""),
        created_at: new Date().toISOString(),
        scope: "mobile",
      },
    ]);
    try {
      await invoke("secretary_send", { text: t, attachments: atts, scope: "mobile", tts: ttsOn });
    } catch (err) {
      setError(String((err as Error).message ?? err));
    } finally {
      setRunning(false);
    }
  };

  const canRecord = !!navigator.mediaDevices?.getUserMedia;

  const toggleMic = async () => {
    if (recording) {
      stopMic();
      return;
    }
    if (!canRecord) {
      setError(
        "Запись голоса доступна только по https или с localhost (ограничение браузера) — напиши текстом",
      );
      return;
    }
    try {
      const media = await navigator.mediaDevices.getUserMedia({ audio: true });
      const mr = new MediaRecorder(media);
      const chunks: Blob[] = [];
      mr.ondataavailable = (ev) => {
        if (ev.data.size) chunks.push(ev.data);
      };
      const t0 = Date.now();
      const timer = window.setInterval(() => setRecSec(Math.round((Date.now() - t0) / 1000)), 250);
      mr.onstop = () => {
        window.clearInterval(timer);
        media.getTracks().forEach((tr) => tr.stop());
        const blob = new Blob(chunks, { type: mr.mimeType || "audio/webm" });
        const fr = new FileReader();
        fr.onload = () => {
          const s = String(fr.result ?? "");
          const b64 = s.includes(",") ? s.slice(s.indexOf(",") + 1) : s;
          setVoice({ b64, ms: Date.now() - t0, mime: blob.type });
        };
        fr.readAsDataURL(blob);
      };
      mr.start();
      recRef.current = { mr, t0, timer };
      setRecording(true);
      setRecSec(0);
    } catch (err) {
      setError(`Микрофон: ${(err as Error).message ?? err}`);
    }
  };

  const stopMic = () => {
    const r = recRef.current;
    recRef.current = null;
    setRecording(false);
    r?.mr.stop();
  };

  const clear = async () => {
    setConfirmClear(false);
    try {
      await invoke("secretary_clear_history", { scope: "mobile" });
      setMsgs([]);
      setStream("");
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  return (
    <div className="tab-page">
      <header className="page-head">
        <div className="head-title">Ассистент</div>
        <button
          className={`btn tiny ${ttsOn ? "" : "ghost"}`}
          onClick={toggleTts}
          title="Озвучивать ответы этого сайта (не трогает десктоп)"
        >
          {ttsOn ? "🔊 озвучка" : "🔇 озвучка"}
        </button>
        <button className="icon-btn" onClick={() => setConfirmClear(true)} aria-label="Очистить чат">
          🗑
        </button>
      </header>

      {error && (
        <div className="error-banner">
          {error}
          <button className="icon-btn" onClick={() => setError(null)} aria-label="Скрыть">
            ✕
          </button>
        </div>
      )}

      <div className="chat-scroll" ref={scroller}>
        {msgs.length === 0 && !stream && (
          <div className="empty">
            Попроси завести задачу, заметку или запустить что-нибудь. Это отдельный ассистент —
            не путается с десктопным.
          </div>
        )}
        {msgs.map((m) => (
          <div key={m.id} className={`bubble ${m.role === "user" ? "user" : "answer"}`}>
            {renderSecBody(m.content)}
          </div>
        ))}
        {stream && (
          <div className="bubble answer">
            {stream}
            <span className="dot-typing">▌</span>
          </div>
        )}
        {running && !stream && (
          <div className="notice-row">
            <span className="dot-typing">●</span> думает…
          </div>
        )}
      </div>

      {recording && (
        <div className="rec-bar">
          <span className="dot-typing">●</span> запись… {recSec} с
          <button className="btn tiny ghost" onClick={stopMic}>
            ⏹ стоп
          </button>
        </div>
      )}

      <form className="composer" onSubmit={send}>
        {voice && (
          <span className="voice-chip">
            🎙 ≈{Math.max(1, Math.round(voice.ms / 1000))} с
            <button type="button" className="chip-x" onClick={() => setVoice(null)} aria-label="Убрать запись">
              ✕
            </button>
          </span>
        )}
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder="Ассистенту: «создай задачу …»"
          rows={1}
        />
        <button
          type="button"
          className={`send-btn mic ${recording ? "stop" : ""}`}
          onClick={toggleMic}
          aria-label="Записать голос"
          title={canRecord ? "Говорить — запись уйдёт вложением" : "Нужен https или localhost"}
        >
          {recording ? "⏹" : "🎙"}
        </button>
        {running ? (
          <button
            type="button"
            className="send-btn stop"
            aria-label="Остановить ход ассистента"
            title="Остановить ход ассистента"
            onClick={() => {
              void invoke("secretary_stop");
              setRunning(false);
            }}
          >
            ⏹
          </button>
        ) : (
          <button
            type="submit"
            className="send-btn"
            disabled={recording || (!text.trim() && !voice)}
            aria-label="Отправить"
          >
            ➤
          </button>
        )}
      </form>

      {confirmClear && (
        <Confirm
          text="Очистить чат ассистента? Журнал этого сайта будет удалён (задачи и заметки — нет)."
          onNo={() => setConfirmClear(false)}
          onYes={clear}
        />
      )}
    </div>
  );
}

/** Линия «[вложение: имя]» — чип закреплённой записи; остальное — текст (транскрипт). */
function renderSecBody(content: string) {
  const chips: string[] = [];
  const lines = content
    .split("\n")
    .filter((l) => {
      const m = l.match(/^\[вложение: (.+)\]$/);
      if (m) {
        chips.push(m[1]);
        return false;
      }
      return true;
    })
    .join("\n")
    .trimEnd();
  return (
    <>
      {lines}
      {chips.map((c) => (
        <span key={c} className="att-chip">
          🎙 {c}
        </span>
      ))}
    </>
  );
}
