/** What starts a launch scene over the app. */
export type LaunchTrigger = "app-start" | "big-picture";

/**
 * Big Picture opening this soon after a scene is part of the same start: a
 * console session goes straight into it once setup or the app start is over.
 */
const SAME_START_MS = 1500;

/** The app-start scene plays once for as long as the app runs. */
let hasStartPlayed = false;
let lastPlayedAt = Number.NEGATIVE_INFINITY;

/** Counts a scene as the app-start one. Onboarding's finale does it when it ends. */
export function markLaunchScenePlayed(): void {
  hasStartPlayed = true;
  lastPlayedAt = performance.now();
}

export function shouldPlay(trigger: LaunchTrigger): boolean {
  if (trigger === "app-start") return !hasStartPlayed;
  // Before the start scene has played, that one covers Big Picture too.
  return hasStartPlayed && performance.now() - lastPlayedAt > SAME_START_MS;
}
