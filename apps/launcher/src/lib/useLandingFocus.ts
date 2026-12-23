import { type RefObject, useEffect } from "react";

/**
 * When a page opens with focus nowhere (after search, a link or Back), puts it
 * on the first control of `ref`, such as Play, so the next controller press
 * acts on the page. Focus the user placed somewhere, such as the game list
 * beside it, stays where it is.
 */
export function useLandingFocus(ref: RefObject<HTMLElement | null>, pageKey: string) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once per page shown
  useEffect(() => {
    const active = document.activeElement;
    if (active && active !== document.body) return;
    // Without scrolling: Back has just put the page where it was left.
    ref.current
      ?.querySelector<HTMLElement>("button:not([disabled]), a[href]")
      ?.focus({ preventScroll: true });
  }, [pageKey]);
}
