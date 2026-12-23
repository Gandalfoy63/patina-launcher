import type { StoreList } from "@patina/bindings/StoreList";
import { cx, IconButton, SelectionMark } from "@patina/ui";
import {
  CalendarDays,
  ChartNoAxesColumn,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Compass,
  Fingerprint,
  Gift,
  Heart,
  type LucideIcon,
  Rocket,
  Shapes,
  Sparkles,
  Star,
  Tag,
  Tent,
  Trophy,
} from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { Link, useLocation } from "react-router";
import { useT } from "../../i18n/I18nProvider";
import { useGamepadAction } from "../../lib/gamepadActions";
import { focusInView } from "../../lib/spatialNavigation";
import { BROWSE_PATH, parseStoreQuery } from "../../lib/storeQuery";
import { useSideways } from "../../lib/useSideways";
import { type HubTab, hubTab, listHref, tabHref } from "./categories";
import { GenreDialog } from "./GenreDialog";

type Category = { id: string; icon: LucideIcon; href: string };

const listed = (list: StoreList, icon: LucideIcon): Category => ({
  id: list,
  icon,
  href: listHref(list),
});
const tabbed = (tab: HubTab, icon: LucideIcon): Category => ({ id: tab, icon, href: tabHref(tab) });

const GENRES_ID = "genres";
const CURRENT = "[aria-current], [data-current]";

const STORE_CATEGORIES: Category[] = [
  tabbed("for-you", Compass),
  listed("top_sellers", Trophy),
  listed("deals", Tag),
  listed("popular_new", Sparkles),
  tabbed("events", Tent),
];
const MORE_CATEGORIES: Category[] = [
  listed("upcoming", Rocket),
  listed("most_played", ChartNoAxesColumn),
  listed("top_rated", Star),
  listed("free", Gift),
];
const PERSONAL_CATEGORIES: Category[] = [
  tabbed("wishlist", Heart),
  tabbed("calendar", CalendarDays),
  tabbed("taste", Fingerprint),
];

/** The category an address belongs to; null for a list of its own, such as a price. */
function categoryAt(pathname: string, search: string): string | null {
  const params = new URLSearchParams(search);
  if (pathname !== BROWSE_PATH) return hubTab(params.get("tab"));
  if (params.has("event")) return "events";
  const query = parseStoreQuery(params);
  if (query.list === "new_releases") return "popular_new";
  if (query.list) return query.list;
  return query.tags.length > 0 ? GENRES_ID : null;
}

const itemClasses = (isCurrent: boolean) =>
  cx(
    "relative flex h-10 shrink-0 items-center gap-2 whitespace-nowrap rounded-md px-2 @min-[84rem]:px-3 font-semibold outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset",
    isCurrent ? "text-fg" : "text-fg-muted hover:bg-surface-hover hover:text-fg",
  );

/** On a narrow line the categories are their names alone, so all of them fit. */
const iconClasses = (isCurrent: boolean) =>
  cx("hidden shrink-0 @min-[84rem]:block", isCurrent && "text-accent");

/**
 * The way through the store, over Discover and its browse pages: one line that
 * scrolls sideways when the window is narrow. The games scroll under it, so it
 * is always in sight; X on the controller comes back to it from far down.
 */
export function CategoryBar() {
  const t = useT();
  const { pathname, search } = useLocation();
  const current = categoryAt(pathname, search);
  const barRef = useRef<HTMLElement>(null);
  const trackRef = useRef<HTMLUListElement>(null);
  const { hasBefore, hasAfter, page } = useSideways(trackRef);
  const [isChoosingGenre, setIsChoosingGenre] = useState(false);
  useGamepadAction("x", t("store-categories"), () => {
    const item =
      barRef.current?.querySelector<HTMLElement>(CURRENT) ??
      barRef.current?.querySelector<HTMLElement>("a[href]");
    if (item) focusInView(item);
  });

  // Where one is stays in sight when the line is longer than the window.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once per category
  useLayoutEffect(() => {
    const track = trackRef.current;
    const item = track?.querySelector<HTMLElement>(CURRENT);
    if (!track || !item) return;
    const left = item.offsetLeft - (track.clientWidth - item.offsetWidth) / 2;
    track.scrollTo({ left, behavior: "instant" });
  }, [current]);

  const link = ({ id, icon: Icon, href }: Category, isPersonal = false) => {
    const isCurrent = id === current;
    const label = t(`store-category-${id}`);
    return (
      <li key={id} className="shrink-0">
        <Link
          to={href}
          data-category={id}
          aria-current={isCurrent ? "page" : undefined}
          aria-label={label}
          title={isPersonal ? label : undefined}
          className={itemClasses(isCurrent)}
        >
          {isCurrent && <SelectionMark axis="x" />}
          <Icon
            aria-hidden
            data-nav-icon
            size="1rem"
            className={
              isPersonal ? cx("shrink-0", isCurrent && "text-accent") : iconClasses(isCurrent)
            }
          />
          {/* The reader's own pages are their icon where there is no room, except to a sofa. */}
          <span
            className={cx(
              isPersonal && !isCurrent && "hidden @min-[84rem]:inline in-[[data-ten-foot]]:inline",
            )}
          >
            {label}
          </span>
        </Link>
      </li>
    );
  };
  const isAtGenre = current === GENRES_ID;

  return (
    <nav
      ref={barRef}
      aria-label={t("store-categories")}
      className="@container relative shrink-0 border-border border-b bg-surface/60"
    >
      {/* For the pointer: arrow keys and the stick bring each category into sight. */}
      {hasBefore && (
        <span className="fade-in absolute inset-y-0 left-0 z-10 flex items-center border-border border-r bg-surface px-1 in-[[data-ten-foot]]:hidden">
          <IconButton
            icon={ChevronLeft}
            label={t("row-previous")}
            size="sm"
            tabIndex={-1}
            onClick={() => page(-1)}
          />
        </span>
      )}
      {hasAfter && (
        <span className="fade-in absolute inset-y-0 right-0 z-10 flex items-center border-border border-l bg-surface px-1 in-[[data-ten-foot]]:hidden">
          <IconButton
            icon={ChevronRight}
            label={t("row-next")}
            size="sm"
            tabIndex={-1}
            onClick={() => page(1)}
          />
        </span>
      )}
      <ul
        ref={trackRef}
        data-selection-track
        className="relative isolate flex items-center scroll-px-12 overflow-x-auto px-6 @min-[84rem]:gap-1 py-2 [scrollbar-width:none]"
      >
        {STORE_CATEGORIES.map((category) => link(category))}
        <li className="shrink-0">
          <button
            type="button"
            aria-haspopup="dialog"
            data-current={isAtGenre || undefined}
            onClick={() => setIsChoosingGenre(true)}
            className={itemClasses(isAtGenre)}
          >
            {isAtGenre && <SelectionMark axis="x" />}
            <Shapes aria-hidden data-nav-icon size="1rem" className={iconClasses(isAtGenre)} />
            {t("store-category-genres")}
            <ChevronDown aria-hidden size="0.875rem" className="text-fg-subtle" />
          </button>
        </li>
        {MORE_CATEGORIES.map((category) => link(category))}
        <li aria-hidden className="mx-1 h-6 w-px shrink-0 bg-border-strong" />
        {PERSONAL_CATEGORIES.map((category) => link(category, true))}
      </ul>
      <GenreDialog isOpen={isChoosingGenre} onClose={() => setIsChoosingGenre(false)} />
    </nav>
  );
}
