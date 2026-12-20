import { fallbackMouth, getPetSettings, getPetState, mouthFromRms, rms, setPetState, smoothMouth } from "./pet";

/**
 * Уровень рта 0..1: пишет липсинк, читает оверлей в своём тике.
 * Отдельный объект, а не React-состояние: 60 обновлений в секунду не должны
 * перерисовывать дерево приложения.
 */
export const petMouth = { level: 0 };

/**
 * Липсинк: амплитуда с AnalyserNode поверх <audio>, а если анализатор не слышит речь
 * (AudioContext не запущен, webview не отдаёт сигнал) — рот по времени воспроизведения.
 * Тикер работает всегда, поэтому рот двигается даже без Web Audio.
 * Возвращает остановку.
 */
export function startLipsync(audio: HTMLAudioElement): () => void {
  let ctx: AudioContext | null = null;
  let analyser: AnalyserNode | null = null;
  try {
    ctx = new AudioContext();
    const src = ctx.createMediaElementSource(audio);
    analyser = ctx.createAnalyser();
    analyser.fftSize = 1024;
    src.connect(analyser);
    analyser.connect(ctx.destination);
    // AudioContext, созданный вне жеста пользователя, может стартовать «спящим»
    void ctx.resume().catch(() => {});
  } catch {
    analyser = null;
  }
  const buf = new Float32Array(analyser?.fftSize ?? 1024);
  // true, как только анализатор реально услышал речь; до этого — запасной рот по времени
  let heard = false;
  let raf = 0;
  let last = performance.now();
  let stopped = false;
  const tick = (now: number) => {
    if (stopped) return;
    const sens = getPetSettings().lipsync;
    let target = 0;
    if (!audio.paused && !audio.ended) {
      if (analyser && ctx?.state === "running") {
        analyser.getFloatTimeDomainData(buf);
        const level = rms(buf);
        if (level > 0.002) heard = true;
        if (heard) target = mouthFromRms(level, sens);
      }
      if (!heard) target = fallbackMouth(audio.currentTime, sens);
    }
    petMouth.level = smoothMouth(petMouth.level, target, now - last);
    last = now;
    raf = requestAnimationFrame(tick);
  };
  if (typeof requestAnimationFrame === "function") raf = requestAnimationFrame(tick);
  return () => {
    stopped = true;
    if (typeof cancelAnimationFrame === "function") cancelAnimationFrame(raf);
    petMouth.level = 0;
    if (ctx) void ctx.close().catch(() => {});
  };
}

/** текущая озвучка: одна за раз. Новый ответ или новый запрос не должны говорить поверх старого */
let current: { audio: HTMLAudioElement; end: () => void } | null = null;

/** остановить текущую озвучку: тишина, рот закрыт, состояние — idle (если не error) */
export function stopSpeech(): void {
  if (!current) return;
  const { audio, end } = current;
  current = null;
  audio.pause();
  audio.removeAttribute("src");
  end();
}

/** проиграть озвучку, предварительно остановив предыдущую */
export function playSpeech(audio: HTMLAudioElement): void {
  stopSpeech();
  const end = speakWithPet(audio);
  current = { audio, end };
  audio.addEventListener(
    "ended",
    () => {
      if (current?.audio === audio) current = null;
    },
    { once: true },
  );
  void audio.play().catch(() => {
    if (current?.audio === audio) current = null;
    end();
  });
}

/**
 * Озвучка ассистента: состояние speaking, рот в такт аудио, по окончании — idle.
 * Возвращает `end`: его зовут и при ошибке play(), чтобы не зависнуть в speaking.
 */
export function speakWithPet(audio: HTMLAudioElement): () => void {
  setPetState("speaking");
  const stopLips = startLipsync(audio);
  let done = false;
  const end = () => {
    if (done) return;
    done = true;
    stopLips();
    if (getPetState() === "speaking") setPetState("idle");
  };
  audio.addEventListener("ended", end);
  audio.addEventListener("error", end);
  return end;
}
