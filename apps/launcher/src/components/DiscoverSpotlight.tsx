import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import { Badge, buttonClasses, cx } from "@patina/ui";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowRight, Gift, Heart, Minus, ThumbsDown, ThumbsUp } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatPrice } from "../lib/format";
import { fileUrl } from "../lib/ipc";
import { useReducedMotion } from "../lib/motion";
import { useStoreMedia } from "../lib/queries";
import { REVIEW_TONE_CLASSES, type ReviewTone, reviewSummary } from "../lib/reviews";
import { itemCaption, itemHref, matchExplanation } from "./DiscoverCard";
import { StoreHoverCard } from "./StoreHoverCard";

/** Games beside the spotlight, like the Epic Games Store's front page. */
const SPOTLIGHT_SIZE = 6;
/** Entries in each ranked column, like Steam's and Epic's top lists. */
const COLUMN_SIZE = 5;
const COLUMN_KINDS = ["top_sellers", "new_releases", "on_sale"] as const;
/** The trailer starts once a game has been shown this long, as on Steam. */
const TRAILER_DELAY_MS = 1200;

const TONE_ICONS: Record<ReviewTone, typeof ThumbsUp> = {
  positive: ThumbsUp,
  mixed: Minus,
  negative: ThumbsDown,
  none: Minus,
};

/** Opens the game's page in Patina, or its store page when Patina has none. */
function ItemLink({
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
        if (item.store_url) void openUrl(item.store_url);
      }}
    >
      {children}
    </a>
  );
}

/** Steam's 460 x 215 capsule, used only at or below its own size. */
function Capsule({ item, className }: { item: DiscoverItem; className?: string }) {
  const [hasFailed, setHasFailed] = useState(false);
  const source = hasFailed ? null : fileUrl(item.header_path ?? item.cover_path);
  return (
    <div className={cx("overflow-hidden bg-surface-raised", className)}>
      {source && (
        <img
          src={source}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      )}
    </div>
  );
}

/** Steam's price block: the discount, then the old price struck above the new one. */
function PriceBlock({ item, compact = false }: { item: DiscoverItem; compact?: boolean }) {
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
      <span className="flex items-center gap-1.5 text-xs tabular-nums">
        <span className="rounded-sm bg-success px-1 font-semibold text-canvas">
          -{price.discount_percent}%
        </span>
        <s className="text-fg-subtle">
          {formatPrice(locale, price.original_cents, price.currency)}
        </s>
        <span className="text-fg">{formatPrice(locale, price.final_cents, price.currency)}</span>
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

function ReviewLine({ item, className }: { item: DiscoverItem; className?: string }) {
  const { locale, t } = useI18n();
  const summary = reviewSummary(item.percent_positive, item.review_count, locale, t);
  if (!summary) return null;
  const Icon = TONE_ICONS[summary.tone];
  return (
    <span
      className={cx(
        "flex min-w-0 items-center gap-1 text-xs",
        REVIEW_TONE_CLASSES[summary.tone],
        className,
      )}
    >
      <Icon aria-hidden size={12} className="shrink-0" />
      <span className="truncate">{summary.label}</span>
    </span>
  );
}

type Shown = { kind: "hero" } | { kind: "screenshot"; index: number };

/** The large slot: sharp hero art with the logo, then the silent trailer. */
function FeaturedMedia({ item, shown }: { item: DiscoverItem; shown: Shown }) {
  const media = useStoreMedia(item.catalog_id, "featured");
  const isReduced = useReducedMotion();
  const [isTrailerDue, setTrailerDue] = useState(false);

  // biome-ignore lint/correctness/useExhaustiveDependencies: restart the wait for each game
  useEffect(() => {
    setTrailerDue(false);
    if (isReduced) return;
    const timer = setTimeout(() => setTrailerDue(true), TRAILER_DELAY_MS);
    return () => clearTimeout(timer);
  }, [item.key, isReduced]);

  const data = media.data;
  const hero = fileUrl(data?.hero_path ?? null);
  const logo = fileUrl(data?.logo_path ?? null);
  const trailer = fileUrl(data?.trailer_path ?? null);
  const screenshot =
    shown.kind === "screenshot"
      ? fileUrl(data?.screenshots_full[shown.index] ?? data?.screenshots[shown.index] ?? null)
      : null;
  const isTrailerShown = shown.kind === "hero" && isTrailerDue && trailer !== null;

  return (
    <div className="relative aspect-[2/1] w-full overflow-hidden bg-surface-raised">
      {/* While the sharp art loads, the capsule holds the place. */}
      {!hero && <Capsule item={item} className="absolute inset-0" />}
      {hero && (
        <img
          src={hero}
          alt=""
          draggable={false}
          className="absolute inset-0 h-full w-full object-cover"
        />
      )}
      {trailer && (
        <video
          key={trailer}
          src={trailer}
          muted
          loop
          playsInline
          aria-hidden
          className={cx(
            "absolute inset-0 h-full w-full object-cover transition-opacity duration-(--duration-slow) ease-standard",
            isTrailerShown ? "opacity-100" : "opacity-0",
          )}
          ref={(video) => {
            if (!video) return;
            if (isTrailerShown) void video.play().catch(() => undefined);
            else video.pause();
          }}
        />
      )}
      {screenshot && (
        <img
          src={screenshot}
          alt=""
          draggable={false}
          className="absolute inset-0 h-full w-full object-cover"
        />
      )}
      {logo && shown.kind === "hero" && (
        <img
          src={logo}
          alt=""
          draggable={false}
          className="absolute bottom-6 left-6 max-h-[38%] max-w-[42%] object-contain object-left-bottom"
        />
      )}
    </div>
  );
}

/**
 * The front page's lead, like Steam's featured carousel: one game large,
 * with its trailer and screenshots, why it was picked and its price below
 * the art rather than over it, and the next picks beside it. Hovering or
 * focusing a pick shows it; nothing changes on its own.
 */
export function Spotlight({ items }: { items: DiscoverItem[] }) {
  const { t } = useI18n();
  const picks = items.slice(0, SPOTLIGHT_SIZE);
  const [selectedKey, setSelectedKey] = useState(picks[0]?.key ?? null);
  const [shown, setShown] = useState<Shown>({ kind: "hero" });
  // Like Epic's store: the next pick every ten seconds, held while the
  // pointer or focus is on the spotlight, off with reduced motion.
  const isReduced = useReducedMotion();
  const [isHovered, setIsHovered] = useState(false);
  const [hasFocus, setHasFocus] = useState(false);
  const isRotating = !isReduced && picks.length > 1;
  const isPaused = isHovered || hasFocus;
  const selected = picks.find((item) => item.key === selectedKey) ?? picks[0];
  const media = useStoreMedia(selected?.catalog_id ?? null, "featured");
  if (!selected) return null;
  const reason = matchExplanation(selected, t);
  const thumbnails = media.data?.screenshots ?? [];
  const select = (key: string) => {
    setSelectedKey(key);
    setShown({ kind: "hero" });
  };
  const advance = () => {
    const index = picks.findIndex((item) => item.key === selected.key);
    const next = picks[(index + 1) % picks.length];
    if (next) select(next.key);
  };

  return (
    <section
      aria-labelledby="spotlight-heading"
      className="flex flex-col gap-4"
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      onFocus={() => setHasFocus(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setHasFocus(false);
      }}
    >
      <h2 id="spotlight-heading" className="font-semibold text-fg text-xl">
        {t("discover-spotlight")}
      </h2>
      <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
        <div className="flex min-w-0 flex-col overflow-hidden rounded-lg border border-border bg-surface/85">
          <ItemLink
            item={selected}
            className="block outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset"
          >
            <FeaturedMedia item={selected} shown={shown} />
          </ItemLink>
          <ItemLink
            item={selected}
            className="truncate px-4 pt-4 font-semibold text-fg text-xl outline-none hover:underline focus-visible:underline"
          >
            {selected.title}
          </ItemLink>
          <div className="flex flex-wrap items-start gap-x-6 gap-y-3 px-4 pt-2 pb-4">
            <div className="flex min-w-0 flex-1 basis-64 flex-col gap-1.5">
              {reason && <p className="text-fg-muted text-sm">{reason}</p>}
              <ReviewLine item={selected} className="text-sm" />
              <div className="flex flex-wrap items-center gap-2 pt-1">
                {selected.genres.slice(0, 3).map((genre) => (
                  <Badge key={genre}>{genre}</Badge>
                ))}
                {selected.is_wishlisted && (
                  <Badge tone="info" icon={Heart}>
                    {t("discover-wishlisted")}
                  </Badge>
                )}
              </div>
            </div>
            <div className="flex flex-col items-end gap-3">
              {thumbnails.length > 0 && (
                <ul className="flex gap-2" aria-label={t("spotlight-screenshots")}>
                  {thumbnails.map((shot, index) => (
                    <li key={shot}>
                      <button
                        type="button"
                        aria-label={t("spotlight-screenshot", { number: index + 1 })}
                        onMouseEnter={() => setShown({ kind: "screenshot", index })}
                        onMouseLeave={() => setShown({ kind: "hero" })}
                        onFocus={() => setShown({ kind: "screenshot", index })}
                        onBlur={() => setShown({ kind: "hero" })}
                        className={cx(
                          "block w-24 overflow-hidden rounded-sm border outline-none focus-visible:ring-2 focus-visible:ring-focus",
                          shown.kind === "screenshot" && shown.index === index
                            ? "border-accent"
                            : "border-border hover:border-border-strong",
                        )}
                      >
                        <img
                          src={fileUrl(shot) ?? undefined}
                          alt=""
                          draggable={false}
                          className="aspect-[600/338] w-full object-cover"
                        />
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              <div className="flex items-center gap-3">
                <PriceBlock item={selected} />
                <ItemLink item={selected} className={buttonClasses("secondary", "sm")}>
                  {t("discover-view")}
                  <ArrowRight aria-hidden size={14} />
                </ItemLink>
              </div>
            </div>
          </div>
        </div>
        <ol className="flex flex-col gap-1" aria-label={t("discover-spotlight-picks")}>
          {picks.map((item) => {
            const isSelected = item.key === selected.key;
            return (
              <li key={item.key}>
                <ItemLink
                  item={item}
                  onFocus={() => select(item.key)}
                  className={cx(
                    "relative flex items-center gap-3 overflow-hidden rounded-md border-l-2 p-2 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
                    isSelected
                      ? "border-accent bg-surface-raised text-fg"
                      : "border-transparent text-fg-muted hover:bg-surface-hover hover:text-fg",
                  )}
                >
                  <Capsule item={item} className="aspect-[460/215] w-28 shrink-0 rounded-sm" />
                  <span className="flex min-w-0 flex-col gap-1">
                    <span className="line-clamp-2 text-sm leading-snug">{item.title}</span>
                    <ReviewLine item={item} />
                  </span>
                  {isSelected && isRotating && (
                    // The time left before the next pick; its end moves the spotlight on.
                    <span
                      key={item.key}
                      aria-hidden
                      onAnimationEnd={advance}
                      style={{ animationPlayState: isPaused ? "paused" : "running" }}
                      className="absolute inset-x-0 bottom-0 h-0.5 origin-left animate-[spotlight-progress_10s_linear_forwards] bg-accent"
                    />
                  )}
                </ItemLink>
              </li>
            );
          })}
        </ol>
      </div>
    </section>
  );
}

function columnTitle(t: Translate, kind: (typeof COLUMN_KINDS)[number]): string {
  return t(`discover-column-${kind}`);
}

/** Top sellers, new releases and specials side by side, like Steam's tabs. */
export function RankedColumns({ rows }: { rows: DiscoverRow[] }) {
  const { t } = useI18n();
  const columns = COLUMN_KINDS.flatMap((kind) => {
    const row = rows.find((candidate) => candidate.kind === kind);
    return row && row.items.length > 0 ? [{ kind, items: row.items.slice(0, COLUMN_SIZE) }] : [];
  });
  if (columns.length === 0) return null;
  return (
    <div className="grid gap-4 xl:grid-cols-3">
      {columns.map(({ kind, items }) => (
        <section
          key={kind}
          aria-labelledby={`column-${kind}`}
          className="flex flex-col gap-1 rounded-lg border border-border bg-surface/85 p-2"
        >
          <h2 id={`column-${kind}`} className="px-2 pt-1 pb-2 font-semibold text-fg text-lg">
            {columnTitle(t, kind)}
          </h2>
          <ol className="flex flex-col">
            {items.map((item, index) => (
              <li key={item.key}>
                <StoreHoverCard item={item}>
                  <ItemLink
                    item={item}
                    className="flex items-center gap-3 rounded-md p-2 outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
                  >
                    <span className="w-4 shrink-0 text-right text-fg-subtle text-sm tabular-nums">
                      {index + 1}
                    </span>
                    <Capsule item={item} className="aspect-[460/215] w-24 shrink-0 rounded-sm" />
                    <span className="flex min-w-0 flex-1 flex-col gap-1">
                      <span className="truncate text-fg text-sm">{item.title}</span>
                      <ReviewLine item={item} />
                      <span className="flex">
                        <PriceBlock item={item} compact />
                      </span>
                    </span>
                  </ItemLink>
                </StoreHoverCard>
              </li>
            ))}
          </ol>
        </section>
      ))}
    </div>
  );
}

/** Giveaways in their own block, with when each ends. */
export function FreeNow({ items }: { items: DiscoverItem[] }) {
  const { locale, t } = useI18n();
  if (items.length === 0) return null;
  return (
    <section
      aria-labelledby="free-now-heading"
      className="flex flex-col gap-4 rounded-lg border border-border bg-surface/85 p-6"
    >
      <h2 id="free-now-heading" className="flex items-center gap-2 font-semibold text-fg text-xl">
        <Gift aria-hidden size={20} className="text-accent" />
        {t("discover-free-now")}
      </h2>
      <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {items.map((item) => (
          <li key={item.key}>
            <ItemLink
              item={item}
              className="group flex flex-col gap-2 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus"
            >
              <Capsule
                item={item}
                className="aspect-[460/215] w-full rounded-md border border-border group-hover:border-border-strong"
              />
              <span className="truncate text-fg">{item.title}</span>
              <span className="text-fg-muted text-sm">
                {item.free_until !== null
                  ? t("discover-free-until", {
                      date: new Date(item.free_until * 1000).toLocaleDateString(locale, {
                        month: "short",
                        day: "numeric",
                      }),
                    })
                  : t("discover-free")}
              </span>
            </ItemLink>
          </li>
        ))}
      </ul>
    </section>
  );
}

export const SPOTLIGHT_ROW_KINDS = new Set<string>(["free_now", ...COLUMN_KINDS]);
export { SPOTLIGHT_SIZE };
