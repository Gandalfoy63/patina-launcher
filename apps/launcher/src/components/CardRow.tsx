import { glideList, IconButton, Skeleton } from "@patina/ui";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { type ReactNode, useCallback, useRef } from "react";
import { Link } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { useNearView } from "../lib/useNearView";
import { useSideways } from "../lib/useSideways";

/** `cover` for 2:3 covers, `wide` for the stores' 460 x 215 capsules. */
export type CardShape = "cover" | "wide";
const CARD_WIDTHS: Record<CardShape, string> = { cover: "w-40", wide: "w-72" };
/** The card and the gap after it. */
const CARD_STEPS_PX: Record<CardShape, number> = { cover: 176, wide: 304 };
/** How far from the view a row brings in the cards past its right edge. */
const LOAD_MARGIN_PX = 400;
const SKELETON_COUNT = 6;

type CardRowProps<T> = {
  title: string;
  items: T[];
  getKey: (item: T) => string;
  renderItem: (item: T) => ReactNode;
  seeAllHref?: string;
  /** Shown beside the title, before See all. */
  action?: ReactNode;
  /** All cards from the start: focus comes back to one of them. */
  isWhole?: boolean;
  shape?: CardShape;
};

/** A titled horizontal row of cards, scrolled by wheel, keyboard and controller. */
export function CardRow<T>(props: CardRowProps<T>) {
  return props.items.length > 0 ? <FilledRow {...props} /> : null;
}

function FilledRow<T>({
  title,
  items,
  getKey,
  renderItem,
  seeAllHref,
  action,
  isWhole = false,
  shape = "cover",
}: CardRowProps<T>) {
  const t = useT();
  const ref = useRef<HTMLElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const { hasBefore, hasAfter, page } = useSideways(listRef);
  // The same function every time, or each render would start the glide over.
  const followList = useCallback((list: HTMLUListElement | null) => {
    listRef.current = list;
    return glideList(list);
  }, []);
  const [isNear, load] = useNearView(ref, LOAD_MARGIN_PX, isWhole);
  // The cards in sight come with the page; the rest hold their place until needed.
  const firstCount = Math.ceil(window.innerWidth / CARD_STEPS_PX[shape]) + 1;
  return (
    <section ref={ref} aria-label={title} onFocus={load} className="min-w-0">
      <div className="mb-3 flex min-h-9 items-center justify-between gap-4">
        <h2 className="min-w-0 truncate font-semibold text-fg text-lg">{title}</h2>
        <span className="ml-auto" />
        {action}
        {seeAllHref && (
          <Link
            to={seeAllHref}
            data-row-link
            className="shrink-0 rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("action-see-all")}
          </Link>
        )}
        {(hasBefore || hasAfter) && (
          // For the pointer only: the arrow keys and the stick already walk along the cards.
          <span className="flex shrink-0 gap-1 in-[[data-ten-foot]]:hidden">
            <IconButton
              icon={ChevronLeft}
              label={t("row-previous")}
              size="sm"
              tabIndex={-1}
              disabled={!hasBefore}
              onClick={() => page(-1)}
            />
            <IconButton
              icon={ChevronRight}
              label={t("row-next")}
              size="sm"
              tabIndex={-1}
              disabled={!hasAfter}
              onClick={() => page(1)}
            />
          </span>
        )}
      </div>
      {/* Focus moving along the row scrolls it: smoothly, so the covers glide under it.
          A card that joins or leaves makes the others slide. The padding is room for the focus ring. */}
      <ul
        ref={followList}
        data-card-list
        data-still-images
        className="-mx-2 -mt-2 flex gap-4 overflow-x-auto scroll-smooth px-2 pt-2 pb-2 [scrollbar-width:none]"
      >
        {items.map((item, index) => (
          <li key={getKey(item)} className={`${CARD_WIDTHS[shape]} shrink-0`}>
            {(isNear || index < firstCount) && renderItem(item)}
          </li>
        ))}
      </ul>
    </section>
  );
}

export function CardRowSkeleton({ shape = "cover" }: { shape?: CardShape }) {
  return (
    <div className="min-w-0">
      <Skeleton className="mb-3 h-6 w-48" />
      <div className="flex gap-4 overflow-hidden">
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // Placeholders have no identity; the index is stable.
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <div key={index} className={`${CARD_WIDTHS[shape]} shrink-0`}>
            <Skeleton
              className={shape === "wide" ? "aspect-[460/215] w-full" : "aspect-[2/3] w-full"}
            />
            <Skeleton className="mt-2 h-4 w-3/4" />
          </div>
        ))}
      </div>
    </div>
  );
}
