/**
 * Arrow keys and the controller move focus to the nearest focusable element
 * in that direction, so every screen works without a mouse.
 */

export type Direction = "up" | "down" | "left" | "right";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
/** Off-axis distance counts this much more than distance along the axis. */
const OFF_AXIS_WEIGHT = 3;
/** Added to elements that are not in line with the current one. */
const OFF_LINE_PENALTY = 100_000;
/** Elements may overlap the current one by this much and still count as ahead. */
const OVERLAP_TOLERANCE = 4;

const KEY_DIRECTIONS: Record<string, Direction> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
};

function isVisible(element: HTMLElement): boolean {
  const rect = element.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0 && !element.closest("[inert], [aria-hidden='true']");
}

/** Gap from `from` to `to` along `direction`, edge to edge; negative when `to` is not ahead. */
function gapAlong(from: DOMRect, to: DOMRect, direction: Direction): number {
  switch (direction) {
    case "down":
      return to.top - from.bottom;
    case "up":
      return from.top - to.bottom;
    case "right":
      return to.left - from.right;
    case "left":
      return from.left - to.right;
  }
}

/** How far apart the two rects are across the direction of travel (0 when they overlap). */
function offsetAcross(from: DOMRect, to: DOMRect, direction: Direction): number {
  const isVertical = direction === "up" || direction === "down";
  const [fromStart, fromEnd, toStart, toEnd] = isVertical
    ? [from.left, from.right, to.left, to.right]
    : [from.top, from.bottom, to.top, to.bottom];
  return Math.max(0, toStart - fromEnd, fromStart - toEnd);
}

/**
 * Lower is better. Elements in line with the current one (overlapping across
 * the direction) always beat elements off to the side, so Down from a tab goes
 * to the field under it, not to a sidebar item a few pixels lower.
 */
function score(from: DOMRect, to: DOMRect, direction: Direction): number | null {
  const gap = gapAlong(from, to, direction);
  if (gap < -OVERLAP_TOLERANCE) return null;
  const across = offsetAcross(from, to, direction);
  return (across > 0 ? OFF_LINE_PENALTY : 0) + Math.max(gap, 0) + across * OFF_AXIS_WEIGHT;
}

/** Focus scope: the open dialog when there is one, otherwise the document. */
function scope(): ParentNode {
  return document.querySelector("dialog[open]") ?? document;
}

export function moveFocus(direction: Direction): boolean {
  const current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const candidates = [...scope().querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (element) => element !== current && isVisible(element),
  );
  if (!current || current === document.body) {
    candidates[0]?.focus();
    return candidates.length > 0;
  }

  const from = current.getBoundingClientRect();
  let best: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const candidate of candidates) {
    const candidateScore = score(from, candidate.getBoundingClientRect(), direction);
    if (candidateScore !== null && candidateScore < bestScore) {
      bestScore = candidateScore;
      best = candidate;
    }
  }
  if (!best) return false;
  best.focus();
  best.scrollIntoView({ block: "nearest", inline: "nearest" });
  return true;
}

/**
 * Arrow keys a control needs for itself: text fields keep left and right for
 * the caret, textareas keep all four, tab lists move between tabs. Selects
 * keep none, so a controller never gets stuck on one; Enter opens them.
 */
function handlesOwnArrows(element: Element | null, direction: Direction): boolean {
  if (!element) return false;
  const isHorizontal = direction === "left" || direction === "right";
  if (
    element instanceof HTMLInputElement &&
    element.type !== "checkbox" &&
    element.type !== "radio"
  ) {
    return isHorizontal;
  }
  if (element instanceof HTMLTextAreaElement) return true;
  return isHorizontal && element.closest('[role="tablist"]') !== null;
}

export function installKeyboardNavigation(): () => void {
  const onKeyDown = (event: KeyboardEvent) => {
    const direction = KEY_DIRECTIONS[event.key];
    if (!direction || event.altKey || event.ctrlKey || event.metaKey || event.defaultPrevented)
      return;
    if (handlesOwnArrows(document.activeElement, direction)) return;
    if (moveFocus(direction)) event.preventDefault();
  };
  window.addEventListener("keydown", onKeyDown);
  return () => window.removeEventListener("keydown", onKeyDown);
}
