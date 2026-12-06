import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SecretaryPanel from "./SecretaryPanel";
import { mockBackend } from "../lib/bridge";

async function mount(autoSend: boolean) {
  const backend = mockBackend();
  const cfg = await backend.appCfgGet();
  await backend.appCfgSet({ ...cfg, secretary_auto_send_voice: autoSend });
  const { container } = render(<SecretaryPanel backend={backend} settings={null} />);
  await waitFor(() => expect(container.querySelector("footer.composer")).toBeTruthy());
  return { backend, container };
}

describe("Секретарь: автоотправка голосовой записи", () => {
  it("с включённой галочкой запись уходит сама, кнопка «отправить» не нужна", async () => {
    const { container } = await mount(true);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    // автоотправка: оптимистичный пузырь с голосом появляется без нажатия «↑»
    await waitFor(() => expect(container.textContent).toContain("🎙 голосовая запись"));
  });

  it("без галочки запись просто ложится в чип, ничего не отправляется", async () => {
    const { container } = await mount(false);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    await waitFor(() => expect(container.textContent).toContain("запись ≈"));
    expect(container.textContent).not.toContain("🎙 голосовая запись");
  });
});