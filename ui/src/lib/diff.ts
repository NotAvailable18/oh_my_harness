export type DiffLine = { kind: "ctx" | "del" | "add"; text: string };

/** Больше этих строк не диффим (LCS O(n·m)) — карточка покажет «было/стало» укороченно. */
export const DIFF_MAX_LINES = 400;

/** Построчный дифф old → new через LCS. null, если куски слишком большие. */
export function diffLines(oldText: string, newText: string): DiffLine[] | null {
  const a = oldText.split("\n");
  const b = newText.split("\n");
  if (a.length > DIFF_MAX_LINES || b.length > DIFF_MAX_LINES) return null;
  const n = a.length;
  const m = b.length;
  const dp: Uint32Array[] = [];
  for (let i = 0; i <= n; i++) dp.push(new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }
  const out: DiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      out.push({ kind: "ctx", text: a[i] });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      out.push({ kind: "del", text: a[i] });
      i++;
    } else {
      out.push({ kind: "add", text: b[j] });
      j++;
    }
  }
  while (i < n) out.push({ kind: "del", text: a[i++] });
  while (j < m) out.push({ kind: "add", text: b[j++] });
  return out;
}

/** Сжать дифф: только изменённые блоки плюс N строк контекста; промежутки — метка. */
export function trimDiff(lines: DiffLine[], context = 2): DiffLine[] {
  const keep = new Set<number>();
  lines.forEach((l, idx) => {
    if (l.kind === "ctx") return;
    for (let k = Math.max(0, idx - context); k <= Math.min(lines.length - 1, idx + context); k++) keep.add(k);
  });
  const out: DiffLine[] = [];
  let skipped = 0;
  lines.forEach((l, idx) => {
    if (keep.has(idx)) {
      if (skipped > 0) {
        out.push({ kind: "ctx", text: `… пропущено ${skipped} строк` });
        skipped = 0;
      }
      out.push(l);
    } else {
      skipped++;
    }
  });
  if (skipped > 0) out.push({ kind: "ctx", text: `… пропущено ${skipped} строк` });
  return out;
}

/** Сколько строк удалено/добавлено (для подписи в карточке). */
export function diffCounts(lines: DiffLine[]): { del: number; add: number } {
  let del = 0;
  let add = 0;
  for (const l of lines) {
    if (l.kind === "del") del++;
    else if (l.kind === "add") add++;
  }
  return { del, add };
}
