import { useEffect, useMemo, useRef, useState } from "react";
import type { Backend } from "../lib/bridge";
import type { AppCfg, GuiSettings, ModelInfo, Provider, SttStatus, ToolEntry, TtsVoicesResp } from "../types";
import { group } from "../lib/format";
import { applyUiPrefs, DEFAULT_UI } from "../lib/ui";
import { orderedProviders, defaultModelId } from "./ModelPicker";
import PetSettings from "./PetSettings";
import PhoneSettings from "./PhoneSettings";
import AuditLog from "./AuditLog";

interface Props {
  settings: GuiSettings;
  backend: Backend;
  onClose: () => void;
  onSaved: (s: GuiSettings) => void;
  /** data/config.json: модель секретаря + TTS-подключение */
  appCfg: AppCfg | null;
  onAppCfgSaved: (cfg: AppCfg) => void;
  /** вкладка, которая откроется сразу (например, «Ассистент» из панели ассистента) */
  initialTab?: SettingsTab;
  /** открытый проект/сессия: журнал решений умеет фильтровать по текущей сессии */
  auditScope?: { workspaceId: string | null; sessionId: string | null };
}

export type SettingsTab = "providers" | "profiles" | "tokens" | "stt" | "secretary" | "subagents" | "tts" | "ui" | "mcp" | "web" | "genui" | "character" | "phone" | "audit";
type Tab = SettingsTab;

const TITLES: Record<Tab, string> = { providers: "Провайдеры", profiles: "Профили", tokens: "Агент", stt: "STT", secretary: "Ассистент", subagents: "Суб-агенты", tts: "TTS", ui: "Интерфейс", mcp: "MCP-серверы", web: "Поиск в сети", genui: "Карточки", character: "Персонаж", phone: "Телефон", audit: "Журнал решений" };
/* пресеты фона в индиго-гамме редизайна (мокап UI_Plan) */
const SWATCHES = ["#2a2a40", "#232336", "#31314a", "#262639", "#2e2e44"];

/** движки поиска: порядок в цепочке задаётся в секции, список фиксирован */
const WEB_ENGINES = ["duckduckgo", "bing", "mojeek", "searxng"];
const WEB_DEFAULT = {
  enabled: true,
  engines: [...WEB_ENGINES],
  searxng_url: "",
  timeout_s: 15,
  max_results: 5,
  fetch_max_chars: 20_000,
  blocked_domains: [],
  allow_private: false,
};

/** карточки GenUI: всё есть, всё отключается; действия агенту — по отдельному тумблеру */
const GENU_DEFAULT = {
  cards: true,
  charts: true,
  media: true,
  interactive: true,
  actions: false,
  mermaid: false,
  scene3d: false,
};

export default function Settings(p: Props) {
  const [draft, setDraft] = useState<GuiSettings>(() => ({
    ...structuredClone(p.settings),
    ui: { ...DEFAULT_UI, ...p.settings.ui },
    web: { ...WEB_DEFAULT, ...p.settings.web },
    genui: { ...GENU_DEFAULT, ...p.settings.genui },
  }));
  const [tab, setTab] = useState<Tab>(p.initialTab ?? "providers");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [sttStatus, setSttStatus] = useState<SttStatus | null>(null);
  const savedRef = useRef(p.settings);
  savedRef.current = p.settings;
  /** зеркало draft для синхронного чтения: patch + await persist в одном тике
      иначе persist сохранит замыкание рендера (старый draft) и потеряет правки,
      например только что загруженные модели */
  const draftRef = useRef(draft);

  // живой предпросмотр прозрачности/цвета; при закрытии без сохранения — откат
  useEffect(() => applyUiPrefs(draft.ui), [draft.ui]);
  useEffect(() => () => applyUiPrefs(savedRef.current.ui), []);

  function patch(mut: (s: GuiSettings) => void) {
    // клонируем из draftRef, а не из замыкания: несколько patch в одном тике
    // должны накопиться, а следующий persist обязан увидеть свежее значение
    const next = structuredClone(draftRef.current);
    mut(next);
    draftRef.current = next;
    setDraft(next);
  }

  async function persist() {
    const now = draftRef.current;
    await p.backend.saveSettings(now);
    p.onSaved(now);
    savedRef.current = now;
  }

  async function save() {
    setBusy(true);
    try {
      await persist();
      if (cfgDraft) {
        const saved = await p.backend.appCfgSet(structuredClone(cfgDraft));
        setCfgDraft(saved);
        p.onAppCfgSaved(saved);
      }
      setMessage("сохранено");
      setTimeout(p.onClose, 350);
    } catch (e) {
      setMessage(`ошибка: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  /** проверка STT-сервера идёт по сохранённым настройкам: ядро читает settings.json */
  async function checkStt() {
    setBusy(true);
    try {
      await persist();
      const s = await p.backend.sttStatus();
      setSttStatus(s);
      setMessage(s?.ok ? `живой: ${s.engine || "stt"} · ${s.provider || "?"}` : `не отвечает: ${s?.error ?? "нет ответа"}`);
    } catch (e) {
      setSttStatus(null);
      setMessage(`ошибка: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  /** черновик data/config.json (ассистент + TTS): правки до «Сохранить».
   *  Проп может прийти пустым (стартовая загрузка не удалась) — тогда сами
   *  дочитываем конфиг, иначе вкладка «Ассистент» пустая и все её контролы
   *  молча ничего не делают */
  const [cfgDraft, setCfgDraft] = useState<AppCfg | null>(p.appCfg);
  useEffect(() => {
    if (p.appCfg) {
      setCfgDraft(p.appCfg);
      return;
    }
    let alive = true;
    p.backend
      .appCfgGet()
      .then((c) => {
        if (alive && c) setCfgDraft(c);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [p.backend, p.appCfg]);

  function patchCfg(mut: (c: AppCfg) => void) {
    if (!cfgDraft) return;
    const next = structuredClone(cfgDraft);
    mut(next);
    setCfgDraft(next);
  }

  /** каталог инструментов ядра (имя + описание) + дефолтный набор секретаря (config null = дефолт) */
  const [toolCat, setToolCat] = useState<ToolEntry[]>([]);
  const [secToolsDef, setSecToolsDef] = useState<string[]>([]);
  const [secQuery, setSecQuery] = useState("");
  useEffect(() => {
    p.backend.toolCatalog().then(setToolCat).catch(() => {});
    p.backend.secretaryToolsDefault().then(setSecToolsDef).catch(() => {});
  }, [p.backend]);
  /** текущий набор (config null → дефолт) и отфильтрованный по поиску список */
  const secToolsCur = cfgDraft?.secretary_tools ?? secToolsDef;
  const secQ = secQuery.trim().toLowerCase();
  const secFiltered = toolCat.filter(
    (t) => !secQ || t.name.toLowerCase().includes(secQ) || t.description.toLowerCase().includes(secQ),
  );

  /** данные TTS с сервера: модели + движки/голоса (кнопка «получить данные с сервера») */
  const [ttsModels, setTtsModels] = useState<string[] | null>(null);
  const [ttsServer, setTtsServer] = useState<TtsVoicesResp | null>(null);
  const [ttsStatus, setTtsStatus] = useState<string | null>(null);

  /** запросить с сервера модели и движки/голоса TTS (как refreshTts в local_ai_assist) */
  async function fetchTtsData(silent = false) {
    if (!cfgDraft) return;
    const base = cfgDraft.tts_base_url.trim();
    if (!base) {
      setTtsStatus("укажи base url TTS-сервера");
      return;
    }
    setBusy(true);
    if (!silent) setTtsStatus("запрос сервера…");
    try {
      const [models, voices] = await Promise.all([p.backend.ttsFetchModels(base), p.backend.ttsFetchVoices(base)]);
      setTtsModels(models);
      setTtsServer(voices);
      const active = voices.engines.find((e) => e.id === voices.active);
      const nPre = active?.preset_voices?.length ?? 0;
      const nProf = voices.voices.filter((v) => v.type === "profile").length;
      setTtsStatus(`сервер онлайн — движок: ${voices.active || "?"}, пресетов: ${nPre}, профилей: ${nProf}`);
    } catch (e) {
      setTtsModels(null);
      setTtsServer(null);
      setTtsStatus(`сервер: ${String(e).slice(0, 140)}`);
    } finally {
      setBusy(false);
    }
  }

  // при открытии вкладки TTS — тихая попытка достать сервер (как init в local_ai_assist)
  const ttsFetchedRef = useRef(false);
  useEffect(() => {
    if (tab === "tts" && !ttsFetchedRef.current) {
      ttsFetchedRef.current = true;
      void fetchTtsData(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab]);

  /** подпись пресет-голоса: M1/F3 → «мужской 1 (M1)» */
  function voiceLabel(v: string): string {
    const m = /^(M|F)(\d+)$/.exec(v);
    return m ? `${m[1] === "M" ? "мужской" : "женский"} ${m[2]} (${v})` : v;
  }

  /** проверка TTS: сохраняем черновик и просим ядро озвучить фразу */
  async function checkTts() {
    if (!cfgDraft) return;
    setBusy(true);
    try {
      const saved = await p.backend.appCfgSet(structuredClone(cfgDraft));
      setCfgDraft(saved);
      p.onAppCfgSaved(saved);
      const r = await p.backend.ttsSpeak("Проверка связи TTS.");
      setMessage(r == null ? "не прозвучало: сервер не ответил (или озвучка выключена)" : "ок: аудио сгенерировано");
    } catch (e) {
      setMessage(`TTS: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  /** строки моделей всех провайдеров для выбора модели секретаря */
  const modelRows = useMemo(() => {
    const out: { providerId: string; providerName: string; model: ModelInfo }[] = [];
    for (const provider of orderedProviders(draft)) {
      for (const model of provider.models) out.push({ providerId: provider.id, providerName: provider.name, model });
    }
    return out;
  }, [draft]);

  return (
    <div className="backdrop" onClick={p.onClose}>
      <div className="modal settings" onClick={(e) => e.stopPropagation()}>
        <nav className="set-nav">
          {/* мокап: шапка «Настройки» над списком вкладок */}
          <div className="set-nav-brand">
            <span className="nico" aria-hidden="true">
              ⚙
            </span>
            Настройки
          </div>
          <button className={tab === "providers" ? "on" : ""} onClick={() => setTab("providers")}>
            <span className="nico" aria-hidden="true">⛁</span> Провайдеры
          </button>
          <button className={tab === "profiles" ? "on" : ""} onClick={() => setTab("profiles")}>
            <span className="nico" aria-hidden="true">⛯</span> Профили
          </button>
          <button className={tab === "tokens" ? "on" : ""} onClick={() => setTab("tokens")}>
            <span className="nico" aria-hidden="true">▤</span> Агент
          </button>
          <button className={tab === "stt" ? "on" : ""} onClick={() => setTab("stt")}>
            <span className="nico" aria-hidden="true">◉</span> STT
          </button>
          <button className={tab === "secretary" ? "on" : ""} onClick={() => setTab("secretary")}>
            <span className="nico" aria-hidden="true">✉</span> Ассистент
          </button>
          <button className={tab === "subagents" ? "on" : ""} onClick={() => setTab("subagents")}>
            <span className="nico" aria-hidden="true">⑂</span> Суб-агенты
          </button>
          <button className={tab === "character" ? "on" : ""} onClick={() => setTab("character")}>
            <span className="nico" aria-hidden="true">☺</span> Персонаж
          </button>
          <button className={tab === "tts" ? "on" : ""} onClick={() => setTab("tts")}>
            <span className="nico" aria-hidden="true">🔊</span> TTS
          </button>
          <button className={tab === "ui" ? "on" : ""} onClick={() => setTab("ui")}>
            <span className="nico" aria-hidden="true">◐</span> Интерфейс
          </button>
          <button className={tab === "mcp" ? "on" : ""} onClick={() => setTab("mcp")}>
            <span className="nico" aria-hidden="true">⧉</span> MCP
          </button>
          <button className={tab === "web" ? "on" : ""} onClick={() => setTab("web")}>
            <span className="nico" aria-hidden="true">🌐</span> Поиск в сети
          </button>
          <button className={tab === "genui" ? "on" : ""} onClick={() => setTab("genui")}>
            <span className="nico" aria-hidden="true">▦</span> Карточки
          </button>
          <button className={tab === "phone" ? "on" : ""} onClick={() => setTab("phone")}>
            <span className="nico" aria-hidden="true">📱</span> Телефон
          </button>
          <button className={tab === "audit" ? "on" : ""} onClick={() => setTab("audit")}>
            <span className="nico" aria-hidden="true">📜</span> Журнал решений
          </button>
        </nav>

        <div className="set-body">
          <div className="set-head">
            <h2>{TITLES[tab]}</h2>
            <button className="x" title="Закрыть" onClick={p.onClose}>
              ✕
            </button>
          </div>

          {tab === "providers" && (
            <Providers draft={draft} patch={patch} persist={persist} backend={p.backend} busy={busy} setBusy={setBusy} />
          )}

          {tab === "profiles" && (
            <Profiles
              backend={p.backend}
              defaultId={draft.profile_id}
              onDefault={async (id) => {
                patch((s) => (s.profile_id = id));
                await persist();
              }}
              busy={busy}
              setBusy={setBusy}
            />
          )}

          {tab === "tokens" && (
            <>
              <div className="field">
                <label>Язык ответов</label>
                <select
                  value={draft.language ?? "user"}
                  onChange={(e) => patch((s) => (s.language = e.target.value === "user" ? null : e.target.value))}
                  title="на каком языке ассистент отвечает: языке обращения или языке программы"
                >
                  <option value="user">языка, на котором к ассистенту обращаются</option>
                  <option value="program">языка программы (русский)</option>
                </select>
              </div>
              <p className="set-sub">
                Настройка уходит в системный промпт одним правилом: «отвечай на языке
                обращения» либо «отвечай на языке программы».
              </p>
              <div className="field">
                <label>Бюджет контекста</label>
                <input
                  type="number"
                  min={1000}
                  step={500}
                  value={draft.context_budget_tokens}
                  onChange={(e) => patch((s) => (s.context_budget_tokens = Number(e.target.value) || 8000))}
                />
              </div>
              <div className="field">
                <label>Максимум раундов</label>
                <input
                  type="number"
                  min={1}
                  max={999}
                  value={draft.max_tool_rounds}
                  title="потолок раундов на один ход — ограничение затрат, не защита от цикла"
                  onChange={(e) => patch((s) => (s.max_tool_rounds = Number(e.target.value) || 999))}
                />
              </div>
              <div className="field">
                <label>Повторов одного вызова — это цикл</label>
                <input
                  type="number"
                  min={2}
                  max={12}
                  value={draft.loop_repeats}
                  title="за повтор до порога модель получает предупреждение; на пороге ход останавливается и пишется итог"
                  onChange={(e) => patch((s) => (s.loop_repeats = Number(e.target.value) || 3))}
                />
              </div>
              <div className="field">
                <label>Размышления по умолчанию</label>
                <select value={draft.reasoning_mode ?? ""} onChange={(e) => patch((s) => (s.reasoning_mode = e.target.value || null))}>
                  <option value="">не слать</option>
                  <option value="on">высокий (уровень «high» из таблицы модели)</option>
                  <option value="off">выключить</option>
                </select>
              </div>
              <p className="set-sub">
                Это значение по умолчанию: у каждой модели уровень размышлений выбирается свой —
                в чате (пикер «⚡ …») или в «Провайдеры» → раскрыть модель → «уровень по умолчанию».
                Список уровней тоже у модели свой, туда можно вписать что угодно, например
                <code> minimal </code> или <code>think-hard</code>.
              </p>
              <div className="field">
                <label>Формат поля reasoning</label>
                <select value={draft.reasoning_format ?? ""} onChange={(e) => patch((s) => (s.reasoning_format = e.target.value || null))}>
                  <option value="">авто — ключ не отправлять (только reasoning_effort)</option>
                  <option value="object">объект OpenRouter {"{ enabled, effort }"}</option>
                  <option value="string">строка «on»/«off» (старый формат llama.cpp-серверов)</option>
                  <option value="none">ничего не отправлять</option>
                </select>
              </div>
              <p className="set-sub">
                Строковый ключ <code>reasoning</code> роняет Go-серверы (new-api:
                «cannot unmarshal string into openRouterReasoning»). По умолчанию ключ не
                отправляется вовсе — уровень уходит стандартным <code>reasoning_effort</code>,
                а при «выключить» поля нет совсем.
              </p>
              <div className="field">
                <label>HTTP/2</label>
                <input
                  type="checkbox"
                  checked={draft.http2 ?? false}
                  title="выключено — запросы прибиты к HTTP/1.1; включено — h2 только над TLS (по http:// всё равно 1.1)"
                  onChange={(e) => patch((s) => (s.http2 = e.target.checked))}
                />
              </div>
              <div className="field">
                <label>Keep-alive в пуле, сек</label>
                <input
                  type="number"
                  min={0}
                  value={draft.http_pool_idle_secs ?? 90}
                  title="сколько секунд держать простое соединение; 0 — соединение не переиспользовать, каждый запрос на новом TCP (лечит «залипшие» полумёртвые соединения)"
                  onChange={(e) => patch((s) => (s.http_pool_idle_secs = Math.max(0, Number(e.target.value) || 0)))}
                />
              </div>
              <p className="set-sub">
                Если запросы иногда «залипают», а иногда проходят за полсекунды — поставь 0:
                каждое соединение будет новым, полумёртвые keep-alive не переиспользуются.
              </p>
              <div className="field">
                <label>Автосжатие контекста</label>
                <input
                  type="checkbox"
                  checked={draft.auto_compact}
                  onChange={(e) => patch((s) => (s.auto_compact = e.target.checked))}
                />
              </div>
              <div className="field">
                <label>Порог сжатия, % бюджета</label>
                <input
                  type="number"
                  min={5}
                  max={95}
                  value={draft.compact_trigger_percent}
                  onChange={(e) =>
                    patch((s) => (s.compact_trigger_percent = Math.min(95, Math.max(5, Number(e.target.value) || 72))))
                  }
                />
              </div>
              <p className="set-sub">
                Когда запрос занимает больше порога, ядро сворачивает старую часть разговора в
                конспект: модели уходит конспект + свежий хвост, а чат остаётся полным. Вручную
                сжать всегда можно командой <code>/compact</code> в поле ввода.
              </p>
              <p className="set-sub">
                Модель, лимит генерации и картинки настраиваются у каждого провайдера: активный
                провайдер — кликом по карточке, модель — радио в его каталоге.
              </p>
              <div className="sec" style={{ marginTop: 10 }}>
                <div className="mini">
                  <div>
                    <span className="k">окно истории</span>
                    <b>{group(draft.context_budget_tokens)} ток.</b>
                    <span className="k">≈ {Math.round((draft.context_budget_tokens * 3) / 1000)}k симв.</span>
                  </div>
                  <div>
                    <span className="k">автосжатие срабатывает на</span>
                    <b>
                      {draft.auto_compact
                        ? `${draft.compact_trigger_percent}% ≈ ${group(Math.round((draft.context_budget_tokens * draft.compact_trigger_percent) / 100))} ток.`
                        : "выключено"}
                    </b>
                  </div>
                </div>
              </div>
            </>
          )}

          {tab === "stt" && (
            <>
              <div className="field">
                <label>STT-движок (HTTP-сервер)</label>
                <input type="checkbox" checked={draft.stt.enabled} onChange={(e) => patch((s) => (s.stt.enabled = e.target.checked))} />
              </div>
              <div className="field">
                <label>URL сервера</label>
                <input type="text" value={draft.stt.base_url} onChange={(e) => patch((s) => (s.stt.base_url = e.target.value))} />
              </div>
              <div className="field">
                <label>Что делать с записью голоса</label>
                <select value={draft.stt.mode} onChange={(e) => patch((s) => (s.stt.mode = e.target.value))}>
                  <option value="off">не трогать — только input_audio, если модель слышит</option>
                  <option value="tool">файл уходит в чат, агент расшифрует инструментом transcribe</option>
                  <option value="insert">в поле ввода — транскрипт ложится в поле для правки перед отправкой</option>
                </select>
              </div>
              <div className="field">
                <label>Язык</label>
                <input type="text" value={draft.stt.language} onChange={(e) => patch((s) => (s.stt.language = e.target.value.trim() || "ru"))} />
              </div>
              <div className="field">
                <label>Головка модели</label>
                <select value={draft.stt.text_mode} onChange={(e) => patch((s) => (s.stt.text_mode = e.target.value))}>
                  <option value="e2e">e2e — с пунктуацией и заглавными</option>
                  <option value="raw">raw — голый текст без пунктуации</option>
                </select>
              </div>
              <div className="field">
                <label>Автоотправка голосовой записи</label>
                <p className="set-sub">Запись уходит в модель сразу после распознавания.</p>
                <input type="checkbox" checked={draft.stt.auto_send ?? false} onChange={(e) => patch((s) => (s.stt.auto_send = e.target.checked))} />
              </div>
              <div className="field">
                <label>Таймаут запроса, с</label>
                <input
                  type="number"
                  min={1}
                  max={600}
                  value={draft.stt.timeout_s}
                  onChange={(e) => patch((s) => (s.stt.timeout_s = Number(e.target.value) || 60))}
                />
              </div>
              <div className="field">
                <label>Сервер</label>
                <button className="btn" disabled={busy} onClick={() => void checkStt()}>
                  Сохранить и проверить
                </button>
              </div>
              <p className="hint-inline">
                {sttStatus
                  ? sttStatus.ok
                    ? `${sttStatus.engine || "stt"} · ${sttStatus.provider || "?"} · ${sttStatus.model || "модель"}`
                    : `не отвечает: ${sttStatus.error || "нет ответа"}`
                  : "не проверялся"}
              </p>
              <p className="hint-inline">
                provider показываем фактический: CPU-сборка onnxruntime остаётся CPU, даже если в поле выбран cuda.
                Если модель принимает аудио, запись уходит как есть — движок включён только для моделей без audio.
              </p>
            </>
          )}

           {tab === "secretary" && cfgDraft && (
             <>
              <p className="set-sub">
                Ассистент — единый чат без сессий (Задачи + Заметки). Модель — любая из провайдеров;
                если не выбрана, берётся активная. Аудио сохраняется в сессию (data/media),
                расшифровка — через STT-сервер из раздела «STT». Озвучка — в TTS.
              </p>
              <div className="set-sec">Окно флоата</div>
              <div className="field">
                <label>Флоат-ассистент</label>
                <input
                  type="checkbox"
                  checked={cfgDraft?.float_enabled ?? true}
                  onChange={(e) => {
                    patchCfg((c) => (c.float_enabled = e.target.checked));
                    // сразу создаём/прячем окно: флоат иначе создаётся только
                    // при старте, и переключение чекбокса ничего не давало
                    // до перезапуска приложения
                    if (e.target.checked) void p.backend.floatOpen().catch(() => {});
                    else void p.backend.floatClose().catch(() => {});
                  }}
                />
                <p className="set-sub">
                  Включено — окно флоата создаётся сразу при старте и живёт у правого края
                  экрана: × сворачивает его в тонкую полоску, клик по полоске раскрывает
                  панель, уведомления выдвигают иконку на несколько секунд. Выключено —
                  флоат не создаётся вообще.
                </p>
              </div>
              <div className="set-sec">Модель и голос</div>
              <div className="field">
                <label>Модель ассистента</label>
                <select value={cfgDraft.secretary_model ?? ""} onChange={(e) => patchCfg((c) => (c.secretary_model = e.target.value || null))}>
                  <option value="">по умолчанию — {defaultModelId(draft) ?? "первая модель активного провайдера"}</option>
                  {modelRows.map((r) => (
                    <option key={`${r.providerId}:${r.model.id}`} value={r.model.id}>
                      {r.model.display ?? r.model.id} · {r.providerName}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label>Как ассистент понимает голосовые записи</label>
                <select value={cfgDraft.secretary_stt_mode ?? "auto"} onChange={(e) => patchCfg((c) => (c.secretary_stt_mode = e.target.value))}>
                  <option value="auto">авто (модель слышит → аудио; иначе расшифровка)</option>
                  <option value="transcript">расшифровать и отправить транскрипт + файл</option>
                  <option value="insert">в поле ввода</option>
                  <option value="tool">через инструмент</option>
                  <option value="off">выключено</option>
                </select>
                <p className="set-sub">
                  {cfgDraft.secretary_stt_mode === "insert"
                    ? "в поле ввода — STT-сервер расшифровывает запись, текст ложится в поле для правки перед отправкой."
                    : cfgDraft.secretary_stt_mode === "tool"
                      ? "через инструмент — запись уходит вложением, ассистент расшифровывает её сам инструментом transcribe."
                      : cfgDraft.secretary_stt_mode === "transcript"
                        ? "расшифровать и отправить транскрипт + файл — бэкенд сам расшифровывает запись (нужен включённый STT) и в чат уходят транскрипт и голосовой файл. Аудио модели не отправляется, поэтому галка «принимает аудио» не нужна."
                      : cfgDraft.secretary_stt_mode === "off"
                        ? "выключено — запись уходит вложением как есть, без обработки."
                        : "авто — если модель слышит аудио, запись уходит ей как есть. Иначе, при включённом STT, бэкенд расшифровывает запись до отправки, и в чат уходят транскрипт и прикреплённый аудиофайл. Без STT уходит только файл."}
                </p>
              </div>
              <div className="field">
                <label>Автоотправка голосовой записи</label>
                <input type="checkbox" checked={cfgDraft.secretary_auto_send_voice ?? false} onChange={(e) => patchCfg((c) => (c.secretary_auto_send_voice = e.target.checked))} />
              </div>
              <div className="set-sec">Инструменты</div>
              <div className="field">
                <label className="tools-head">
                  Инструменты ассистента
                  <button
                    className="link"
                    title="config.json: secretary_tools null — дефолтный набор (проекты, Todo, заметки, transcribe)"
                    onClick={() => patchCfg((c) => (c.secretary_tools = null))}
                  >
                    дефолт
                  </button>
                </label>
                {/* одна ячейка сетки .field на весь пикер: label сверху, список с
                    поиском и сводкой во всю ширину — иначе сетка раскладывает
                    их по трём ячейкам и список получает узкую колонку */}
                <div className="tool-picker">
                  <input
                    type="text"
                    placeholder="Поиск: имя инструмента или описание…"
                    value={secQuery}
                    onChange={(e) => setSecQuery(e.target.value)}
                  />
                  <div className="tool-list">
                    {secFiltered.map((t) => (
                      <label className="tool-row" key={t.name}>
                        <input
                          type="checkbox"
                          checked={secToolsCur.includes(t.name)}
                          onChange={(e) => {
                            const next = e.target.checked
                              ? [...secToolsCur, t.name]
                              : secToolsCur.filter((x) => x !== t.name);
                            patchCfg((c) => (c.secretary_tools = next));
                          }}
                        />
                        <code>{t.name}</code>
                        <span className="tool-desc">{t.description}</span>
                      </label>
                    ))}
                    {toolCat.length > 0 && secFiltered.length === 0 && (
                      <p className="set-sub">Ничего не найдено по запросу «{secQuery}».</p>
                    )}
                  </div>
                  <p className="set-sub">
                    {secToolsCur.length === 0
                      ? "Ничего не отмечено — ассистент станет чистым чатом без инструментов. "
                      : `Отмечено ${secToolsCur.length} из ${toolCat.length || "?"}. Остальные модель не увидит, а вызов вернёт ошибку. `}
                    По умолчанию — проекты, Todo, заметки и расшифровка голоса.
                  </p>
                </div>
              </div>
            </>
          )}

          {tab === "subagents" && cfgDraft && (
            <>
              <p className="set-sub">
                Суб-агенты — подзадачи, которые модель делегирует из чата
                (spawn_subagent / subagent_*). Система включается галочкой
                «Командная работа» у композера каждого чата; здесь — общие
                правила для всех делегатов.
              </p>
              <div className="set-sec">Одновременность</div>
              <div className="field">
                <label>Максимум одновременных суб-агентов</label>
                <input
                  type="number"
                  min={0}
                  max={16}
                  value={cfgDraft.subagents?.max_concurrent ?? 3}
                  onChange={(e) =>
                    patchCfg((c) => {
                      const s = c.subagents ?? { max_concurrent: 3, reasoning_effort: null, model: null };
                      c.subagents = { ...s, max_concurrent: Math.max(0, Math.min(16, Math.trunc(Number(e.target.value)) || 0)) };
                    })
                  }
                />
                <p className="set-sub">
                  Сколько суб-агентов могут исполняться параллельно. 0 —
                  делегирование запрещено: spawn_subagent вернёт ошибку про лимит.
                </p>
              </div>
              <div className="set-sec">Модель и рассуждения</div>
              <div className="field">
                <label>Уровень рассуждений суб-агентов</label>
                <select
                  value={cfgDraft.subagents?.reasoning_effort ?? ""}
                  onChange={(e) =>
                    patchCfg((c) => {
                      const s = c.subagents ?? { max_concurrent: 3, reasoning_effort: null, model: null };
                      c.subagents = { ...s, reasoning_effort: e.target.value || null };
                    })
                  }
                >
                  <option value="">как у основной модели</option>
                  <option value="low">low</option>
                  <option value="medium">medium</option>
                  <option value="high">high</option>
                </select>
                <p className="set-sub">
                  Переопределяет уровень раздумий делегатов. «как у основной» —
                  берётся уровень активной модели этого чата.
                </p>
              </div>
              <div className="field">
                <label>Модель суб-агентов</label>
                <select
                  value={
                    cfgDraft.subagents?.model
                      ? `${cfgDraft.subagents.model.provider_id}::${cfgDraft.subagents.model.model_id}`
                      : ""
                  }
                  onChange={(e) =>
                    patchCfg((c) => {
                      const s = c.subagents ?? { max_concurrent: 3, reasoning_effort: null, model: null };
                      const v = e.target.value;
                      c.subagents = {
                        ...s,
                        model: v ? { provider_id: v.split("::")[0], model_id: v.split("::")[1] } : null,
                      };
                    })
                  }
                >
                  <option value="">та же, что в чате</option>
                  {modelRows.map((r) => (
                    <option key={`${r.providerId}::${r.model.id}`} value={`${r.providerId}::${r.model.id}`}>
                      {r.model.display ?? r.model.id} · {r.providerName}
                    </option>
                  ))}
                </select>
                <p className="set-sub">
                  Своя модель для делегатов: запрос уходит провайдеру-владельцу
                  модели (адрес и ключ), а приём картинок/аудио и бюджет контекста
                  берутся из её карточки.
                </p>
              </div>
            </>
          )}

          {tab === "tts" && cfgDraft && (
            <>
              <div className="field">
                <label>TTS включён</label>
                <p className="set-sub">Озвучка ответов ассистента через TTS-сервер.</p>
                <input type="checkbox" checked={cfgDraft.tts_enabled} onChange={(e) => patchCfg((c) => (c.tts_enabled = e.target.checked))} />
              </div>
              <div className="field">
                <label>Заглушить (в чате ассистента)</label>
                <input type="checkbox" checked={cfgDraft.tts_muted} onChange={(e) => patchCfg((c) => (c.tts_muted = e.target.checked))} />
              </div>
              <div className="field">
                <label>TTS-сервер (base url)</label>
                <input type="text" value={cfgDraft.tts_base_url} placeholder="http://127.0.0.1:8080" onChange={(e) => patchCfg((c) => (c.tts_base_url = e.target.value))} />
              </div>
              <p className="hint-inline">
                OpenAI-совместимый сервер: POST {"{base}/v1/audio/speech"} — как в local_ai_assist, ключ не нужен.
                Движки и голоса тянутся с сервера: {"{base}/v1/models"}, {"{base}/engines/tts"}, {"{base}/v1/audio/voices"}.
              </p>
              <div className="field">
                <label>Данные с сервера</label>
                <div className="row" style={{ gap: 8, alignItems: "center" }}>
                  <button className="btn" disabled={busy} onClick={() => void fetchTtsData()}>
                    📡 Получить данные с сервера
                  </button>
                  {ttsStatus && <span className="hint-inline" style={{ margin: 0 }}>{ttsStatus}</span>}
                </div>
              </div>
              <div className="grid2">
                <div className="field">
                  <label>Модель TTS</label>
                  {ttsModels ? (
                    <select value={cfgDraft.tts_model ?? ""} onChange={(e) => patchCfg((c) => (c.tts_model = e.target.value || null))}>
                      <option value="">по умолчанию — активный движок</option>
                      {ttsModels.map((id) => (
                        <option key={id} value={id}>{id}</option>
                      ))}
                    </select>
                  ) : (
                    <input type="text" value={cfgDraft.tts_model ?? ""} placeholder="tts-1 (по умолчанию)" onChange={(e) => patchCfg((c) => (c.tts_model = e.target.value.trim() || null))} />
                  )}
                </div>
                <div className="field">
                  <label>Голос</label>
                  {ttsServer ? (
                    <select value={cfgDraft.tts_voice ?? "default"} onChange={(e) => patchCfg((c) => (c.tts_voice = e.target.value === "default" ? null : e.target.value))}>
                      <option value="default">голос движка по умолчанию</option>
                      {(() => {
                        const active = ttsServer.engines.find((e) => e.id === ttsServer.active);
                        const presets = active?.preset_voices ?? [];
                        const profiles = ttsServer.voices.filter((v) => v.type === "profile");
                        const aliases = ttsServer.voices.filter((v) => v.type !== "profile");
                        return (
                          <>
                            {presets.map((v) => (
                              <option key={`p:${v}`} value={v}>{voiceLabel(v)}</option>
                            ))}
                            {profiles.map((v) => {
                              const id = v.id || v.voice_id || "";
                              return (
                                <option key={`pr:${id}`} value={id}>
                                  {v.name || "профиль"} · профиль{v.language ? ` (${v.language})` : ""}
                                </option>
                              );
                            })}
                            {aliases.length > 0 && (
                              <optgroup label="OpenAI-алиасы (все = голос по умолчанию)">
                                {aliases.map((v) => {
                                  const id = v.id || v.voice_id || "";
                                  return <option key={`a:${id}`} value={id}>{v.name || id}</option>;
                                })}
                              </optgroup>
                            )}
                          </>
                        );
                      })()}
                    </select>
                  ) : (
                    <input type="text" value={cfgDraft.tts_voice ?? ""} placeholder="default" onChange={(e) => patchCfg((c) => (c.tts_voice = e.target.value.trim() || null))} />
                  )}
                </div>
              </div>
              {ttsServer && (
                <p className="hint-inline">
                  Движки: {ttsServer.engines.map((e) => `${e.display_name || e.id}${e.available === false ? " (недоступен)" : ""}`).join(", ") || "—"}
                </p>
              )}
              <div className="field">
                <label>Проверка связи</label>
                <button className="btn" disabled={busy} onClick={() => void checkTts()}>
                  Сохранить и озвучить фразу
                </button>
              </div>
            </>
          )}

          {tab === "ui" && (
            <>
              <div className="field">
                <label>Папка проектов по умолчанию</label>
                <input
                  type="text"
                  placeholder="<data>/projects — если пусто"
                  value={draft.projects_dir ?? ""}
                  onChange={(e) => patch((s) => (s.projects_dir = e.target.value.trim() || null))}
                  title="Задача без проекта при запуске получает проект здесь: имя папки генерируется из заголовка задачи"
                />
              </div>
              <div className="field">
                <label>Прозрачность окна</label>
                <div className="range">
                  <input
                    type="range"
                    min={10}
                    max={95}
                    step={1}
                    value={Math.round((1 - draft.ui.veil) * 100)}
                    onChange={(e) => patch((s) => (s.ui.veil = 1 - Number(e.target.value) / 100))}
                  />
                  <b>{Math.round((1 - draft.ui.veil) * 100)}%</b>
                </div>
              </div>
              <div className="field">
                <label>Прозрачность панелей</label>
                <div className="range">
                  <input
                    type="range"
                    min={10}
                    max={95}
                    step={1}
                    value={Math.round((1 - draft.ui.panel) * 100)}
                    onChange={(e) => patch((s) => (s.ui.panel = 1 - Number(e.target.value) / 100))}
                  />
                  <b>{Math.round((1 - draft.ui.panel) * 100)}%</b>
                </div>
              </div>
              <div className="field">
                <label>Цвет фона</label>
                <div className="swatches">
                  {SWATCHES.map((c) => (
                    <button
                      key={c}
                      title={c}
                      className={draft.ui.bg.toLowerCase() === c ? "on" : ""}
                      style={{ background: c }}
                      onClick={() => patch((s) => (s.ui.bg = c))}
                    >
                      <span className="sw-shade" aria-hidden="true" />
                    </button>
                  ))}
                  <input type="color" value={draft.ui.bg} onChange={(e) => patch((s) => (s.ui.bg = e.target.value))} />
                  <b style={{ font: "0.8rem var(--mono)", color: "var(--text-2)" }}>{draft.ui.bg}</b>
                </div>
              </div>
              <div className="field">
                <label>Показывать размышления</label>
                <p className="set-sub">Блок размышлений модели виден в чате над ответом.</p>
                <input type="checkbox" checked={draft.show_reasoning} onChange={(e) => patch((s) => (s.show_reasoning = e.target.checked))} />
              </div>
              <div className="field">
                <label>Цвет в консоли (REPL)</label>
                <p className="set-sub">Раскрашивать вывод терминальной версии агента.</p>
                <input type="checkbox" checked={draft.pretty} onChange={(e) => patch((s) => (s.pretty = e.target.checked))} />
              </div>
              <div className="field">
                <label>Fake-провайдер (без сети)</label>
                <p className="set-sub">Демо-режим: ответы без запросов к провайдерам.</p>
                <input type="checkbox" checked={draft.fake} onChange={(e) => patch((s) => (s.fake = e.target.checked))} />
              </div>
            </>
          )}

          {tab === "character" && <PetSettings />}
          {tab === "phone" && <PhoneSettings backend={p.backend} />}
          {tab === "genui" && (
            <>
              <div className="field">
                <label>Карточки в ответах модели</label>
                <input
                  type="checkbox"
                  checked={draft.genui.cards}
                  onChange={(e) => patch((s) => (s.genui.cards = e.target.checked))}
                />
              </div>
              <p className="hint">
                Модель рисует структурированные блоки (таблицы, графики, шаги, callout-выноски) fence-блоками прямо
                в ответе. Выключенная группа показывается заглушкой с причиной, а не пропускается насквозь.
              </p>
              <div className="grid2">
                <div className="field">
                  <label>Графики (chart, plot)</label>
                  <input type="checkbox" checked={draft.genui.charts} onChange={(e) => patch((s) => (s.genui.charts = e.target.checked))} />
                </div>
                <div className="field">
                  <label>Медиа (картинки, аудио, видео)</label>
                  <input type="checkbox" checked={draft.genui.media} onChange={(e) => patch((s) => (s.genui.media = e.target.checked))} />
                </div>
                <div className="field">
                  <label>Интерактив (кнопки, поля, квизы)</label>
                  <input type="checkbox" checked={draft.genui.interactive} onChange={(e) => patch((s) => (s.genui.interactive = e.target.checked))} />
                </div>
                <div className="field">
                  <label>Действия агенту ([genui-action])</label>
                  <input type="checkbox" checked={draft.genui.actions} onChange={(e) => patch((s) => (s.genui.actions = e.target.checked))} />
                </div>
                <div className="field">
                  <label>Mermaid-диаграммы</label>
                  <input type="checkbox" checked={draft.genui.mermaid} onChange={(e) => patch((s) => (s.genui.mermaid = e.target.checked))} />
                </div>
                <div className="field">
                  <label>3D-сцены (three.js)</label>
                  <input type="checkbox" checked={draft.genui.scene3d} onChange={(e) => patch((s) => (s.genui.scene3d = e.target.checked))} />
                </div>
              </div>
              <p className="hint">
                Mermaid и 3D подгружаются лениво: код библиотеки попадает в чанк и скачивается только при первом
                выключенном→включённом использовании. Кнопки без действия в настройках «Действия» остаются выключенными.
              </p>
            </>
          )}

          {tab === "web" && (
            <>
              <div className="field">
                <label>Поиск в сети (инструменты web_search / web_fetch)</label>
                <input
                  type="checkbox"
                  checked={draft.web.enabled}
                  onChange={(e) => patch((s) => (s.web.enabled = e.target.checked))}
                />
                <p className="hint-inline">Выключено — оба инструмента отвечают, что поиск выключен.</p>
              </div>

              {/* движки — списком под заголовком на всю ширину, а не чипами справа */}
              <div className="field field-stack">
                <label>Приоритет движков (сверху — первый пробный)</label>
                <div className="engine-list">
                  {draft.web.engines.map((e, i) => (
                    <div className="engine-row" key={e}>
                      <span className="engine-pos">{i + 1}</span>
                      <code>{e}</code>
                      <button
                        title="выше"
                        disabled={i === 0 || busy}
                        onClick={() =>
                          patch((s) => {
                            const a = s.web.engines;
                            [a[i - 1], a[i]] = [a[i], a[i - 1]];
                          })
                        }
                      >
                        ↑
                      </button>
                      <button
                        title="ниже"
                        disabled={i === draft.web.engines.length - 1 || busy}
                        onClick={() =>
                          patch((s) => {
                            const a = s.web.engines;
                            [a[i], a[i + 1]] = [a[i + 1], a[i]];
                          })
                        }
                      >
                        ↓
                      </button>
                      <button
                        title="убрать"
                        disabled={busy}
                        onClick={() =>
                          patch((s) => (s.web.engines = s.web.engines.filter((x) => x !== e)))
                        }
                      >
                        ×
                      </button>
                    </div>
                  ))}
                  {WEB_ENGINES.filter((e) => !draft.web.engines.includes(e)).length > 0 && (
                    <div className="engine-add">
                      {WEB_ENGINES.filter((e) => !draft.web.engines.includes(e)).map((e) => (
                        <button
                          key={e}
                          className="btn"
                          disabled={busy}
                          onClick={() => patch((s) => (s.web.engines.push(e)))}
                        >
                          + {e}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
                <p className="hint-inline">
                  При отказе или пустой выдаче движка цепочка переходит к следующему.
                </p>
              </div>

              {draft.web.engines.includes("searxng") && (
                <div className="field">
                  <label>URL инстанса SearXNG</label>
                  <input
                    type="text"
                    value={draft.web.searxng_url}
                    placeholder="https://searx.example.org"
                    onChange={(e) => patch((s) => (s.web.searxng_url = e.target.value.trim()))}
                  />
                  <p className="hint-inline">
                    Без URL движок searxng будет падать в цепочке — укажи инстанс или убери движок.
                  </p>
                </div>
              )}

              <div className="grid2">
                <div className="field">
                  <label>Таймаут запроса, с</label>
                  <input
                    type="number"
                    min={3}
                    max={120}
                    value={draft.web.timeout_s}
                    onChange={(e) => patch((s) => (s.web.timeout_s = Number(e.target.value) || 15))}
                  />
                </div>
                <div className="field">
                  <label>Результатов поиска (потолок)</label>
                  <input
                    type="number"
                    min={1}
                    max={20}
                    value={draft.web.max_results}
                    onChange={(e) => patch((s) => (s.web.max_results = Number(e.target.value) || 5))}
                  />
                </div>
                <div className="field">
                  <label>web_fetch: потолок символов</label>
                  <input
                    type="number"
                    min={500}
                    max={200000}
                    step={1000}
                    value={draft.web.fetch_max_chars}
                    onChange={(e) => patch((s) => (s.web.fetch_max_chars = Number(e.target.value) || 20000))}
                  />
                </div>
                <div className="field">
                  <label>Разрешить локальные адреса (web_fetch)</label>
                  <input
                    type="checkbox"
                    checked={draft.web.allow_private}
                    onChange={(e) => patch((s) => (s.web.allow_private = e.target.checked))}
                  />
                  <p className="hint-inline">
                    По умолчанию localhost и приватные диапазоны отвергаются (SSRF-защита).
                  </p>
                </div>
              </div>

              <div className="field">
                <label>Забаненные домены (через запятую)</label>
                <input
                  type="text"
                  value={draft.web.blocked_domains.join(", ")}
                  onChange={(e) =>
                    patch(
                      (s) =>
                        (s.web.blocked_domains = e.target.value
                          .split(",")
                          .map((x) => x.trim().toLowerCase())
                          .filter(Boolean)),
                    )
                  }
                />
                <p className="hint-inline">Поддомены забаненного домена тоже вычёркиваются.</p>
              </div>

              <p className="hint-inline">
                Инструменты web_search и web_fetch выдаются профилям как все остальные: в разделе
                «Профили» им можно снять галочки.
              </p>
            </>
          )}

          {tab === "mcp" && <Mcp backend={p.backend} busy={busy} setBusy={setBusy} />}
          {tab === "audit" && <AuditLog backend={p.backend} scope={p.auditScope} />}

          {message && <div className="warn-note" style={{ marginTop: 10 }}>⚠ {message}</div>}

          {tab !== "providers" && tab !== "profiles" && tab !== "mcp" && (
            <div className="set-actions">
              <button className="btn primary" disabled={busy} onClick={save}>
                Сохранить
              </button>
              <button className="btn" onClick={p.onClose}>
                Отмена
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

import Providers from "./Providers";
import Mcp from "./Mcp";
import Profiles from "./Profiles";
