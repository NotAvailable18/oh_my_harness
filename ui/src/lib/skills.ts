// Скилы на фронте: только отображение и вспомогательный разбор — вся логика
// (реестр, загрузка, валидация) живёт в Rust; сюда вынесены чистые хелперы,
// которые нужны UI и юнит-тестам.
import type { SkillEntry } from "../types";

/** Минимальный разбор frontmatter SKILL.md (тот же YAML-подмножество, что в Rust:
 *  `key: value` и списки `- item` под `requires_tools` / `requires_mcp`). */
export interface SkillFrontmatter {
  name?: string;
  description?: string;
  requires_tools?: string[];
  requires_mcp?: string[];
  /** frontmatter отсутствует или не разбирается */
  error?: string;
}

export function parseSkillFrontmatter(content: string): SkillFrontmatter {
  const m = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content);
  if (!m) return { error: "нет frontmatter: файл должен начинаться с блока ---…---" };
  const fm: SkillFrontmatter = {};
  let listKey: "requires_tools" | "requires_mcp" | null = null;
  for (const raw of m[1].split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const item = /^-\s*(.+)$/.exec(line);
    if (item && listKey) {
      (fm[listKey] ??= []).push(item[1].trim().replace(/^["']|["']$/g, ""));
      continue;
    }
    const kv = /^([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(.*)$/.exec(line);
    if (!kv) continue;
    const [, key, value] = kv;
    const val = value.trim().replace(/^["']|["']$/g, "");
    if (key === "name") fm.name = val;
    else if (key === "description") fm.description = val;
    else if (key === "requires_tools") {
      fm.requires_tools = val ? splitList(val) : [];
      listKey = "requires_tools";
    } else if (key === "requires_mcp") {
      fm.requires_mcp = val ? splitList(val) : [];
      listKey = "requires_mcp";
    } else {
      listKey = null;
    }
  }
  return fm;
}

/** `a, b, c` или `[a, b, c]` → ["a","b","c"] */
function splitList(val: string): string[] {
  return val
    .replace(/^\[/, "")
    .replace(/\]$/, "")
    .split(",")
    .map((s) => s.trim().replace(/^["']|["']$/g, ""))
    .filter(Boolean);
}

/** Кандидат всплывающей подсказки `/` в поле ввода. */
export interface SlashCandidate {
  /** что вставляется: `/name` (скил) или `/skill NAME` (команда с аргументом) */
  cmd: string;
  desc: string;
  kind: "cmd" | "skill";
}

/** Статические команды харнесса — те же, что знает REPL. */
export const SLASH_STATIC: SlashCandidate[] = [
  { cmd: "/compact", desc: "сжать контекст в конспект", kind: "cmd" },
  { cmd: "/clear", desc: "очистить чат", kind: "cmd" },
  { cmd: "/help", desc: "список команд", kind: "cmd" },
  { cmd: "/skill NAME", desc: "загрузить скил в контекст", kind: "cmd" },
  { cmd: "/skills", desc: "менеджер скилов", kind: "cmd" },
];

/** Кандидаты для popup по набранному хвосту `/токен`: сначала команды, потом скилы
 *  (с ошибочным frontmatter скил не предлагается — агент его всё равно не видит). */
export function slashCandidates(input: string, skills: SkillEntry[]): SlashCandidate[] {
  const q = input.replace(/^\//, "").toLowerCase();
  const all: SlashCandidate[] = [
    ...SLASH_STATIC,
    ...skills
      .filter((s) => !s.error)
      .map((s) => ({ cmd: `/${s.name}`, desc: s.description || s.scopeLabel, kind: "skill" as const })),
  ];
  if (!q) return all;
  return all.filter((c) => c.cmd.slice(1).toLowerCase().includes(q));
}

/** Хвост `/…` в конце строки: `/` в начале строки или после пробела. */
export function slashTail(value: string): { token: string; start: number } | null {
  const m = /(^|\s)\/([^\s/]*)$/.exec(value);
  if (!m) return null;
  return { token: m[2], start: value.length - m[2].length - 1 };
}