import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import App from "./App";

describe("App mount", () => {
  it("renders sidebar, chat and inspector from the mock backend", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText("oh_my_harness").length).toBeGreaterThan(0), {
      timeout: 4000,
    });
    expect(screen.getAllByText(/Метрики/i).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Проекты/i).length).toBeGreaterThan(0);
    await waitFor(() => expect(screen.getAllByText(/Сегодня/i).length).toBeGreaterThan(0));
  }, 15000);
});
