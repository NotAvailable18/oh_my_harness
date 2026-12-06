import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SkillsPanel from "./SkillsPanel";
import { mockBackend } from "../lib/bridge";

async function mount() {
  const backend = mockBackend();
  const utils = render(
    <SkillsPanel backend={backend} workspaceId={null} workspaceName={null} onClose={() => {}} />,
  );
  await waitFor(() => expect(screen.queryByText(/сканирую папки скилов/)).toBeNull());
  return { backend, ...utils };
}

describe("менеджер скилов", () => {
  it("показывает список из реестра с бейджами доверенности", async () => {
    const { container } = await mount();
    expect(container.textContent).toContain("git-workflow");
    expect(container.textContent).toContain("доверенный");
  });

  it("клик по скилу открывает его тело в редакторе", async () => {
    const { container } = await mount();
    fireEvent.click(screen.getByText("git-workflow"));
    await waitFor(() => {
      const ta = container.querySelector("textarea.sk-editor") as HTMLTextAreaElement | null;
      expect(ta?.value).toContain("name: git-workflow");
    });
  });

  it("«Валидировать» на корректном скиле не показывает замечаний", async () => {
    const { container } = await mount();
    fireEvent.click(screen.getByText("git-workflow"));
    await waitFor(() => expect(container.querySelector("textarea.sk-editor")).toBeTruthy());
    fireEvent.click(screen.getByText("Валидировать"));
    await waitFor(() => expect(container.querySelector(".sk-issues")).toBeNull());
  });

  it("создание скила: новая запись появляется в списке и открывается", async () => {
    const { container } = await mount();
    fireEvent.click(screen.getByTitle("создать скил"));
    const input = screen.getByLabelText("имя нового скила");
    fireEvent.change(input, { target: { value: "my-skill" } });
    fireEvent.click(screen.getByText("создать"));
    await waitFor(() => expect(container.textContent).toContain("my-skill"));
    await waitFor(() => {
      const ta = container.querySelector("textarea.sk-editor") as HTMLTextAreaElement | null;
      expect(ta?.value).toContain("name: my-skill");
    });
  });

  it("удаление: скил исчезает из списка после подтверждения", async () => {
    const { container } = await mount();
    fireEvent.click(screen.getByText("git-workflow"));
    await waitFor(() => expect(container.querySelector("textarea.sk-editor")).toBeTruthy());
    fireEvent.click(screen.getByTitle(/удалить SKILL.md/));
    fireEvent.click(screen.getByText("точно удалить"));
    await waitFor(() => expect(screen.queryByText("git-workflow")).toBeNull());
  });
});