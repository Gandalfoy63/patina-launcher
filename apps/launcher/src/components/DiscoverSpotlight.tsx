import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import { Badge, buttonClasses, cx, SelectionMark, Skeleton } from "@patina/ui";
import { ArrowRight, Gift, Heart, Minus, ThumbsDown, ThumbsUp } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { hasBeenShown, noteShown, untilDrawable } from "../lib/artMemory";
import { formatPrice } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { useReducedMotion } from "../lib/motion";
import { useStoreMedia } from "../lib/queries";
import { REVIEW_TONE_CLASSES, type ReviewTone, reviewSummary } from "../lib/reviews";
import { useIsWatched } from "../lib/useIsWatched";
import { useLoadedImage } from "../lib/useLoadedImage";
import { itemCaption, itemHref, matchExplanation } from "./DiscoverCard";
import { useLeaving } from "./discoverMotion";
import { StoreHoverCard } from "./StoreHoverCard";

/** Games beside the spotlight, like the Epic Games Store's front page. */
const SPOTLIGHT_SIZE = 6;
/** Entries in each ranked column, like Steam's and Epic's top lists. */
const COLUMN_SIZE = 5;
const COLUMN_KINDS = ["top_sellers", "new_releases", "on_sale"] as const;
/** The trailer starts once a game has been shown this long, as on Steam. */
const TRAILER_DELAY_MS = 1200;
/** Past the art's fade in styles.css, when what it covers can go. */
const ART_COVERED_MS = 400;
/** Pictures kept under the newest while someone sweeps over the picks. */
const MAX_COVERED = 3;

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
        if (item.store_url) void api.openLink(item.store_url);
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

/** An image that stays out of sight until it is loaded and decoded, then plays `arrival`. */
function ArrivingImage({
  src,
  arrival,
  className,
  onReady,
  onError,
}: {
  src: string;
  arrival: string;
  className: string;
  onReady?: () => void;
  onError?: () => void;
}) {
  const [isReady, setIsReady] = useState(false);
  const isMounted = useRef(false);
  useEffect(() => {
    isMounted.current = true;
    return () => {
      isMounted.current = false;
    };
  }, []);
  const reveal = async (image: HTMLImageElement) => {
    await untilDrawable(image);
    // Another picture may have taken its place meanwhile.
    if (!isMounted.current) return;
    noteShown(src);
    setIsReady(true);
    onReady?.();
  };
  const loaded = useLoadedImage(src, (image) => void reveal(image));
  return (
    <img
      {...loaded}
      src={src}
      alt=""
      draggable={false}
      onError={onError}
      className={cx(className, isReady ? arrival : "invisible")}
    />
  );
}

/**
 * One picture in the stack. `blank` covers the game before with an empty
 * surface; `kept` failed to load and leaves the same game's picture below.
 */
type ArtLayer = {
  id: number;
  src: string | null;
  owner: string;
  state: "loading" | "shown" | "blank" | "kept";
  /** Back on a page that already showed it: just there, without a fade. */
  isReturn?: boolean;
};

/** Never reused: a late answer from a dropped picture must not settle another one. */
let lastLayerId = 0;

/** Puts a picture on top, dropping any that was still loading. */
function stackArt(layers: ArtLayer[], src: string | null, owner: string): ArtLayer[] {
  const settled = layers.filter((layer) => layer.state !== "loading");
  const top = settled.at(-1);
  if (top && top.src === src && top.owner === owner) return settled;
  lastLayerId += 1;
  return [
    ...settled.slice(-MAX_COVERED),
    { id: lastLayerId, src, owner, state: src === null ? "blank" : "loading" },
  ];
}

/** The stack as its page opens. */
function firstArt(src: string | null, owner: string): ArtLayer[] {
  const layers = stackArt([], src, owner);
  if (src === null || !hasBeenShown(src)) return layers;
  return layers.map((layer) => ({ ...layer, state: "shown", isReturn: true }));
}

/** What stays once the newest picture has faded in. */
function dropCovered(layers: ArtLayer[]): ArtLayer[] {
  const newest = layers.at(-1);
  if (!newest || newest.state === "loading") return layers;
  if (newest.state !== "kept") return [newest];
  const below = layers.findLast((layer) => layer.state === "shown" && layer.owner === newest.owner);
  return below ? [below, newest] : [newest];
}

/** The art of `owner`: what is on screen stays until the next picture is ready to cover it. */
function ArtStack({
  src,
  owner,
  fallback,
}: {
  src: string | null;
  owner: string;
  /** Shown when the art cannot be read. */
  fallback: string | null;
}) {
  const [layers, setLayers] = useState<ArtLayer[]>(() => firstArt(src, owner));
  const newest = layers.at(-1);
  if (newest?.src !== src || newest.owner !== owner) setLayers(stackArt(layers, src, owner));

  useEffect(() => {
    if (layers.length < 2 || layers.at(-1)?.state === "loading") return;
    const timer = setTimeout(() => setLayers((now) => dropCovered(now)), ART_COVERED_MS);
    return () => clearTimeout(timer);
  }, [layers]);

  const settle = (id: number, hasLoaded: boolean) =>
    setLayers((now) =>
      now.map((layer) => {
        if (layer.id !== id) return layer;
        if (hasLoaded) return { ...layer, state: "shown" };
        const hasOwnArt = now.some(
          (other) => other.id !== id && other.state === "shown" && other.owner === layer.owner,
        );
        return { ...layer, state: hasOwnArt ? "kept" : "blank", isReturn: false };
      }),
    );

  return layers.map(({ id, src: art, state, isReturn }) => {
    if (state === "kept") return null;
    if (isReturn && art !== null) {
      return (
        <img
          key={id}
          src={art}
          alt=""
          decoding="sync"
          draggable={false}
          onError={() => settle(id, false)}
          className="absolute inset-0 h-full w-full object-cover"
        />
      );
    }
    if (state === "blank" || art === null) {
      return (
        <div key={id} className="spotlight-art absolute inset-0 bg-surface-raised">
          {art !== null && fallback !== null && fallback !== art && (
            <img src={fallback} alt="" className="h-full w-full object-cover" draggable={false} />
          )}
        </div>
      );
    }
    return (
      <ArrivingImage
        key={`${id}-${art}`}
        src={art}
        arrival="spotlight-art"
        className="absolute inset-0 h-full w-full object-cover"
        onReady={() => settle(id, true)}
        onError={() => settle(id, false)}
      />
    );
  });
}

/** The silent trailer, shown only once it really plays, so it never fades in empty. */
function Trailer({ src, isShown }: { src: string; isShown: boolean }) {
  const video = useRef<HTMLVideoElement>(null);
  const [hasPlayed, setHasPlayed] = useState(false);
  const isWatched = useIsWatched(video);
  useEffect(() => {
    // A refused play leaves the art in place, which is fine.
    if (isShown && isWatched) void video.current?.play().catch(() => undefined);
    else video.current?.pause();
  }, [isShown, isWatched]);
  return (
    <video
      ref={video}
      src={src}
      muted
      loop
      playsInline
      aria-hidden
      onPlaying={() => setHasPlayed(true)}
      className={cx(
        "absolute inset-0 h-full w-full object-cover transition-opacity duration-(--duration-slow) ease-standard",
        isShown && hasPlayed ? "opacity-100" : "opacity-0",
      )}
    />
  );
}

/** The current value after the one it replaces, which is still fading out. */
function withLeaving(leaving: string | null, current: string | null): string[] {
  return [leaving === current ? null : leaving, current].filter((src) => src !== null);
}

/** The large slot: sharp hero art with the logo, then the silent trailer. */
function FeaturedMedia({ item, shown }: { item: DiscoverItem; shown: Shown }) {
  const media = useStoreMedia(item.catalog_id, "featured");
  const isReduced = useReducedMotion();
  // The game whose wait is over, so the next one never starts with its trailer due.
  const [dueKey, setDueKey] = useState<string | null>(null);

  useEffect(() => {
    if (isReduced) return;
    const timer = setTimeout(() => setDueKey(item.key), TRAILER_DELAY_MS);
    return () => {
      clearTimeout(timer);
      setDueKey(null);
    };
  }, [item.key, isReduced]);

  const data = media.data;
  const logo = fileUrl(data?.logo_path ?? null);
  // Only once due: a visit in passing starts no decoder, whose end can blank a frame.
  const trailer = dueKey === item.key ? fileUrl(data?.trailer_path ?? null) : null;
  const screenshot =
    shown.kind === "screenshot"
      ? fileUrl(data?.screenshots_full[shown.index] ?? data?.screenshots[shown.index] ?? null)
      : null;
  // The feed's own art is there at once. The same picture read again for this
  // slot must not take its place: that would fade into itself.
  const art =
    screenshot ?? fileUrl(item.hero_path ?? data?.hero_path ?? item.header_path ?? item.cover_path);
  const isTrailerShown = shown.kind === "hero" && trailer !== null;
  const { leaving: leavingLogo } = useLeaving(logo, logo);
  const { leaving: leavingTrailer } = useLeaving(trailer, trailer);

  return (
    // The images here bring their own fade.
    <div
      data-still-images
      className="relative aspect-[2/1] w-full overflow-hidden bg-surface-raised will-change-transform"
    >
      <ArtStack
        src={art}
        owner={item.key}
        fallback={fileUrl(item.header_path ?? item.cover_path)}
      />
      {withLeaving(leavingTrailer, trailer).map((src) => (
        <Trailer key={src} src={src} isShown={src === trailer && isTrailerShown} />
      ))}
      {withLeaving(leavingLogo, logo).map((src) => (
        <ArrivingImage
          key={src}
          src={src}
          arrival="spotlight-logo"
          className={cx(
            "absolute bottom-6 left-6 max-h-[38%] max-w-[42%] object-contain object-left-bottom transition-opacity duration-(--duration-slow) ease-standard",
            src === logo && shown.kind === "hero" ? "opacity-100" : "opacity-0",
          )}
        />
      ))}
    </div>
  );
}

/**
 * Words about the current pick. On a change the old ones fade out over the
 * same spot, out of the layout, while the new ones settle in.
 */
function PickText({
  item,
  className,
  leavingClassName,
  children,
}: {
  item: DiscoverItem;
  className?: string;
  leavingClassName: string;
  children: (item: DiscoverItem) => ReactNode;
}) {
  const { leaving, hasChanged } = useLeaving(item, item.key);
  return (
    <>
      {leaving && leaving.key !== item.key && (
        <div
          key={leaving.key}
          aria-hidden
          className={cx(className, "spotlight-text-out absolute", leavingClassName)}
        >
          {children(leaving)}
        </div>
      )}
      <div key={item.key} className={cx(className, hasChanged && "spotlight-text-in")}>
        {children(item)}
      </div>
    </>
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
  const section = useRef<HTMLElement>(null);
  const isPaused = !useIsWatched(section) || isHovered || hasFocus;
  const selected = picks.find((item) => item.key === selectedKey) ?? picks[0];
  const media = useStoreMedia(selected?.catalog_id ?? null, "featured");
  if (!selected) return null;
  const thumbnails = media.data?.screenshots ?? [];
  const select = (key: string) => {
    setSelectedKey(key);
    setShown({ kind: "hero" });
  };
  const advance = () => {
    const next = picks[(picks.indexOf(selected) + 1) % picks.length];
    if (next) select(next.key);
  };

  return (
    <section
      ref={section}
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
            className="relative block px-4 pt-4 font-semibold text-fg text-xl outline-none hover:underline focus-visible:underline"
          >
            <PickText item={selected} className="truncate" leavingClassName="inset-x-4 top-4">
              {(item) => item.title}
            </PickText>
          </ItemLink>
          <div className="flex flex-wrap items-start gap-x-6 gap-y-3 px-4 pt-2 pb-4">
            <div className="relative min-w-0 flex-1 basis-64">
              <PickText
                item={selected}
                className="flex flex-col gap-1.5"
                leavingClassName="inset-x-0 top-0"
              >
                {(item) => <PickDetails item={item} />}
              </PickText>
            </div>
            {/* The height with screenshots, so the page below never moves when they load or a pick has none. */}
            <div className="flex min-h-27 flex-col items-end justify-end gap-3">
              {thumbnails.length > 0 && (
                <ul
                  data-still-images
                  className="fade-in flex gap-2"
                  aria-label={t("spotlight-screenshots")}
                >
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
                          "block w-24 overflow-hidden rounded-sm border bg-surface-raised outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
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
                <div className="relative">
                  <PickText
                    item={selected}
                    className="flex items-center whitespace-nowrap"
                    leavingClassName="inset-y-0 right-0"
                  >
                    {(item) => <PriceBlock item={item} />}
                  </PickText>
                </div>
                <ItemLink item={selected} className={buttonClasses("secondary", "sm")}>
                  {t("discover-view")}
                  <ArrowRight aria-hidden size={14} />
                </ItemLink>
              </div>
            </div>
          </div>
        </div>
        <ol
          data-selection-track
          className="relative isolate grid min-w-0 auto-rows-fr grid-cols-1 gap-1 self-start"
          aria-label={t("discover-spotlight-picks")}
        >
          {picks.map((item) => {
            const isSelected = item.key === selected.key;
            return (
              <li key={item.key} className="relative grid grid-cols-1">
                {isSelected && (
                  <SelectionMark className="inset-0 -z-10 rounded-md border-accent border-l-2 bg-surface-raised" />
                )}
                <ItemLink
                  item={item}
                  onFocus={() => select(item.key)}
                  className={cx(
                    "relative flex items-center gap-3 overflow-hidden rounded-md border-transparent border-l-2 p-2 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
                    isSelected ? "text-fg" : "text-fg-muted hover:bg-surface-hover hover:text-fg",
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

/** Why it was picked, what players say, and what it is. */
function PickDetails({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  const reason = matchExplanation(item, t);
  return (
    <>
      {reason && <p className="text-fg-muted text-sm">{reason}</p>}
      <ReviewLine item={item} className="text-sm" />
      <div className="flex flex-wrap items-center gap-2 pt-1">
        {item.genres.slice(0, 3).map((genre) => (
          <Badge key={genre}>{genre}</Badge>
        ))}
        {item.is_wishlisted && (
          <Badge tone="info" icon={Heart}>
            {t("discover-wishlisted")}
          </Badge>
        )}
      </div>
    </>
  );
}

/** The front page's lead and ranked columns while they load, in their own shape. */
export function StoreFrontSkeleton() {
  return (
    <>
      <div className="flex flex-col gap-4">
        <Skeleton className="h-8 w-56" />
        <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
          <div className="overflow-hidden rounded-lg border border-border bg-surface/85">
            <Skeleton className="aspect-[2/1] w-full rounded-none" />
            <div className="px-4 pt-4 pb-4">
              <Skeleton className="h-8 w-64" />
              <div className="flex h-29 flex-col gap-2 pt-2">
                <Skeleton className="h-5 w-80 max-w-full" />
                <Skeleton className="h-5 w-40" />
              </div>
            </div>
          </div>
          <div className="flex flex-col gap-1">
            {Array.from({ length: SPOTLIGHT_SIZE }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-18.5 w-full" />
            ))}
          </div>
        </div>
      </div>
      <div className="grid gap-4 xl:grid-cols-3">
        {COLUMN_KINDS.map((kind) => (
          <Skeleton key={kind} className="h-111 rounded-lg" />
        ))}
      </div>
    </>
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
