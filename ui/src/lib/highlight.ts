// Подсветка в обзоре файлов: маленький лексический разбор (комментарии, строки,
// ключевые слова, числа, имена) — без внешних зависимостей и без полного парсера.

export function escapeHtml(s: string): string {
  return s.replace(/[&<>]/g, (c) => (c === "&" ? "&amp;" : c === "<" ? "&lt;" : "&gt;"));
}

const RE = new RegExp(
  [
    "(\\/\\/[^\\n]*|#[^\\n]*|\\/\\*[\\s\\S]*?\\*)", // 1 комментарий
    "(\"(?:[^\"\\\\\\n]|\\\\.)*\"|'(?:[^'\\\\\\n]|\\\\.)*'|`(?:[^`\\\\]|\\\\.)*`)", // 2 строка
    "\\b(fn|let|mut|pub|struct|enum|impl|async|await|if|else|for|while|match|return|break|continue|const|var|class|def|import|from|export|use|crate|self|package|func|type|interface)\\b", // 3 ключевое
    "\\b(\\d+(?:\\.\\d+)?)\\b", // 4 число
    "\\b([A-Z][A-Za-z0-9_]{2,})\\b", // 5 имя типа
  ].join("|"),
  "g"
);

/** html для <pre class="code">; спаны только с классами hl c/s/k/n/t */
export function highlight(code: string): string {
  let out = "";
  let last = 0;
  for (const m of code.matchAll(RE)) {
    const i = m.index ?? 0;
    out += escapeHtml(code.slice(last, i));
    const cls = m[1] ? "c" : m[2] ? "s" : m[3] ? "k" : m[4] ? "n" : "t";
    out += `<span class="hl ${cls}">${escapeHtml(m[0])}</span>`;
    last = i + m[0].length;
  }
  out += escapeHtml(code.slice(last));
  return out;
}

/** файл слишком большой для подсветки целиком — показываем начало */
export function tooBig(text: string, maxLines = 400): boolean {
  return text.split("\n").length > maxLines;
}
