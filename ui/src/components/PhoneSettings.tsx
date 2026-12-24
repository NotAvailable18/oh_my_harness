import { useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { PhoneDevice, PhoneOffer, PhoneStatus } from "../types";

interface Props {
  backend: Backend;
}

function fmtMs(ms: number): string {
  return ms ? new Date(ms).toLocaleString("ru-RU") : "—";
}

/** Вкладка «Телефон» в настройках десктопа: статус моста, сопряжение по коду/QR,
 *  список устройств и перевыпуск сертификата. Зеркало admin-страницы /pair,
 *  но живёт внутри настроек — отдельного окна сопряжения больше нет. */
export default function PhoneSettings({ backend }: Props) {
  const [status, setStatus] = useState<PhoneStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [offer, setOffer] = useState<PhoneOffer | null>(null);
  const [addr, setAddr] = useState(0);
  const [devices, setDevices] = useState<PhoneDevice[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function refresh() {
    try {
      const [st, list] = await Promise.all([backend.phoneStatus(), backend.phoneDevices()]);
      setStatus(st);
      setStatusError(null);
      setDevices(list);
    } catch (e) {
      setStatus(null);
      setStatusError(String(e));
    }
  }

  useEffect(() => {
    refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function newOffer() {
    setBusy(true);
    setMessage(null);
    try {
      const o = await backend.phoneOffer();
      setOffer(o);
      setAddr(0);
    } catch (e) {
      setMessage(`не удалось создать код: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  /** код не истечёт по времени: снятие только вручную или при закрытии настроек */
  async function revokeOffer() {
    setBusy(true);
    setMessage(null);
    try {
      await backend.phoneRevokeOffer();
      setOffer(null);
      setMessage("Код отозван.");
    } catch (e) {
      setMessage(`Ошибка отзыва кода: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  async function revoke(d: PhoneDevice) {
    if (!confirm(`Отозвать устройство «${d.name}»? Оно потеряет доступ, пока его не сопрягут заново.`)) return;
    setBusy(true);
    try {
      await backend.phoneRevoke(d.id);
      setMessage("Устройство отозвано.");
      await refresh();
    } catch (e) {
      setMessage(`Ошибка отзыва: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  async function regenerate() {
    if (!confirm("Перевыпустить сертификат? Все устройства будут отозваны, телефоны придётся сопрячь заново.")) return;
    setBusy(true);
    setMessage(null);
    try {
      const fp = await backend.phoneRegenerateCert();
      setOffer(null);
      setMessage(`Сертификат перевыпущен. Новый отпечаток: ${fp}`);
      await refresh();
    } catch (e) {
      setMessage(`Ошибка перевыпуска: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <div className="field field-stack">
        <label>Мобильный мост</label>
        {statusError ? (
          <p className="hint-inline">Мост недоступен: {statusError}</p>
        ) : status ? (
          <p className="hint-inline">
            {status.running ? "запущен" : "остановлен"} · порт {status.lan_port} · устройств: {status.devices}
            {status.addresses.length > 0 && <> · {status.addresses.join(", ")}</>}
          </p>
        ) : (
          <p className="hint-inline">статус загружается…</p>
        )}
        {status && (
          <p className="set-sub">
            Отпечаток сертификата: <code>{status.fingerprint}</code> — телефон сверяет его при сопряжении.
          </p>
        )}
      </div>

      <div className="field field-stack">
        <label>Сопряжение телефона</label>
        <p className="hint-inline">
          Отсканируйте QR-код в приложении Moh или введите код вручную. Код действует, пока телефон по нему не
          подключится, пока ты не закроешь настройки или не нажмёшь «Отозвать код»; пять неверных попыток
          сжигают код.
        </p>
        <div className="phone-offer-actions">
          <button className="btn" disabled={busy} onClick={newOffer}>
            {offer ? "Новый код" : "Показать код"}
          </button>
          {offer && (
            <button className="btn" disabled={busy} onClick={revokeOffer}>
              Отозвать код
            </button>
          )}
        </div>
        {offer && (
          <div className="phone-offer">
            <div
              className="phone-qr"
              // SVG рисует сам ПК из своих данных, поэтому вставка как HTML безопасна
              dangerouslySetInnerHTML={{ __html: offer.qr_svg[addr] ?? "" }}
            />
            <div className="phone-offer-side">
              <p>
                Код: <span className="phone-code">{offer.code}</span>
              </p>
              <p className="hint-inline">Код действует до подключения, отзыва или закрытия настроек.</p>
              {offer.addresses.length > 1 && (
                <p>
                  Адрес ПК:{" "}
                  <select value={addr} onChange={(e) => setAddr(Number(e.target.value))}>
                    {offer.addresses.map((a, i) => (
                      <option key={a} value={i}>
                        {a}
                      </option>
                    ))}
                  </select>
                </p>
              )}
              <p className="set-sub">
                Ссылка для QR: <code>{offer.qr[addr] ?? ""}</code>
              </p>
            </div>
          </div>
        )}
      </div>

      <div className="field field-stack">
        <label>Подключённые устройства</label>
        {devices.length === 0 ? (
          <p className="hint-inline">Устройств пока нет.</p>
        ) : (
          <table className="phone-devices">
            <thead>
              <tr>
                <th>Имя</th>
                <th>Сопряжено</th>
                <th>Был в сети</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {devices.map((d) => (
                <tr key={d.id}>
                  <td>{d.name}</td>
                  <td>{fmtMs(d.created_at)}</td>
                  <td>{fmtMs(d.last_seen_at)}</td>
                  <td>
                    <button className="btn" disabled={busy} onClick={() => revoke(d)}>
                      Отозвать
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="field field-stack">
        <label>Сертификат</label>
        <p className="hint-inline">
          Перевыпуск создаёт новый сертификат и отзывает все устройства. Телефоны придётся сопрячь заново.
        </p>
        <button className="btn" disabled={busy} onClick={regenerate}>
          Перевыпустить сертификат
        </button>
      </div>

      {message && <p className="hint-inline">{message}</p>}
    </>
  );
}
