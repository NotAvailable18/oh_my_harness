import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { ContentPreview, EditDiff, OutputView, stopText } from "./Chat";

describe("вывод инструмента в карточке", () => {
  it("короткий вывод показан целиком без кнопки", () => {
    render(<OutputView text={"одна\nдве\nтри"} />);
    expect(screen.getAllByText(/одна/).length).toBe(1);
    expect(screen.queryByText(/ещё .* строк/)).toBeNull();
  });

  it("длинный вывод — начало, кнопка «ещё N строк», конец; по кнопке — всё", () => {
    const lines = Array.from({ length: 40 }, (_, i) => `строка ${i + 1}`);
    const { container } = render(<OutputView text={lines.join("\n")} />);
    const pres = Array.from(container.querySelectorAll("pre"));
    expect(pres[0].textContent).toBe("строка 1\nстрока 2\nстрока 3");
    expect(pres[1].textContent).toBe("строка 39\nстрока 40");
    expect(container.textContent).not.toContain("строка 20");
    fireEvent.click(screen.getByText(/ещё 35 строк/));
    expect(container.textContent).toContain("строка 20");
    expect(screen.queryByText(/ещё 35 строк/)).toBeNull();
  });
});

describe("превью правки и записи в тулкарточке", () => {
  const args = (o: Record<string, unknown>) => JSON.stringify(o);

  it("EditDiff показывает удалённую и добавленную строки (− / +)", () => {
    const { container } = render(
      <EditDiff args={args({ path: "a.ts", old_text: "const a = 1;", new_text: "const a = 2;" })} />,
    );
    expect(container.querySelector(".dl-del")?.textContent).toContain("const a = 1;");
    expect(container.querySelector(".dl-add")?.textContent).toContain("const a = 2;");
    expect(container.textContent).toContain("−1 +1 строк");
  });

  it("EditDiff при обрезанных на полслове аргументах не падает", () => {
    const { container } = render(<EditDiff args={`{"path":"a","old_text":"x","new_te`} />);
    expect(container.textContent).toBe("");
  });

  it("ContentPreview показывает записанное содержимое, а не только размер", () => {
    const { container } = render(<ContentPreview args={args({ path: "b.txt", content: "раз\nдва\nтри" })} />);
    expect(container.textContent).toContain("раз");
    expect(container.textContent).toContain("три");
    expect(container.querySelector(".dl-add")?.textContent).toContain("+");
  });

  it("ContentPreview длинное сворачивает и разворачивает по кнопке", () => {
    const content = Array.from({ length: 40 }, (_, i) => `строка ${i + 1}`).join("\n");
    const { container } = render(<ContentPreview args={args({ path: "c.txt", content })} />);
    expect(container.textContent).not.toContain("строка 30");
    fireEvent.click(screen.getByText(/ещё 16 строк/));
    expect(container.textContent).toContain("строка 30");
  });
});

describe("причина остановки в метриках", () => {
  it("цикл показывается отдельно от лимита раундов", () => {
    expect(stopText("tool_calls", false, true)).toBe("цикл: повторяющиеся вызовы");
    expect(stopText("stop", true, false)).toBe("лимит раундов");
    expect(stopText("length")).toBe("упёрся в max tokens");
    expect(stopText("stop")).toBe("EOS / stop");
  });
});
