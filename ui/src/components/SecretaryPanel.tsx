import { useEffect, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { AppCfg, SecretaryMessage } from "../types";

/**
 * Агент-секретарь: единый чат без сессий. STT-ввод (микр. + VAD-авто-стоп),
 * TTS-озвучка ответов (event `tts_audio`), mute, «Очистить чат» с подтверждением.
 * Инструменты секретаря — только Todo и Заметки (на стороне ядра).
 */
export default function SecretaryPanel({ backend }: { backend: Backend }) {
  const [msgs, setMsgs] = useState<SecretaryMessage[]>([]);
  const [stream, setStream] = useState("");
  const [running, setRunning] = useState(false);
  const [text, setText] = useState("");
  const [cfg, setCfg] = useState<AppCfg | null>(null);
  const [recording, setRecording] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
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
      if (e?.type === "delta") setStream((s) => s + (e.text ?? ""));
      if (e?.type === "done") {
        setRunning(false);
        setStream("");
        reload();
        if (e.error) setErr(e.error);
      }
    });
    const offTts = backend.onNamed("tts_audio", (e: any) => {
      if (e?.error) {
        setErr(`TTS: ${e.error}`);
        return;
      }
      if (e?.data) {
        try {
          const audio = new Audio(`data:audio/wav;base64,${e.data}`);
          void audio.play().catch(() => {});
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

  async function send() {
    const t = text.trim();
    if (!t || running) return;
    setText("");
    setErr(null);
    setRunning(true);
    setStream("");
    setMsgs((m) => [...m, { id: Date.now(), role: "user", content: t, created_at: new Date().toISOString() }]);
    scrollBottom();
    try {
      await backend.secretarySend(t);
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
  const recordingRef = useRef(false);

  async function stopMic() {
    recordingRef.current = false;
    setRecording(false);
    try {
      const rec = await backend.micStop();
      const tr = await backend.sttTranscribe(rec.wav_b64);
      setText((s) => (s ? s + " " : "") + tr.text);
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

  return (
    <section className="main sec-panel">
      <header className="head">
        <h1>Агент-секретарь</h1>
        <div className="right">
          <button
            className={`pill ${cfg?.tts_muted ? "" : "on"}`}
            title={cfg?.tts_muted ? "TTS выключен" : "TTS включён (озвучивает ответы)"}
            onClick={async () => {
              const next = !(cfg?.tts_muted ?? false);
              await backend.ttsSetMuted(next);
              setCfg((c) => (c ? { ...c, tts_muted: next } : c));
            }}
          >
            {cfg?.tts_muted ? "🔇 TTS" : "🔊 TTS"}
          </button>
          <button className="pill" onClick={() => setConfirmClear(true)}>Очистить чат</button>
        </div>
      </header>
      {err && <div className="warn-note">⚠ {err}</div>}
      <div className="sec-log" ref={scroller}>
        {msgs.length === 0 && !stream && (
          <div className="notes-empty">Единый чат без сессий: попроси завести задачу, заметку или запустить что-нибудь.</div>
        )}
        {msgs.map((m) => (
          <div key={m.id} className={`sec-msg ${m.role}`}>
            <div className="sec-role">{m.role === "user" ? "ты" : "секретарь"}</div>
            <div className="sec-body">{m.content}</div>
          </div>
        ))}
        {stream && (
          <div className="sec-msg assistant">
            <div className="sec-role">секретарь</div>
            <div className="sec-body">{stream}<span className="sec-cursor">▌</span></div>
          </div>
        )}
      </div>
      <footer className="composer">
        <div className="pill-box">
          <textarea
            className="sec-input"
            value={text}
            placeholder="секретарю: «создай задачу … и запусти в проекте …» (Enter — отправить)"
            rows={1}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void send();
              }
            }}
          />
          <button
            className={`pill mic ${recording ? "on rec" : ""}`}
            title={recording ? "остановить запись" : "говорить (VAD-остановка по тишине)"}
            onClick={() => void toggleMic()}
          >
            {recording ? "⏹" : "🎙"}
          </button>
          <button className="pill on" disabled={running || !text.trim()} onClick={() => void send()}>
            {running ? "…" : "➤"}
          </button>
        </div>
      </footer>

      {confirmClear && (
        <div className="dlg-back" onClick={() => setConfirmClear(false)}>
          <div className="dlg" onClick={(e) => e.stopPropagation()}>
            <h2>Очистить чат секретаря?</h2>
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
