import { isMotionReduced } from "@patina/ui";
import { runEachFrame, stopRunning, THEN_FOLLOW } from "../lib/frames";
import { scrollAhead } from "../lib/glideScroll";
import { inputMode, onInputModeChange } from "../lib/inputMode";
import { FOCUS_EDGE_EVENT } from "../lib/spatialNavigation";

/** The spring between two targets: quick, with a touch of overshoot. */
const STIFFNESS = 760;
const DAMPING = 43;
/** Small steps keep the spring even when a frame is late. */
const SUBSTEP_SECONDS = 0.004;
const REST_PX = 0.2;
const REST_SPEED = 6;
/** Frames without a change before the cursor counts as at rest. */
const REST_FRAMES = 20;
/** At rest it only looks now and then whether its target moved by itself. */
const LOOK_EVERY_MS = 250;
/** In rem, so they grow with the screen and the viewing distance. */
const GAP_REM = 0.25;
const LINE_REM = 0.16;
/** One corner. Two of them are the smallest ring there is. */
const CORNER_REM = 0.9;
const BREATH_REM = 0.3;
/** How much wider it starts when it comes from nowhere, and closes in. */
const CLOSE_IN_REM = 0.5;
const EDGE_BUMP_REM = 34;
const PRESS_REM = 20;
/** Straight pieces run this far under the corners, so no gap can open. */
const OVERLAP_PX = 1;

type Box = { x: number; y: number; w: number; h: number };
const AXES = ["x", "y", "w", "h"] as const;
const nothing = (): Box => ({ x: 0, y: 0, w: 0, h: 0 });

type Ring = { pieces: HTMLElement[]; outset: number };

/** What the cursor is around: the marked part of the focused control, or all of it. */
function targetOf(element: Element | null): HTMLElement | null {
  if (!(element instanceof HTMLElement) || element === document.body) return null;
  if (element.closest(".launch-scene")) return null;
  return element.querySelector<HTMLElement>("[data-cursor-box]") ?? element;
}

/** Whether the middle of the target is in view of the region it scrolls in. */
function isInView(target: HTMLElement, rect: DOMRect): boolean {
  const x = rect.left + rect.width / 2;
  const y = rect.top + rect.height / 2;
  if (x < 0 || y < 0 || x > window.innerWidth || y > window.innerHeight) return false;
  const region = target.closest("ul, main, [role=listbox], [data-page]")?.getBoundingClientRect();
  if (!region) return true;
  return x >= region.left && x <= region.right && y >= region.top && y <= region.bottom;
}

/**
 * Runs Big Picture's cursor in `root` (FocusCursor.tsx): a ring that glides
 * from one focused control to the next and stays on it while the page scrolls.
 * It keeps an offset from the live place of its target, which the spring lets
 * go to nothing, so a target that moves is followed without lag. Each frame
 * only places pieces already drawn: nothing is painted again on the way.
 * Returns the way to stop.
 */
export function runCursor(root: HTMLElement): () => void {
  const document_ = document.documentElement;
  const body = root.querySelector<HTMLElement>("[data-body]");
  const rings: Ring[] = [...root.querySelectorAll<HTMLElement>("[data-ring]")].map((ring) => ({
    pieces: [...ring.children] as HTMLElement[],
    outset: 0,
  }));
  const breathing = root.querySelector<HTMLElement>("[data-breath]");
  if (!body || !breathing) return () => undefined;

  let target: HTMLElement | null = null;
  let layer: Element | null = null;
  let isShown = false;
  let shown = nothing();
  let offset = nothing();
  let speed = nothing();
  let stillFrames = 0;
  let corner = 0;
  let line = 0;
  let gap = 0;
  let rem = 16;

  const snap = (value: number) =>
    Math.round(value * window.devicePixelRatio) / window.devicePixelRatio;

  const measure = () => {
    rem = Number.parseFloat(getComputedStyle(document_).fontSize);
    [corner, gap] = [snap(CORNER_REM * rem), snap(GAP_REM * rem)];
    line = Math.max(2, snap(LINE_REM * rem));
    root.style.setProperty("--cursor-corner", `${corner}px`);
    root.style.setProperty("--cursor-line", `${line}px`);
    for (const [index, ring] of rings.entries()) ring.outset = index * line;
  };

  /** Where the ring belongs around `rect`, never smaller than its own corners. */
  const around = (rect: DOMRect, ahead: { x: number; y: number }): Box => {
    const w = Math.max(rect.width + 2 * gap, 2 * corner);
    const h = Math.max(rect.height + 2 * gap, 2 * corner);
    return {
      x: rect.left - ahead.x - (w - rect.width) / 2,
      y: rect.top - ahead.y - (h - rect.height) / 2,
      w,
      h,
    };
  };

  const draw = (box: Box) => {
    // Whole pixels, so pieces that touch never let the page through.
    const [left, top] = [snap(box.x), snap(box.y)];
    const [right, bottom] = [
      Math.max(snap(box.x + box.w), left + 2 * corner),
      Math.max(snap(box.y + box.h), top + 2 * corner),
    ];
    for (const { pieces, outset } of rings) {
      const [l, t, r, b] = [left - outset, top - outset, right + outset, bottom + outset];
      const inner = corner - OVERLAP_PX;
      const across = r - l - 2 * inner;
      const down = b - t - 2 * inner;
      const places = [
        `translate(${l}px, ${t}px)`,
        `translate(${r - corner}px, ${t}px)`,
        `translate(${r - corner}px, ${b - corner}px)`,
        `translate(${l}px, ${b - corner}px)`,
        `translate(${l + inner}px, ${t}px) scaleX(${across})`,
        `translate(${r - line}px, ${t + inner}px) scaleY(${down})`,
        `translate(${l + inner}px, ${b - line}px) scaleX(${across})`,
        `translate(${l}px, ${t + inner}px) scaleY(${down})`,
      ];
      for (const [index, place] of places.entries()) {
        const piece = pieces[index];
        if (piece) piece.style.transform = place;
      }
    }
  };

  const setShown = (next: boolean) => {
    if (next === isShown) return;
    isShown = next;
    root.toggleAttribute("data-shown", next);
  };

  const rest = () => {
    if (!isShown || isMotionReduced()) return;
    const breath = 2 * BREATH_REM * rem;
    breathing.style.left = `${snap(shown.x)}px`;
    breathing.style.top = `${snap(shown.y)}px`;
    breathing.style.width = `${snap(shown.w)}px`;
    breathing.style.height = `${snap(shown.h)}px`;
    body.style.setProperty("--cursor-breath-x", String(1 + breath / shown.w));
    body.style.setProperty("--cursor-breath-y", String(1 + breath / shown.h));
    body.dataset.rest = "";
  };

  const settle = (dt: number): boolean => {
    let isMoving = false;
    for (let left = dt; left > 0; left -= SUBSTEP_SECONDS) {
      const part = Math.min(left, SUBSTEP_SECONDS);
      for (const axis of AXES) {
        speed[axis] -= (STIFFNESS * offset[axis] + DAMPING * speed[axis]) * part;
        offset[axis] += speed[axis] * part;
      }
    }
    for (const axis of AXES) {
      if (Math.abs(offset[axis]) > REST_PX || Math.abs(speed[axis]) > REST_SPEED) isMoving = true;
      else [offset[axis], speed[axis]] = [0, 0];
    }
    return isMoving;
  };

  const step = (dt: number): boolean => {
    const rect = target?.isConnected ? target.getBoundingClientRect() : undefined;
    const ahead = target ? scrollAhead(target) : { x: 0, y: 0 };
    const isScrolling = Math.abs(ahead.x) + Math.abs(ahead.y) > 0;
    const canShow =
      target !== null &&
      rect !== undefined &&
      inputMode() === "focus" &&
      rect.width > 0 &&
      rect.height > 0 &&
      !document.querySelector(".launch-scene") &&
      (isScrolling || isInView(target, rect));
    if (!canShow) {
      setShown(false);
      return false;
    }
    const place = around(rect, ahead);
    if (!isShown) {
      // From nowhere it closes in on its target instead of flying across the screen.
      const wider = isMotionReduced() ? 0 : CLOSE_IN_REM * rem;
      offset = { x: -wider, y: -wider, w: 2 * wider, h: 2 * wider };
      speed = nothing();
    }
    const isMoving = settle(dt);
    const next = nothing();
    for (const axis of AXES) next[axis] = place[axis] + offset[axis];
    const isStill = !isMoving && !isScrolling && AXES.every((axis) => next[axis] === shown[axis]);
    stillFrames = isStill ? stillFrames + 1 : 0;
    if (!isStill || !isShown) {
      shown = next;
      delete body.dataset.rest;
      draw(shown);
    }
    setShown(true);
    document_.dataset.cursor = "on";
    if (stillFrames < REST_FRAMES) return true;
    rest();
    return false;
  };

  const wake = () => {
    stillFrames = 0;
    runEachFrame(THEN_FOLLOW, step);
  };

  /** A dialog opens above everything, the cursor included: it goes back on top. */
  const raise = () => {
    const next = document.activeElement?.closest("dialog[open], [popover]") ?? null;
    if (next === layer && root.matches(":popover-open")) return;
    layer = next;
    if (root.matches(":popover-open")) root.hidePopover();
    root.showPopover();
  };

  const observer = new ResizeObserver(wake);
  const follow = () => {
    const next = targetOf(document.activeElement);
    if (next !== target) {
      if (target) observer.unobserve(target);
      target = next;
      if (next) {
        observer.observe(next);
        raise();
        const style = getComputedStyle(next);
        const radius = Number.parseFloat(style.borderTopLeftRadius) || 0;
        root.style.setProperty("--cursor-radius", `${Math.min(radius + gap, corner)}px`);
        const family = next.closest<HTMLElement>("[data-platform-family]")?.dataset.platformFamily;
        if (family) root.dataset.platformFamily = family;
        else delete root.dataset.platformFamily;
        if (isShown) {
          const place = around(next.getBoundingClientRect(), scrollAhead(next));
          for (const axis of AXES) offset[axis] = isMotionReduced() ? 0 : shown[axis] - place[axis];
          if (isMotionReduced()) speed = nothing();
        }
      }
    }
    wake();
  };

  const bump = (event: Event) => {
    if (!isShown || isMotionReduced()) return;
    const direction = (event as CustomEvent<string>).detail;
    const push = EDGE_BUMP_REM * rem * (direction === "left" || direction === "up" ? -1 : 1);
    speed[direction === "left" || direction === "right" ? "x" : "y"] += push;
    wake();
  };
  /** It squeezes what is chosen, and lets go. */
  const press = () => {
    if (!isShown || isMotionReduced()) return;
    const push = PRESS_REM * rem;
    speed = {
      x: speed.x + push,
      y: speed.y + push,
      w: speed.w - 2 * push,
      h: speed.h - 2 * push,
    };
    wake();
  };
  const resize = () => {
    measure();
    wake();
  };
  // Focus that is lost with its element sends no event, and scripts move things unseen.
  const look = () => {
    if (targetOf(document.activeElement) !== target) follow();
    else if (target && isShown) {
      const place = around(target.getBoundingClientRect(), scrollAhead(target));
      if (AXES.some((axis) => Math.abs(place[axis] - shown[axis]) > REST_PX)) wake();
    } else if (target) wake();
  };

  measure();
  follow();
  const stopMode = onInputModeChange(wake);
  const timer = window.setInterval(look, LOOK_EVERY_MS);
  document.addEventListener("focusin", follow);
  document.addEventListener("scroll", wake, { capture: true, passive: true });
  document.addEventListener("animationstart", wake, { capture: true });
  document.addEventListener("click", press, { capture: true });
  window.addEventListener(FOCUS_EDGE_EVENT, bump);
  window.addEventListener("resize", resize);
  return () => {
    stopMode();
    window.clearInterval(timer);
    observer.disconnect();
    stopRunning(THEN_FOLLOW);
    document.removeEventListener("focusin", follow);
    document.removeEventListener("scroll", wake, { capture: true });
    document.removeEventListener("animationstart", wake, { capture: true });
    document.removeEventListener("click", press, { capture: true });
    window.removeEventListener(FOCUS_EDGE_EVENT, bump);
    window.removeEventListener("resize", resize);
    delete document_.dataset.cursor;
  };
}
