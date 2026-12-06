import { describe, expect, it } from "vitest";
import { atTail, midLabel } from "./completion";
import { mockBackend } from "./bridge";

describe("atTail — триггер @-автодополнения", () => {
  it("срабатывает в начале строки и после пробела", () => {
    expect(atTail("@ses")).toEqual({ token: "ses", start: 0 });
    expect(atTail("файл @src/ses")).toEqual({ token: "src/ses", start: 5 });
    expect(atTail("текст @")).toEqual({ token: "", start: 6 });
    expect(atTail("@")).toEqual({ token: "", start: 0 });
  });

  it("срабатывает после открывающей скобки", () => {
    expect(atTail("( @src/main")).toEqual({ token: "src/main", start: 2 });
  });

  it("НЕ срабатывает внутри e-mail и слов", () => {
    expect(atTail("user@example.com")).toBeNull();
    expect(atTail("a@b")).toBeNull();
    expect(atTail("mail:ivan@host")).toBeNull();
  });

  it("вторая @ закрывает токен: `@a@b` не триггер", () => {
    expect(atTail("@a@b")).toBeNull();
    expect(atTail("@a @b")).toEqual({ token: "b", start: 3 });
  });

  it("токен не содержит пробелов: `@a b` — не триггер", () => {
    expect(atTail("@a b")).toBeNull();
  });

  it("пустая строка и обычный текст — null", () => {
    expect(atTail("")).toBeNull();
    expect(atTail("просто сообщение")).toBeNull();
  });
});

describe("midLabel — усечение длинных путей", () => {
  it("короткий путь не меняется", () => {
    expect(midLabel("src/session.rs")).toBe("src/session.rs");
  });

  it("длинный путь режется по центру, середина — многоточие", () => {
    const long = "some/very/deep/project/path/to/components/Chat/completion/file.ts";
    const label = midLabel(long);
    expect(label.length).toBeLessThanOrEqual(42);
    expect(label).toContain("…");
    expect(label.startsWith(long.slice(0, 20))).toBe(true);
    expect(label.endsWith(long.slice(long.length - 15))).toBe(true);
  });
});

describe("mock filesSearch (@-автодополнение в тест-режиме)", () => {
  it("@ses находит src/session.rs и не находит мусор", async () => {
    const b = mockBackend();
    const hits = await b.filesSearch("ses", "ws-demo1");
    const paths = hits.map((h) => h.path);
    expect(paths).toContain("src/session.rs");
    expect(paths.some((p) => p.startsWith("target/"))).toBe(false);
    expect(paths.some((p) => p.startsWith("node_modules/"))).toBe(false);
    expect(paths).not.toContain("Cargo.lock");
  });

  it("пустой запрос — список по алфавиту без мусора (как в Rust-индексе)", async () => {
    const b = mockBackend();
    const hits = await b.filesSearch("", "ws-demo1");
    expect(hits.length).toBeGreaterThan(0);
    expect(hits[0].score).toBe(0);
    expect(hits.map((h) => h.path)).toEqual([...hits.map((h) => h.path)].sort());
  });

  it("запрос без совпадений — пустой список, без паники", async () => {
    const b = mockBackend();
    expect(await b.filesSearch("zzzqqq", "ws-demo1")).toEqual([]);
  });
});