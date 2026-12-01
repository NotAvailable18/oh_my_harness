import { describe, expect, it } from "vitest";
import { diffCounts, diffLines, trimDiff } from "./diff";

describe("diffLines", () => {
  it("замена одной строки в середине", () => {
    const d = diffLines("a\nb\nc", "a\nB\nc");
    expect(d).not.toBeNull();
    expect(d!.filter((x) => x.kind === "del").map((x) => x.text)).toEqual(["b"]);
    expect(d!.filter((x) => x.kind === "add").map((x) => x.text)).toEqual(["B"]);
  });

  it("добавление и удаление сохраняют порядок ctx/del/add", () => {
    const d = diffLines("one\ntwo\nthree", "one\ntwo\nx\nthree");
    expect(d!.map((x) => `${x.kind}:${x.text}`)).toEqual([
      "ctx:one",
      "ctx:two",
      "add:x",
      "ctx:three",
    ]);
  });

  it("identical → только ctx", () => {
    const d = diffLines("x\ny", "x\ny");
    expect(diffCounts(d!)).toEqual({ del: 0, add: 0 });
  });

  it("слишком большие куски → null", () => {
    const big = Array.from({ length: 401 }, (_, i) => `l${i}`).join("\n");
    expect(diffLines(big, "x")).toBeNull();
  });
});

describe("trimDiff", () => {
  it("срезает длинныеctx-промежутки между правками до метки «пропущено»", () => {
    const a = Array.from({ length: 30 }, (_, i) => `l${i}`);
    const b = a.slice();
    b[0] = "L0";
    b[29] = "L29";
    const d = diffLines(a.join("\n"), b.join("\n"))!;
    const t = trimDiff(d, 2);
    expect(t.some((x) => x.text.includes("пропущено"))).toBe(true);
    expect(t.some((x) => x.kind === "del" && x.text === "l0")).toBe(true);
    expect(t.some((x) => x.kind === "add" && x.text === "L0")).toBe(true);
    expect(t.some((x) => x.kind === "add" && x.text === "L29")).toBe(true);
  });
});
