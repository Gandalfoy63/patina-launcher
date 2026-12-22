import { cx, type Flight, glideFrom, isMotionReduced, type Place, placeWithin } from "@patina/ui";
import { type ReactNode, type RefObject, useLayoutEffect, useRef } from "react";
import "./shell.css";

const APPEAR_MS = 160;
const SHAKE_MS = 240;
/** Past this many the rest are out of view, or too many to move at once. */
const MAX_MOVING = 24;

/**
 * Items marked `data-slide="id"` glide to their new place when a list changes,
 * and new ones fade in. `root` must be positioned. Runs only when `changeKey`
 * changes, so refetched data with the same items moves nothing.
 */
export function useSlidingItems(root: RefObject<HTMLElement | null>, changeKey: string) {
  const places = useRef(new Map<string, Place>());
  const flights = useRef(new Map<string, Flight>());
  const windowWidth = useRef(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the key says when the items may have moved
  useLayoutEffect(() => {
    const before = places.current;
    const running = flights.current;
    const items = [...(root.current?.querySelectorAll<HTMLElement>("[data-slide]") ?? [])].map(
      (element) => ({
        element,
        id: element.dataset.slide ?? "",
        // The left edge: an item that got wider must not start to the side.
        place: placeWithin(element, root.current as HTMLElement, "left"),
      }),
    );
    places.current = new Map(items.map(({ id, place }) => [id, place]));
    flights.current = new Map();
    // Places from another window size say nothing about what moved in the list.
    const isResized = windowWidth.current !== window.innerWidth;
    windowWidth.current = window.innerWidth;
    if (before.size === 0 || isResized || isMotionReduced()) return;
    let moving = 0;
    for (const { element, id, place } of items) {
      if (moving >= MAX_MOVING) break;
      const from = before.get(id);
      if (!from) {
        element.animate([{ opacity: 0 }, {}], { duration: APPEAR_MS, easing: "ease-out" });
        moving += 1;
        continue;
      }
      const flight = glideFrom(element, from, place, running.get(id));
      if (!flight) continue;
      flights.current.set(id, flight);
      moving += 1;
    }
  }, [changeKey]);
}

/** One of two labels, cross-faded in the room of the wider one, so the button keeps its size. */
export function SwapLabel({
  isSwapped,
  label,
  swapped,
}: {
  isSwapped: boolean;
  label: ReactNode;
  swapped: ReactNode;
}) {
  const layer = (isShown: boolean) =>
    cx(
      "col-start-1 row-start-1 text-center transition-opacity duration-(--duration-base) ease-standard",
      !isShown && "opacity-0",
    );
  return (
    <span className="grid">
      <span aria-hidden={isSwapped} className={layer(!isSwapped)}>
        {label}
      </span>
      <span aria-hidden={!isSwapped} className={layer(isSwapped)}>
        {swapped}
      </span>
    </span>
  );
}

/** A short refusal, like a wrong PIN. */
export function shake(element: HTMLElement | null) {
  if (!element || isMotionReduced()) return;
  element.animate(
    [0, -6, 5, -3, 0].map((x) => ({ transform: `translateX(${x}px)` })),
    { duration: SHAKE_MS, easing: "ease-out" },
  );
}
