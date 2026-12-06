import { describe, expect, it } from "vitest";
import { parseSkillFrontmatter, slashCandidates, slashTail } from "./skills";
import type { SkillEntry } from "../types";

const skill = (name: string, error?: string): SkillEntry => ({
  name,
  description: `описание ${name}`,
  requiresTools: [],
  requiresMcp: [],
  scope: "global",
  scopeLabel: "глобальный",
  trusted: true,
  superseded: false,
  path: `/tmp/${name}/SKILL.md`,
  ...(error ? { error } : {}),
});

describe("parseSkillFrontmatter", () => {
  it("полный скил: name, description и списки requires_*", () => {
    const fm = parseSkillFrontmatter(
      "---\nname: git-workflow\ndescription: как коммитить\nrequires_tools:\n- exec\n- read_file\nrequires_mcp: [github]\n---\n\n# тело\n",
    );
    expect(fm.error).toBeUndefined();
    expect(fm.name).toBe("git-workflow");
    expect(fm.description).toBe("как коммитить");
    expect(fm.requires_tools).toEqual(["exec", "read_file"]);
    expect(fm.requires_mcp).toEqual(["github"]);
  });

  it("без frontmatter — ошибка, а не падение", () => {
    const fm = parseSkillFrontmatter("# просто заголовок\n");
    expect(fm.error).toBeTruthy();
    expect(fm.name).toBeUndefined();
  });

  it("битый блок: обрыв --- в середине файла тоже ловится", () => {
    const fm = parseSkillFrontmatter("name: x\ndescription: y\n---\nтело\n");
    expect(fm.error).toBeTruthy();
  });
});

describe("slashTail", () => {
  it("«/» в начале строки: токен после слэша", () => {
    expect(slashTail("/com")).toEqual({ token: "com", start: 0 });
    expect(slashTail("/")).toEqual({ token: "", start: 0 });
  });

  it("«/» после пробела в середине строки", () => {
    const t = slashTail("напиши /ski");
    expect(t).toEqual({ token: "ski", start: 7 });
  });

  it("не срабатывает на «a/b» и на токене с пробелом", () => {
    expect(slashTail("a/b")).toBeNull();
    expect(slashTail("/skill x")).toBeNull();
  });
});

describe("slashCandidates", () => {
  const skills = [skill("git-workflow"), skill("broken-skill", "битый frontmatter")];

  it("пустой запрос: сначала команды, потом скилы; битый скил исключён", () => {
    const all = slashCandidates("", skills);
    expect(all.slice(0, 5).map((c) => c.cmd)).toEqual(["/compact", "/clear", "/help", "/skill NAME", "/skills"]);
    expect(all.map((c) => c.cmd)).toContain("/git-workflow");
    expect(all.map((c) => c.cmd)).not.toContain("/broken-skill");
  });

  it("фильтр по подстроке без учёта регистра", () => {
    const got = slashCandidates("/gi", skills).map((c) => c.cmd);
    expect(got).toContain("/git-workflow");
    expect(got).not.toContain("/compact");
  });

  it("подстрока ищет и в середине: «skill» находит /skills и /skill NAME", () => {
    const got = slashCandidates("/skill", skills).map((c) => c.cmd);
    expect(got).toEqual(["/skill NAME", "/skills"]);
  });
});