import { type RefObject, useLayoutEffect, useRef } from "react";
import { useLocation } from "react-router";
import { inputMode } from "./inputMode";

/** A link in a page: games can be in several rows, so also which of the same links it was. */
type KeptLink = { href: string; index: number; rowLeft: number };

/** The link that had focus, per place in the history and region name. */
const links = new Map<string, KeptLink>();
/** Rows and covers further down are rendered a few frames after their page. */
const FIND_LIMIT_MS = 1000;

const linksTo = (region: HTMLElement, href: string) =>
  [...region.querySelectorAll<HTMLAnchorElement>("a[href]")].filter(
    (link) => link.getAttribute("href") === href,
  );

/** The row a card is in, when that scrolls sideways. */
const rowOf = (link: HTMLElement) => link.closest<HTMLElement>("ul.overflow-x-auto");

const isFocusFree = () => !document.activeElement || document.activeElement === document.body;

/**
 * Puts focus back on the link it was on when this place in the history was
 * last on screen. For Big Picture, where Back would otherwise leave a
 * controller without a cursor; the scroll position is scrollMemory's.
 */
export function useKeptFocus(ref: RefObject<HTMLElement | null>, name: string) {
  const id = `${name}:${useLocation().key}`;
  const current = useRef(id);
  useLayoutEffect(() => {
    current.current = id;
  }, [id]);
  useLayoutEffect(() => {
    const region = ref.current;
    if (!region) return;
    let focused: HTMLAnchorElement | null = null;
    const onFocusIn = (event: FocusEvent) => {
      focused = (event.target as HTMLElement).closest<HTMLAnchorElement>("a[href]") ?? focused;
    };
    region.addEventListener("focusin", onFocusIn);

    const kept = links.get(current.current);
    const start = performance.now();
    let frame = 0;
    const restore = () => {
      if (!kept || inputMode() === undefined || !isFocusFree()) return;
      const link = linksTo(region, kept.href)[kept.index];
      if (link) {
        rowOf(link)?.scrollTo({ left: kept.rowLeft, behavior: "instant" });
        link.focus({ preventScroll: true });
      } else if (performance.now() - start < FIND_LIMIT_MS) {
        frame = requestAnimationFrame(restore);
      }
    };
    restore();

    return () => {
      cancelAnimationFrame(frame);
      region.removeEventListener("focusin", onFocusIn);
      // Read as the page goes, when its rows have come to rest.
      const href = focused?.getAttribute("href");
      if (!focused?.isConnected || !href) return;
      links.set(current.current, {
        href,
        index: linksTo(region, href).indexOf(focused),
        rowLeft: rowOf(focused)?.scrollLeft ?? 0,
      });
    };
  }, [ref]);
}
