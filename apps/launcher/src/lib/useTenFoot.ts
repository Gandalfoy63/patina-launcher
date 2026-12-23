import type { Settings } from "@patina/bindings/Settings";
import { useEffect, useLayoutEffect } from "react";
import { configureFeedback } from "./feedback";
import { trackInputMode } from "./inputMode";

/** The hero art stops panning after this long without input. */
const IDLE_AFTER_MS = 60_000;
const IDLE_CHECK_MS = 5_000;
// Focus moves with the controller too, so it counts as input.
const INPUT_EVENTS = ["keydown", "pointermove", "pointerdown", "wheel", "focusin"] as const;

/**
 * Applies Big Picture to the whole document: the 10-foot size set and
 * viewing distance, menu sounds and rumble, and the idle flag that pauses
 * animated backgrounds.
 */
export function useTenFoot(isOn: boolean, settings: Settings | undefined) {
  const distance = settings?.big_picture_distance ?? "normal";
  const volume = settings?.menu_sound_volume ?? 0;
  const rumble = settings?.rumble_strength ?? 0;

  // Before the first paint: the layout must not be seen at desktop size first.
  useLayoutEffect(() => {
    const root = document.documentElement;
    if (!isOn) return;
    root.dataset.tenFoot = "";
    root.dataset.distance = distance;
    return () => {
      delete root.dataset.tenFoot;
      delete root.dataset.distance;
    };
  }, [isOn, distance]);

  useLayoutEffect(() => (isOn ? trackInputMode() : undefined), [isOn]);

  useEffect(() => {
    configureFeedback(isOn ? { volume, rumble } : { volume: 0, rumble: 0 });
  }, [isOn, volume, rumble]);

  useEffect(() => {
    if (!isOn) return;
    const root = document.documentElement;
    let lastInput = Date.now();
    const onInput = () => {
      lastInput = Date.now();
      delete root.dataset.idle;
    };
    for (const name of INPUT_EVENTS) window.addEventListener(name, onInput, { passive: true });
    const timer = window.setInterval(() => {
      if (Date.now() - lastInput >= IDLE_AFTER_MS) root.dataset.idle = "";
    }, IDLE_CHECK_MS);
    return () => {
      for (const name of INPUT_EVENTS) window.removeEventListener(name, onInput);
      window.clearInterval(timer);
      delete root.dataset.idle;
    };
  }, [isOn]);
}
