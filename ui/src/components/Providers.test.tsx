import { describe, expect, it } from "vitest";
import { useEffect, useRef, useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import Providers from "./Providers";
import { mockBackend } from "../lib/bridge";
import type { Backend } from "../lib/bridge";
import type { GuiSettings } from "../types";

/** черновик настроек живёт в state — как в Settings.tsx, включая draftRef:
    persist обязан сохранять свежее значение, а не замыкание рендера */
function Harness({ backend }: { backend: Backend }) {
  const [draft, setDraft] = useState<GuiSettings | null>(null);
  const draftRef = useRef<GuiSettings | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void backend.getSettings().then((s) => {
      draftRef.current = s;
      setDraft(s);
    });
  }, [backend]);
  if (!draft) return null;
  return (
    <Providers
      draft={draft}
      patch={(mut) => {
        const next = structuredClone(draftRef.current!);
        mut(next);
        draftRef.current = next;
        setDraft(next);
      }}
      persist={async () => backend.saveSettings(structuredClone(draftRef.current!))}
      backend={backend}
      busy={busy}
      setBusy={setBusy}
    />
  );
}

describe("Providers", () => {
  it("создание провайдера: заполнил → добавил → вернулся к списку", async () => {
    render(<Harness backend={mockBackend()} />);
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
    render(<Harness backend={mockBackend()} />);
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

  it("«Настроить» раскрывает один редактор (поля + модели) под карточкой", async () => {
    render(<Harness backend={mockBackend()} />);
    await waitFor(() => expect(screen.getAllByText("Настроить").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("Настроить")[0]);
    await waitFor(() => expect(screen.getAllByText("Сохранить провайдера").length).toBeGreaterThan(0));
    // модели — тут же, в этом же редакторе: секция и кнопка добавления модели
    expect(screen.getAllByText(/Модели ·/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("＋ Добавить модель").length).toBeGreaterThan(0);
    // список провайдеров остаётся на месте: это один экран
    expect(screen.getAllByText("＋ Добавить провайдера").length).toBeGreaterThan(0);
    fireEvent.click(screen.getByText("Сохранить провайдера"));
    await waitFor(() => expect(screen.queryAllByText("Сохранить провайдера").length).toBe(0));
  }, 15000);

  it("настройки модели раскрываются прямо в карточке модели", async () => {
    render(<Harness backend={mockBackend()} />);
    await waitFor(() => expect(screen.getAllByText("Настроить").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("Настроить")[0]);
    await waitFor(() => expect(screen.getAllByText("Сохранить провайдера").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByTitle("настройки модели")[0]);
    await waitFor(() => expect(screen.getAllByText("Окно контекста").length).toBeGreaterThan(0));
    expect(screen.getAllByText("Типы входа").length).toBeGreaterThan(0);
    fireEvent.click(screen.getByTitle("свернуть"));
    await waitFor(() => expect(screen.queryAllByText("Окно контекста").length).toBe(0));
  }, 15000);

  it("загруженные модели сохраняются в настройки сразу, без «Сохранить провайдера»", async () => {
    const backend = mockBackend();
    render(<Harness backend={backend} />);
    await waitFor(() => expect(screen.getAllByText("Настроить").length).toBeGreaterThan(0));
    fireEvent.click(screen.getAllByText("Настроить")[0]);
    await waitFor(() => expect(screen.getAllByText("Загрузить доступные").length).toBeGreaterThan(0));
    fireEvent.click(screen.getByText("Загрузить доступные"));
    await waitFor(() => expect(screen.getAllByText(/загружено моделей: \d/).length).toBeGreaterThan(0), {
      timeout: 6000,
    });
    // скачали и НЕ жали сохранение — но на диске модель уже есть
    await waitFor(async () => {
      const s = await backend.getSettings();
      const local = s.providers.find((x) => x.id === "local");
      expect(local?.models.some((m) => m.id === "llama-3.3-70b-instruct")).toBe(true);
    }, { timeout: 4000 });
  }, 15000);
});
