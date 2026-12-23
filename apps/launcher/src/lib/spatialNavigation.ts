/**
 * Arrow keys and the controller move focus to the nearest focusable element
 * in that direction, so every screen works without a mouse.
 */

import { revealInBigPicture } from "./glideScroll";
import { inputMode, noteFocusInput } from "./inputMode";

export type Direction = "up" | "down" | "left" | "right";

/** Sent on window with the direction when nothing lies further that way. */
export const FOCUS_EDGE_EVENT = "patina-focus-edge";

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

/**
 * Focus scope: the open dialog when there is one, then an open menu or other
 * element marked `data-focus-scope` that holds focus, otherwise the document.
 */
function scope(current: HTMLElement | null): ParentNode {
  return (
    document.querySelector("dialog[open]") ?? current?.closest("[data-focus-scope]") ?? document
  );
}

/**
 * Landmarks focus stays inside while it can: the sidebar, the top bar, the
 * main region, a library list, a settings section. Up from the last button of
 * a section goes to the row above it, not to the search field far above that.
 */
const REGION = "nav, header, main, aside, [data-nav-region]";

/** Controls whose near edges are this close count as one row for Up and Down. */
const ROW_BAND = 16;

/**
 * Up and Down go to the nearest row first, then to the closest control in it,
 * so Down from a tab reaches the button just below it even when another
 * control further down sits exactly in line. Left and Right keep the in-line
 * scoring, so a card row moves card by card.
 */
function nearest(
  from: DOMRect,
  candidates: HTMLElement[],
  direction: Direction,
): HTMLElement | null {
  const ahead = candidates
    .map((element) => ({ element, rect: element.getBoundingClientRect() }))
    .filter(({ rect }) => gapAlong(from, rect, direction) >= -OVERLAP_TOLERANCE);
  const isVertical = direction === "up" || direction === "down";
  const pool = isVertical ? nearestRow(from, ahead, direction) : ahead;

  let best: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const { element, rect } of pool) {
    const candidateScore = score(from, rect, direction);
    if (candidateScore !== null && candidateScore < bestScore) {
      bestScore = candidateScore;
      best = element;
    }
  }
  return best;
}

type Placed = { element: HTMLElement; rect: DOMRect };

function nearestRow(from: DOMRect, ahead: Placed[], direction: Direction): Placed[] {
  const gap = ({ rect }: Placed) => Math.max(gapAlong(from, rect, direction), 0);
  const closest = Math.min(...ahead.map(gap));
  return ahead.filter((placed) => gap(placed) <= closest + ROW_BAND);
}

/**
 * Up and Down go to a row's cards: its "See all" link sits above them and
 * would catch every move. Right from the last
 * card leads to it instead.
 */
const CARD_LIST = "[data-card-list]";
const ROW_LINK = "[data-row-link]";

function afterLastCard(current: HTMLElement): HTMLElement | null {
  const card = current.closest(`${CARD_LIST} > li`);
  if (!card || card.nextElementSibling) return null;
  return card.closest("section")?.querySelector<HTMLElement>(ROW_LINK) ?? null;
}

/** Moves focus and brings it into view, in one scroll. */
export function focusInView(element: HTMLElement): void {
  // Scrolled first, so the cursor knows where its new target will come to rest.
  if (inputMode() !== undefined) revealInBigPicture(element);
  else element.scrollIntoView({ block: "nearest", inline: "nearest" });
  element.focus({ preventScroll: true });
}

/** The first control of the page that is on screen: where a move without a start begins. */
function firstInPage(candidates: HTMLElement[]): HTMLElement | undefined {
  const page = document.getElementById("main");
  if (!page) return undefined;
  const frame = page.getBoundingClientRect();
  return candidates.find((element) => {
    if (!page.contains(element)) return false;
    const rect = element.getBoundingClientRect();
    return rect.top >= frame.top - OVERLAP_TOLERANCE && rect.top < frame.bottom;
  });
}

export function moveFocus(direction: Direction): boolean {
  noteFocusInput();
  const current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const isVertical = direction === "up" || direction === "down";
  const candidates = [...scope(current).querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (element) =>
      element !== current && !(isVertical && element.matches(ROW_LINK)) && isVisible(element),
  );
  if (!current || current === document.body) {
    const start = firstInPage(candidates) ?? candidates[0];
    if (start) focusInView(start);
    return start !== undefined;
  }

  const from = current.getBoundingClientRect();
  const region = current.closest(REGION);
  const inRegion = region ? candidates.filter((element) => region.contains(element)) : [];
  const rowLink = direction === "right" ? afterLastCard(current) : null;
  const best =
    rowLink ?? nearest(from, inRegion, direction) ?? nearest(from, candidates, direction);
  if (!best) {
    window.dispatchEvent(new CustomEvent(FOCUS_EDGE_EVENT, { detail: direction }));
    return false;
  }
  focusInView(best);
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
