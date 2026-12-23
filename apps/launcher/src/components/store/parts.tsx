import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { cx } from "@patina/ui";
import { Minus, ThumbsDown, ThumbsUp } from "lucide-react";
import { type ReactNode, useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../../i18n/I18nProvider";
import { formatPrice } from "../../lib/format";
import { api, fileUrl } from "../../lib/ipc";
import { useQueuedCover } from "../../lib/queries";
import {
  REVIEW_TONE_CLASSES,
  type ReviewTone,
  reviewSummary,
  shortReviews,
} from "../../lib/reviews";
import { itemCaption, itemHref } from "../DiscoverCard";

const TONE_ICONS: Record<ReviewTone, typeof ThumbsUp> = {
  positive: ThumbsUp,
  mixed: Minus,
  negative: ThumbsDown,
  none: Minus,
};

/** Opens the game's page in Patina, or its store page when Patina has none. */
export function ItemLink({
  item,
  className,
  children,
  onFocus,
}: {
  item: DiscoverItem;
  className?: string;
  children: ReactNode;
  onFocus?: () => void;
}) {
  const href = itemHref(item);
  if (href) {
    return (
      <Link to={href} className={className} onFocus={onFocus} onMouseEnter={onFocus}>
        {children}
      </Link>
    );
  }
  return (
    <a
      href={item.store_url ?? "#"}
      className={className}
      onFocus={onFocus}
      onMouseEnter={onFocus}
      onClick={(event) => {
        event.preventDefault();
        if (item.store_url) void api.openLink(item.store_url);
      }}
    >
      {children}
    </a>
  );
}

/** Steam's 460 x 215 capsule, used only at or below its own size. Its box is there before the picture. */
export function Capsule({ item, className }: { item: DiscoverItem; className?: string }) {
  const [hasFailed, setHasFailed] = useState(false);
  const path = useQueuedCover(item.catalog_id, item.header_path ?? item.cover_path);
  const source = hasFailed ? null : fileUrl(path);
  return (
    <div data-still-images className={cx("overflow-hidden bg-surface-raised", className)}>
      {source && (
        <img
          src={source}
          alt=""
          loading="lazy"
          // Small, so quick to decode: the row shows whole and not one hole at a time.
          decoding="sync"
          draggable={false}
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      )}
    </div>
  );
}

/** Steam's price block: the discount, then the old price struck above the new one. */
export function PriceBlock({ item, compact = false }: { item: DiscoverItem; compact?: boolean }) {
  const { locale, t } = useI18n();
  const price = item.price;
  if (!price || price.discount_percent <= 0) {
    return (
      <span
        className={cx(
          "shrink-0 tabular-nums",
          compact ? "text-fg-muted text-xs" : "text-fg text-sm",
        )}
      >
        {itemCaption(item, locale, t)}
      </span>
    );
  }
  if (compact) {
    return (
      // One line high: where all three do not fit, the old price goes to a second line, out of sight.
      <span className="flex h-5 min-w-0 flex-wrap content-start gap-x-1.5 overflow-hidden whitespace-nowrap text-xs leading-5 tabular-nums">
        <span className="my-0.5 rounded-sm bg-success px-1 font-semibold text-canvas leading-4">
          -{price.discount_percent}%
        </span>
        <span className="text-fg">{formatPrice(locale, price.final_cents, price.currency)}</span>
        <s className="text-fg-subtle">
          {formatPrice(locale, price.original_cents, price.currency)}
        </s>
      </span>
    );
  }
  return (
    <span className="flex shrink-0 items-stretch overflow-hidden rounded-sm tabular-nums">
      <span className="flex items-center bg-success px-1.5 font-semibold text-canvas text-sm">
        -{price.discount_percent}%
      </span>
      <span className="flex flex-col items-end justify-center bg-surface-hover px-2 py-0.5 leading-tight">
        <s className="text-fg-subtle text-xs">
          {formatPrice(locale, price.original_cents, price.currency)}
        </s>
        <span className="text-fg text-sm">
          {formatPrice(locale, price.final_cents, price.currency)}
        </span>
      </span>
    </span>
  );
}

/** What players say. `isShort` in narrow places, where the words would be cut off. */
export function ReviewLine({
  item,
  className,
  isShort = false,
}: {
  item: DiscoverItem;
  className?: string;
  isShort?: boolean;
}) {
  const { locale, t } = useI18n();
  const summary = reviewSummary(item.percent_positive, item.review_count, locale, t);
  if (!summary) return null;
  const Icon = TONE_ICONS[summary.tone];
  const { percent_positive: percent, review_count: count } = item;
  const short =
    isShort && summary.tone !== "none" && percent !== null && count !== null
      ? shortReviews(percent, count, locale, t)
      : null;
  return (
    <span
      className={cx(
        "flex min-w-0 items-center gap-1 text-xs",
        REVIEW_TONE_CLASSES[summary.tone],
        className,
      )}
    >
      <Icon aria-hidden size={12} className="shrink-0" />
      {short ? (
        <>
          <span aria-hidden title={summary.label} className="truncate tabular-nums">
            {short}
          </span>
          <span className="sr-only">{summary.label}</span>
        </>
      ) : (
        <span className="truncate">{summary.label}</span>
      )}
    </span>
  );
}
