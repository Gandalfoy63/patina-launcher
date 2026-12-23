import { useSyncExternalStore } from "react";

/** The art Big Picture shows behind its page. `isSoft`: too small for the screen, so it is blurred on purpose. */
export type HeroArt = { src: string; isSoft: boolean };

let current: HeroArt | null = null;
const listeners = new Set<() => void>();

/** Asks for `art` behind the page; `null` leaves it to the backdrop. The screen shows it once it is ready. */
export function setHeroArt(art: HeroArt | null): void {
  if (art?.src === current?.src && art?.isSoft === current?.isSoft) return;
  current = art;
  for (const listener of listeners) listener();
}

export function useHeroArt(): HeroArt | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => current,
  );
}
