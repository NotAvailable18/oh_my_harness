import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { useRef } from "react";
import MessageNav, { navAnchorId, snippet, type NavEntry } from "./MessageNav";

const entries: NavEntry[] = [
  { id: "1", role: "user", text: "Первый вопрос\nс переносом строки" },
  { id: "2", role: "answer", text: "Ответ. ".repeat(30) },
  { id: "3", role: "question", text: "Уточнить?" },
];

/** хост с настоящей прокручивающейся областью — как в Chat/SecretaryPanel */
function Harness({ items }: { items: NavEntry[] }) {
  const scroller = useRef<HTMLDivElement>(null);
  return (
    <div>
      <div ref={scroller} style={{ height: 100, overflowY: "auto" }} />
      <MessageNav entries={items} scroller={scroller} />
    </div>
  );
}

describe("MessageNav: навигация по сообщениям сессии", () => {
  it("пустой список — компонент не рисуется", () => {
    const { container } = render(<Harness items={[]} />);
    expect(container.querySelector(".mnav")).toBeNull();
  });

  it("рельс: точка на каждое сообщение, кликом переходим", () => {
    const { container } = render(<Harness items={entries} />);
    const dots = container.querySelectorAll(".mnav-dot");
    expect(dots.length).toBe(3);
    expect(dots[0].className).toContain("u"); // пользовательские чуть светлее
    fireEvent.click(dots[1]);
    expect(dots[1].className).toContain("on");
  });

  it("кнопка ☰ открывает список карточек со сниппетами", () => {
    const { container } = render(<Harness items={entries} />);
    fireEvent.click(container.querySelector(".mnav-toggle")!);
    const items = container.querySelectorAll(".mnav-item");
    expect(items.length).toBe(3);
    expect(items[0].textContent).toContain("Первый вопрос с переносом строки");
    expect(items[1].textContent).toContain("…"); // длинный ответ обрезан
    expect(items[1].textContent).toContain("2 · ответ");
    // клик по карточке закрывает список
    fireEvent.click(items[2]);
    expect(container.querySelector(".mnav-list")).toBeNull();
  });

  it("шаги ↑/↓ двигают активную запись; без активной ↓ берёт первую", () => {
    const { container } = render(<Harness items={entries} />);
    const dots = () => container.querySelectorAll(".mnav-dot");
    fireEvent.click(container.querySelectorAll(".mnav-step")[1]); // ↓
    expect(dots()[0].className).toContain("on");
    fireEvent.click(container.querySelectorAll(".mnav-step")[1]); // ↓
    expect(dots()[1].className).toContain("on");
    fireEvent.click(container.querySelectorAll(".mnav-step")[0]); // ↑
    expect(dots()[0].className).toContain("on");
  });

  it("сниппет и якорь: одна строка, потолок 140 символов", () => {
    expect(snippet("a\nb  c")).toBe("a b c");
    expect(snippet("x".repeat(200))).toHaveLength(141);
    expect(navAnchorId("42")).toBe("nav-a-42");
  });
});