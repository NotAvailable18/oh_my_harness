import { useEffect, useRef, useState } from "react";
import type { GuiSettings, ProjectInfo, Workspace } from "../types";
import ModelPicker from "./ModelPicker";

interface Props {
  workspace: Workspace | null;
  settings: GuiSettings | null;
  /** null, пока ядро не ответило */
  info: ProjectInfo | null;
  loading: boolean;
  /** ход сборки документации идёт */
  building: boolean;
  error: string | null;
  /** превью скриншотов проекта (temp/*.png) */
  readImage: ((rel: string) => Promise<string | null>) | null;
  onStartChat: () => void;
  /** модель для сборки выбирается здесь, а не «активная в чате» */
  onBuild: (providerId: string | null, modelId: string | null) => void;
  onRefresh: () => void;
}

/** Панель проекта: открыт проект, чат ещё не выбран. */
export default function ProjectPanel(p: Props) {
  const [shots, setShots] = useState<{ rel: string; url: string }[]>([]);
  const [picked, setPicked] = useState<{ providerId: string; modelId: string } | null>(null);

  // rels/readImage меняются каждый рендер — deps строка + ref, иначе эффект зациклится
  const relKey = (p.info?.screenshots ?? []).join("|");
  const readRef = useRef(p.readImage);
  readRef.current = p.readImage;
  useEffect(() => {
    let dead = false;
    const rels = relKey ? relKey.split("|") : [];
    const read = readRef.current;
    if (!read || rels.length === 0) {
      setShots((cur) => (cur.length ? [] : cur));
      return;
    }
    Promise.all(
      rels.map(async (rel) => {
        const url = await read(rel).catch(() => null);
        return url ? { rel, url } : null;
      })
    ).then((list) => {
      if (!dead) setShots((cur) => (list.filter(Boolean).length === cur.length ? cur : (list.filter(Boolean) as { rel: string; url: string }[])));
    });
    return () => {
      dead = true;
    };
  }, [relKey]);

  const info = p.info;
  return (
    <div className="proj">
      <div className="proj-head">
        <div>
          <h2>{p.workspace?.name ?? "проект"}</h2>
          <code className="proj-path">{info?.path ?? p.workspace?.path ?? "—"}</code>
        </div>
        <div className="proj-head-r">
          {info?.stack.length ? (
            <div className="proj-stack">
              {info.stack.map((s) => (
                <span key={s} className="chip">
                  {s}
                </span>
              ))}
            </div>
          ) : (
            <span className="proj-none">стек не определён</span>
          )}
          <button className="btn" onClick={p.onRefresh} disabled={p.loading} title="перечитать проект с диска">
            {p.loading ? "читаю…" : "обновить"}
          </button>
        </div>
      </div>

      {p.error && <div className="warn-note">⚠ {p.error}</div>}

      <div className="proj-grid">
        <section className="pcard">
          <h3>О проекте</h3>
          {info?.readme ? (
            <pre className="proj-md">{info.readme}</pre>
          ) : (
            <p className="proj-none">
              README не найден — «собрать информацию» напишет его обзор в `Project_Docs/`.
            </p>
          )}
        </section>

        <section className="pcard">
          <h3>Как запускать</h3>
          {info?.run.length ? (
            <ul className="proj-run">
              {info.run.map((r) => (
                <li key={r}>
                  <code>{r}</code>
                </li>
              ))}
            </ul>
          ) : (
            <p className="proj-none">команды запуска не найдены</p>
          )}
        </section>

        <section className="pcard wide">
          <h3>Карта проекта</h3>
          {info?.tree.length ? (
            <ul className="proj-tree">
              {info.tree.map((t) => (
                <li key={t.path} className={t.kind}>
                  {t.kind === "dir" ? "▸" : "·"} {t.path}
                </li>
              ))}
            </ul>
          ) : (
            <p className="proj-none">папка пуста</p>
          )}
        </section>

        {shots.length > 0 && (
          <section className="pcard">
            <h3>Скриншоты</h3>
            <div className="proj-shots">
              {shots.map((s) => (
                <img key={s.rel} src={s.url} alt={s.rel} />
              ))}
            </div>
          </section>
        )}

        <section className="pcard">
          <h3>Project_Docs</h3>
          {info?.docs.length ? (
            <div className="proj-docs">
              {info.docs.map((d) => (
                <details key={d.name}>
                  <summary>{d.name}</summary>
                  <pre>{d.preview}</pre>
                </details>
              ))}
            </div>
          ) : (
            <p className="proj-none">
              папки `Project_Docs/` нет — агент соберёт обзор, стек, карту и запуск туда.
            </p>
          )}
        </section>
      </div>

      <div className="proj-actions">
        <span className="lbl">модель для сборки:</span>
        <ModelPicker settings={p.settings} onPick={(providerId, modelId) => setPicked({ providerId, modelId })} />
        <button
          className="btn primary"
          onClick={() => p.onBuild(picked?.providerId ?? null, picked?.modelId ?? null)}
          disabled={p.building}
          title="агент изучит проект и запишет Project_Docs/ — прогресс в чате"
        >
          {p.building ? "собираю…" : "собрать информацию о проекте"}
        </button>
        <button className="btn" onClick={p.onStartChat}>
          начать чат
        </button>
      </div>
    </div>
  );
}
