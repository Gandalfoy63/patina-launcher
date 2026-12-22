import { EASE_OUT_SOFT, EASE_SPRING, isMotionReduced } from "@patina/ui";
import { type RefObject, useLayoutEffect, useRef } from "react";

type ChangeMotion = "fade" | "count" | "pop";

const MOTIONS: Record<ChangeMotion, { from: Keyframe; timing: KeyframeAnimationOptions }> = {
  /** Text that says something else now. */
  fade: { from: { opacity: 0 }, timing: { duration: 200, easing: "ease-out" } },
  /** A number that went up or down. Needs a box: `inline-block` on a span. */
  count: {
    from: { opacity: 0, transform: "translateY(6px)" },
    timing: { duration: 200, easing: EASE_OUT_SOFT },
  },
  /** A small thing that lands: a check, a dot, a reaction. */
  pop: {
    from: { opacity: 0.3, transform: "scale(0.6)" },
    timing: { duration: 240, easing: EASE_SPRING },
  },
};

/**
 * Plays a small motion on the element each time `value` changes, and never
 * when it mounts: a refetch, a reordered row or a page seen again stay still.
 */
export function useChangeMotion<T extends Element>(
  value: string | number | boolean | null | undefined,
  motion: ChangeMotion,
): RefObject<T | null> {
  const ref = useRef<T>(null);
  const shown = useRef(value);
  useLayoutEffect(() => {
    if (shown.current === value) return;
    shown.current = value;
    if (isMotionReduced()) return;
    const { from, timing } = MOTIONS[motion];
    ref.current?.animate([from, {}], timing);
  }, [value, motion]);
  return ref;
}
