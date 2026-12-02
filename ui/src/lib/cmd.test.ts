import { describe, expect, it } from "vitest";
import { describeCommand } from "./cmd";

describe("краткая суть команды", () => {
  it("по заголовку понятно, что делает команда, не раскрывая карточку", () => {
    expect(describeCommand("cargo test --quiet 2>&1 | Select-Object -Last 40")).toBe("тесты Rust");
    expect(describeCommand("git commit -q -m 'UI: иконки в строке'")).toBe("git: коммит · UI: иконки в строке");
    expect(describeCommand("Select-String -Path 'src\\tools.rs' -Pattern 'nope' -Context 0,3")).toBe(
      "поиск по файлам · nope",
    );
    expect(describeCommand("Get-ChildItem ui/src")).toBe("список файлов");
    expect(describeCommand("pwsh -Command \"cargo build\"")).toBe("сборка Rust");
    expect(describeCommand("& '.\\node_modules\\.bin\\vitest.cmd' run")).toBe("тесты vitest");
    expect(describeCommand("& '.\\node_modules\\.bin\\tsc.cmd' --noEmit -p tsconfig.json")).toBe("проверка типов");
  });

  it("незнакомая программа показывается как есть, но с объектом действия", () => {
    expect(describeCommand("ffmpeg -i in.mp4 out.mp4")).toBe("ffmpeg · in.mp4");
    expect(describeCommand("git push")).toBe("git: отправляем");
  });

  it("пустая команда не превращается в пустой заголовок", () => {
    expect(describeCommand("")).toBe("PowerShell");
    expect(describeCommand("   ")).toBe("PowerShell");
  });
});
