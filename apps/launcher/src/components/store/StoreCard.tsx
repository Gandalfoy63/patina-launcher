import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { cx, Skeleton } from "@patina/ui";
import { Bot, CircleCheck, Heart } from "lucide-react";
import { memo, useMemo, useState } from "react";
import { useI18n } from "../../i18n/I18nProvider";
import { formatDate } from "../../lib/format";
import { fileUrl } from "../../lib/ipc";
import { useQueuedCover } from "../../lib/queries";
import { StoreCardFrame, useCurrentFeedback } from "../DiscoverCard";
import { PriceBlock, ReviewLine } from "./parts";

export type StoreLook = "comfortable" | "dense" | "list";

/** Genres named in a list row. */
const LIST_GENRES = 4;

function useWithFeedback(item: DiscoverItem): DiscoverItem {
  const feedback = useCurrentFeedback(item.key, item.feedback);
  return useMemo(() => ({ ...item, feedback }), [item, feedback]);
}

function OwnedMark() {
  const { t } = useI18n();
  return (
    <span className="flex min-w-0 items-center gap-1 text-accent text-xs">
      <CircleCheck aria-hidden size="0.75rem" className="shrink-0" />
      <span className="truncate">{t("discover-owned")}</span>
    </span>
  );
}

/** Steam's wide capsule, or the whole cover in the same box for a game without one. */
export function WideArt({ item, className }: { item: DiscoverItem; className?: string }) {
  const [hasFailed, setHasFailed] = useState(false);
  const cover = useQueuedCover(item.catalog_id, item.header_path ?? item.cover_path);
  const source = hasFailed ? null : fileUrl(cover);
  return (
    <div
      className={cx(
        "flex shrink-0 items-center justify-center overflow-hidden rounded-sm bg-surface",
        className,
      )}
    >
      {source && (
        <img
          src={source}
          alt=""
          decoding="async"
          draggable={false}
          onError={() => setHasFailed(true)}
          className={cx("h-full", item.header_path ? "w-full object-cover" : "object-contain")}
        />
      )}
    </div>
  );
}

/** A store game of the grid. Its height is set by the look alone, as the grid counts on it. */
export const StoreCard = memo(function StoreCard({
  item: read,
  isDense,
}: {
  item: DiscoverItem;
  isDense: boolean;
}) {
  const { t } = useI18n();
  const item = useWithFeedback(read);
  const [hasFailed, setHasFailed] = useState(false);
  const cover = useQueuedCover(item.catalog_id, item.cover_path);
  const source = hasFailed ? null : fileUrl(cover);
  return (
    <StoreCardFrame
      item={item}
      feedbackClassName={cx("right-2", isDense ? "bottom-13" : "bottom-18")}
    >
      <div
        data-cursor-box
        className={cx(
          "relative aspect-[2/3] overflow-hidden rounded-md border border-border bg-surface-raised transition-colors duration-(--duration-fast) ease-standard group-hover:border-border-strong",
          item.feedback === "not_interested" && "opacity-50",
        )}
      >
        {source ? (
          <img
            src={source}
            alt=""
            decoding="async"
            draggable={false}
            onError={() => setHasFailed(true)}
            className="h-full w-full object-cover"
          />
        ) : (
          <div className="flex h-full items-end p-3">
            <span
              className={cx(
                "line-clamp-4 font-semibold text-fg-muted",
                isDense ? "text-sm" : "text-lg",
              )}
            >
              {item.title}
            </span>
          </div>
        )}
        {item.is_wishlisted && (
          <Heart
            aria-label={t("discover-wishlisted")}
            size="1rem"
            className="absolute top-2 right-2 fill-accent text-accent"
          />
        )}
        {item.has_ai_content && !isDense && (
          <span className="absolute top-2 left-2 flex items-center gap-1 rounded-sm bg-canvas/85 px-1.5 py-0.5 text-fg-muted text-xs">
            <Bot aria-hidden size="0.75rem" />
            {t("points-ai-badge")}
          </span>
        )}
      </div>
      <p className={cx("mt-2 truncate text-fg", isDense ? "h-4 text-xs" : "h-5")}>{item.title}</p>
      <div className="flex h-5 items-center overflow-hidden whitespace-nowrap">
        {item.game_id ? <OwnedMark /> : <PriceBlock item={item} compact />}
      </div>
      {!isDense && <ReviewLine item={item} isShort className="h-4" />}
    </StoreCardFrame>
  );
});

/** A line of the list, as in Steam's search: capsule, name and genres, date, reviews, price. */
export const StoreRow = memo(function StoreRow({ item: read }: { item: DiscoverItem }) {
  const { locale, t } = useI18n();
  const item = useWithFeedback(read);
  const date =
    item.release_date !== null
      ? formatDate(locale, item.release_date)
      : item.is_coming_soon
        ? t("discover-coming-soon")
        : (item.release_year ?? "");
  const facts = item.has_ai_content
    ? [...item.genres.slice(0, LIST_GENRES), t("points-ai-badge")]
    : item.genres.slice(0, LIST_GENRES);
  return (
    <StoreCardFrame item={item} feedbackClassName="bottom-3 left-4" className="h-full">
      <div
        className={cx(
          "@container flex h-full items-center gap-4 rounded-md px-2 group-hover:bg-surface-hover",
          item.feedback === "not_interested" && "opacity-50",
        )}
      >
        <WideArt item={item} className="h-[4.3rem] w-[11.5rem]" />
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-2">
            <span className="truncate text-base text-fg">{item.title}</span>
            {item.is_wishlisted && (
              <Heart
                aria-label={t("discover-wishlisted")}
                size="0.875rem"
                className="shrink-0 fill-accent text-accent"
              />
            )}
          </p>
          <p className="truncate text-fg-subtle text-xs">{facts.join(", ")}</p>
          <ReviewLine item={item} className="mt-1" />
        </div>
        <span className="hidden w-28 shrink-0 text-right text-fg-muted text-sm tabular-nums @2xl:block">
          {date}
        </span>
        <span className="flex w-32 shrink-0 justify-end">
          {item.game_id ? <OwnedMark /> : <PriceBlock item={item} />}
        </span>
      </div>
    </StoreCardFrame>
  );
});

/** What stands where a card will be: same size, so nothing moves when it comes. */
export function StoreCardSkeleton({ look }: { look: StoreLook }) {
  if (look === "list") {
    return (
      <div className="flex h-full items-center gap-4 px-2">
        <Skeleton className="h-[4.3rem] w-[11.5rem] shrink-0 rounded-sm" />
        <div className="flex flex-1 flex-col gap-2">
          <Skeleton className="h-5 w-1/2" />
          <Skeleton className="h-3 w-1/3" />
        </div>
        <Skeleton className="h-6 w-20" />
      </div>
    );
  }
  return (
    <div>
      <Skeleton className="aspect-[2/3] w-full" />
      <Skeleton className="mt-2 h-4 w-3/4" />
      <Skeleton className="mt-1 h-3 w-1/3" />
    </div>
  );
}
