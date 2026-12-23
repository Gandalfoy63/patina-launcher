import { type ReactNode, useLayoutEffect, useRef } from "react";
import { useNearView } from "../lib/useNearView";

/** How far below the view a section starts to load, so scrolling meets it whole. */
const LOAD_MARGIN_PX = 600;
/** About as tall as most sections, until one of this kind has been measured. */
const FIRST_GUESS_PX = 160;

/** Sections already loaded once: on a return they are there from the start. */
const loaded = new Set<string>();
/** The last height of each kind of section, held open until it loads. */
const heights = new Map<string, number>();

/**
 * One section of the game page. A page has up to 25, each with its own
 * commands: those far below the view wait until someone comes near.
 */
export function GameSection({
  id,
  gameId,
  title,
  isEager = false,
  children,
}: {
  id: string;
  gameId: string;
  title: string;
  /** Loads at once, for a section that opens something by itself. */
  isEager?: boolean;
  children: ReactNode;
}) {
  const key = `${gameId}:${id}`;
  const ref = useRef<HTMLElement>(null);
  const [isLoaded] = useNearView(ref, LOAD_MARGIN_PX, isEager || loaded.has(key));

  useLayoutEffect(() => {
    const section = ref.current;
    if (!section || !isLoaded) return;
    loaded.add(key);
    return () => void heights.set(id, section.offsetHeight);
  }, [id, key, isLoaded]);

  return (
    <section
      ref={ref}
      aria-labelledby={`${id}-heading`}
      style={isLoaded ? undefined : { minHeight: heights.get(id) ?? FIRST_GUESS_PX }}
    >
      <h2 id={`${id}-heading`} className="mb-4 font-semibold text-fg text-lg">
        {title}
      </h2>
      {isLoaded && children}
    </section>
  );
}
