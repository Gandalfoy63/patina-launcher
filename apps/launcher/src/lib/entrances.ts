import { ARRIVE_MS, EASE_OUT_SOFT, isMotionReduced } from "@patina/ui";
import { type RefObject, useLayoutEffect, useRef } from "react";

/** Pages whose entrance has played since the app started. */
const seen = new Set<string>();
/** These keep time instead of bringing something in. */
const TIMERS = new Set(["spotlight-progress"]);

/**
 * Jumps every entrance that has just started under `root` to its end, before
 * the first paint: what is there shows at once, whole and in its place.
 */
function finishEntrances(root: HTMLElement) {
  for (const animation of root.getAnimations({ subtree: true })) {
    if (!(animation instanceof CSSAnimation) || TIMERS.has(animation.animationName)) continue;
    const { effect } = animation;
    if (!(effect instanceof KeyframeEffect)) continue;
    // A skeleton keeps its wait: most answers are there before it would show.
    if (effect.target?.classList.contains("skeleton")) continue;
    if (Number.isFinite(effect.getComputedTiming().endTime)) animation.finish();
  }
}

/** Regions on their way in, so one inside another does not move twice. */
const entering = new Map<HTMLElement, Animation>();

/**
 * Brings a region in as one: it has a layer of its own from the start
 * (will-change), and the web engine shows any new one blank for a moment.
 * From half there and not from nothing, so a page never goes blank first.
 */
function enter(region: HTMLElement) {
  if (isMotionReduced()) return;
  for (const [other, animation] of entering) {
    if (other !== region && other.contains(region)) return;
    if (region.contains(other)) animation.cancel();
  }
  const animation = region.animate([{ opacity: 0.5, transform: "translateY(8px)" }, {}], {
    duration: ARRIVE_MS,
    easing: EASE_OUT_SOFT,
  });
  entering.set(region, animation);
  const forget = () => {
    if (entering.get(region) === animation) entering.delete(region);
  };
  animation.addEventListener("finish", forget);
  animation.addEventListener("cancel", forget);
}

/**
 * The entrance of `page`, in the region that is or holds `ref`, plays the
 * first time it is opened in a session. On a return the page is simply there,
 * as it was left. `isContinued`: it takes the place of a page like it.
 * `isInner`: a region inside a page, which arrives with that page at first.
 */
export function useEntranceOnce(
  ref: RefObject<HTMLElement | null>,
  page: string,
  { isContinued = false, isInner = false } = {},
) {
  const current = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (current.current === page) return;
    const isFirst = current.current === null;
    current.current = page;
    const isReturn = seen.has(page);
    seen.add(page);
    if (!ref.current) return;
    if (isReturn || isContinued) finishEntrances(ref.current);
    else if (!isInner || !isFirst) {
      const region = ref.current.closest<HTMLElement>('[data-page="whole"]');
      if (region) enter(region);
    }
  }, [ref, page, isContinued, isInner]);
}
