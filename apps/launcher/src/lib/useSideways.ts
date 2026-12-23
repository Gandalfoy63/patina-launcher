import { isMotionReduced } from "@patina/ui";
import { type RefObject, useEffect, useState } from "react";

/** Part of the view a press moves by, so the last card in sight is still there after it. */
const PAGE_PART = 0.85;
/** Positions are fractions of a pixel on scaled screens. */
const SLACK_PX = 2;

/** Whether a line that scrolls sideways goes on to each side, and the way to page through it. */
export function useSideways(ref: RefObject<HTMLElement | null>) {
  const [ends, setEnds] = useState({ hasBefore: false, hasAfter: false });
  useEffect(() => {
    const track = ref.current;
    if (!track) return;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const hasBefore = track.scrollLeft > SLACK_PX;
      const hasAfter = track.scrollLeft + track.clientWidth < track.scrollWidth - SLACK_PX;
      setEnds((last) =>
        last.hasBefore === hasBefore && last.hasAfter === hasAfter ? last : { hasBefore, hasAfter },
      );
    };
    const measureSoon = () => {
      frame ||= requestAnimationFrame(measure);
    };
    measureSoon();
    const resized = new ResizeObserver(measureSoon);
    resized.observe(track);
    // Cards that join or leave change its length, not its own size.
    const changed = new MutationObserver(measureSoon);
    changed.observe(track, { childList: true });
    track.addEventListener("scroll", measureSoon, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      resized.disconnect();
      changed.disconnect();
      track.removeEventListener("scroll", measureSoon);
    };
  }, [ref]);

  const page = (direction: -1 | 1) => {
    const track = ref.current;
    if (!track) return;
    track.scrollBy({
      left: direction * track.clientWidth * PAGE_PART,
      behavior: isMotionReduced() ? "instant" : "smooth",
    });
  };
  return { ...ends, page };
}
