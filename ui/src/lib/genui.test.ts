import { describe, expect, it } from "vitest";
import { compileExpr, splitSegments, validateSpec } from "./genui";

describe("разбор fence-блоков в ответе", () => {
  it("текст без fence — один текстовый сегмент", () => {
    const segs = splitSegments("просто текст\nв две строки");
    expect(segs).toHaveLength(1);
    expect(segs[0].kind).toBe("text");
  });

  it("закрытый fence moh-ui и dsh-ui — сегмент карточки со спекой", () => {
    for (const tag of ["moh-ui", "dsh-ui", "DSH-UI"]) {
      const text = `до\n\`\`\`${tag}\n{"items":[{"type":"text","content":"привет"}]}\n\`\`\`\nпосле`;
      const segs = splitSegments(text);
      expect(segs.map((s) => s.kind)).toEqual(["text", "ui", "text"]);
      const ui = segs[1];
      if (ui.kind !== "ui") throw new Error("неверный тип сегмента");
      expect(ui.complete).toBe(true);
      expect(ui.spec?.items[0]).toMatchObject({ type: "text", content: "привет" });
      expect(segs[0].kind === "text" && segs[0].text).toContain("до");
      expect(segs[2].kind === "text" && segs[2].text).toContain("после");
    }
  });

  it("JSON на строке открытия fence — всё равно сегмент карточки", () => {
    const text =
      'текст\n```moh-ui {"items":[{"type":"text","content":"ok"}]}\n```\nпосле';
    const segs = splitSegments(text);
    expect(segs.map((s) => s.kind)).toEqual(["text", "ui", "text"]);
    const ui = segs[1];
    if (ui.kind !== "ui") throw new Error("неверный тип сегмента");
    expect(ui.complete).toBe(true);
    expect(ui.spec?.items[0]).toMatchObject({ type: "text", content: "ok" });
  });

  it("незакрытый fence во время стрима — плейсхолдер, без спеки", () => {
    const segs = splitSegments('текст\n```moh-ui\n{"items":[{"type":"tex');
    expect(segs).toHaveLength(2);
    const ui = segs[1];
    expect(ui.kind).toBe("ui");
    if (ui.kind !== "ui") throw new Error("неверный тип");
    expect(ui.complete).toBe(false);
    expect(ui.spec).toBeUndefined();
  });

  it("битый JSON — сегмент с предупреждениями, без спеки", () => {
    const segs = splitSegments('```moh-ui\n{"items": [}\n```');
    const ui = segs[0];
    if (ui.kind !== "ui") throw new Error("неверный тип");
    expect(ui.complete).toBe(true);
    expect(ui.spec).toBeUndefined();
    expect(ui.warnings.length).toBeGreaterThan(0);
  });

  it("похожий, но чужой маркер — обычный текст", () => {
    const segs = splitSegments("```dsh-ui-extended\n{}\n```");
    expect(segs.every((s) => s.kind === "text")).toBe(true);
  });
});

describe("валидация спеки", () => {
  it("неизвестный тип — пропуск с предупреждением", () => {
    const { spec, warnings } = validateSpec('{"items":[{"type":"echart","preset":"bar"},{"type":"text","content":"ок"}]}');
    expect(warnings.join(" ")).toContain("echart");
    expect(spec?.items).toHaveLength(1);
    expect(spec?.items[0].type).toBe("text");
  });

  it("таблица без rows — пропуск с причиной", () => {
    const { spec, warnings } = validateSpec('{"items":[{"type":"table","columns":["a"]}]}');
    expect(spec?.items ?? []).toHaveLength(0);
    expect(warnings.join(" ")).toContain("rows");
  });

  it("callout требует content, не text", () => {
    const { spec, warnings } = validateSpec('{"items":[{"type":"callout","text":"привет"}]}');
    expect(spec?.items ?? []).toHaveLength(0);
    expect(warnings.join(" ")).toContain("content");
  });

  it("вложенные items проходят рекурсивно", () => {
    const { spec } = validateSpec('{"items":[{"type":"card","title":"c","items":[{"type":"list","items":["a","b"]}]}]}');
    const card = spec?.items[0];
    expect(card?.type).toBe("card");
    expect(Array.isArray(card?.items)).toBe(true);
  });
});

describe("evalor выражений plot", () => {
  it("арифметика, степени и функции", () => {
    expect(compileExpr("x^2").fn(3, {})).toBe(9);
    expect(compileExpr("2*x + sin(0)").fn(4, {})).toBe(8);
    expect(compileExpr("pi").fn(0, {})).toBeCloseTo(Math.PI);
  });

  it("параметры берутся извне", () => {
    expect(compileExpr("a*x").fn(2, { a: 5 })).toBe(10);
  });

  it("1/x не ошибка разбора (NaN лишь при x=0)", () => {
    const c = compileExpr("1/x");
    expect(c.error).toBeUndefined();
    expect(c.fn(2, {})).toBe(0.5);
  });

  it("неизвестная функция и мусор — ошибка", () => {
    expect(compileExpr("nope(x)").error).toBeDefined();
    expect(compileExpr("2 +").error).toBeDefined();
    expect(compileExpr("").error).toBeDefined();
  });

  it("вызов JS-кода невозможен: скобочки и запятые только внутри выражения", () => {
    expect(compileExpr("alert(1)").error).toBeDefined();
    expect(compileExpr("max(1,2)").fn(0, {})).toBe(2);
  });
});
