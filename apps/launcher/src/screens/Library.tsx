import type { Collection } from "@patina/bindings/Collection";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { Platform } from "@patina/bindings/Platform";
import type { SmartFilter } from "@patina/bindings/SmartFilter";
import type { Store } from "@patina/bindings/Store";
import { Button, cx, Dialog, EmptyState, IconButton, Select, Skeleton } from "@patina/ui";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  FilterX,
  FolderClosed,
  FolderOpen,
  Gamepad2,
  LayoutGrid,
  List,
  SlidersHorizontal,
  Timer,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { PlatformIcon, StoreIcon } from "../components/BrandIcon";
import { Cover } from "../components/Cover";
import { QueryError } from "../components/ErrorMessage";
import { GameCard } from "../components/GameCard";
import { isSameFilter, LibraryCollections } from "../components/LibraryCollections";
import { useI18n } from "../i18n/I18nProvider";
import { hasArt } from "../lib/art";
import { useBigPicture } from "../lib/bigPicture";
import { formatBytes, formatPlaytime, formatRelativeTime } from "../lib/format";
import { platformLabel, storeLabel } from "../lib/labels";
import { hasPlayMode, isPlayMode, PLAY_MODES } from "../lib/multiplayer";
import { useBootstrap, useCollections, useGames, useSearch } from "../lib/queries";
import { SHORT_SESSION_MINUTES } from "../lib/sessions";

type Sort = "title" | "recent" | "playtime" | "added";
type InstalledFilter = "all" | "yes" | "no";

const SORTS: Sort[] = ["title", "recent", "playtime", "added"];
const CARD_MIN_WIDTH = { compact: 136, comfortable: 176 } as const;
const GRID_GAP = 16;
/** Title and playtime under the cover. */
const CARD_CAPTION_HEIGHT = 48;
const LIST_ROW_HEIGHT = 56;
const SKELETON_CARDS = 18;
const REMEMBERED_FILTERS_KEY = "patina.library.filters";

function sortGames(games: GameSummary[], sort: Sort): GameSummary[] {
  const sorted = [...games];
  switch (sort) {
    case "recent":
      return sorted.sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0));
    case "playtime":
      return sorted.sort((left, right) => right.playtime_minutes - left.playtime_minutes);
    case "added":
      return sorted.sort((left, right) => right.added_at - left.added_at);
    case "title":
      return sorted.sort((left, right) => left.sort_title.localeCompare(right.sort_title));
  }
}

function playersOf(value: string | null) {
  return isPlayMode(value) ? value : null;
}

/** Filters, sort and view live in the URL, so Back and links restore them. */
function useLibraryParams() {
  const [params, setParams] = useSearchParams();

  // Opening the Library with no filters in the URL restores the last ones used, once.
  const hasRestored = useRef(false);
  useEffect(() => {
    if (hasRestored.current) return;
    hasRestored.current = true;
    const remembered = localStorage.getItem(REMEMBERED_FILTERS_KEY);
    if (params.size === 0 && remembered)
      setParams(new URLSearchParams(remembered), { replace: true });
  }, [params, setParams]);

  const sortParam = params.get("sort");
  const installedParam = params.get("installed");
  const state = {
    sort: (SORTS as string[]).includes(sortParam ?? "") ? (sortParam as Sort) : "title",
    installed: (installedParam === "yes" || installedParam === "no"
      ? installedParam
      : "all") as InstalledFilter,
    store: (params.get("store") as Store | null) ?? null,
    platform: (params.get("platform") as Platform | null) ?? null,
    view: params.get("view") === "list" ? ("list" as const) : ("grid" as const),
    query: params.get("q")?.trim() ?? "",
    collection: params.get("collection"),
    isShort: params.get("short") === "yes",
    players: playersOf(params.get("players")),
    series: params.get("series"),
    /** The "No artwork" folder: only games without cover art. */
    isMissingArt: params.get("art") === "missing",
  };
  const update = (changes: Record<string, string | null>) => {
    const next = new URLSearchParams(params);
    for (const [key, value] of Object.entries(changes)) {
      if (value === null) next.delete(key);
      else next.set(key, value);
    }
    localStorage.setItem(REMEMBERED_FILTERS_KEY, next.toString());
    setParams(next, { replace: true });
  };
  return { ...state, update };
}

export function Library() {
  const { t } = useI18n();
  const games = useGames();
  const bootstrap = useBootstrap();
  const filters = useLibraryParams();
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const [isFilterPanelOpen, setIsFilterPanelOpen] = useState(false);
  const collections = useCollections();
  const currentFilter: SmartFilter = {
    installed: filters.installed === "all" ? null : filters.installed === "yes",
    store: filters.store,
    platform: filters.platform,
    query: filters.query || null,
  };
  // A manual collection is chosen by id; a smart one shows while its filters are on.
  const selectedCollection =
    (collections.data ?? []).find((collection) =>
      collection.filter
        ? isSameFilter(collection.filter, currentFilter)
        : collection.id === filters.collection,
    ) ?? null;
  const memberIds =
    selectedCollection && !selectedCollection.filter ? selectedCollection.game_ids : null;
  const members = useMemo(() => (memberIds ? new Set(memberIds) : null), [memberIds]);
  const selectCollection = (collection: Collection | null) => {
    if (!collection) {
      filters.update({ collection: null });
      return;
    }
    if (!collection.filter) {
      filters.update({ collection: collection.id });
      return;
    }
    const filter = collection.filter;
    filters.update({
      collection: null,
      installed: filter.installed === null ? null : filter.installed ? "yes" : "no",
      store: filter.store,
      platform: filter.platform,
      q: filter.query,
    });
  };

  const allGames = games.data ?? [];
  const hidesMissingArt = bootstrap.data?.settings.hide_games_without_art ?? true;
  const missingArtCount = useMemo(
    () => allGames.filter((game) => !hasArt(game)).length,
    [allGames],
  );
  const search = useSearch(filters.query);
  const visible = useMemo(() => {
    // A search query keeps its relevance order, like Steam's search results.
    const ranked = filters.query
      ? (search.data ?? []).flatMap((id) => allGames.find((game) => game.id === id) ?? [])
      : allGames;
    const filtered = ranked.filter(
      (game) =>
        (filters.installed === "all" || game.is_installed === (filters.installed === "yes")) &&
        (filters.store === null || game.stores.includes(filters.store)) &&
        (filters.platform === null || game.platform === filters.platform) &&
        (filters.players === null || hasPlayMode(game.multiplayer, filters.players)) &&
        (filters.series === null || game.series.includes(filters.series)) &&
        (!filters.isShort ||
          (game.average_session_minutes !== null &&
            game.average_session_minutes <= SHORT_SESSION_MINUTES)) &&
        (members === null || members.has(game.id)) &&
        // A search finds every game; otherwise games without art wait in their folder.
        (filters.isMissingArt
          ? !hasArt(game)
          : !hidesMissingArt || filters.query !== "" || hasArt(game)),
    );
    return filters.query ? filtered : sortGames(filtered, filters.sort);
  }, [
    allGames,
    search.data,
    filters.query,
    filters.installed,
    filters.store,
    filters.platform,
    filters.isShort,
    filters.players,
    filters.series,
    filters.sort,
    filters.isMissingArt,
    hidesMissingArt,
    members,
  ]);

  const stores = useMemo(
    () => [...new Set(allGames.flatMap((game) => game.stores))].sort(),
    [allGames],
  );
  const platforms = useMemo(
    () => [...new Set(allGames.map((game) => game.platform))].sort(),
    [allGames],
  );
  const hasFilters =
    filters.query !== "" ||
    filters.installed !== "all" ||
    filters.store !== null ||
    filters.platform !== null ||
    filters.players !== null ||
    filters.series !== null ||
    filters.isShort ||
    members !== null;

  const filterControls = (
    <>
      <fieldset className="flex gap-1">
        <legend className="sr-only">{t("view-label")}</legend>
        <IconButton
          icon={LayoutGrid}
          label={t("view-grid")}
          aria-pressed={filters.view === "grid"}
          variant={filters.view === "grid" ? "secondary" : "ghost"}
          onClick={() => filters.update({ view: null })}
        />
        <IconButton
          icon={List}
          label={t("view-list")}
          aria-pressed={filters.view === "list"}
          variant={filters.view === "list" ? "secondary" : "ghost"}
          onClick={() => filters.update({ view: "list" })}
        />
      </fieldset>
      <Select
        aria-label={t("filter-installed-label")}
        value={filters.installed}
        onChange={(value) => filters.update({ installed: value === "all" ? null : value })}
        options={[
          { value: "all", label: t("filter-all-games") },
          { value: "yes", label: t("filter-installed") },
          { value: "no", label: t("filter-not-installed") },
        ]}
      />
      <Select
        aria-label={t("filter-store-label")}
        value={filters.store ?? ""}
        onChange={(value) => filters.update({ store: value || null })}
        options={[
          { value: "", label: t("filter-all-stores") },
          ...stores.map((store) => ({
            value: store,
            label: storeLabel(t, store),
            icon: <StoreIcon store={store} size={14} />,
          })),
        ]}
      />
      <Select
        aria-label={t("filter-platform-label")}
        value={filters.platform ?? ""}
        onChange={(value) => filters.update({ platform: value || null })}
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
        aria-label={t("filter-players-label")}
        value={filters.players ?? ""}
        onChange={(value) => filters.update({ players: value || null })}
        options={[
          { value: "", label: t("filter-any-players") },
          ...PLAY_MODES.map((mode) => ({ value: mode, label: t(`play-mode-${mode}`) })),
        ]}
      />
      <Button
        variant={filters.isShort ? "secondary" : "ghost"}
        icon={Timer}
        aria-pressed={filters.isShort}
        className={cx(filters.isShort && "ring-1 ring-accent")}
        onClick={() => filters.update({ short: filters.isShort ? null : "yes" })}
      >
        {t("filter-short-sessions", { minutes: SHORT_SESSION_MINUTES })}
      </Button>
      <LibraryCollections
        collections={collections.data ?? []}
        selected={selectedCollection}
        current={currentFilter}
        hasFilters={
          filters.installed !== "all" ||
          filters.store !== null ||
          filters.platform !== null ||
          filters.query !== ""
        }
        onSelect={selectCollection}
      />
      <Select
        aria-label={t("sort-label")}
        value={filters.sort}
        onChange={(value) => filters.update({ sort: value === "title" ? null : value })}
        options={SORTS.map((sort) => ({ value: sort, label: t(`sort-${sort}`) }))}
      />
    </>
  );
  const activeFilterCount = [
    filters.installed !== "all",
    filters.store !== null,
    filters.platform !== null,
    filters.players !== null,
    filters.isShort,
    members !== null,
  ].filter(Boolean).length;

  return (
    <div className="flex h-full flex-col">
      <div className="flex flex-col gap-3 border-border border-b px-8 py-4">
        <div className="flex min-h-9 items-center gap-3">
          <h1 className="font-semibold text-fg text-xl">
            {t("library-title")}
            {games.data && (
              <span className="ml-3 font-normal text-fg-subtle text-sm tabular-nums">
                {t("library-count", { count: visible.length })}
              </span>
            )}
          </h1>
          {filters.query && (
            <Button
              variant="secondary"
              size="sm"
              icon={X}
              onClick={() => filters.update({ q: null })}
            >
              {t("library-query", { query: filters.query })}
            </Button>
          )}
          {isBigPicture && (
            <Button
              variant="secondary"
              icon={SlidersHorizontal}
              className="ml-auto"
              onClick={() => setIsFilterPanelOpen(true)}
            >
              {activeFilterCount > 0
                ? t("library-filters-active", { count: activeFilterCount })
                : t("library-filters")}
            </Button>
          )}
          {filters.isMissingArt ? (
            <Button
              variant="secondary"
              size="sm"
              icon={X}
              onClick={() => filters.update({ art: null })}
            >
              {t("library-no-art-folder", { count: missingArtCount })}
            </Button>
          ) : (
            hidesMissingArt &&
            missingArtCount > 0 && (
              <Button
                variant="ghost"
                size="sm"
                icon={FolderClosed}
                onClick={() => filters.update({ art: "missing" })}
              >
                {t("library-no-art-folder", { count: missingArtCount })}
              </Button>
            )
          )}
          {filters.series && (
            <Button
              variant="secondary"
              size="sm"
              icon={X}
              onClick={() => filters.update({ series: null })}
            >
              {t("library-series", { series: filters.series })}
            </Button>
          )}
        </div>
        {isBigPicture ? (
          <Dialog
            isOpen={isFilterPanelOpen}
            title={t("library-filters")}
            closeLabel={t("action-close")}
            onClose={() => setIsFilterPanelOpen(false)}
            size="side"
          >
            <div className="flex flex-col items-stretch gap-3">{filterControls}</div>
          </Dialog>
        ) : (
          // View first, then filters: one row, so arrow keys and the controller move along it.
          <div className="flex flex-wrap items-center gap-3">{filterControls}</div>
        )}
      </div>

      {games.isPending ? (
        <GridSkeleton />
      ) : games.isError ? (
        <div className="p-8">
          <QueryError error={games.error} onRetry={() => void games.refetch()} />
        </div>
      ) : allGames.length === 0 ? (
        <EmptyState
          className="mt-24"
          icon={Gamepad2}
          title={t("home-empty-title")}
          description={t("home-empty-description")}
        />
      ) : visible.length === 0 && members !== null && members.size === 0 ? (
        <EmptyState
          className="mt-24"
          icon={FolderOpen}
          title={t("collection-empty-title")}
          description={t("collection-empty-description")}
        />
      ) : visible.length === 0 ? (
        <EmptyState
          className="mt-24"
          icon={FilterX}
          title={t("library-filtered-empty")}
          action={
            hasFilters && (
              <Button
                variant="secondary"
                onClick={() =>
                  filters.update({
                    q: null,
                    installed: null,
                    store: null,
                    platform: null,
                    players: null,
                    series: null,
                    short: null,
                    collection: null,
                  })
                }
              >
                {t("action-clear-filters")}
              </Button>
            )
          }
        />
      ) : filters.view === "list" ? (
        <GameList games={visible} />
      ) : (
        <GameGrid
          games={visible}
          density={bootstrap.data?.settings.grid_density ?? "comfortable"}
        />
      )}
    </div>
  );
}

function useElementWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry?.contentRect.width ?? 0));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, width };
}

function GameGrid({
  games,
  density,
}: {
  games: GameSummary[];
  density: keyof typeof CARD_MIN_WIDTH;
}) {
  const { ref, width } = useElementWidth<HTMLDivElement>();
  // Big Picture cards show their caption over the cover, not under it.
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const captionHeight = isBigPicture ? 0 : CARD_CAPTION_HEIGHT;
  const columns = Math.max(
    1,
    Math.floor((width + GRID_GAP) / (CARD_MIN_WIDTH[density] + GRID_GAP)),
  );
  const cardWidth =
    width > 0 ? (width - GRID_GAP * (columns - 1)) / columns : CARD_MIN_WIDTH[density];
  const rowHeight = (cardWidth * 3) / 2 + captionHeight + GRID_GAP;
  const rowCount = Math.ceil(games.length / columns);

  const virtualizer = useVirtualizer({
    count: rowCount,
    getScrollElement: () => ref.current,
    estimateSize: () => rowHeight,
    overscan: 3,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: cached row sizes are stale when the row height changes
  useEffect(() => virtualizer.measure(), [virtualizer, rowHeight]);

  return (
    <div ref={ref} className="min-h-0 flex-1 overflow-y-auto px-8 py-6">
      <ul className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((row) => (
          <li
            key={row.key}
            className="absolute right-0 left-0 grid"
            style={{
              top: row.start,
              gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              columnGap: GRID_GAP,
            }}
          >
            {games.slice(row.index * columns, row.index * columns + columns).map((game) => (
              <GameCard key={game.id} game={game} />
            ))}
          </li>
        ))}
      </ul>
    </div>
  );
}

function GameList({ games }: { games: GameSummary[] }) {
  const { locale, t } = useI18n();
  const ref = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: games.length,
    getScrollElement: () => ref.current,
    estimateSize: () => LIST_ROW_HEIGHT,
    overscan: 8,
  });
  const columns =
    "grid grid-cols-[minmax(0,3fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)] items-center gap-4";

  return (
    <div ref={ref} className="min-h-0 flex-1 overflow-y-auto px-8 py-4">
      <div>
        <div
          aria-hidden
          className={cx(columns, "h-10 border-border border-b px-2 text-fg-subtle text-xs")}
        >
          <span>{t("column-title")}</span>
          <span>{t("column-platform")}</span>
          <span>{t("column-playtime")}</span>
          <span>{t("column-last-played")}</span>
          <span>{t("column-size")}</span>
        </div>
        <ul className="relative" style={{ height: virtualizer.getTotalSize() }}>
          {virtualizer.getVirtualItems().map((item) => {
            const game = games[item.index];
            if (!game) return null;
            return (
              <li
                key={game.id}
                className="absolute right-0 left-0"
                style={{ top: item.start, height: LIST_ROW_HEIGHT }}
              >
                <Link
                  to={`/game/${game.id}`}
                  className={cx(
                    columns,
                    "h-full rounded-md px-2 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus",
                  )}
                >
                  <span className="flex min-w-0 items-center gap-3">
                    <Cover game={game} isThumbnail className="w-7 shrink-0 rounded-sm" />
                    <span className="truncate text-fg">{game.title}</span>
                  </span>
                  <span className="flex min-w-0 items-center gap-2 text-fg-muted">
                    <PlatformIcon platform={game.platform} size={14} />
                    <span className="truncate">{platformLabel(t, game.platform)}</span>
                  </span>
                  <span className="text-fg-muted tabular-nums">
                    {formatPlaytime(locale, game.playtime_minutes)}
                  </span>
                  <span className="text-fg-muted">
                    {game.last_played
                      ? formatRelativeTime(locale, game.last_played)
                      : t("game-never-played")}
                  </span>
                  <span className="text-fg-muted tabular-nums">
                    {game.size_bytes ? formatBytes(locale, game.size_bytes) : ""}
                  </span>
                </Link>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}

function GridSkeleton() {
  return (
    <div
      className="grid grid-cols-[repeat(auto-fill,minmax(176px,1fr))] gap-4 px-8 py-6"
      aria-busy="true"
    >
      {Array.from({ length: SKELETON_CARDS }, (_, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
        <div key={index}>
          <Skeleton className="aspect-[2/3] w-full" />
          <Skeleton className="mt-2 h-4 w-3/4" />
        </div>
      ))}
    </div>
  );
}
