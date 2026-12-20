import { afterEach, describe, expect, it } from "vitest";
import { act, render } from "@testing-library/react";
import ScenePet from "./ScenePet";
import { patchPetSettings, setPetState, type PetState } from "../lib/pet";

const ALL: PetState[] = ["idle", "listening", "thinking", "writing", "speaking", "compacting", "error"];

afterEach(() => {
  setPetState("idle");
  patchPetSettings({ enabled: false, kind: "scenes" });
});

describe("персонаж-сцены", () => {
  it("выключен — ничего не рисует", () => {
    patchPetSettings({ enabled: false, kind: "scenes" });
    const { container } = render(<ScenePet />);
    expect(container.querySelector(".pet-scene")).toBeNull();
  });

  it("в виде Live2D — сцены не рисуются (их заменяет модель)", () => {
    patchPetSettings({ enabled: true, kind: "live2d" });
    const { container } = render(<ScenePet />);
    expect(container.querySelector(".pet-scene")).toBeNull();
  });

  it.each(ALL)("состояние %s рисует свою сцену", (state) => {
    patchPetSettings({ enabled: true, kind: "scenes" });
    const { container } = render(<ScenePet />);
    act(() => setPetState(state));
    expect(container.querySelector(`svg[data-scene="${state}"]`)).toBeTruthy();
  });

  it("книжка при чтении, печь при сжатии — реквизит разный", () => {
    patchPetSettings({ enabled: true, kind: "scenes" });
    const { container } = render(<ScenePet />);
    act(() => setPetState("thinking"));
    expect(container.querySelector(".pc-book")).toBeTruthy();
    expect(container.querySelector(".pc-furnace")).toBeNull();
    act(() => setPetState("compacting"));
    expect(container.querySelector(".pc-furnace")).toBeTruthy();
    expect(container.querySelector(".pc-book")).toBeNull();
  });
});
