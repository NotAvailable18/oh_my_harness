import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { OutputView } from "./Chat";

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
