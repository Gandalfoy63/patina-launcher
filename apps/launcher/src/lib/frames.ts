/** Longer gaps count as this: after a pause things go on, they do not jump. */
const LONGEST_STEP_MS = 32;
const FRAME_MS = 16;

/** Moves something by `dt` seconds. False once it is at rest. */
type Step = (dt: number) => boolean;

/** Scrolling comes first, so what follows a scrolled item reads its new place in the same frame. */
export const SCROLL_FIRST = 0;
export const THEN_FOLLOW = 1;

const running: (Step | undefined)[] = [];
let frame = 0;
let last = 0;

function tick(now: number) {
  const dt = Math.min(last === 0 ? FRAME_MS : now - last, LONGEST_STEP_MS) / 1000;
  last = now;
  for (const [order, step] of running.entries()) {
    if (step && !step(dt)) running[order] = undefined;
  }
  frame = running.some((step) => step !== undefined) ? requestAnimationFrame(tick) : 0;
  if (frame === 0) last = 0;
}

/** Calls `step` on every frame, in the order of `order`, until it is at rest. */
export function runEachFrame(order: number, step: Step): void {
  running[order] = step;
  if (frame === 0) frame = requestAnimationFrame(tick);
}

export function stopRunning(order: number): void {
  running[order] = undefined;
}
