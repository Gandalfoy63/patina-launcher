import type { CatalogGameDetail } from "@patina/bindings/CatalogGameDetail";
import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { Badge, Button, buttonClasses, cx, EmptyState, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft,
  Bell,
  CalendarDays,
  ExternalLink,
  Heart,
  Inbox,
  Library,
  SearchX,
  Send,
  Sparkles,
  Tag,
} from "lucide-react";
import { useEffect, useRef } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { FeedbackButtons, matchExplanation } from "../components/DiscoverCard";
import { describeError, QueryError } from "../components/ErrorMessage";
import { PriceHistory } from "../components/PriceHistory";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPrice } from "../lib/format";
import { api, fileUrl, PatinaError } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { invalidateDiscover, keys, useDepotRequests, useDepotStatus } from "../lib/queries";
import { useLandingFocus } from "../lib/useLandingFocus";
import { BarStat, Detail } from "./GamePage";
import "../components/game-motion.css";

/** A store game from Discover: art, price, why it matches, and a link to buy it. */
export function StoreGame() {
  const { catalogId = "" } = useParams();
  const { t } = useI18n();
  const navigate = useNavigate();
  const game = useQuery({
    queryKey: keys.catalogGame(catalogId),
    queryFn: () => api.getCatalogGame(catalogId),
  });

  if (game.isPending) return <StoreGameSkeleton />;
  if (game.isError) {
    if (game.error instanceof PatinaError && game.error.code === "not_found") {
      return (
        <EmptyState
          className="mt-24"
          icon={SearchX}
          title={t("store-game-missing")}
          action={
            <Button variant="secondary" icon={ArrowLeft} onClick={() => navigate("/discover")}>
              {t("action-back-to-discover")}
            </Button>
          }
        />
      );
    }
    return (
      <div className="p-8">
        <QueryError error={game.error} onRetry={() => void game.refetch()} />
      </div>
    );
  }
  return <StoreGameView game={game.data} />;
}

/** The page's own shape, so nothing moves when the game arrives. */
function StoreGameSkeleton() {
  return (
    <div aria-busy="true" className="game-waiting">
      <Skeleton className="h-96 w-full rounded-none" />
      <div className="flex items-center gap-8 border-border border-y bg-surface/80 px-8 py-4">
        <Skeleton className="h-12 w-44" />
        <Skeleton className="h-10 w-40" />
        <Skeleton className="h-10 w-24" />
      </div>
      <div className="grid gap-10 px-8 py-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="flex flex-col gap-10">
          <Skeleton className="h-20 rounded-lg" />
          <Skeleton className="h-40 max-w-prose" />
        </div>
        <Skeleton className="h-32" />
      </div>
    </div>
  );
}

/** The heart fills with a small spring when the game joins the wishlist. */
function WishlistHeart({ isFilled, isHidden }: { isFilled: boolean; isHidden: boolean }) {
  return (
    <span aria-hidden className={cx("relative flex", isHidden && "invisible")}>
      <Heart size={16} />
      <Heart
        size={16}
        className={cx(
          "absolute inset-0 fill-accent text-accent transition-[opacity,scale] duration-(--motion-pop)",
          isFilled
            ? "scale-100 opacity-100 ease-(--ease-spring)"
            : "scale-50 opacity-0 ease-standard",
        )}
      />
    </span>
  );
}

function StoreGameView({ game }: { game: CatalogGameDetail }) {
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const client = useQueryClient();
  const { item } = game;
  const actionBarRef = useRef<HTMLDivElement>(null);
  useLandingFocus(actionBarRef, item.key);
  const hero = fileUrl(game.hero_path ?? item.header_path);
  const explanation = matchExplanation(item, t);
  const wishlist = useMutation({
    mutationFn: () => api.setWishlisted(item.catalog_id ?? item.key, !item.is_wishlisted),
    onSuccess: () => invalidateDiscover(client),
  });

  return (
    <article className="game-page">
      <header
        className={cx(
          "game-hero relative flex items-end overflow-hidden bg-surface",
          hero ? "min-h-96" : "min-h-40",
        )}
      >
        {hero && (
          <div className="game-hero-art absolute inset-0">
            <img src={hero} alt="" className="h-full w-full object-cover" draggable={false} />
          </div>
        )}
        {/* The only gradient allowed: a scrim so text stays readable over art. */}
        {hero && (
          <div
            className="absolute inset-0 bg-gradient-to-t from-canvas via-canvas/40 to-transparent"
            aria-hidden
          />
        )}
        <div className="relative flex w-full flex-col gap-4 px-8 pt-6 pb-6">
          <Button
            variant="ghost"
            size="sm"
            icon={ArrowLeft}
            className="absolute top-4 left-6"
            onClick={() => navigate(-1)}
          >
            {t("action-back")}
          </Button>
          <h1 className="game-hero-title mt-12 font-semibold text-4xl text-fg">{item.title}</h1>
        </div>
      </header>

      <div
        ref={actionBarRef}
        className="flex flex-wrap items-center gap-x-8 gap-y-4 border-border border-y bg-surface/80 px-8 py-4"
      >
        {item.game_id ? (
          <Link
            to={`/game/${item.game_id}`}
            className={cx(
              buttonClasses("secondary", "lg"),
              "outline-none focus-visible:ring-2 focus-visible:ring-focus",
            )}
          >
            <Library aria-hidden size={20} />
            {t("action-open-in-library")}
          </Link>
        ) : (
          item.store_url && (
            <Button
              size="lg"
              icon={ExternalLink}
              onClick={() => item.store_url && void openUrl(item.store_url)}
            >
              {t("action-view-on-store")}
            </Button>
          )
        )}
        {!item.game_id && <RequestButton item={item} />}
        {!item.game_id && (
          <Button
            variant={item.is_wishlisted ? "secondary" : "ghost"}
            aria-pressed={item.is_wishlisted}
            isLoading={wishlist.isPending}
            onClick={() => wishlist.mutate()}
          >
            {/* Hidden, not removed, under the button's spinner: the button keeps its width. */}
            <WishlistHeart isFilled={item.is_wishlisted} isHidden={wishlist.isPending} />
            {item.is_wishlisted ? t("action-wishlisted") : t("action-add-to-wishlist")}
          </Button>
        )}
        <PriceStat game={game} />
        {item.release_date !== null && (
          <BarStat
            icon={CalendarDays}
            label={item.is_coming_soon ? t("store-releases") : t("game-released")}
            value={formatDate(locale, item.release_date)}
          />
        )}
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {item.platforms.map((platform) => (
            <Badge key={platform} leading={<PlatformIcon platform={platform} size={12} />}>
              {platformLabel(t, platform)}
            </Badge>
          ))}
          <FeedbackButtons itemKey={item.key} current={item.feedback} />
        </div>
      </div>
      {wishlist.isError && (
        <p role="alert" className="px-8 pt-4 text-danger">
          {describeError(t, wishlist.error)}
        </p>
      )}

      <div className="game-body grid gap-10 px-8 py-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="game-sections list-in flex min-w-0 flex-col gap-10">
          {item.match && (
            <section
              aria-labelledby="match-heading"
              className="flex items-start gap-4 rounded-lg border border-border bg-surface/85 p-4"
            >
              <Sparkles aria-hidden size={20} className="mt-0.5 text-accent" />
              <div>
                <h2 id="match-heading" className="font-semibold text-fg">
                  {t("match-percent", { percent: item.match.percent })}
                </h2>
                {explanation && <p className="text-fg-muted">{explanation}</p>}
              </div>
            </section>
          )}
          <section aria-labelledby="about-heading">
            <h2 id="about-heading" className="mb-4 font-semibold text-fg text-lg">
              {t("section-about")}
            </h2>
            <p className="max-w-prose whitespace-pre-line text-fg-muted">
              {game.description ?? t("game-no-description")}
            </p>
            {item.genres.length + game.tags.length > 0 && (
              <ul className="mt-4 flex flex-wrap gap-2" aria-label={t("game-tags")}>
                {[...new Set([...item.genres, ...game.tags])].map((tag) => (
                  <li key={tag}>
                    <Badge>{tag}</Badge>
                  </li>
                ))}
              </ul>
            )}
          </section>
          {item.catalog_id && (
            <PriceHistory
              queryKey={keys.catalogPrices(item.catalog_id)}
              load={() => api.getCatalogPrices(item.catalog_id ?? "")}
            />
          )}
        </div>
        <aside className="list-in">
          <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-3">
            {game.developer && <Detail label={t("game-developer")} value={game.developer} />}
            {item.release_year !== null && (
              <Detail label={t("game-released")} value={String(item.release_year)} />
            )}
            {game.score !== null && <Detail label={t("store-score")} value={String(game.score)} />}
            {game.review_count !== null && (
              <Detail
                label={t("store-reviews")}
                value={new Intl.NumberFormat(locale).format(game.review_count)}
              />
            )}
            {game.age_rating !== null && (
              <Detail
                label={t("store-age-rating")}
                value={t("store-age", { age: game.age_rating })}
              />
            )}
          </dl>
        </aside>
      </div>
    </article>
  );
}

/**
 * With a linked Depot, a game it does not have can be asked for: Request
 * game, or Notify me when someone asked already. Once asked, it links to
 * the request.
 */
function RequestButton({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const depot = useDepotStatus();
  const isLinked = depot.data?.is_linked === true;
  const catalogKey = item.catalog_id ?? item.key;
  const requests = useDepotRequests(isLinked);
  const followed = requests.data?.find(
    (request) => request.catalog_key === catalogKey && request.status !== "cancelled",
  );
  const open = useQuery({
    queryKey: keys.depotOpenRequest(catalogKey),
    queryFn: () => api.depotOpenRequest(catalogKey),
    enabled: isLinked && requests.isSuccess && !followed,
  });
  const ask = useMutation({
    mutationFn: () =>
      api.createDepotRequest({
        kind: "game",
        title: item.title,
        platform: item.platforms[0] ?? "pc",
        catalog_key: catalogKey,
        system_kind: null,
        note: null,
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.depotRequests }),
  });
  // The button becomes a link once asked: keep focus on it.
  const actionRef = useRef<HTMLAnchorElement & HTMLButtonElement>(null);
  const state = followed ? "followed" : "ask";
  useEffect(() => {
    if (state && (!document.activeElement || document.activeElement === document.body)) {
      actionRef.current?.focus();
    }
  }, [state]);

  if (!isLinked || requests.isError) return null;
  if (followed) {
    return (
      <Link
        ref={actionRef}
        to="/requests"
        className={cx(
          buttonClasses("secondary", "lg"),
          "fade-in outline-none focus-visible:ring-2 focus-visible:ring-focus",
        )}
      >
        <Inbox aria-hidden size={20} />
        {t(`request-status-${followed.status}`)}
      </Link>
    );
  }
  const isJoining = open.data != null;
  return (
    <>
      <Button
        ref={actionRef}
        variant="secondary"
        size="lg"
        className="fade-in"
        icon={isJoining ? Bell : Send}
        isLoading={ask.isPending || requests.isPending || open.isPending}
        onClick={() => ask.mutate()}
      >
        {isJoining ? t("action-notify-me") : t("action-request-game")}
      </Button>
      {ask.isError && (
        <p role="alert" className="reveal-in order-last basis-full text-danger">
          {describeError(t, ask.error)}
        </p>
      )}
    </>
  );
}

function PriceStat({ game }: { game: CatalogGameDetail }) {
  const { locale, t } = useI18n();
  const { item } = game;
  if (item.is_free) {
    return <BarStat icon={Tag} label={t("store-price")} value={t("discover-free")} />;
  }
  if (!item.price) return null;
  const price = formatPrice(locale, item.price.final_cents, item.price.currency);
  if (item.price.discount_percent <= 0) {
    return <BarStat icon={Tag} label={t("store-price")} value={price} />;
  }
  return (
    <div className="flex items-center gap-3">
      <span className="rounded-sm bg-success px-2 py-1 font-semibold text-canvas tabular-nums">
        -{item.price.discount_percent}%
      </span>
      <div className="flex flex-col">
        <span className="text-fg-subtle text-xs tabular-nums line-through">
          {formatPrice(locale, item.price.original_cents, item.price.currency)}
        </span>
        <span className="font-semibold text-fg tabular-nums">{price}</span>
      </div>
    </div>
  );
}
