import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { Badge, cx, Skeleton } from "@patina/ui";
import { Bot, Minus, ThumbsDown, ThumbsUp } from "lucide-react";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatDate } from "../lib/format";
import { fileUrl } from "../lib/ipc";
import { useStoreMedia } from "../lib/queries";
import { REVIEW_TONE_CLASSES, type ReviewTone, reviewSummary } from "../lib/reviews";
import { matchExplanation, pointsExplanation } from "./DiscoverCard";

/** Long enough that sweeping the pointer across a row opens nothing. */
const OPEN_DELAY_MS = 450;
const CARD_WIDTH = 320;
const GAP = 12;
const EDGE = 8;
const SMALL_SHOTS = 3;

const TONE_ICONS: Record<ReviewTone, typeof ThumbsUp> = {
  positive: ThumbsUp,
  mixed: Minus,
  negative: ThumbsDown,
  none: Minus,
};

type Anchor = { left: number; right: number; top: number };

/**
 * Steam's store hover: after a pause on a game, a card beside it shows its
 * screenshots, what players say, genres and release date. It sits outside
 * the scrolling row so it is never clipped, and closes on leave or scroll.
 * Big Picture has no pointer, so it never opens there.
 */
export function StoreHoverCard({ item, children }: { item: DiscoverItem; children: ReactNode }) {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const wrapper = useRef<HTMLDivElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const [anchor, setAnchor] = useState<Anchor | null>(null);

  const close = () => {
    clearTimeout(timer.current);
    setAnchor(null);
  };
  const open = () => {
    if (isBigPicture || !item.catalog_id) return;
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      const box = wrapper.current?.getBoundingClientRect();
      if (box) setAnchor({ left: box.left, right: box.right, top: box.top });
    }, OPEN_DELAY_MS);
  };

  useEffect(() => {
    if (!anchor) return;
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  });
  useEffect(() => () => clearTimeout(timer.current), []);

  return (
    // The wrapper only listens; the link inside stays the focus stop.
    // biome-ignore lint/a11y/noStaticElementInteractions: hover preview, the content is also on the game page
    <div ref={wrapper} onMouseEnter={open} onMouseLeave={close} onBlur={close} className="h-full">
      {children}
      {anchor && createPortal(<HoverContent item={item} anchor={anchor} />, document.body)}
    </div>
  );
}

function HoverContent({ item, anchor }: { item: DiscoverItem; anchor: Anchor }) {
  const { locale, t } = useI18n();
  const media = useStoreMedia(item.catalog_id, "hover");
  const card = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(anchor.top);

  const fitsRight = anchor.right + GAP + CARD_WIDTH <= window.innerWidth - EDGE;
  const left = fitsRight ? anchor.right + GAP : Math.max(EDGE, anchor.left - GAP - CARD_WIDTH);

  // Keep the whole card on screen once its height is known, before it is
  // painted, so it never shows in one place and jumps to another.
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the media lands
  useLayoutEffect(() => {
    const height = card.current?.offsetHeight ?? 0;
    setTop(Math.max(EDGE, Math.min(anchor.top, window.innerHeight - height - EDGE)));
  }, [anchor.top, media.data]);

  const reviews = reviewSummary(item.percent_positive, item.review_count, locale, t);
  const reason = matchExplanation(item, t);
  const breakdown = pointsExplanation(item, t);
  const ToneIcon = reviews ? TONE_ICONS[reviews.tone] : Minus;
  const shots = media.data?.screenshots ?? [];
  const date =
    item.release_date !== null
      ? formatDate(locale, item.release_date)
      : item.release_year !== null
        ? String(item.release_year)
        : null;

  return (
    <div
      ref={card}
      role="tooltip"
      style={{ left, top, width: CARD_WIDTH }}
      className={cx(
        "pop-in pointer-events-none fixed z-50 flex flex-col gap-3 rounded-lg border border-border-strong bg-surface-raised p-3 text-sm",
        fitsRight ? "origin-top-left" : "origin-top-right",
      )}
    >
      <div className="flex flex-col gap-1">
        <p className="font-semibold text-base text-fg leading-snug">{item.title}</p>
        {date && (
          <p className="text-fg-subtle text-xs">
            {item.is_coming_soon ? t("hover-coming", { date }) : t("hover-released", { date })}
          </p>
        )}
      </div>
      {media.isPending ? (
        <div className="flex flex-col gap-1.5">
          <Skeleton className="aspect-[600/338] w-full" />
          <div className="grid grid-cols-3 gap-1.5">
            {Array.from({ length: SMALL_SHOTS }, (_, index) => (
              <Skeleton
                // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
                key={index}
                className="aspect-[600/338] w-full rounded-sm"
              />
            ))}
          </div>
        </div>
      ) : shots.length > 0 ? (
        <div className="flex flex-col gap-1.5">
          <img
            src={fileUrl(shots[0]) ?? undefined}
            alt=""
            className="aspect-[600/338] w-full rounded-md bg-surface-hover object-cover"
          />
          {shots.length > 1 && (
            <div className="grid grid-cols-3 gap-1.5">
              {shots.slice(1, 1 + SMALL_SHOTS).map((shot) => (
                <img
                  key={shot}
                  src={fileUrl(shot) ?? undefined}
                  alt=""
                  className="aspect-[600/338] w-full rounded-sm bg-surface-hover object-cover"
                />
              ))}
            </div>
          )}
        </div>
      ) : null}
      {reviews && (
        <div className="flex flex-col gap-0.5">
          <p className="text-fg-subtle text-xs">{t("hover-reviews")}</p>
          <p
            className={`flex items-center gap-1.5 font-semibold ${REVIEW_TONE_CLASSES[reviews.tone]}`}
          >
            <ToneIcon aria-hidden size={14} />
            {reviews.label}
          </p>
        </div>
      )}
      {item.genres.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {item.genres.slice(0, 4).map((genre) => (
            <Badge key={genre}>{genre}</Badge>
          ))}
        </div>
      )}
      {reason && <p className="text-fg-muted text-xs">{reason}</p>}
      {(item.points || item.has_ai_content) && (
        <div className="flex items-center justify-between gap-2 border-border border-t pt-2 text-xs">
          {item.points && <span className="text-fg-muted tabular-nums">{breakdown}</span>}
          {item.has_ai_content && (
            <span className="flex items-center gap-1 text-fg-muted">
              <Bot aria-hidden size={12} />
              {t("points-ai-badge")}
            </span>
          )}
        </div>
      )}
    </div>
  );
}
