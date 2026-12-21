import { useEffect, useRef, useSyncExternalStore } from "react";

/**
 * Context actions on the X, Y, Start and Select buttons. Screens register
 * what each button does with a label; the latest registration wins and the
 * Big Picture hint bar shows the labels.
 */
export type GamepadAction = "x" | "y" | "start" | "select";

type Entry = { id: number; action: GamepadAction; label: string; run: () => void };

let entries: Entry[] = [];
let nextId = 0;
let snapshot: Partial<Record<GamepadAction, string>> = {};
const listeners = new Set<() => void>();

function publish() {
  const labels: Partial<Record<GamepadAction, string>> = {};
  for (const entry of entries) labels[entry.action] = entry.label;
  snapshot = labels;
  for (const listener of listeners) listener();
}

function top(action: GamepadAction): Entry | undefined {
  return entries.findLast((entry) => entry.action === action);
}

/** Runs the button's current action; false when nothing is registered. */
export function runGamepadAction(action: GamepadAction): boolean {
  const entry = top(action);
  if (!entry) return false;
  entry.run();
  return true;
}

function register(action: GamepadAction, label: string, run: () => void): () => void {
  nextId += 1;
  const entry = { id: nextId, action, label, run };
  entries = [...entries, entry];
  publish();
  return () => {
    entries = entries.filter((candidate) => candidate.id !== entry.id);
    publish();
  };
}

/** Gives a button an action while the component is mounted and `isEnabled`. */
export function useGamepadAction(
  action: GamepadAction,
  label: string,
  run: () => void,
  isEnabled = true,
) {
  const latest = useRef(run);
  latest.current = run;
  useEffect(() => {
    if (!isEnabled) return;
    return register(action, label, () => latest.current());
  }, [action, label, isEnabled]);
}

/** The label of each button's current action, for the hint bar. */
export function useGamepadActionLabels(): Partial<Record<GamepadAction, string>> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => snapshot,
  );
}
