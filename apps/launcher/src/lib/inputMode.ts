/** What the user holds in Big Picture: a controller or keyboard, or the mouse. */
export type InputMode = "focus" | "pointer";

/** A pointer that moved less than this was bumped, not used. */
const POINTER_SLOP_PX = 4;

const listeners = new Set<() => void>();

export const inputMode = (): InputMode | undefined =>
  document.documentElement.dataset.input as InputMode | undefined;

function set(mode: InputMode) {
  if (inputMode() === mode) return;
  document.documentElement.dataset.input = mode;
  for (const listener of listeners) listener();
}

/** A move or a press from a controller or the keyboard. Counts in Big Picture only. */
export function noteFocusInput(): void {
  if (inputMode() !== undefined) set("focus");
}

export function onInputModeChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Follows what is in use while Big Picture is on. Returns the way to stop. */
export function trackInputMode(): () => void {
  set("focus");
  let start: { x: number; y: number } | null = null;
  // Content that scrolls under a resting pointer sends moves too, without a distance.
  const onMove = (event: PointerEvent) => {
    start ??= { x: event.screenX, y: event.screenY };
    const distance = Math.hypot(event.screenX - start.x, event.screenY - start.y);
    if (distance > POINTER_SLOP_PX) set("pointer");
  };
  const onDown = () => set("pointer");
  const onKey = () => {
    start = null;
    set("focus");
  };
  window.addEventListener("pointermove", onMove, { passive: true });
  window.addEventListener("pointerdown", onDown, { passive: true });
  window.addEventListener("keydown", onKey, { capture: true });
  return () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerdown", onDown);
    window.removeEventListener("keydown", onKey, { capture: true });
    delete document.documentElement.dataset.input;
    for (const listener of listeners) listener();
  };
}
