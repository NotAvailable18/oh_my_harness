import { describe, expect, it } from "vitest";
import { useEffect, useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import Providers from "./Providers";
import { mockBackend } from "../lib/bridge";
import type { GuiSettings } from "../types";

/** черновик настроек живёт вstate — как в Settings.tsx */
function Harness() {
  const backend = mockBackend();
  const [draft, setDraft] = useState<GuiSettings | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void backend.getSettings().then(setDraft);
  }, []);
  if (!draft) return null;
  return (
    <Providers
      draft={draft}
      patch={(mut) =>
        setDraft((d) => {
          if (!d) return d;
          const c = structuredClone(d);
          mut(c);
          return c;
        })
      }
      persist={async () => backend.saveSettings(draft)}
      backend={backend}
      busy={busy}
      setBusy={setBusy}
    />
  );
}

describe("Providers", () => {
  it("создание провайдера: заполнил → добавил → вернулся к списку", async () => {
    render(<Harness />);
    await waitFor(() => expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("＋ Добавить провайдера")[0]);

    fireEvent.change(screen.getByPlaceholderText("acme-gateway"), { target: { value: "acme" } });
    fireEvent.change(screen.getByPlaceholderText("Название"), { target: { value: "Acme" } });
    fireEvent.change(screen.getByPlaceholderText("https://gateway.example/v1"), {
      target: { value: "http://127.0.0.1:9000/v1" },
    });

    fireEvent.click(screen.getByText("Создать провайдера"));
    await waitFor(() => expect(screen.getAllByText(/провайдер «Acme» (добавлен|сохранён)/).length).toBeGreaterThan(0));
    // форма закрыта: снова видим список
    expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Acme").length).toBeGreaterThan(0);
  }, 15000);

  it("загрузка моделей не мешает создать того же провайдера (черновик — наш)", async () => {
    render(<Harness />);
    await waitFor(() => expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("＋ Добавить провайдера")[0]);

    fireEvent.change(screen.getByPlaceholderText("acme-gateway"), { target: { value: "ghosty" } });
    fireEvent.change(screen.getByPlaceholderText("Название"), { target: { value: "Ghost" } });
    fireEvent.click(screen.getByText("Загрузить доступные"));
    await waitFor(() => expect(screen.getAllByText(/загружено моделей: \d/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });

    fireEvent.click(screen.getByText("Создать провайдера"));
    await waitFor(() => expect(screen.getAllByText(/провайдер «Ghost» (добавлен|сохранён)/).length).toBeGreaterThan(0));
    expect(screen.queryAllByText(/уже есть/).length).toBe(0);
  }, 15000);

  it("«Применить» в каталоге моделей возвращает к списку провайдеров", async () => {
    render(<Harness />);
    await waitFor(() => expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("Модели")[0]);
    await waitFor(() => expect(screen.getAllByText(/Модели ·/).length).toBeGreaterThan(0));
    fireEvent.click(screen.getByText("Применить"));
    await waitFor(() => expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0));
  }, 15000);
});
