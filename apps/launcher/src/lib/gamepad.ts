import { type Direction, moveFocus } from "./spatialNavigation";

// Standard gamepad mapping: https://w3c.github.io/gamepad/#remapping
const BUTTON_CONFIRM = 0;
const BUTTON_BACK = 1;
const BUTTON_DIRECTIONS: [number, Direction][] = [
  [12, "up"],
  [13, "down"],
  [14, "left"],
  [15, "right"],
];
const STICK_THRESHOLD = 0.6;
const FIRST_REPEAT_MS = 400;
const REPEAT_MS = 120;

function stickDirection(pad: Gamepad): Direction | null {
  const [x = 0, y = 0] = pad.axes;
  if (Math.abs(x) < STICK_THRESHOLD && Math.abs(y) < STICK_THRESHOLD) return null;
  if (Math.abs(x) > Math.abs(y)) return x > 0 ? "right" : "left";
  return y > 0 ? "down" : "up";
}

function heldDirection(pad: Gamepad): Direction | null {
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

/**
 * Polls connected controllers: the D-pad and left stick move focus, A
 * activates the focused element, B goes back or closes the open dialog.
 */
export function installGamepadNavigation(onBack: () => void): () => void {
  let frame = 0;
  let lastDirection: Direction | null = null;
  let nextRepeatAt = 0;
  const pressed = new Set<number>();

  const isNewPress = (pad: Gamepad, button: number) => {
    const isDown = pad.buttons[button]?.pressed ?? false;
    const wasDown = pressed.has(button);
    if (isDown) pressed.add(button);
    else pressed.delete(button);
    return isDown && !wasDown;
  };

  const poll = (now: number) => {
    const pad = navigator.getGamepads().find((candidate) => candidate?.connected);
    if (pad) {
      const direction = heldDirection(pad);
      if (direction && (direction !== lastDirection || now >= nextRepeatAt)) {
        moveFocus(direction);
        nextRepeatAt = now + (direction === lastDirection ? REPEAT_MS : FIRST_REPEAT_MS);
      }
      lastDirection = direction;
      if (isNewPress(pad, BUTTON_CONFIRM) && document.activeElement instanceof HTMLElement) {
        document.activeElement.click();
      }
      if (isNewPress(pad, BUTTON_BACK)) goBack(onBack);
    }
    frame = requestAnimationFrame(poll);
  };

  const start = () => {
    if (frame === 0) frame = requestAnimationFrame(poll);
  };
  window.addEventListener("gamepadconnected", start);
  if (navigator.getGamepads().some((pad) => pad?.connected)) start();

  return () => {
    window.removeEventListener("gamepadconnected", start);
    cancelAnimationFrame(frame);
    frame = 0;
  };
}
