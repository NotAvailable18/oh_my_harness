import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SecretaryPanel from "./SecretaryPanel";
import { mockBackend } from "../lib/bridge";

async function mount(autoSend: boolean) {
  const backend = mockBackend();
  // журнал секретаря — состояние модуля: чистим, чтобы не текло между тестами
  await backend.secretaryClear();
  const cfg = await backend.appCfgGet();
  await backend.appCfgSet({ ...cfg, secretary_auto_send_voice: autoSend });
  const { container } = render(<SecretaryPanel backend={backend} settings={null} />);
  await waitFor(() => expect(container.querySelector("footer.composer")).toBeTruthy());
  return { backend, container };
}

describe("Ассистент: автоотправка голосовой записи", () => {
  it("с включённой галочкой запись уходит сама, кнопка «отправить» не нужна", async () => {
    const { container } = await mount(true);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    // автоотправка: сообщение появляется в журнале без нажатия «↑»
    // (событие message подменяет оптимистичный пузырь каноническим из журнала)
    await waitFor(() => {
      const user = container.querySelector(".sec-msg.user");
      expect(user).toBeTruthy();
      expect(user!.textContent).toContain("voice-");
    });
  });

  it("кнопка «стоп» гасит ход ассистента", async () => {
    const { container } = await mount(false);
    const ta = container.querySelector("textarea")!;
    fireEvent.change(ta, { target: { value: "привет" } });
    fireEvent.keyDown(ta, { key: "Enter" });
    // во время хода появляется красный «стоп» рядом с «отправить»
    await waitFor(() => expect(screen.getByTitle(/остановить ход ассистента/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить ход ассистента/));
    await waitFor(() => expect(screen.queryByTitle(/остановить ход ассистента/)).toBeNull());
  });

  it("без галочки запись просто ложится в чип, ничего не отправляется", async () => {
    const { container } = await mount(false);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    await waitFor(() => expect(container.textContent).toContain("запись ≈"));
    expect(container.querySelector(".sec-msg.user")).toBeNull();
  });
});
