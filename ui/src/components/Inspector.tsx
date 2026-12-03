import { useEffect, useState } from "react";
import type { Block, BrowserShot, BrowserTab, FileEntry, FileText, GuiSettings, Profile, SessionMeta, TurnStats, Workspace } from "../types";
import { answerRate, fmtBytes, fmtMs, fmtRate, group } from "../lib/format";
import { activeModel } from "../lib/attachments";
import { contextBudget, contextSource } from "../lib/context";
import { highlight, tooBig } from "../lib/highlight";

interface Props {
  stats: TurnStats | null;
  running: boolean;
  liveRate: number;
  blocks: Block[];
  settings: GuiSettings | null;
  workspace: Workspace | null;
  session: SessionMeta | null;
  profiles: Profile[];
  /** панель свёрнута → ширина уезжает в 0 с анимацией */
  open: boolean;
  /** файлы проекта для обзора */
  files?: FileEntry[] | null;
  /** чтение текстового файла проекта (для подсветки) */
  readFileText?: ((rel: string) => Promise<FileText | null>) | null;
  /** картинка проекта как data: URL */
  readFileImage?: ((rel: string) => Promise<string | null>) | null;
  /** браузер через CDP: вкладки, открытие url, снимок окна */
  browserTabs?: (() => Promise<BrowserTab[]>) | null;
  browserOpen?: ((url: string) => Promise<BrowserTab | null>) | null;
  browserShot?: (() => Promise<BrowserShot | null>) | null;
}

type Tab = "session" | "metrics" | "tools" | "files" | "browser";

export default function Inspector(p: Props) {
  const [picked, setTab] = useState<Tab>("session");
  const [openFile, setOpenFile] = useState<string | null>(null);
  const [fileText, setFileText] = useState<string | null>(null);
  const [fileImage, setFileImage] = useState<string | null>(null);
  const [fileTruncated, setFileTruncated] = useState(false);
  const [btabs, setBtabs] = useState<BrowserTab[]>([]);
  const [bshot, setBshot] = useState<BrowserShot | null>(null);
  const [burl, setBurl] = useState("");
  const [bbusy, setBbusy] = useState(false);

  useEffect(() => {
    if (picked !== "browser" || !p.browserTabs) return;
    void p.browserTabs().then((t) => setBtabs(t)).catch(() => setBtabs([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picked, p.browserTabs]);
  // в новом диалоге метрик нет: вкладка появится, когда придут данные.
  // Это касается только «Метрик»: «Инструменты» должны открываться и без статистики,
  // иначе выбор вкладки молча возвращается к «Сессии».
  const hasMetrics = Boolean(p.stats) || p.running;
  const tab = picked === "metrics" && !hasMetrics ? "session" : picked;
  const s = p.stats;
  const total = s ? Math.max(s.reasoning_ms + s.answer_ms + s.tools_ms, 1) : 1;
  const provider = p.settings?.providers.find((x) => x.id === p.settings?.active_provider);

  const [bnote, setBnote] = useState<string | null>(null);

  async function openBrowserTab() {
    if (!p.browserOpen || !burl.trim()) return;
    setBbusy(true);
    setBnote(null);
    try {
      const t = await p.browserOpen(burl.trim());
      if (t) setBtabs((x) => [...x, t]);
    } catch (e) {
      setBnote(`CDP не ответил: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  async function browserScreenshot() {
    if (!p.browserShot) return;
    setBbusy(true);
    setBnote(null);
    try {
      const s = await p.browserShot();
      setBshot(s);
      if (!s) setBnote("окно браузера не найдено");
    } catch (e) {
      setBnote(`снимок не получился: ${(e as Error).message}`);
    } finally {
      setBbusy(false);
    }
  }

  async function showFile(f: FileEntry) {
    setOpenFile(f.rel);
    setFileText(null);
    setFileImage(null);
    setFileTruncated(false);
    if (f.kind === "image") {
      const url = await p.readFileImage?.(f.rel).catch(() => null);
      setFileImage(url ?? null);
      return;
    }
    const t = await p.readFileText?.(f.rel).catch(() => null);
    if (!t) {
      setFileText("файл не читается (нет чтения или он не текстовый)");
      return;
    }
    setFileText(t.text);
    setFileTruncated(t.truncated);
  }

  return (
    <aside className={p.open ? "insp" : "insp closed"} aria-hidden={!p.open}>
      <div className="tabs">
        <button className={`pill ${tab === "session" ? "on" : ""}`} onClick={() => setTab("session")}>
          Сессия
        </button>
        {hasMetrics && (
          <button className={`pill ${tab === "metrics" ? "on" : ""}`} onClick={() => setTab("metrics")}>
            Метрики
          </button>
        )}
        <button className={`pill ${tab === "tools" ? "on" : ""}`} onClick={() => setTab("tools")}>
          Инструменты
        </button>
        <button className={`pill ${tab === "files" ? "on" : ""}`} onClick={() => setTab("files")}>
          Файлы
        </button>
        <button className={`pill ${tab === "browser" ? "on" : ""}`} onClick={() => setTab("browser")}>
          Браузер
        </button>
      </div>

      <div className="body">
        {tab === "session" && (
          <>
            <div className="sec">
              <h3>Контекст</h3>
              <dl className="kv">
                <dt>Бюджет</dt>
                <dd>
                  {p.settings
                    ? `${group(contextBudget(activeModel(p.settings), p.settings.context_budget_tokens))} ток. · ${
                        contextSource(activeModel(p.settings)) === "model" ? "окно модели" : "настройка"
                      }`
                    : "—"}
                </dd>
                <dt>Сообщений</dt>
                <dd>{p.session ? p.session.messages : 0}</dd>
                <dt>Оценка окна</dt>
                <dd>{p.session ? `≈${group(p.session.est_tokens)} ток.` : "—"}</dd>
              </dl>
            </div>
            <div className="sec">
              <h3>Агент</h3>
              <dl className="kv">
                <dt>Провайдер</dt>
                <dd>{provider?.name ?? "—"}</dd>
                <dt>Модель</dt>
                <dd>{p.settings?.selected_model ?? provider?.selected_model ?? "—"}</dd>
                <dt>Профиль</dt>
                <dd>
                  {(() => {
                    const f = p.profiles.find((x) => x.id === (p.session?.profile ?? p.settings?.profile_id));
                    return f ? (
                      <>
                        {f.name}
                        <i className="hint-inline">{f.tools.length ? f.tools.join(" · ") : "все инструменты"}</i>
                      </>
                    ) : (
                      "—"
                    );
                  })()}
                </dd>
                <dt>Размышления</dt>
                <dd>
                  {(() => {
                    const m = activeModel(p.settings);
                    if (!m || m.reasoning_enabled === false) return "нет у модели";
                    const sel = m.reasoning_selected ?? null;
                    if (sel === "off") return "выключены";
                    if (sel) {
                      const api = (m.reasoning_levels ?? []).find((l) => l.level === sel)?.api_value;
                      return `${sel}${api ? ` → ${api}` : ""}`;
                    }
                    const g = p.settings?.reasoning_mode ?? null;
                    return g ? `общая: ${g}` : "авто";
                  })()}
                </dd>
                <dt>Раунды</dt>
                <dd>до {p.settings?.max_tool_rounds ?? 12}</dd>
                <dt>Поток</dt>
                <dd>{p.settings?.fake ? "fake (без сети)" : "live SSE"}</dd>
              </dl>
            </div>
            <div className="sec">
              <h3>Окружение</h3>
              <dl className="kv">
                <dt>Проект</dt>
                <dd>{p.workspace?.path ?? "—"}</dd>
                <dt>Сессия</dt>
                <dd>{p.session?.path ?? "—"}</dd>
                <dt>Обновлена</dt>
                <dd>{p.session ? new Date(p.session.updated_at).toLocaleString("ru-RU") : "—"}</dd>
              </dl>
            </div>
          </>
        )}

        {tab === "metrics" && (
          <>
            <div className="sec">
              <div className="speed">
                <span className="big">{fmtRate(p.running ? p.liveRate : s ? answerRate(s) : 0)}</span>
                <span className="cap">{p.running ? "в реальном времени" : "средняя скорость ответа"}</span>
              </div>
              <div className="bars" style={{ marginTop: 10 }}>
                <div className="brow">
                  <span>размышление</span>
                  <div className="bar">
                    <i style={{ width: `${Math.round(((s?.reasoning_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.reasoning_ms) : "—"}</span>
                </div>
                <div className="brow">
                  <span>ответ</span>
                  <div className="bar bar-a">
                    <i className="a" style={{ width: `${Math.round(((s?.answer_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.answer_ms) : "—"}</span>
                </div>
                <div className="brow">
                  <span>тулы</span>
                  <div className="bar">
                    <i style={{ width: `${Math.round(((s?.tools_ms ?? 0) / total) * 100)}%` }} />
                  </div>
                  <span>{s ? fmtMs(s.tools_ms) : "—"}</span>
                </div>
              </div>
            </div>
            <div className="sec">
              <h3>Ход</h3>
              <div className="mini">
                <div>
                  <span className="k">всего</span>
                  <b>{s ? fmtMs(s.total_ms) : "—"}</b>
                </div>
                <div>
                  <span className="k">первый символ</span>
                  <b>{s ? fmtMs(s.ttft_ms) : "—"}</b>
                </div>
                <div>
                  <span className="k">токены в</span>
                  <b>{s ? group(s.prompt_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">токены из</span>
                  <b>{s ? group(s.completion_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">размышление, ток.</span>
                  <b>{s ? group(s.reasoning_tokens) : "—"}</b>
                </div>
                <div>
                  <span className="k">тулов</span>
                  <b>{s ? `${s.tool_calls}${s.tool_errors ? ` · ${s.tool_errors} ошиб.` : ""}` : "—"}</b>
                </div>
              </div>
            </div>
            <div className="sec">
              <h3>Скорость провайдера</h3>
              <div className="mini">
                <div>
                  <span className="k">генерация</span>
                  <b>{s ? fmtRate(s.provider_tok_per_sec) : "—"}</b>
                </div>
                <div>
                  <span className="k">промпт</span>
                  <b>{s ? fmtRate(s.provider_prompt_tok_per_sec) : "—"}</b>
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "tools" && (
          <div className="sec">
            <h3>Вызовы</h3>
            {p.blocks.filter((b) => b.kind === "tool").length === 0 && (
              <div className="empty">в этой сессии вызовов ещё не было</div>
            )}
            <dl className="kv">
              {p.blocks
                .filter((b) => b.kind === "tool")
                .map((b, i) => {
                  const done = Boolean(b.meta?.done);
                  const ok = b.meta?.ok as boolean | undefined;
                  return (
                    <div key={i} style={{ display: "contents" }}>
                      <dt>{done ? (ok ? "✓" : "✗") : "…"}</dt>
                      <dd>
                        {(b.meta?.name as string) ?? "tool"} ·{" "}
                        {done ? fmtMs((b.meta?.ms as number) ?? 0) : "выполняется"} ·{" "}
                        {done ? fmtBytes(((b.meta?.output as string) ?? "").length) : "—"}
                      </dd>
                    </div>
                  );
                })}
            </dl>
          </div>
        )}
        {tab === "files" && (
          <div className="sec">
            <h3>Обзор файлов</h3>
            <div className="mini">
              <div>
                <span className="k">файлов</span>
                <b>{p.files?.length ?? 0}</b>
              </div>
              <div>
                <span className="k">текстовых</span>
                <b>{(p.files ?? []).filter((f) => f.kind === "text").length}</b>
              </div>
              <div>
                <span className="k">картинок</span>
                <b>{(p.files ?? []).filter((f) => f.kind === "image").length}</b>
              </div>
            </div>
            <div className="filelist">
              {(p.files ?? []).length === 0 && <div className="empty">файлов нет — выбери проект</div>}
              {(p.files ?? []).map((f) => (
                <button
                  key={f.rel}
                  className={`frow ${openFile === f.rel ? "on" : ""}`}
                  onClick={() => void showFile(f)}
                  title={`${f.rel} · ${fmtBytes(f.size)} · ${f.kind}`}
                >
                  <span>{f.kind === "image" ? "🖼" : f.kind === "text" ? "📄" : "·"}</span>
                  <b>{f.rel}</b>
                  <em>{fmtBytes(f.size)}</em>
                </button>
              ))}
            </div>
            {openFile && (
              <div className="fileview">
                <h3>
                  {openFile}
                  {fileTruncated ? " · показано начало" : ""}
                </h3>
                {fileImage && <img className="thumb" src={fileImage} alt={openFile} />}
                {fileText !== null && !tooBig(fileText) && (
                  <pre className="code" dangerouslySetInnerHTML={{ __html: highlight(fileText) }} />
                )}
                {fileText !== null && tooBig(fileText) && (
                  <pre className="code">{fileText.slice(0, 4000)}</pre>
                )}
              </div>
            )}
          </div>
        )}
        {tab === "browser" && (
          <div className="sec">
            <h3>Браузер (CDP, порт 9222)</h3>
            <div className="browserrow">
              <input
                type="text"
                value={burl}
                placeholder="https://…"
                onChange={(e) => setBurl(e.target.value)}
              />
              <button className="btn" disabled={bbusy || !burl.trim() || !p.browserOpen} onClick={() => void openBrowserTab()}>
                открыть
              </button>
              <button className="btn" disabled={bbusy || !p.browserShot} onClick={() => void browserScreenshot()}>
                снимок
              </button>
            </div>
            {bnote && <div className="warn-note">⚠ {bnote}</div>}
            {bbusy && <div className="empty">ждёт ответ CDP…</div>}
            <div className="filelist">
              {btabs.length === 0 && (
                <div className="empty">
                  вкладок нет: браузер нужно запустить с --remote-debugging-port=9222
                </div>
              )}
              {btabs.map((t) => (
                <div key={t.id} className="frow" title={`${t.url} · id ${t.id}`}>
                  <span>{t.ty === "page" ? "▸" : "·"}</span>
                  <b>{t.title}</b>
                  <em>{t.url}</em>
                </div>
              ))}
            </div>
            {bshot && <img className="thumb" src={bshot.data} alt={bshot.rel} />}
            <p className="hint-inline">
              Клик по кнопкам и ввод в поля через CDP в этой сборке не работают: нужен WebSocket-канал,
              который мы не можем добавить офлайн. Доступны вкладки, открытие url и снимок окна.
            </p>
          </div>
        )}
      </div>
    </aside>
  );
}
