import { describe, expect, it, vi } from "vitest";
import { playSpeech, stopSpeech } from "./petRuntime";

/** в jsdom нет медиа-движка: play() возвращает промис, pause — шпион */
function fakeAudio(): HTMLAudioElement {
  const a = new Audio();
  a.play = () => Promise.resolve();
  a.pause = vi.fn();
  return a;
}

describe("озвучка: один голос за раз", () => {
  it("новая озвучка останавливает предыдущую", () => {
    const first = fakeAudio();
    const second = fakeAudio();
    playSpeech(first);
    playSpeech(second);
    expect(first.pause).toHaveBeenCalled();
    expect(second.pause).not.toHaveBeenCalled();
  });

  it("stopSpeech гасит текущую озвучку и безопасен, когда её нет", () => {
    const a = fakeAudio();
    playSpeech(a);
    stopSpeech();
    expect(a.pause).toHaveBeenCalled();
    expect(() => stopSpeech()).not.toThrow();
  });
});
