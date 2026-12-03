import { describe, expect, it } from "vitest";
import { escapeHtml, highlight, tooBig } from "./highlight";

describe("подсветка файлов", () => {
  it("разбирает комментарий, строку, ключевое слово и число", () => {
    const html = highlight('fn main() { // тест\nlet x = "текст"; let n = 42; }');
    expect(html).toContain('<span class="hl c">// тест</span>');
    expect(html).toContain('<span class="hl s">"текст"</span>');
    expect(html).toContain('<span class="hl k">fn</span>');
    expect(html).toContain('<span class="hl n">42</span>');
  });

  it("html-спецсимволы экранируются, разметка из файла не проходит", () => {
    const html = highlight('let x = "<script>alert(1)</script>";');
    expect(html).toContain("&lt;script&gt;");
    expect(html).not.toContain("<script>");
  });

  it("подсветка — строка; большой файл помечается", () => {
    expect(typeof highlight("fn a() {}")).toBe("string");
    expect(tooBig("a\n".repeat(500))).toBe(true);
    expect(tooBig("a\nb\nc")).toBe(false);
    expect(escapeHtml("a&b")).toBe("a&amp;b");
  });
});
