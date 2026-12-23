import type { DiscoverFilters } from "@patina/bindings/DiscoverFilters";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import type { Ownership } from "@patina/bindings/Ownership";
import type { Platform } from "@patina/bindings/Platform";
import { Button, cx, EmptyState, Select, Skeleton, Tabs } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import {
  ChevronDown,
  ChevronUp,
  Compass,
  FilterX,
  Fingerprint,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { CardRow, CardRowSkeleton } from "../components/CardRow";
import { DiscoverCard } from "../components/DiscoverCard";
import {
  FreeNow,
  RankedColumns,
  SPOTLIGHT_ROW_KINDS,
  SPOTLIGHT_SIZE,
  Spotlight,
  StoreFrontSkeleton,
} from "../components/DiscoverSpotlight";
import { QueryError } from "../components/ErrorMessage";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPrice } from "../lib/format";
import { api } from "../lib/ipc";
import { useKeptFocus } from "../lib/keptFocus";
import { platformLabel } from "../lib/labels";
import { isPlayMode, PLAY_MODES } from "../lib/multiplayer";
import { keys, SHORT_LIVED_MS, useCatalogRefresh, useGames } from "../lib/queries";
import { Calendar } from "./discover/Calendar";
import { TasteProfile } from "./discover/TasteProfile";
import { Wishlist } from "./discover/Wishlist";

const TABS = ["for-you", "wishlist", "calendar", "taste"] as const;
type Tab = (typeof TABS)[number];
const SKELETON_FILTERS = 6;
const SKELETON_ROWS = 3;
/** Steam prices are read in US dollars (the catalog asks for the US store). */
const CATALOG_CURRENCY = "USD";
const PRICE_LIMITS_CENTS = [0, 1000, 2000] as const;
const OWNERSHIPS: Ownership[] = ["all", "owned", "not_owned"];

function rowTitle(t: Translate, row: DiscoverRow): string {
  return t(`discover-row-${row.kind}`, { subject: row.subject ?? "" });
}

/** The tab and filters live in the URL, so Back and links restore them. */
function useDiscoverParams() {
  const [params, setParams] = useSearchParams();
  const tabParam = params.get("tab");
  const tab: Tab = (TABS as readonly string[]).includes(tabParam ?? "")
    ? (tabParam as Tab)
    : "for-you";
  const priceParam = params.get("price");
  const ownedParam = params.get("owned");
  const playersParam = params.get("players");
  const filters: DiscoverFilters = {
    platform: (params.get("platform") as Platform | null) ?? null,
    genre: params.get("genre"),
    era: params.get("era"),
    max_price_cents:
      priceParam !== null && !Number.isNaN(Number(priceParam)) ? Number(priceParam) : null,
    ownership: (OWNERSHIPS as string[]).includes(ownedParam ?? "")
      ? (ownedParam as Ownership)
      : "all",
    players: isPlayMode(playersParam) ? playersParam : null,
  };
  const update = (changes: Record<string, string | null>) => {
    const next = new URLSearchParams(params);
    for (const [key, value] of Object.entries(changes)) {
      if (value === null) next.delete(key);
      else next.set(key, value);
    }
    setParams(next, { replace: true });
  };
  const hasFilters =
    filters.platform !== null ||
    filters.genre !== null ||
    filters.era !== null ||
    filters.max_price_cents !== null ||
    filters.players !== null ||
    filters.ownership !== "all";
  return { tab, filters, hasFilters, update };
}

export function Discover() {
  const { t } = useI18n();
  const { tab, filters, hasFilters, update } = useDiscoverParams();
  useCatalogRefresh();
  const pageRef = useRef<HTMLDivElement>(null);
  useKeptFocus(pageRef, "discover");
  const tabs = TABS.map((id) => ({ id, label: t(`discover-tab-${id}`) }));

  return (
    <div ref={pageRef} className="flex flex-col gap-6 p-8">
      <div className="flex flex-col gap-4">
        <h1 className="font-semibold text-2xl text-fg">{t("nav-discover")}</h1>
        <Tabs
          label={t("nav-discover")}
          tabs={tabs}
          selected={tab}
          onSelect={(id) => update({ tab: id === "for-you" ? null : id })}
        />
      </div>
      {tab === "for-you" && <ForYou filters={filters} hasFilters={hasFilters} update={update} />}
      {tab === "wishlist" && <Wishlist />}
      {tab === "calendar" && <Calendar />}
      {tab === "taste" && <TasteProfile />}
    </div>
  );
}

type ForYouProps = {
  filters: DiscoverFilters;
  hasFilters: boolean;
  update: (changes: Record<string, string | null>) => void;
};

/**
 * A Discover row. Poorly reviewed games and those with too few points
 * wait behind More, which adds them at the end of the row.
 */
function DiscoverRowView({ row }: { row: DiscoverRow }) {
  const { t } = useI18n();
  const [isShowingMore, setShowingMore] = useState(false);
  const items = isShowingMore ? [...row.items, ...row.more] : row.items;
  return (
    <CardRow
      title={rowTitle(t, row)}
      items={items}
      getKey={(item) => item.key}
      renderItem={(item) => <DiscoverCard item={item} />}
      action={
        row.more.length > 0 ? (
          <Button
            variant="ghost"
            size="sm"
            icon={isShowingMore ? ChevronUp : ChevronDown}
            aria-expanded={isShowingMore}
            onClick={() => setShowingMore(!isShowingMore)}
          >
            {isShowingMore
              ? t("discover-show-less")
              : t("discover-show-more", { count: row.more.length })}
          </Button>
        ) : undefined
      }
    />
  );
}

/**
 * Discover on a PC, laid out like the Steam and Epic Games Store front
 * pages: a spotlight with picks beside it, ranked columns, giveaways, then
 * the rest of the rows.
 */
function StoreFront({ rows }: { rows: DiscoverRow[] }) {
  const recommended = rows.find((row) => row.kind === "recommended")?.items ?? [];
  const freeNow = rows.find((row) => row.kind === "free_now")?.items ?? [];
  const rest = rows.flatMap((row) => {
    if (SPOTLIGHT_ROW_KINDS.has(row.kind)) return [];
    if (row.kind !== "recommended") return [row];
    const left = row.items.slice(SPOTLIGHT_SIZE);
    return left.length > 0 ? [{ ...row, items: left }] : [];
  });
  return (
    <>
      <Spotlight items={recommended} />
      <RankedColumns rows={rows} />
      <FreeNow items={freeNow} />
      {rest.map((row) => (
        <DiscoverRowView key={`${row.kind}-${row.subject ?? ""}`} row={row} />
      ))}
    </>
  );
}

function ForYou({ filters, hasFilters, update }: ForYouProps) {
  const { t } = useI18n();
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const feed = useQuery({
    queryKey: keys.discover(filters),
    queryFn: () => api.getDiscover(filters),
    placeholderData: (previous) => previous,
    // What changes it is announced: rows never reorder because time went by.
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: hasFilters ? SHORT_LIVED_MS : Number.POSITIVE_INFINITY,
  });
  const refresh = useMutation({ mutationFn: () => api.refreshCatalog(true) });
  const clearFilters = () =>
    update({ platform: null, genre: null, era: null, price: null, owned: null, players: null });

  if (feed.isPending) {
    return (
      <div className="flex flex-col gap-10" aria-busy="true">
        <div className="flex flex-wrap gap-2">
          {Array.from({ length: SKELETON_FILTERS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-10 w-36" />
          ))}
        </div>
        {isBigPicture ? (
          Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <CardRowSkeleton key={index} />
          ))
        ) : (
          <>
            <StoreFrontSkeleton />
            <CardRowSkeleton />
          </>
        )}
      </div>
    );
  }
  if (feed.isLoadingError) {
    return <QueryError error={feed.error} onRetry={() => void feed.refetch()} />;
  }
  if (feed.data.is_hidden_by_limits) {
    return (
      <EmptyState
        className="mt-16"
        icon={ShieldCheck}
        title={t("discover-limited-title")}
        description={t("discover-limited-description")}
      />
    );
  }
  if (!feed.data.has_catalog) {
    return (
      <EmptyState
        className="mt-16"
        icon={Compass}
        title={t("discover-empty-title")}
        description={t("discover-empty-description")}
        action={
          <Button
            icon={RefreshCw}
            variant="secondary"
            isLoading={refresh.isPending}
            onClick={() => refresh.mutate()}
          >
            {t("action-refresh")}
          </Button>
        }
      />
    );
  }

  return (
    // The sections arrive one after the other, instead of the whole tab as one block.
    <div className="list-in flex animate-none flex-col gap-10">
      <DiscoverFilterBar
        filters={filters}
        genres={feed.data.genres}
        eras={feed.data.eras}
        update={update}
      />
      {!feed.data.has_taste && (
        <div className="flex flex-wrap items-center gap-4 rounded-lg border border-border bg-surface/85 p-4">
          <Fingerprint aria-hidden size={20} className="text-accent" />
          <div className="min-w-0 flex-1">
            <p className="font-semibold text-fg">{t("discover-taste-prompt-title")}</p>
            <p className="text-fg-muted">{t("discover-taste-prompt-body")}</p>
          </div>
          <Link
            to="/discover?tab=taste"
            className="rounded-md bg-surface-raised px-4 py-2 font-semibold text-fg outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
          >
            {t("action-pick-favourites")}
          </Link>
        </div>
      )}
      {/* New filters: the old results dim if the new ones take a moment, then change in place. */}
      <div
        aria-busy={feed.isPlaceholderData}
        className={cx(
          "list-in flex animate-none flex-col gap-10 transition-opacity duration-(--duration-base) ease-standard",
          feed.isPlaceholderData && "opacity-60 delay-150",
        )}
      >
        {feed.data.rows.length === 0 ? (
          <EmptyState
            icon={FilterX}
            title={t("discover-filtered-empty")}
            action={
              hasFilters ? (
                <Button variant="secondary" icon={FilterX} onClick={clearFilters}>
                  {t("action-clear-filters")}
                </Button>
              ) : undefined
            }
          />
        ) : isBigPicture ? (
          feed.data.rows.map((row) => (
            <DiscoverRowView key={`${row.kind}-${row.subject ?? ""}`} row={row} />
          ))
        ) : (
          <StoreFront rows={feed.data.rows} />
        )}
      </div>
    </div>
  );
}

type FilterBarProps = {
  filters: DiscoverFilters;
  genres: string[];
  eras: string[];
  update: (changes: Record<string, string | null>) => void;
};

function DiscoverFilterBar({ filters, genres, eras, update }: FilterBarProps) {
  const { locale, t } = useI18n();
  const games = useGames();
  // Store games are PC games; owned games bring their own platforms.
  const platforms = useMemo(() => {
    const owned = (games.data ?? []).map((game) => game.platform);
    return [...new Set<Platform>(["pc", ...owned])].sort();
  }, [games.data]);

  return (
    <div className="flex flex-wrap gap-2">
      <Select
        aria-label={t("filter-platform-label")}
        value={filters.platform ?? ""}
        onChange={(value) => update({ platform: value || null })}
        options={[
          { value: "", label: t("filter-all-platforms") },
          ...platforms.map((platform) => ({
            value: platform,
            label: platformLabel(t, platform),
            icon: <PlatformIcon platform={platform} size={14} />,
          })),
        ]}
      />
      <Select
        aria-label={t("filter-genre-label")}
        value={filters.genre ?? ""}
        onChange={(value) => update({ genre: value || null })}
        options={[
          { value: "", label: t("filter-all-genres") },
          ...genres.map((genre) => ({ value: genre, label: genre })),
        ]}
      />
      <Select
        aria-label={t("filter-era-label")}
        value={filters.era ?? ""}
        onChange={(value) => update({ era: value || null })}
        options={[
          { value: "", label: t("filter-all-eras") },
          ...eras.map((era) => ({ value: era, label: era })),
        ]}
      />
      <Select
        aria-label={t("filter-players-label")}
        value={filters.players ?? ""}
        onChange={(value) => update({ players: value || null })}
        options={[
          { value: "", label: t("filter-any-players") },
          ...PLAY_MODES.map((mode) => ({ value: mode, label: t(`play-mode-${mode}`) })),
        ]}
      />
      <Select
        aria-label={t("filter-price-label")}
        value={filters.max_price_cents === null ? "" : String(filters.max_price_cents)}
        onChange={(value) => update({ price: value || null })}
        options={[
          { value: "", label: t("filter-any-price") },
          ...PRICE_LIMITS_CENTS.map((cents) => ({
            value: String(cents),
            label:
              cents === 0
                ? t("discover-free")
                : t("filter-under-price", {
                    price: formatPrice(locale, cents, CATALOG_CURRENCY),
                  }),
          })),
        ]}
      />
      <Select
        aria-label={t("filter-owned-label")}
        value={filters.ownership}
        onChange={(value) => update({ owned: value === "all" ? null : value })}
        options={OWNERSHIPS.map((ownership) => ({
          value: ownership,
          label: t(`filter-ownership-${ownership}`),
        }))}
      />
    </div>
  );
}
