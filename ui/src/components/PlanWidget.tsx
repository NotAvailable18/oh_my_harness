import { useState } from "react";
import type { PlanStep, PlanStepStatus, PlanSummary } from "../types";

/**
 * Виджет плана сессии («To-dos») — сворачиваемый аккордеон по референсу:
 * шапка (иконка чеклиста + сводка «1 in progress · 5 pending») и список шагов
 * ○ pending / ● doing / ✓ done / — skipped. Состояние сворачивания — локально.
 */
export default function PlanWidget({ steps, summary }: { steps: PlanStep[]; summary: PlanSummary }) {
  let openInitial = true;
  try {
    openInitial = localStorage.getItem("moh.plan.open") !== "0";
  } catch {
    /* тест-среда */
  }
  const [open, setOpen] = useState(openInitial);
  const toggle = () => {
    const v = !open;
    setOpen(v);
    try {
      localStorage.setItem("moh.plan.open", v ? "1" : "0");
    } catch {
      /* ignore */
    }
  };

  const parts: string[] = [];
  if (summary.doing > 0) parts.push(`${summary.doing} in progress`);
  if (summary.pending > 0) parts.push(`${summary.pending} pending`);
  if (summary.done > 0) parts.push(`${summary.done} done`);

  // «doing» — кружащийся жёлтый круг: статичные жёлтые точки сливались
  // с зелёными ✓, анимация однозначно читается как «делается сейчас»
  const mark = (s: PlanStepStatus) =>
    s === "doing" ? (
      <span className="plan-spin" title="выполняется сейчас" aria-label="выполняется сейчас" />
    ) : s === "done" ? (
      "✓"
    ) : s === "skipped" ? (
      "—"
    ) : (
      "○"
    );

  return (
    <div className={`plan-widget ${open ? "open" : "closed"}`}>
      <button className="plan-head" onClick={toggle} title={open ? "свернуть" : "развернуть"}>
        <span className="plan-ico">☑</span>
        <span className="plan-title">To-dos</span>
        <span className="plan-sum">{parts.join(" · ") || "нет шагов"}</span>
        <span className={`plan-chev ${open ? "up" : ""}`}>⌄</span>
      </button>
      {open && (
        <ul className="plan-list">
          {steps.map((s) => (
            <li key={s.position} className={`plan-step st-${s.status}`}>
              <span className="plan-mark">{mark(s.status)}</span>
              <span className="plan-text">
                {s.title}
                {s.note ? <span className="plan-note"> · {s.note}</span> : null}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
