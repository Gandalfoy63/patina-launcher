import { glideList, Skeleton } from "@patina/ui";
import { type ReactNode, useRef } from "react";
import { Link } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { useNearView } from "../lib/useNearView";

const ROW_CARD_WIDTH = "w-40";
/** The card and the gap after it. */
const CARD_STEP_PX = 176;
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
};

/** A titled horizontal row of 2:3 cards, scrolled by wheel, keyboard and controller. */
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
}: CardRowProps<T>) {
  const t = useT();
  const ref = useRef<HTMLElement>(null);
  const [isNear, load] = useNearView(ref, LOAD_MARGIN_PX, isWhole);
  // The cards in sight come with the page; the rest hold their place until needed.
  const firstCount = Math.ceil(window.innerWidth / CARD_STEP_PX) + 1;
  return (
    <section ref={ref} aria-label={title} onFocus={load} className="min-w-0">
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="font-semibold text-fg text-lg">{title}</h2>
        <span className="ml-auto" />
        {action}
        {seeAllHref && (
          <Link
            to={seeAllHref}
            data-row-link
            className="rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("action-see-all")}
          </Link>
        )}
      </div>
      {/* Focus moving along the row scrolls it: smoothly, so the covers glide under it.
          A card that joins or leaves makes the others slide. The padding is room for the focus ring. */}
      <ul
        ref={glideList}
        data-card-list
        data-still-images
        className="-mx-2 -mt-2 flex gap-4 overflow-x-auto scroll-smooth px-2 pt-2 pb-2 [scrollbar-width:thin]"
      >
        {items.map((item, index) => (
          <li key={getKey(item)} className={`${ROW_CARD_WIDTH} shrink-0`}>
            {(isNear || index < firstCount) && renderItem(item)}
          </li>
        ))}
      </ul>
    </section>
  );
}

export function CardRowSkeleton() {
  return (
    <div className="min-w-0">
      <Skeleton className="mb-3 h-6 w-48" />
      <div className="flex gap-4 overflow-hidden">
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // Placeholders have no identity; the index is stable.
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <div key={index} className={`${ROW_CARD_WIDTH} shrink-0`}>
            <Skeleton className="aspect-[2/3] w-full" />
            <Skeleton className="mt-2 h-4 w-3/4" />
          </div>
        ))}
      </div>
    </div>
  );
}
