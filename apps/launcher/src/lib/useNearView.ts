import { type RefObject, useEffect, useState } from "react";

/**
 * True from the moment `ref` comes within `margin` pixels of the view of the
 * region it scrolls in, and from then on: for content that can wait.
 */
export function useNearView(
  ref: RefObject<HTMLElement | null>,
  margin: number,
  isInitially = false,
): [boolean, () => void] {
  const [isNear, setIsNear] = useState(isInitially);
  useEffect(() => {
    const element = ref.current;
    if (isNear || !element) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) setIsNear(true);
      },
      // The margin only counts around the region that scrolls.
      { root: element.closest("[data-page]"), rootMargin: `${margin}px 0px` },
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref, margin, isNear]);
  return [isNear, () => setIsNear(true)];
}
