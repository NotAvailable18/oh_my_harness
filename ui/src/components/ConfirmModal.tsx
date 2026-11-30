import { useState } from "react";

interface Props {
  title: string;
  /** что произойдёт — коротко и честно */
  body: string;
  confirmLabel: string;
  busyLabel?: string;
  /** красный акцент для разрушающих действий */
  danger?: boolean;
  onConfirm: () => Promise<void> | void;
  onClose: () => void;
}

/** Своё окно подтверждения: браузерные confirm/alert в WebView2 unreliable. */
export default function ConfirmModal(p: Props) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function go() {
    setBusy(true);
    try {
      await p.onConfirm();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="backdrop" onClick={p.onClose}>
      <div className={`modal confirm${p.danger ? " danger" : ""}`} onClick={(e) => e.stopPropagation()}>
        <div className="set-head">
          <h2>{p.title}</h2>
          <button className="x" title="Закрыть" onClick={p.onClose}>
            ✕
          </button>
        </div>
        <p className="confirm-body">{p.body}</p>
        {error && <div className="warn-note">⚠ {error}</div>}
        <div className="set-actions">
          <button className={`btn primary${p.danger ? " red" : ""}`} disabled={busy} onClick={go}>
            {busy ? (p.busyLabel ?? "…") : p.confirmLabel}
          </button>
          <button className="btn" onClick={p.onClose}>
            Отмена
          </button>
        </div>
      </div>
    </div>
  );
}
