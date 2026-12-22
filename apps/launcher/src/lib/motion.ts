import { isMotionReduced } from "@patina/ui";
import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void): () => void {
  const media = window.matchMedia("(prefers-reduced-motion: reduce)");
  media.addEventListener("change", onChange);
  const observer = new MutationObserver(onChange);
  observer.observe(document.documentElement, { attributeFilter: ["data-motion"] });
  return () => {
    media.removeEventListener("change", onChange);
    observer.disconnect();
  };
}

/** Whether the system or Patina's own setting asks for less motion; trailers then never autoplay. */
export function useReducedMotion(): boolean {
  return useSyncExternalStore(subscribe, isMotionReduced);
}
