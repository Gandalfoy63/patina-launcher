import { type RefObject, useEffect, useState } from "react";

/**
 * Whether `target` is in view in a window the player is using. Trailers and
 * other lasting motion stop when it is not: they would only take power from
 * the game being played.
 */
export function useIsWatched(target: RefObject<Element | null>): boolean {
  const [isActive, setIsActive] = useState(() => !document.hidden && document.hasFocus());
  const [isInView, setIsInView] = useState(true);
  useEffect(() => {
    const update = () => setIsActive(!document.hidden && document.hasFocus());
    window.addEventListener("focus", update);
    window.addEventListener("blur", update);
    document.addEventListener("visibilitychange", update);
    return () => {
      window.removeEventListener("focus", update);
      window.removeEventListener("blur", update);
      document.removeEventListener("visibilitychange", update);
    };
  }, []);
  useEffect(() => {
    if (!target.current) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry) setIsInView(entry.isIntersecting);
    });
    observer.observe(target.current);
    return () => observer.disconnect();
  }, [target]);
  return isActive && isInView;
}
