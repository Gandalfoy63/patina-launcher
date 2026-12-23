import { type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { useLocation, useNavigationType } from "react-router";

/** How far each region was scrolled, per place in the history and region name. */
const positions = new Map<string, number>();

/** Notes the position of `ref` for the place in the history shown now. */
function useNotedScroll(ref: RefObject<HTMLElement | null>, id: string) {
  const current = useRef(id);
  useLayoutEffect(() => {
    current.current = id;
  }, [id]);
  useEffect(() => {
    const region = ref.current;
    if (!region) return;
    const note = () => positions.set(current.current, region.scrollTop);
    region.addEventListener("scroll", note, { passive: true });
    return () => region.removeEventListener("scroll", note);
  }, [ref]);
}

/**
 * For a scrolling region that outlives its pages: a new page starts at its
 * top, Back finds the last one where it was left. A change of filters or tab
 * replaces the address of the same page and moves nothing.
 */
export function useScrollMemory(ref: RefObject<HTMLElement | null>, name: string) {
  const { key, pathname } = useLocation();
  const isBack = useNavigationType() === "POP";
  const shownPath = useRef<string | null>(null);
  const id = `${name}:${key}`;
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once per place in the history
  useLayoutEffect(() => {
    const isSamePage = shownPath.current === pathname;
    shownPath.current = pathname;
    if (isBack) ref.current?.scrollTo({ top: positions.get(id) ?? 0, behavior: "instant" });
    else if (!isSamePage) ref.current?.scrollTo({ top: 0, behavior: "instant" });
  }, [id]);
  useNotedScroll(ref, id);
}

/**
 * For a list that mounts with its page: where it was when this place in the
 * history was last on screen, or 0. `isReady` once its content has a height.
 */
export function useKeptScroll(
  ref: RefObject<HTMLElement | null>,
  name: string,
  isReady: boolean,
): number {
  const { key } = useLocation();
  const id = `${name}:${key}`;
  const start = useRef(positions.get(id) ?? 0).current;
  const hasRestored = useRef(false);
  useLayoutEffect(() => {
    if (!isReady || hasRestored.current) return;
    hasRestored.current = true;
    if (start > 0) ref.current?.scrollTo({ top: start, behavior: "instant" });
  }, [ref, isReady, start]);
  useNotedScroll(ref, id);
  return start;
}
