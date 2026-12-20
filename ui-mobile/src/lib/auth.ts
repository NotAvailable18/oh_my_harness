// Данные сопряжения в localStorage: device-токен и постоянный UUID устройства.
// Токен появляется при сопряжении и стирается при 401/4401 или «Забыть устройство».
// deviceId создаётся один раз и переиспользуется при каждом повторном сопряжении.

const TOKEN_KEY = "mohm.token";
const DEVICE_KEY = "mohm.deviceId";

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function setToken(token: string): void {
  localStorage.setItem(TOKEN_KEY, token);
}

export function clearToken(): void {
  localStorage.removeItem(TOKEN_KEY);
}

export function getDeviceId(): string {
  const saved = localStorage.getItem(DEVICE_KEY);
  if (saved) return saved;
  const id = newUuid();
  localStorage.setItem(DEVICE_KEY, id);
  return id;
}

/** crypto.randomUUID доступен только в безопасном контексте (https или localhost).
 *  Для простого http по LAN берём getRandomValues, он работает всегда. */
function newUuid(): string {
  if (typeof crypto.randomUUID === "function") return crypto.randomUUID();
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const hex = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
