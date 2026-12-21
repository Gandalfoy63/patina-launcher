import type { ControllerState } from "@patina/bindings/ControllerState";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { type Cue, playCue } from "./feedback";
import { type GamepadAction, runGamepadAction } from "./gamepadActions";
import { type Direction, moveFocus } from "./spatialNavigation";

// Standard gamepad mapping: https://w3c.github.io/gamepad/#remapping
// Buttons are named by position: 0 is the bottom face button on every pad.
const BUTTON_CONFIRM = 0;
const BUTTON_BACK = 1;
const BUTTON_ACTIONS: [number, GamepadAction][] = [
  [2, "x"],
  [3, "y"],
  [8, "select"],
  [9, "start"],
];
const BUTTON_PREVIOUS_TAB = 4;
const BUTTON_NEXT_TAB = 5;
const BUTTON_PREVIOUS_ROW = 6;
const BUTTON_NEXT_ROW = 7;
const BUTTON_DIRECTIONS: [number, Direction][] = [
  [12, "up"],
  [13, "down"],
  [14, "left"],
  [15, "right"],
];
const STICK_THRESHOLD = 0.6;
const FIRST_REPEAT_MS = 400;
const REPEAT_MS = 120;
/** Holding A this long on a `data-long-press` element sends `long-press`. */
const LONG_PRESS_MS = 500;
export const LONG_PRESS_EVENT = "long-press";
/** Sent on window with the text field A was pressed on. */
export const TEXT_ENTRY_EVENT = "patina-text-entry";
/** Rows Left trigger and Right trigger jump between. */
const ROW_SELECTOR = "main section, main [data-row]";
const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export type ControllerFamily = "xbox" | "playstation" | "nintendo";

/** What the poller reads: a browser `Gamepad`, or the backend's view of one. */
export type Pad = {
  id: string;
  buttons: readonly { pressed: boolean }[];
  axes: readonly number[];
  vibrationActuator?: GamepadHapticActuator | null;
};

/** Matches `CONTROLLER_STATE_EVENT` in the backend. */
const CONTROLLER_STATE_EVENT = "controller-state";

// USB vendor ids as browsers print them in Gamepad.id.
const SONY_VENDOR = "054c";
const NINTENDO_VENDOR = "057e";

export function controllerFamily(id: string): ControllerFamily {
  const lower = id.toLowerCase();
  if (
    lower.includes(SONY_VENDOR) ||
    /playstation|dualsense|dualshock|wireless controller/.test(lower)
  )
    return "playstation";
  if (lower.includes(NINTENDO_VENDOR) || /nintendo|pro controller|joy-con/.test(lower))
    return "nintendo";
  return "xbox";
}

let family: ControllerFamily = "xbox";
const familyListeners = new Set<() => void>();

function setFamily(next: ControllerFamily) {
  if (next === family) return;
  family = next;
  for (const listener of familyListeners) listener();
}

/** The family of the controller in use, for button glyphs. */
export function useControllerFamily(): ControllerFamily {
  return useSyncExternalStore(
    (listener) => {
      familyListeners.add(listener);
      return () => familyListeners.delete(listener);
    },
    () => family,
  );
}

function stickDirection(pad: Pad): Direction | null {
  const [x = 0, y = 0] = pad.axes;
  if (Math.abs(x) < STICK_THRESHOLD && Math.abs(y) < STICK_THRESHOLD) return null;
  if (Math.abs(x) > Math.abs(y)) return x > 0 ? "right" : "left";
  return y > 0 ? "down" : "up";
}

function heldDirection(pad: Pad): Direction | null {
  for (const [index, direction] of BUTTON_DIRECTIONS) {
    if (pad.buttons[index]?.pressed) return direction;
  }
  return stickDirection(pad);
}

/**
 * B acts like Escape first, so it closes whatever is open (a listbox, the
 * search results); then it closes a dialog; otherwise it goes back.
 */
function goBack(onBack: () => void) {
  const target = document.activeElement ?? document.body;
  const escapeEvent = new KeyboardEvent("keydown", {
    key: "Escape",
    bubbles: true,
    cancelable: true,
  });
  if (!target.dispatchEvent(escapeEvent)) return;
  const dialog = document.querySelector<HTMLDialogElement>("dialog[open]");
  if (dialog) dialog.close();
  else onBack();
}

function isTextField(element: Element | null): element is HTMLInputElement | HTMLTextAreaElement {
  if (element instanceof HTMLTextAreaElement) return true;
  if (!(element instanceof HTMLInputElement)) return false;
  return ["text", "search", "password", "email", "url", "number", ""].includes(element.type);
}

function isVisible(element: HTMLElement): boolean {
  const rect = element.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0;
}

/** Moves focus to the first control of the row before or after the current one. */
export function jumpRow(delta: -1 | 1): boolean {
  const rows = [...document.querySelectorAll<HTMLElement>(ROW_SELECTOR)].filter(
    (row) => isVisible(row) && !row.parentElement?.closest(ROW_SELECTOR),
  );
  if (rows.length === 0) return false;
  const active = document.activeElement;
  const current = rows.findIndex((row) => active && row.contains(active));
  const next = current === -1 ? (delta > 0 ? 0 : rows.length - 1) : current + delta;
  const row = rows[next];
  const target = row
    ? [...row.querySelectorAll<HTMLElement>(FOCUSABLE)].find((element) => isVisible(element))
    : undefined;
  if (!target) return false;
  target.focus();
  target.scrollIntoView({ block: "nearest", inline: "nearest" });
  return true;
}

export type GamepadOptions = {
  onBack: () => void;
  /** Left and right shoulder buttons. */
  onTab?: (delta: -1 | 1) => void;
};

/**
 * Polls connected controllers: the D-pad and left stick move focus, A
 * activates the focused element, B goes back or closes the open dialog,
 * the shoulders switch tabs, the triggers jump rows, and X, Y, Start and
 * Select run the screen's context actions.
 */
export function installGamepadNavigation(options: GamepadOptions): () => void {
  let frame = 0;
  let lastDirection: Direction | null = null;
  let nextRepeatAt = 0;
  let longPress: { element: HTMLElement; startedAt: number; hasFired: boolean } | null = null;
  const pressed = new Set<number>();
  // WebKitGTK may see no controller; the backend's gilrs then stands in.
  let bridged: Pad | null = null;

  const isNewPress = (pad: Pad, button: number) => {
    const isDown = pad.buttons[button]?.pressed ?? false;
    const wasDown = pressed.has(button);
    if (isDown) pressed.add(button);
    else pressed.delete(button);
    return isDown && !wasDown;
  };
  const isReleased = (pad: Pad, button: number) => {
    const wasDown = pressed.has(button);
    return wasDown && !(pad.buttons[button]?.pressed ?? false);
  };

  const confirm = (pad: Pad, now: number) => {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement)) return;
    if (isTextField(active)) {
      window.dispatchEvent(new CustomEvent(TEXT_ENTRY_EVENT, { detail: active }));
      playCue("select", pad);
      return;
    }
    if (active.hasAttribute("data-long-press")) {
      longPress = { element: active, startedAt: now, hasFired: false };
      return;
    }
    active.click();
    playCue("select", pad);
  };

  const trackLongPress = (pad: Pad, now: number) => {
    if (!longPress) return;
    if (isReleased(pad, BUTTON_CONFIRM)) {
      if (!longPress.hasFired) {
        longPress.element.click();
        playCue("select", pad);
      }
      longPress = null;
      return;
    }
    if (!longPress.hasFired && now - longPress.startedAt >= LONG_PRESS_MS) {
      longPress.hasFired = true;
      longPress.element.dispatchEvent(new CustomEvent(LONG_PRESS_EVENT, { bubbles: true }));
      playCue("select", pad);
    }
  };

  const cue = (name: Cue, pad: Pad, hasMoved: boolean) => {
    if (hasMoved) playCue(name, pad);
  };

  const poll = (now: number) => {
    const pad =
      navigator.getGamepads().find((candidate) => candidate?.connected) ??
      // Like the browser, react only while the window has focus.
      (document.hasFocus() ? bridged : null);
    if (pad) {
      setFamily(controllerFamily(pad.id));
      const direction = heldDirection(pad);
      if (direction && (direction !== lastDirection || now >= nextRepeatAt)) {
        cue("move", pad, moveFocus(direction));
        nextRepeatAt = now + (direction === lastDirection ? REPEAT_MS : FIRST_REPEAT_MS);
      }
      lastDirection = direction;
      // Read before isNewPress records this frame's state.
      trackLongPress(pad, now);
      if (isNewPress(pad, BUTTON_CONFIRM)) confirm(pad, now);
      if (isNewPress(pad, BUTTON_BACK)) {
        playCue("back", pad);
        goBack(options.onBack);
      }
      if (isNewPress(pad, BUTTON_PREVIOUS_TAB) && options.onTab) {
        options.onTab(-1);
        playCue("move", pad);
      }
      if (isNewPress(pad, BUTTON_NEXT_TAB) && options.onTab) {
        options.onTab(1);
        playCue("move", pad);
      }
      if (isNewPress(pad, BUTTON_PREVIOUS_ROW)) cue("move", pad, jumpRow(-1));
      if (isNewPress(pad, BUTTON_NEXT_ROW)) cue("move", pad, jumpRow(1));
      for (const [button, action] of BUTTON_ACTIONS) {
        if (isNewPress(pad, button)) cue("select", pad, runGamepadAction(action));
      }
    }
    frame = requestAnimationFrame(poll);
  };

  const start = () => {
    if (frame === 0) frame = requestAnimationFrame(poll);
  };
  window.addEventListener("gamepadconnected", start);
  if (navigator.getGamepads().some((pad) => pad?.connected)) start();
  const unlisten = listen<ControllerState | null>(CONTROLLER_STATE_EVENT, (event) => {
    const state = event.payload;
    bridged = state && {
      id: state.id,
      buttons: state.buttons.map((isPressed) => ({ pressed: isPressed })),
      axes: state.axes,
    };
    if (bridged) start();
  });

  return () => {
    void unlisten.then((stop) => stop());
    window.removeEventListener("gamepadconnected", start);
    cancelAnimationFrame(frame);
    frame = 0;
  };
}
