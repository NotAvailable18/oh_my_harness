import { useCallback, useEffect, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { AuditEvent } from "../types";

interface Props {
  backend: Backend;
  /** открытый проект/сессия: нужен для фильтра «только текущая сессия» */
  scope?: { workspaceId: string | null; sessionId: string | null };
}

/** типы событий журнала решений (этап 7 `GPT_Audit/11_security_foundation.md`) */
const EVENT_TYPES = [
  "policy_decision",
  "approval_request",
  "approval_result",
  "secret_substitution",
  "exec_start",
  "exec_end",
  "file_write",
  "mcp_server_added",
  "config_changed",
];

function fmtTs(ts: number): string {
  return ts ? new Date(ts).toLocaleString("ru-RU") : "—";
}

/** «Журнал решений» (этап 7): события audit.jsonl — решения policy-движка,
 *  подтверждения, замены секретов, исполнения exec и записи файлов.
 *  Фильтры: по типу события и по текущей сессии. */
export default function AuditLog({ backend, scope }: Props) {
  const [events, setEvents] = useState<AuditEvent[]>([]);
  const [eventFilter, setEventFilter] = useState("");
  const [sessionOnly, setSessionOnly] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const wsId = scope?.workspaceId ?? null;
  const sid = scope?.sessionId ?? null;
  const canScope = Boolean(wsId && sid);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const list = await backend.auditEvents(
        sessionOnly && canScope ? wsId : null,
        sessionOnly && canScope ? sid : null,
        eventFilter || null,
      );
      setEvents(list);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [backend, eventFilter, sessionOnly, canScope, wsId, sid]);

  // загрузка и перезагрузка при смене фильтров
  useEffect(() => {
    refresh();
  }, [refresh]);

  return (
    <>
      <div className="field field-stack">
        <label>Журнал решений</label>
        <p className="hint-inline">
          Каждое решение policy-движка, подтверждение, замена секрета и исполнение инструментов пишутся
          в audit.jsonl. Здесь — последние события, свежие первыми.
        </p>
      </div>

      <div className="field field-stack">
        <label>Фильтры</label>
        <div className="audit-filters">
          <select
            value={eventFilter}
            onChange={(e) => setEventFilter(e.target.value)}
            aria-label="Тип события"
          >
            <option value="">Все события</option>
            {EVENT_TYPES.map((t) => (
              <option key={t} value={t}>
                {t}
              </option>
            ))}
          </select>
          <label className="audit-session-toggle">
            <input
              type="checkbox"
              checked={sessionOnly}
              disabled={!canScope}
              onChange={(e) => setSessionOnly(e.target.checked)}
            />
            только текущая сессия
          </label>
          <button className="btn" disabled={loading} onClick={() => refresh()}>
            {loading ? "Обновление…" : "Обновить"}
          </button>
        </div>
        {!canScope && (
          <p className="set-sub">Фильтр по сессии доступен, когда открыт проект и сессия.</p>
        )}
        {error && <p className="hint-inline">Журнал недоступен: {error}</p>}
      </div>

      <div className="field field-stack">
        <label>События ({events.length})</label>
        {events.length === 0 ? (
          <p className="hint-inline">Событий нет.</p>
        ) : (
          <div className="audit-table-wrap">
            <table className="audit-table">
              <thead>
                <tr>
                  <th>Время</th>
                  <th>Событие</th>
                  <th>Кто</th>
                  <th>Действие</th>
                  <th>Цель</th>
                  <th>Итог</th>
                </tr>
              </thead>
              <tbody>
                {events.map((ev, i) => (
                  <tr key={`${ev.ts}-${i}`}>
                    <td className="audit-ts">{fmtTs(ev.ts)}</td>
                    <td>
                      <code>{ev.event}</code>
                    </td>
                    <td>{ev.actor}</td>
                    <td>{ev.action}</td>
                    <td className="audit-target">{ev.target ?? "—"}</td>
                    <td>
                      {ev.result ?? ""}
                      {ev.ms !== undefined ? ` (${ev.ms} мс)` : ""}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </>
  );
}