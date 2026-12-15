import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import FloatAssistant from "./FloatAssistant";
import { mockAsked, mockBackend, mockEmitNamed } from "../lib/bridge";

async function mount(autoSend: boolean, sttMode = "auto") {
  const backend = mockBackend();
  // журнал секретаря — состояние модуля: чистим, чтобы не текло между тестами
  await backend.secretaryClear();
  const cfg = await backend.appCfgGet();
  await backend.appCfgSet({ ...cfg, secretary_auto_send_voice: autoSend, secretary_stt_mode: sttMode });
  const { container } = render(<FloatAssistant backend={backend} />);
  // флоат стартует свёрнутым (полоска у края) — раскрываем кликом, как пользователь
  await waitFor(() => expect(container.querySelector(".float-mini")).toBeTruthy());
  fireEvent.click(container.querySelector(".float-mini")!);
  await waitFor(() => expect(container.querySelector(".float-foot")).toBeTruthy());
  return { backend, container };
}

describe("Флоат-ассистент: голосовой ввод", () => {
  it("с включённой автоотправкой запись уходит сама, «↑» нажимать не нужно", async () => {
    const { container } = await mount(true);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    // автоотправка: сообщение появляется в журнале без нажатия «↑».
    // После reload журнал отдаёт канонический контент — вложение чипом «🎙 voice-…»
    await waitFor(() => {
      const user = container.querySelector(".float-user");
      expect(user).toBeTruthy();
      expect(user!.textContent).toContain("voice-");
    });
  });

  it("без автоотправки запись просто ложится в чип, ничего не отправляется", async () => {
    const { container } = await mount(false);
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    await waitFor(() => expect(container.textContent).toContain("запись ≈"));
    expect(container.querySelector(".float-user")).toBeNull();
  });

  it("сообщение, отправленное не из флоата, попадает в журнал по событию message", async () => {
    const { backend, container } = await mount(false);
    // имитация отправки из другого окна: журнал флоата должен обновиться
    void backend.secretarySend("привет из главного окна");
    await waitFor(() => expect(container.textContent).toContain("привет из главного окна"));
  });

  it("вопрос сессии: карточка с вариантами, клик по варианту закрывает вопрос", async () => {
    const { container } = await mount(false);
    mockAsked.length = 0;
    mockEmitNamed("moh://notify", {
      kind: "question",
      title: "Агент ждёт ответа",
      body: "Продолжить?",
      ws: "moh",
      ask: [{ id: "q1", question: "Продолжить?", options: ["да", "нет"] }],
    });
    await waitFor(() => expect(container.querySelector(".float-ask")).toBeTruthy());
    expect(container.textContent).toContain("проект «moh» ждёт ответа");
    expect(container.textContent).toContain("Продолжить?");
    fireEvent.click(screen.getByText("да"));
    // ответ ушёл в answer_question, карточка исчезла
    await waitFor(() => expect(container.querySelector(".float-ask")).toBeNull());
    expect(mockAsked).toEqual([{ id: "q1", answer: "да" }]);
  });

  it("режим insert: транскрипт встраивается в поле ввода", async () => {
    const { backend, container } = await mount(false, "insert");
    // мок STT отказывает при выключенном движке — включаем для этого теста
    const s = await backend.getSettings();
    s.stt.enabled = true;
    fireEvent.click(screen.getByTitle(/говорить/));
    await waitFor(() => expect(screen.getByTitle(/остановить/)).toBeTruthy());
    fireEvent.click(screen.getByTitle(/остановить/));
    // мок STT возвращает «мок-транскрипт: запись получена»
    await waitFor(() => {
      const ta = container.querySelector(".float-inputrow textarea") as HTMLTextAreaElement;
      expect(ta.value).toBe("мок-транскрипт: запись получена");
    });
    // чип записи не появляется — это режим транскрипта
    expect(container.textContent).not.toContain("запись ≈");
  });
});