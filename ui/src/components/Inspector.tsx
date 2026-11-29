import type { Block, GuiSettings, TurnStats } from "../types";
import { fmtMs, fmtRate, group, answerRate } from "../lib/format";

interface Props {
  stats: TurnStats | null;
  running: boolean;
  liveRate: number;
  blocks: Block[];
  settings: GuiSettings | null;
}

export default function Inspector(p: Props) {
  const s = p.stats;
  const total = s ? Math.max(s.reasoning_ms + s.answer_ms + s.tools_ms, 1) : 1;
  const shares = {
    r: s ? s.reasoning_ms / total : 0,
    a: s ? s.answer_ms / total : 0,
    t: s ? s.tools_ms / total : 0,
  };
  const counts = countBlocks(p.blocks);

  return (
    <aside className="pane inspector">
      <div className="section-label">Метрики хода</div>
      <div className="body">
        <div className="speed-live">
          {p.running && <span className="live-dot" />}
          <span className="big">{fmtRate(p.running ? p.liveRate : s ? answerRate(s) : 0)}</span>
          <span style={{ color: "var(--text-2)", fontSize: 12 }}>
            {p.running ? "в реальном времени" : "средняя скорость ответа"}
          </span>
        </div>

        <div className="bars">
          <div className="bar-row">
            <span>раздумье</span>
            <div className="bar">
              <i className="r" style={{ width: `${Math.round(shares.r * 100)}%` }} />
            </div>
            <span>{s ? fmtMs(s.reasoning_ms) : "—"}</span>
          </div>
          <div className="bar-row">
            <span>ответ</span>
            <div className="bar">
              <i className="a" style={{ width: `${Math.round(shares.a * 100)}%` }} />
            </div>
            <span>{s ? fmtMs(s.answer_ms) : "—"}</span>
          </div>
          <div className="bar-row">
            <span>тулы</span>
            <div className="bar">
              <i className="t" style={{ width: `${Math.round(shares.t * 100)}%` }} />
            </div>
            <span>{s ? fmtMs(s.tools_ms) : "—"}</span>
          </div>
        </div>

        <div className="stat-grid">
          <div className="stat">
            <div className="k">всего</div>
            <div className="v">{s ? fmtMs(s.total_ms) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">первый символ</div>
            <div className="v">{s ? fmtMs(s.ttft_ms) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">токены в</div>
            <div className="v">{s ? group(s.prompt_tokens) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">токены из</div>
            <div className="v">{s ? group(s.completion_tokens) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">раздумье, ток.</div>
            <div className="v">{s ? group(s.reasoning_tokens) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">тулов</div>
            <div className="v">
              {s ? `${s.tool_calls}${s.tool_errors ? ` · ${s.tool_errors} ошиб.` : ""}` : "—"}
            </div>
          </div>
        </div>

        <div className="section-label" style={{ padding: "0" }}>
          Скорость провайдера
        </div>
        <div className="stat-grid">
          <div className="stat">
            <div className="k">генерация</div>
            <div className="v">{s ? fmtRate(s.provider_tok_per_sec) : "—"}</div>
          </div>
          <div className="stat">
            <div className="k">промпт</div>
            <div className="v">{s ? fmtRate(s.provider_prompt_tok_per_sec) : "—"}</div>
          </div>
        </div>

        <div className="section-label" style={{ padding: "0" }}>
          Таймлайн
        </div>
        <div className="stat-grid">
          <div className="stat">
            <div className="k">раундов</div>
            <div className="v">{counts.rounds}</div>
          </div>
          <div className="stat">
            <div className="k">раздумий</div>
            <div className="v">{counts.reasoning}</div>
          </div>
          <div className="stat">
            <div className="k">вызовов</div>
            <div className="v">{counts.tools}</div>
          </div>
          <div className="stat">
            <div className="k">ответов</div>
            <div className="v">{counts.answers}</div>
          </div>
        </div>

        {p.settings && (
          <div className="section-label" style={{ padding: "0" }}>
            Контекст
          </div>
        )}
        {p.settings && (
          <div className="stat">
            <div className="k">бюджет окна</div>
            <div className="v">{group(p.settings.context_budget_tokens)} ток.</div>
          </div>
        )}
      </div>
    </aside>
  );
}

function countBlocks(blocks: Block[]) {
  return {
    rounds: blocks.filter((b) => b.kind === "round").length,
    reasoning: blocks.filter((b) => b.kind === "reasoning").length,
    tools: blocks.filter((b) => b.kind === "tool").length,
    answers: blocks.filter((b) => b.kind === "answer").length,
  };
}
