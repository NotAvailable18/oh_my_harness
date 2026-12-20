import { FormEvent, useState } from "react";
import { pairWithCode } from "../lib/api";
import { Field } from "./Sheet";

/** Экран сопряжения: 6-значный код с ПК становится device-токеном. Показывается, пока токена нет. */
export default function PairScreen({ onPaired }: { onPaired: () => void }) {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (busy || code.length !== 6) return;
    setBusy(true);
    setError(null);
    try {
      await pairWithCode(code, deviceName());
      onPaired(); // экран после этого размонтируется, busy не сбрасываем
    } catch (err) {
      setError(String((err as Error).message ?? err));
      setBusy(false);
    }
  };

  return (
    <div className="app">
      <main className="app-main">
        <div className="tab-page">
          <header className="page-head">
            <div className="head-title">Сопряжение с Moh</div>
          </header>

          {error && (
            <div className="error-banner" role="alert">
              {error}
            </div>
          )}

          <div className="list scroll">
            <form className="form settings-block" onSubmit={submit}>
              <Field label="Код с ПК (6 цифр)">
                <input
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  placeholder="000000"
                  value={code}
                  onChange={(e) => setCode(e.target.value.replace(/\D/g, "").slice(0, 6))}
                  autoFocus
                  style={{ textAlign: "center", fontSize: 24, letterSpacing: "0.4em" }}
                />
              </Field>
              <div className="sheet-actions">
                <button className="btn" type="submit" disabled={busy || code.length !== 6}>
                  Подключить
                </button>
              </div>
              <div className="hint">
                На ПК откройте трей → «Подключить телефон…» или страницу /pair и введите код.
              </div>
              <div className="hint">
                При первом открытии браузер предупредит о самоподписанном сертификате. Примите его один раз.
              </div>
            </form>
          </div>
        </div>
      </main>
    </div>
  );
}

/** Имя устройства в списке на ПК: только платформа, без персональных данных. */
function deviceName(): string {
  const ua = navigator.userAgent;
  if (/iPhone|iPad|iPod/.test(ua)) return "Телефон iOS";
  if (/Android/.test(ua)) return "Телефон Android";
  return "Браузер";
}
