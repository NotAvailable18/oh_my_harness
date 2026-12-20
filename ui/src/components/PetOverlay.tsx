import { useSyncExternalStore } from "react";
import { getPetSettings, subscribePetSettings } from "../lib/pet";
import Live2DOverlay from "./Live2DOverlay";
import ScenePet from "./ScenePet";

/**
 * Один вход для персонажа в корне приложения: выбирает вид по настройке.
 * Live2D-модуль грузится только когда выбран Live2D (он тяжёлый и нужен не всем).
 */
export default function PetOverlay() {
  const kind = useSyncExternalStore(subscribePetSettings, () => getPetSettings().kind);
  return kind === "live2d" ? <Live2DOverlay /> : <ScenePet />;
}
