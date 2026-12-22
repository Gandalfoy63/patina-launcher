import { glideList, Skeleton } from "@patina/ui";
import type { ReactNode } from "react";
import { Link } from "react-router";
import { useT } from "../i18n/I18nProvider";

const ROW_CARD_WIDTH = "w-40";
const SKELETON_COUNT = 6;

type CardRowProps<T> = {
  title: string;
  items: T[];
  getKey: (item: T) => string;
  renderItem: (item: T) => ReactNode;
  seeAllHref?: string;
  /** Shown beside the title, before See all. */
  action?: ReactNode;
};

/** A titled horizontal row of 2:3 cards, scrolled by wheel, keyboard and controller. */
export function CardRow<T>({
  title,
  items,
  getKey,
  renderItem,
  seeAllHref,
  action,
}: CardRowProps<T>) {
  const t = useT();
  if (items.length === 0) return null;
  return (
    <section aria-label={title} className="min-w-0">
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="font-semibold text-fg text-lg">{title}</h2>
        <span className="ml-auto" />
        {action}
        {seeAllHref && (
          <Link
            to={seeAllHref}
            className="rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("action-see-all")}
          </Link>
        )}
      </div>
      {/* Focus moving along the row scrolls it: smoothly, so the covers glide under it.
          A card that joins or leaves makes the others slide. */}
      <ul
        ref={glideList}
        className="-mx-1 flex gap-4 overflow-x-auto scroll-smooth px-1 pb-2 [scrollbar-width:thin]"
      >
        {items.map((item) => (
          <li key={getKey(item)} className={`${ROW_CARD_WIDTH} shrink-0`}>
            {renderItem(item)}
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
