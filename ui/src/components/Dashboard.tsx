import { useState } from "react";
import type { GuiSettings, SessionMeta, Task, Workspace } from "../types";
import type { Backend } from "../lib/bridge";
import brandUrl from "../assets/brand.png";

interface Props {
  workspaces: Workspace[];
  tasks: Task[];
  sessions: SessionMeta[];
  settings: GuiSettings | null;
  backend: Backend | null;
  onNewProject: () => void;
  onOpenSettings: () => void;
  onOpenGlobal: (v: "todo" | "notes" | "secretary" | null) => void;
  onOpenWorkspace: (id: string) => void;
  onOpenSession: (id: string) => void;
}

/** Главный экран из мокапа UI_Plan: hero-баннер, быстрые действия,
 *  активные процессы, модели и последние события — всё на живых данных. */
export default function Dashboard(p: Props) {
  const [checkMsg, setCheckMsg] = useState<string | null>(null);
  const doing = p.tasks.filter((t) => t.status === "doing");
  const todo = p.tasks.filter((t) => t.status === "todo");
  // если в настройках Moh провайдер не выбран, источником истины служит harness.json:
  // единственный прокси и его модель считаем активными, иначе карточка вечно «не выбрана»
  const hasActiveCfg = Boolean(p.settings?.active_provider);
  const models = (p.settings?.providers ?? []).flatMap((pr) =>
    pr.models.slice(0, 2).map((m) => {
      // активная модель может жить и в провайдере (providers[].selected_model),
      // и в вершине настроек — сверяем с тем, что реально заполнено
      const sel = p.settings?.selected_model ?? pr.selected_model;
      return {
        key: `${pr.id}/${m.id}`,
        name: m.display || m.id,
        ctx: m.context,
        active: hasActiveCfg
          ? pr.id === p.settings?.active_provider && m.id === sel && !m.missing
          : !m.missing,
        missing: Boolean(m.missing),
      };
    }),
  );
  const events = [...p.sessions].sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 5);
  return (
    <div className="dash">
      {/* hero-баннер как в мокапе: «Привет! 👋» и статус систем */}
      <div className="dash-hero">
        <img className="hero-mark" src={brandUrl} alt="" />
        <div className="hero-txt">
          <h2>Привет! 👋</h2>
          <p>Ваш локальный ИИ-помощник готов к работе.</p>
          <span className="dash-ok">● Все системы в порядке</span>
        </div>
      </div>

      <div className="dash-grid">
        <section className="dash-card">
          <div className="dash-h">
            <span className="nico" aria-hidden="true">
              ⚡
            </span>
            Быстрые действия
            <span className="dash-more" aria-hidden="true">
              ···
            </span>
          </div>
          {/* быстрые действия = то, чего нет в сайдбаре: прошлый чат, синк скилов,
              живая проверка прокси и папка проекта — без дублей пунктов меню */}
          <div className="dash-quick">
            <button
              onClick={() => p.sessions[0] && p.onOpenSession(p.sessions[0].id)}
              disabled={!p.sessions.length}
              title="открыть последний чат"
            >
              <i aria-hidden="true">▶</i>
              Прошлый чат
            </button>
            <button
              onClick={async () => {
                if (!p.backend) return;
                try {
                  const r = await p.backend.skillsList(null);
                  setCheckMsg(`скилы синхронизированы: ${r.length}`);
                } catch (e) {
                  setCheckMsg(`скилы: ${String(e)}`);
                }
              }}
              title="пересканировать скилы глобальные и проектные"
            >
              <i aria-hidden="true">⟳</i>
              Синк скилов
            </button>
            <button
              onClick={async () => {
                if (!p.backend) return;
                const pid = p.settings?.active_provider || p.settings?.providers[0]?.id;
                if (!pid) {
                  setCheckMsg("провайдер не настроен");
                  return;
                }
                try {
                  const models = await p.backend.fetchModels(pid);
                  setCheckMsg(`прокси отвечает: ${models.length} ${models.length === 1 ? "модель" : "моделей"}`);
                } catch (e) {
                  setCheckMsg(`прокси: ${String(e)}`);
                }
              }}
              title="живой GET /v1/models у активного провайдера"
            >
              <i aria-hidden="true">🧪</i>
              Проверка прокси
            </button>
            <button
              onClick={async () => {
                const ws = p.workspaces[0];
                if (!ws || !p.backend) return;
                await p.backend.revealInExplorer(ws.path, ws.id);
              }}
              disabled={!p.workspaces.length}
              title="открыть папку первого проекта в проводнике"
            >
              <i aria-hidden="true">📁</i>
              Папка проекта
            </button>
          </div>
          {checkMsg && <div className="dash-check">{checkMsg}</div>}
        </section>

        <section className="dash-card">
          <div className="dash-h">
            <span className="nico" aria-hidden="true">
              📈
            </span>
            Активные процессы
            <span className="dash-count">
              {doing.length} / {doing.length + todo.length}
            </span>
          </div>
          {doing.length === 0 && <div className="dash-empty">Нет запущенных процессов</div>}
          {doing.map((t) => (
            <div className="dash-row" key={t.id}>
              <span className="dash-tile" aria-hidden="true">
                🧩
              </span>
              <span className="dash-body">
                <b>{t.title}</b>
                <span>
                  {t.task_type_name ?? "задача"} · {t.workspace_path ? "в проекте" : "глобально"}
                </span>
              </span>
              <span className="dash-pill">▶ идёт</span>
            </div>
          ))}
        </section>

        <section className="dash-card">
          <div className="dash-h">
            <span className="nico" aria-hidden="true">
              🧠
            </span>
            Модели
            <span className="dash-count">Всего: {models.length}</span>
          </div>
          {models.length === 0 && <div className="dash-empty">нет провайдеров — добавь в настройках</div>}
          {models.slice(0, 4).map((m) => (
            <div className="dash-row" key={m.key}>
              <span className="dash-tile" aria-hidden="true">
                🧠
              </span>
              <span className="dash-body">
                <b>{m.name}</b>
                <span>{m.ctx ? `${Math.round(m.ctx / 1000)}K контекст` : "контекст не указан"}</span>
              </span>
              {/* честные подписи: это список провайдеров, а не серверных процессов —
                  «остановлена» здесь неуместна: модель либо есть на прокси и выбрана,
                  либо есть, но не выбрана, либо прокси её не вернул */}
              <span className={`dash-pill ${m.active && !m.missing ? "" : "off"}`}>
                {m.missing ? "нет на прокси" : m.active ? "Активна" : "не выбрана"}
              </span>
            </div>
          ))}
        </section>

        <section className="dash-card">
          <div className="dash-h">
            <span className="nico" aria-hidden="true">
              🕒
            </span>
            Последние события
          </div>
          {events.length === 0 && <div className="dash-empty">пока тихо</div>}
          {events.map((s) => (
            <div className="dash-row" key={s.id}>
              <span className="dash-time">{s.updated_at.slice(11, 16)}</span>
              <span className="dash-dot" aria-hidden="true" />
              <span className="dash-body">
                <b>{s.title}</b>
                <span>{s.messages} сообщ.</span>
              </span>
            </div>
          ))}
        </section>
      </div>

      {/* лента проектов: клик — открыть проект */}
      <div className="dash-projs">
        {p.workspaces.map((w) => (
          <button key={w.id} className="dash-proj" onClick={() => p.onOpenWorkspace(w.id)}>
            <span className="dash-tile big" aria-hidden="true">
              {w.icon ?? "⧉"}
            </span>
            <span className="dash-body">
              <b>{w.name}</b>
              <span>{w.path}</span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
