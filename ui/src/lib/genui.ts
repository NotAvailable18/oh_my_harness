/** GenUI: разбор fence-блоков в ответе модели и валидация спецификации.
 *  Язык карточек совместим с dsh-genui (fence `dsh-ui`), Moh принимает и `moh-ui`.
 *  Парсер потоковый: незакрытый fence — сегмент complete:false (плейсхолдер),
 *  битый JSON — сегмент с ошибками (рендер как код-блок с предупреждением). */

export type UiNode = { type: string; [k: string]: unknown };
export type UiSpec = { title?: string; gap?: number; items: UiNode[] };

export interface SegText {
  kind: "text";
  text: string;
}
export interface SegUi {
  kind: "ui";
  raw: string;
  complete: boolean;
  spec?: UiSpec;
  warnings: string[];
}
export type Segment = SegText | SegUi;

/** Маркеры fence: Accept both Moh and DSH tags, case-insensitive. */
const TAGS = ["dsh-ui", "moh-ui"];

/** Разбивает текст ответа на чередующиеся «текст | карточка» сегменты. */
export function splitSegments(text: string): Segment[] {
  const segs: Segment[] = [];
  let pos = 0;
  for (;;) {
    // самое раннее вхождение任何一个 opening-маркера
    let open = -1;
    let tagLen = 0;
    const lower = text.toLowerCase();
    for (const tag of TAGS) {
      const i = lower.indexOf("```" + tag, pos);
      if (i >= 0 && (open < 0 || i < open)) {
        open = i;
        tagLen = 3 + tag.length;
      }
    }
    if (open < 0) break;
    // строка открытия: после тега допустимы пробелы/пунктуация до конца строки
    let lineEnd = text.indexOf("\n", open);
    if (lineEnd < 0) lineEnd = text.length;
    const head = text.slice(open + tagLen, lineEnd);
    // модель иногда печатает JSON на той же строке, что и тег fence
    // («```moh-ui {"items":…») — тело тогда начинается сразу после тега.
    const headTrim = head.trim();
    const sameLine = headTrim.length > 0 && /^[[{]/.test(headTrim);
    if (!sameLine && !/^[>:\s]*$/.test(head)) {
      // не наш fence-маркер (например, ```dsh-ui-foo) — пропускаем вхождение
      pos = open + tagLen;
      continue;
    }
    if (open > pos) segs.push({ kind: "text", text: text.slice(pos, open) });
    const bodyStart = sameLine ? open + tagLen : lineEnd + 1;
    const close = text.indexOf("\n```", bodyStart);
    if (close < 0) {
      // стримится: показываем плейсхолдер, сырой текст копим для валидации после закрытия
      segs.push({ kind: "ui", raw: text.slice(bodyStart), complete: false, warnings: [] });
      pos = text.length;
      break;
    }
    const raw = text.slice(bodyStart, close);
    const { spec, warnings } = validateSpec(raw);
    segs.push({ kind: "ui", raw, complete: true, spec, warnings });
    pos = close + 4;
  }
  if (pos < text.length) segs.push({ kind: "text", text: text.slice(pos) });
  return segs;
}

/** Типы, которые рендерит Moh v1. Остальные (echart, diagram, map, icon-набор…)
 *  validator выбрасывает с предупреждением — модель получит понятную причину. */
export const SUPPORTED_TYPES = new Set([
  "text", "row", "col", "grid", "card", "carousel", "divider", "spacer", "arrow", "hero",
  "stat", "badge", "progress", "list", "table", "keyvalue", "avatar", "image", "image-group",
  "audio", "video", "timeline", "file-tree", "breadcrumb", "diff", "json", "code", "callout",
  "steps", "blocks", "chart", "plot", "svg", "mermaid", "scene3d", "quiz",
  "button", "input", "select", "checkbox", "radio", "switch", "slider", "textarea",
  "tabs", "accordion", "copy", "link", "submit",
]);

const MAX_NODES = 200;
const MAX_DEPTH = 8;

/** Валидирует JSON-спеку: возвращает spec либо undefined + список предупреждений. */
export function validateSpec(raw: string): { spec?: UiSpec; warnings: string[] } {
  const warnings: string[] = [];
  let root: unknown;
  try {
    root = JSON.parse(raw);
  } catch (e) {
    return { warnings: [`JSON не разобрался: ${(e as Error).message}`] };
  }
  if (typeof root !== "object" || root === null || Array.isArray(root)) {
    return { warnings: ["корень спецификации — объект {items:[…]}"] };
  }
  const r = root as Record<string, unknown>;
  if (!Array.isArray(r.items)) return { warnings: ["нет массива items"] };
  let count = 0;
  const walk = (nodes: unknown[], depth: number): UiNode[] => {
    const out: UiNode[] = [];
    for (const n of nodes) {
      if (count >= MAX_NODES) {
        warnings.push(`обрезано: больше ${MAX_NODES} узлов`);
        return out;
      }
      if (typeof n !== "object" || n === null || Array.isArray(n)) {
        warnings.push("узел — не объект");
        continue;
      }
      const node = n as UiNode;
      const t = node.type;
      if (typeof t !== "string") {
        warnings.push("узел без type — пропущен");
        continue;
      }
      if (!SUPPORTED_TYPES.has(t)) {
        warnings.push(`тип «${t}» не поддерживается в Moh v1 — пропущен`);
        continue;
      }
      const problem = requiredProblem(t, node);
      if (problem) {
        warnings.push(`${t}: ${problem} — пропущен`);
        continue;
      }
      count++;
      if (depth >= MAX_DEPTH) {
        warnings.push("глубина вложенности превышена — ветка обрезана");
        out.push(node);
        continue;
      }
      const clean = { ...node };
      for (const key of ["items", "tabs", "details"] as const) {
        const v = clean[key];
        if (Array.isArray(v)) (clean as Record<string, unknown>)[key] = walk(v, depth + 1);
      }
      out.push(clean);
    }
    return out;
  };
  const items = walk(r.items as unknown[], 0);
  if (!items.length) return { warnings: warnings.length ? warnings : ["спека пуста"] };
  const spec: UiSpec = { items };
  if (typeof r.title === "string") spec.title = r.title;
  if (typeof r.gap === "number") spec.gap = r.gap;
  return { spec, warnings };
}

/** Обязательные поля по типам: строка с сутью проблемы либо null. */
function requiredProblem(t: string, n: UiNode): string | null {
  const s = (k: string) => typeof n[k] === "string" && (n[k] as string).length > 0;
  const arr = (k: string) => Array.isArray(n[k]);
  const num = (k: string) => typeof n[k] === "number" && Number.isFinite(n[k] as number);
  switch (t) {
    case "text":
      return s("content") ? null : "нет content";
    case "row":
    case "col":
    case "grid":
    case "card":
    case "carousel":
      return arr("items") || (t === "card" && s("title")) ? null : "нет items";
    case "callout":
      return s("content") ? null : "нет content";
    case "list":
    case "timeline":
    case "file-tree":
    case "breadcrumb":
    case "image-group":
      return arr("items") ? null : "нет items";
    case "table":
      return arr("columns") && arr("rows") ? null : "нужны columns и rows";
    case "keyvalue":
      return arr("pairs") ? null : "нужен pairs";
    case "stat":
      return s("label") && (s("value") || num("value")) ? null : "нужны label и value";
    case "progress":
      return num("value") ? null : "нужен value 0–100";
    case "badge":
      return s("label") || s("text") ? null : "нет label";
    case "steps":
      return arr("steps") ? null : "нужен steps";
    case "blocks":
      return arr("rows") ? null : "нужен rows";
    case "avatar":
      return s("name") ? null : "нет name";
    case "image":
    case "audio":
    case "video":
      return typeof n.src === "string" && (n.src as string).length ? null : "нет src";
    case "diff":
      return arr("diffs") ? null : "нужен diffs";
    case "json":
      return n.value !== undefined || n.content !== undefined ? null : "нет value";
    case "code":
      return typeof n.code === "string" ? null : "нет code";
    case "link":
      return s("label") ? null : "нет label";
    case "chart":
      return (n.kind === "bars" || n.kind === "line" || n.kind === "donut") && arr("data")
        ? null
        : "нужны kind bars|line|donut и data";
    case "plot":
      return arr("series") ? null : "нужен series";
    case "svg":
      return typeof n.code === "string" && (n.code as string).length ? null : "нет code";
    case "mermaid":
      return typeof n.code === "string" && (n.code as string).length ? null : "нет code";
    case "scene3d":
      return arr("meshes") ? null : "нужен meshes";
    case "quiz":
      return s("question") && arr("options") ? null : "нужны question и options";
    case "button":
    case "submit":
      return s("label") ? null : "нет label";
    case "input":
    case "textarea":
    case "slider":
    case "switch":
    case "checkbox":
      return s("label") ? null : "нет label";
    case "select":
    case "radio":
      return s("label") && arr("options") ? null : "нужны label и options";
    case "tabs":
      return arr("tabs") ? null : "нужен tabs";
    case "accordion":
      return arr("items") ? null : "нужен items";
    case "copy":
      return typeof n.text === "string" ? null : "нет text";
    default:
      return null;
  }
}

/** Безопасный evalor выражений для plot: числа, x, параметры, whitelist-функции.
 *  Разбор в AST рекурсивным спуском — без new Function: код модели не исполняется как JS.
 *  Неизвестные идентификаторы считаются параметрами (значение прилетает извне). */
type Ast =
  | { k: "num"; v: number }
  | { k: "var"; name: string }
  | { k: "neg"; a: Ast }
  | { k: "bin"; op: "+" | "-" | "*" | "/" | "%" | "^"; a: Ast; b: Ast }
  | { k: "call"; name: string; args: Ast[] };

const FUNCS: Record<string, (...a: number[]) => number> = {
  sin: Math.sin, cos: Math.cos, tan: Math.tan, asin: Math.asin, acos: Math.acos,
  atan: Math.atan, sqrt: Math.sqrt, cbrt: Math.cbrt, exp: Math.exp, log: Math.log,
  ln: Math.log, abs: Math.abs, floor: Math.floor, ceil: Math.ceil, round: Math.round,
  min: Math.min, max: Math.max, pow: Math.pow,
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E, tau: Math.PI * 2 };

export function compileExpr(expr: string): { fn: (x: number, params: Record<string, number>) => number; error?: string } {
  const src = expr.replace(/\s+/g, "");
  let i = 0;
  const peek = () => src[i];
  function primary(): Ast {
    const c = peek();
    if (c === "(") {
      i++;
      const a = sum();
      if (peek() !== ")") throw new Error("ожидалась )");
      i++;
      return a;
    }
    if (c === "-" || c === "+") {
      i++;
      const a = primary();
      return c === "-" ? { k: "neg", a } : a;
    }
    if (/[0-9.]/.test(c ?? "")) {
      const start = i;
      while (i < src.length && /[0-9.]/.test(src[i])) i++;
      const v = Number(src.slice(start, i));
      if (!Number.isFinite(v)) throw new Error("число не разобралось");
      return { k: "num", v };
    }
    if (/[a-zA-Z]/.test(c ?? "")) {
      const start = i;
      while (i < src.length && /[a-zA-Z]/.test(src[i])) i++;
      const name = src.slice(start, i);
      if (peek() === "(") {
        i++;
        const args: Ast[] = [];
        if (peek() !== ")") {
          for (;;) {
            args.push(sum());
            if (peek() === ",") { i++; continue; }
            break;
          }
        }
        if (peek() !== ")") throw new Error("ожидалась ) у функции");
        i++;
        if (!FUNCS[name]) throw new Error(`функция «${name}» неизвестна`);
        return { k: "call", name, args };
      }
      return { k: "var", name };
    }
    throw new Error(`неожиданный символ «${c ?? "конец"}»`);
  }
  function power(): Ast {
    const a = primary();
    if (peek() === "^") {
      i++;
      return { k: "bin", op: "^", a, b: power() };
    }
    return a;
  }
  function term(): Ast {
    let a = power();
    for (;;) {
      const c = peek();
      if (c === "*" || c === "/" || c === "%") {
        i++;
        a = { k: "bin", op: c as "*" | "/" | "%", a, b: power() };
      } else return a;
    }
  }
  function sum(): Ast {
    let a = term();
    for (;;) {
      const c = peek();
      if (c === "+" || c === "-") {
        i++;
        a = { k: "bin", op: c as "+" | "-", a, b: term() };
      } else return a;
    }
  }
  try {
    if (!src.length) throw new Error("пустое выражение");
    const ast = sum();
    if (i < src.length) throw new Error(`хвост «${src.slice(i)}»`);
    const evalAst = (a: Ast, x: number, p: Record<string, number>): number => {
      switch (a.k) {
        case "num": return a.v;
        case "neg": return -evalAst(a.a, x, p);
        case "var":
          if (a.name === "x") return x;
          if (a.name in CONSTS) return CONSTS[a.name];
          return p[a.name] ?? NaN;
        case "bin": {
          const l = evalAst(a.a, x, p);
          const r = evalAst(a.b, x, p);
          switch (a.op) {
            case "+": return l + r;
            case "-": return l - r;
            case "*": return l * r;
            case "/": return l / r;
            case "%": return l % r;
            case "^": return Math.pow(l, r);
          }
          break;
        }
        case "call": return FUNCS[a.name](...a.args.map((t) => evalAst(t, x, p)));
      }
    };
    return { fn: (x, p) => evalAst(ast, x, p) };
  } catch (e) {
    return { fn: () => NaN, error: (e as Error).message };
  }
}
