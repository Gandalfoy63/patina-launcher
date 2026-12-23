import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { Feedback } from "@patina/bindings/Feedback";
import { cx } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Bot, EyeOff, Heart, ThumbsDown, ThumbsUp } from "lucide-react";
import { memo, type ReactNode, useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPrice } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { invalidateDiscover, keys, SHORT_LIVED_MS, useQueuedCover } from "../lib/queries";
import { StoreHoverCard } from "./StoreHoverCard";
import { PriceBlock, ReviewLine } from "./store/parts";

/** Where a card leads: the store game page, the owned game, or the giveaway page. */
export function itemHref(item: DiscoverItem): string | null {
  if (item.catalog_id) return `/store/${encodeURIComponent(item.catalog_id)}`;
  if (item.game_id) return `/game/${item.game_id}`;
  return null;
}

/** The short line under a card title: price, discount, free until, release date or match. */
export function itemCaption(item: DiscoverItem, locale: string, t: Translate): string {
  if (item.game_id) return t("discover-owned");
  if (item.free_until !== null) {
    return t("discover-free-until", { date: formatDate(locale, item.free_until) });
  }
  if (item.is_coming_soon) {
    return item.release_date !== null
      ? formatDate(locale, item.release_date)
      : t("discover-coming-soon");
  }
  if (item.is_free) return t("discover-free");
  if (item.price) return formatPrice(locale, item.price.final_cents, item.price.currency);
  return item.release_year !== null ? String(item.release_year) : "";
}

/** Where a store game's points came from, for its tooltip. */
export function pointsExplanation(item: DiscoverItem, t: Translate): string | null {
  const points = item.points;
  if (!points) return null;
  const parts = [
    t("points-reviews", { points: points.reviews }),
    t("points-fame", { points: points.fame }),
    t("points-players", { points: points.players }),
    t("points-taste", { points: points.taste }),
  ];
  if (points.wishlist > 0) parts.push(t("points-wishlist", { points: points.wishlist }));
  if (points.deal > 0) parts.push(t("points-deal", { points: points.deal }));
  if (points.ai_penalty > 0) parts.push(t("points-ai", { points: points.ai_penalty }));
  return t("points-summary", { total: points.total, parts: parts.join(", ") });
}

/** "You played Hades 40 h, likes roguelike and action", for hover and the store page. */
export function matchExplanation(item: DiscoverItem, t: Translate): string | null {
  if (!item.match) return null;
  const reasons = item.match.reasons
    .filter((reason) => reason.kind === "genre" || reason.kind === "tag")
    .map((reason) => reason.value)
    .join(", ");
  const played = item.similar_to
    ? t("match-played", {
        title: item.similar_to.title,
        hours: Math.max(1, Math.round(item.similar_to.minutes / 60)),
      })
    : null;
  const likes = reasons ? t("match-likes", { reasons }) : null;
  const parts = [played, likes].filter((part) => part !== null);
  return parts.length > 0 ? parts.join(", ") : t("match-percent", { percent: item.match.percent });
}

/** Tells Discover that the next change of its rows answers a press. */
export const FEEDBACK_MUTATION = ["feedback"] as const;

export function useFeedback(itemKey: string) {
  const client = useQueryClient();
  return useMutation({
    mutationKey: FEEDBACK_MUTATION,
    mutationFn: (feedback: Feedback | null) => api.setFeedback(itemKey, feedback),
    onSuccess: () => {
      // Given on the game's own page, it shows in Discover on the way back.
      client.removeQueries({ queryKey: keys.leftFeed });
      invalidateDiscover(client);
    },
  });
}

/**
 * The thumb given to a game since its list was read: a long list is not read
 * again for one press, and Discover waits with a new one.
 */
export function useCurrentFeedback(itemKey: string, read: Feedback | null): Feedback | null {
  const { data } = useQuery<Feedback | null>({
    queryKey: keys.feedback(itemKey),
    queryFn: () => api.getFeedback(itemKey),
    initialData: read,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: SHORT_LIVED_MS,
  });
  return data;
}

const FEEDBACK_ACTIONS = [
  { value: "up", icon: ThumbsUp, label: "action-thumbs-up" },
  { value: "down", icon: ThumbsDown, label: "action-thumbs-down" },
  { value: "not_interested", icon: EyeOff, label: "action-not-interested" },
] as const;

/** Thumbs up, thumbs down and Not interested; pressing the active one clears it. */
export function FeedbackButtons({
  itemKey,
  current: read,
  className,
}: {
  itemKey: string;
  current: Feedback | null;
  className?: string;
}) {
  const { t } = useI18n();
  const current = useCurrentFeedback(itemKey, read);
  const feedback = useFeedback(itemKey);
  return (
    // biome-ignore lint/a11y/useSemanticElements: a toolbar of toggles, not a form group
    <div role="group" aria-label={t("feedback-label")} className={cx("flex gap-1", className)}>
      {FEEDBACK_ACTIONS.map(({ value, icon: Icon, label }) => {
        const isActive = current === value;
        return (
          <button
            key={value}
            type="button"
            title={t(label)}
            aria-label={t(label)}
            aria-pressed={isActive}
            // aria-disabled, not disabled: a disabled button drops keyboard focus.
            aria-disabled={feedback.isPending || undefined}
            onClick={(event) => {
              event.preventDefault();
              if (feedback.isPending) return;
              feedback.mutate(isActive ? null : value);
            }}
            className={cx(
              "flex size-7 items-center justify-center rounded-sm outline-none transition-[color,background-color,scale] duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus active:scale-[0.94]",
              isActive
                ? "bg-accent text-on-accent"
                : "bg-surface-raised/90 text-fg-muted hover:bg-surface-hover hover:text-fg",
            )}
          >
            {/* The chosen icon springs to a slightly larger size and stays there. */}
            <Icon
              aria-hidden
              size="0.875rem"
              className={cx(
                "transition-[scale] duration-(--motion-pop) ease-(--ease-spring)",
                isActive && "scale-[1.15]",
              )}
            />
          </button>
        );
      })}
    </div>
  );
}

/**
 * A store card's link with what comes over it: the hover preview, and the
 * thumbs once the pointer or focus is on it. The others go without them.
 */
export function StoreCardFrame({
  item,
  children,
  feedbackClassName,
  className,
}: {
  item: DiscoverItem;
  children: ReactNode;
  /** Where the thumbs sit over the card. */
  feedbackClassName: string;
  className?: string;
}) {
  const [isHovered, setIsHovered] = useState(false);
  const [hasFocus, setHasFocus] = useState(false);
  const href = itemHref(item);
  const linkClasses = cx(
    "group block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas",
    className,
  );
  return (
    <StoreHoverCard item={item}>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: only notes where the pointer and focus are */}
      <div
        className="group/card relative h-full"
        onPointerEnter={() => setIsHovered(true)}
        onPointerLeave={() => setIsHovered(false)}
        onFocus={() => setHasFocus(true)}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) setHasFocus(false);
        }}
      >
        {href ? (
          <Link to={href} className={linkClasses}>
            {children}
          </Link>
        ) : (
          <a
            href={item.store_url ?? "#"}
            className={linkClasses}
            onClick={(event) => {
              event.preventDefault();
              if (item.store_url) void api.openLink(item.store_url);
            }}
          >
            {children}
          </a>
        )}
        {(isHovered || hasFocus) && (
          <FeedbackButtons
            itemKey={item.key}
            current={item.feedback}
            className={cx(
              "absolute opacity-0 transition-opacity duration-(--duration-fast) ease-standard focus-within:opacity-100 group-hover/card:opacity-100",
              feedbackClassName,
            )}
          />
        )}
      </div>
    </StoreHoverCard>
  );
}

/** Memoized: a change of the feed renders the cards it touches, not every row. */
export const DiscoverCard = memo(function DiscoverCard({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  const [hasFailed, setHasFailed] = useState(false);
  const path = useQueuedCover(item.catalog_id, item.cover_path);
  const source = hasFailed ? null : fileUrl(path);

  const cover = (
    <div
      data-cursor-box
      className="relative aspect-[2/3] overflow-hidden rounded-md border border-border bg-surface-raised transition-colors duration-(--duration-fast) ease-standard group-hover:border-border-strong"
    >
      {source ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      ) : (
        <div className="flex h-full items-end p-3">
          <span className="line-clamp-4 font-semibold text-fg-muted text-lg">{item.title}</span>
        </div>
      )}
      <div className="absolute top-2 left-2 flex flex-col items-start gap-1">
        {item.points ? (
          <span className="rounded-sm bg-canvas/85 px-1.5 py-0.5 font-semibold text-accent text-xs tabular-nums">
            {t("points-percent", { percent: item.points.total })}
          </span>
        ) : (
          item.match && (
            <span className="rounded-sm bg-canvas/85 px-1.5 py-0.5 font-semibold text-accent text-xs tabular-nums">
              {t("match-percent", { percent: item.match.percent })}
            </span>
          )
        )}
      </div>
      {item.has_ai_content && (
        <span className="absolute right-2 bottom-2 flex items-center gap-1 rounded-sm bg-canvas/85 px-1.5 py-0.5 text-fg-muted text-xs">
          <Bot aria-hidden size="0.75rem" />
          {t("points-ai-badge")}
        </span>
      )}
      {item.is_wishlisted && (
        <Heart
          aria-label={t("discover-wishlisted")}
          size="1rem"
          className="absolute top-2 right-2 fill-accent text-accent"
        />
      )}
    </div>
  );

  return (
    <StoreCardFrame item={item} feedbackClassName="right-2 bottom-18">
      {cover}
      <div className="mt-2 min-w-0">
        <p className="truncate text-fg">{item.title}</p>
        <div className="flex h-5 items-center overflow-hidden whitespace-nowrap">
          <PriceBlock item={item} compact />
        </div>
        <ReviewLine item={item} isShort className="h-4" />
      </div>
    </StoreCardFrame>
  );
});
