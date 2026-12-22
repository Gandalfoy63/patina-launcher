import type { NavIcon } from "./navIcons";

export type NavItem = {
  to: string;
  label: string;
  icon: NavIcon;
  /** Unread or waiting items, shown beside the label. */
  count?: number;
};

/** The tab a path belongs to: the longest matching prefix, Home only for "/". */
export function tabIndex(items: NavItem[], path: string): number {
  let best = -1;
  items.forEach(({ to }, index) => {
    const isMatch = to === "/" ? path === "/" : path === to || path.startsWith(`${to}/`);
    if (isMatch && (best === -1 || to.length > (items[best]?.to.length ?? 0))) best = index;
  });
  return best;
}
