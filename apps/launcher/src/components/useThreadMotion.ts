import { EASE_OUT_SOFT, EASE_SPRING, isMotionReduced } from "@patina/ui";
import { type RefObject, useLayoutEffect, useRef } from "react";

const SHIFT_MS = 300;
const LAND_MS = 280;
/** After a reconnection many can come at once: only the last ones move. */
const MAX_LANDING = 4;
/** Closer to the end than this, the reader is following the conversation. */
const NEAR_END_PX = 64;

type Shown = { newestId?: number; oldestId?: number; oldestTop: number };

/**
 * Keeps a conversation's scroll and motion together. Opening it starts at the
 * end, without motion. A new message lands from its author's side while the
 * thread slides up to make room. Older messages are added above without
 * moving what is being read: WebKit has no scroll anchoring of its own.
 *
 * The box and the list must both be positioned, and each message carries
 * `data-message-id`, plus `data-mine` on the viewer's own.
 */
export function useThreadMotion(
  isLoaded: boolean,
  oldestId: number | undefined,
  newestId: number | undefined,
): { boxRef: RefObject<HTMLDivElement | null>; listRef: RefObject<HTMLOListElement | null> } {
  const boxRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLOListElement>(null);
  const shown = useRef<Shown | null>(null);
  const shift = useRef<Animation | null>(null);

  useLayoutEffect(() => {
    const box = boxRef.current;
    const list = listRef.current;
    if (!isLoaded || !box || !list) return;
    const find = (id: number | undefined) =>
      id === undefined ? null : list.querySelector<HTMLElement>(`[data-message-id="${id}"]`);
    const topOf = (row: HTMLElement | null) => (row ? list.offsetTop + row.offsetTop : 0);
    const bottomOf = (row: HTMLElement) => row.offsetTop + row.offsetHeight;

    const previous = shown.current;
    const oldest = find(oldestId);
    const newest = find(newestId);

    const firstShown = find(previous?.oldestId);
    if (previous && firstShown && previous.oldestId !== oldestId) {
      box.scrollTop += topOf(firstShown) - previous.oldestTop;
    }
    if (newest && previous?.newestId !== newestId) {
      const lastShown = find(previous?.newestId);
      const added = lastShown ? bottomOf(newest) - bottomOf(lastShown) : 0;
      const wasNearEnd = box.scrollHeight - added - box.clientHeight - box.scrollTop <= NEAR_END_PX;
      box.scrollTop = box.scrollHeight;
      if (previous && !isMotionReduced()) {
        if (added > 0 && added < box.clientHeight && wasNearEnd) {
          // Two in a row: go on from where the first shift has got to.
          const rest =
            shift.current?.playState === "running"
              ? new DOMMatrix(getComputedStyle(list).transform).f
              : 0;
          shift.current?.cancel();
          shift.current = list.animate(
            [{ transform: `translateY(${added + rest}px)` }, { transform: "none" }],
            { duration: SHIFT_MS, easing: EASE_OUT_SOFT },
          );
        }
        land(list, lastShown);
      }
    }
    shown.current = { newestId, oldestId, oldestTop: topOf(oldest) };
  }, [isLoaded, oldestId, newestId]);

  return { boxRef, listRef };
}

/** Everything after `lastShown` is new. */
function land(list: HTMLOListElement, lastShown: HTMLElement | null): void {
  const rows = [...list.querySelectorAll<HTMLElement>("[data-message-id]")];
  const added = rows.slice(lastShown ? rows.indexOf(lastShown) + 1 : 0);
  for (const row of added.slice(-MAX_LANDING)) {
    const isMine = row.dataset.mine !== undefined;
    const origin = isMine ? "100% 100%" : "0% 100%";
    row.animate(
      [
        {
          opacity: 0,
          transform: isMine ? "translateY(10px) scale(0.94)" : "translateX(-10px) scale(0.96)",
          transformOrigin: origin,
        },
        { transformOrigin: origin },
      ],
      { duration: LAND_MS, easing: EASE_SPRING },
    );
  }
}
