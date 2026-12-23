import { isMotionReduced } from "@patina/ui";
import { runEachFrame, SCROLL_FIRST } from "./frames";

/** How hard a region is pulled to its place, per second: there in about a third of a second. */
const PULL = 15;
/** Closer and slower than this is there. */
const REST_PX = 1.5;
const REST_SPEED = 30;
/** A region this far from where it was put was scrolled by someone else. */
const TAKEN_OVER_PX = 2;
/** Room left around what is brought into view, so its neighbours show. */
const VERTICAL_ROOM_REM = 1.25;
const HORIZONTAL_ROOM = 0.9;
/** What comes into view whole with the item in it: a row with its title, the hero. */
const BLOCKS = "section, [data-row]";

type Axis = "left" | "top";
type Travel = { to: number; at: number; speed: number; put: number };
type Glide = Partial<Record<Axis, Travel>>;

const glides = new Map<HTMLElement, Glide>();

const read = (region: HTMLElement, axis: Axis) =>
  axis === "left" ? region.scrollLeft : region.scrollTop;

/** A spring without overshoot: moves on from its present speed when the target changes. */
function advance(travel: Travel, dt: number): boolean {
  const offset = travel.at - travel.to;
  const push = (travel.speed + PULL * offset) * dt;
  const decay = Math.exp(-PULL * dt);
  travel.at = travel.to + (offset + push) * decay;
  travel.speed = (travel.speed - PULL * push) * decay;
  const isThere = Math.abs(travel.at - travel.to) < REST_PX && Math.abs(travel.speed) < REST_SPEED;
  if (isThere) travel.at = travel.to;
  return !isThere;
}

function step(dt: number): boolean {
  for (const [region, glide] of glides) {
    for (const axis of ["left", "top"] as const) {
      const travel = glide[axis];
      if (!travel) continue;
      if (!region.isConnected || Math.abs(read(region, axis) - travel.put) > TAKEN_OVER_PX) {
        delete glide[axis];
        continue;
      }
      if (!advance(travel, dt)) delete glide[axis];
      region.scrollTo({ [axis]: Math.round(travel.at), behavior: "instant" });
      travel.put = read(region, axis);
    }
    if (!glide.left && !glide.top) glides.delete(region);
  }
  return glides.size > 0;
}

/** How far a region still has to go. */
function remaining(region: HTMLElement, axis: Axis): number {
  const travel = glides.get(region)?.[axis];
  return travel ? travel.to - read(region, axis) : 0;
}

function scrollBy(region: HTMLElement, axis: Axis, to: number) {
  const at = read(region, axis);
  if (isMotionReduced()) {
    region.scrollTo({ [axis]: to, behavior: "instant" });
    return;
  }
  const glide = glides.get(region) ?? {};
  const travel = glide[axis];
  glide[axis] = travel ? { ...travel, to } : { to, at, speed: 0, put: at };
  glides.set(region, glide);
  runEachFrame(SCROLL_FIRST, step);
}

function scrolls(region: HTMLElement, axis: Axis): boolean {
  const style = getComputedStyle(region);
  const overflow = axis === "left" ? style.overflowX : style.overflowY;
  if (overflow !== "auto" && overflow !== "scroll") return false;
  return axis === "left"
    ? region.scrollWidth > region.clientWidth
    : region.scrollHeight > region.clientHeight;
}

/** The shortest way to bring `start..end` inside `0..size`, with `room` on both sides. */
export function shortestWay(start: number, end: number, size: number, room: number): number {
  const kept = Math.max(0, Math.min(room, (size - (end - start)) / 2));
  if (start < kept) return start - kept;
  if (end > size - kept) return Math.min(end - (size - kept), start - kept);
  return 0;
}

/**
 * Brings `element` into view in every region around it, one glide per region
 * and direction. A new call while one runs changes where it goes, so holding
 * a direction scrolls evenly instead of starting again with each step.
 */
export function revealInBigPicture(element: HTMLElement): void {
  const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  // Where regions inside will leave it, seen from the ones further out.
  let shift = { left: 0, top: 0 };
  for (let region = element.parentElement; region; region = region.parentElement) {
    if (region === document.body) return;
    const frame = region.getBoundingClientRect();
    if (scrolls(region, "left")) {
      const rest = remaining(region, "left");
      const rect = element.getBoundingClientRect();
      const start = rect.left - shift.left - rest - frame.left;
      const way = shortestWay(
        start,
        start + rect.width,
        region.clientWidth,
        rect.width * HORIZONTAL_ROOM,
      );
      const from = read(region, "left") + rest;
      const to = Math.max(0, Math.min(from + way, region.scrollWidth - region.clientWidth));
      if (to !== from) scrollBy(region, "left", to);
      shift = { ...shift, left: shift.left + to - read(region, "left") };
    }
    if (scrolls(region, "top")) {
      const room = rem * VERTICAL_ROOM_REM;
      const block = element.closest<HTMLElement>(BLOCKS);
      const isWhole =
        block !== null &&
        region.contains(block) &&
        block.getBoundingClientRect().height <= region.clientHeight - 2 * room;
      const rect = (isWhole ? block : element).getBoundingClientRect();
      const rest = remaining(region, "top");
      const start = rect.top - shift.top - rest - frame.top;
      const way = shortestWay(start, start + rect.height, region.clientHeight, room);
      const from = read(region, "top") + rest;
      const to = Math.max(0, Math.min(from + way, region.scrollHeight - region.clientHeight));
      if (to !== from) scrollBy(region, "top", to);
      shift = { ...shift, top: shift.top + to - read(region, "top") };
    }
  }
}

/** How far `element` will still move because of the regions around it. */
export function scrollAhead(element: HTMLElement): { x: number; y: number } {
  let [x, y] = [0, 0];
  for (const [region] of glides) {
    if (!region.contains(element)) continue;
    x += remaining(region, "left");
    y += remaining(region, "top");
  }
  return { x, y };
}
