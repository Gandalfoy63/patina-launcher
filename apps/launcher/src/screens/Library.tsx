import type { Collection } from "@patina/bindings/Collection";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { Platform } from "@patina/bindings/Platform";
import type { SmartFilter } from "@patina/bindings/SmartFilter";
import type { Store } from "@patina/bindings/Store";
import {
  Button,
  cx,
  Dialog,
  EASE_OUT_SOFT,
  EmptyState,
  IconButton,
  isMotionReduced,
  Select,
  Skeleton,
} from "@patina/ui";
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
import { memo, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { PlatformIcon, StoreIcon } from "../components/BrandIcon";
import { Cover } from "../components/Cover";
import { QueryError } from "../components/ErrorMessage";
import { GameCard, useCardLook } from "../components/GameCard";
import { isSameFilter, LibraryCollections } from "../components/LibraryCollections";
import { PendingGames } from "../components/PendingGames";
import { useI18n } from "../i18n/I18nProvider";
import { hasArt } from "../lib/art";
import { useBigPicture } from "../lib/bigPicture";
import { useEntranceOnce } from "../lib/entrances";
import { formatBytes, formatPlaytime, formatRelativeTime } from "../lib/format";
import { useKeptFocus } from "../lib/keptFocus";
import { platformLabel, storeLabel } from "../lib/labels";
import { hasPlayMode, isPlayMode, PLAY_MODES } from "../lib/multiplayer";
import { useBootstrap, useCollections, useGames, usePrefetchGame, useSearch } from "../lib/queries";
import { useKeptScroll } from "../lib/scrollMemory";
import { SHORT_SESSION_MINUTES } from "../lib/sessions";
import "../components/library-motion.css";

type Sort = "title" | "recent" | "playtime" | "added";
type InstalledFilter = "all" | "yes" | "no";

const SORTS: Sort[] = ["title", "recent", "playtime", "added"];
const CARD_MIN_WIDTH = { compact: 136, comfortable: 176 } as const;
const GRID_GAP = 16;
/** Title and playtime under the cover. */
const CARD_CAPTION_HEIGHT = 48;
const LIST_ROW_HEIGHT = 56;
const LIST_COLUMNS =
  "grid grid-cols-[minmax(0,3fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)] items-center gap-4";
const SKELETON_CARDS = 18;
const SKELETON_ROWS = 12;
/** An answer to a press: under 250 ms, with the same curve as --ease-out-soft. */
const RESULT_FADE = { duration: 220, easing: EASE_OUT_SOFT };
const NO_GAMES: GameSummary[] = [];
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
  const [urlParams, setParams] = useSearchParams();

  // Opening the Library with no filters in the URL restores the last ones used, once.
  // They apply from the first render, so the grid never shows unfiltered while the URL catches up.
  const [restoring, setRestoring] = useState(() =>
    urlParams.size === 0 ? localStorage.getItem(REMEMBERED_FILTERS_KEY) : null,
  );
  useEffect(() => {
    if (!restoring) return;
    if (urlParams.size > 0) setRestoring(null);
    else setParams(new URLSearchParams(restoring), { replace: true });
  }, [restoring, urlParams, setParams]);
  const params = restoring && urlParams.size === 0 ? new URLSearchParams(restoring) : urlParams;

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
    setRestoring(null);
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

  const allGames = games.data ?? NO_GAMES;
  const hasGames = games.data !== undefined;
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

  // Until a new search or the chosen collection is known, the last results stay:
  // no flash of an empty or unfiltered library.
  const isResolving =
    (filters.query !== "" && (search.isPending || search.isPlaceholderData)) ||
    (filters.collection !== null && collections.isPending);
  const resultKey = [
    filters.query,
    filters.installed,
    filters.store,
    filters.platform,
    filters.isShort,
    filters.players,
    filters.series,
    filters.sort,
    filters.isMissingArt,
    filters.collection,
  ].join("|");
  const pageRef = useRef<HTMLDivElement>(null);
  // From a game back to the grid nothing arrives again, not even the count.
  useEntranceOnce(pageRef, "library", { isInner: true });
  const settledRef = useRef<{ games: GameSummary[]; key: string } | null>(null);
  const shown = isResolving ? settledRef.current : { games: visible, key: resultKey };
  const shownCount = shown?.games.length ?? 0;
  useLayoutEffect(() => {
    if (!isResolving && hasGames) settledRef.current = { games: visible, key: resultKey };
  }, [isResolving, hasGames, visible, resultKey]);
  const density = bootstrap.data?.settings.grid_density ?? "comfortable";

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
      <fieldset>
        <legend className="sr-only">{t("view-label")}</legend>
        <div className="view-switch relative flex gap-1" data-view={filters.view}>
          <span
            aria-hidden
            className="view-switch-key absolute top-0 left-0 size-10 rounded-md border border-border bg-surface-raised"
          />
          <IconButton
            icon={LayoutGrid}
            label={t("view-grid")}
            aria-pressed={filters.view === "grid"}
            className="relative"
            onClick={() => filters.update({ view: null })}
          />
          <IconButton
            icon={List}
            label={t("view-list")}
            aria-pressed={filters.view === "list"}
            className="relative"
            onClick={() => filters.update({ view: "list" })}
          />
        </div>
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
    <div ref={pageRef} className="flex h-full flex-col">
      <div className="flex flex-col gap-3 border-border border-b px-8 py-4">
        <div className="flex min-h-9 items-center gap-3">
          <h1 className="font-semibold text-fg text-xl">
            {t("library-title")}
            {games.data && shown && (
              <span className="fade-in ml-3 font-normal text-fg-subtle text-sm tabular-nums">
                {t("library-count", { count: shownCount })}
              </span>
            )}
          </h1>
          {filters.query && (
            <Button
              variant="secondary"
              size="sm"
              icon={X}
              className="fade-in"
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
              className="fade-in"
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
                className="fade-in"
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
              className="fade-in"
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

      {!isBigPicture && !hasFilters && <PendingGames className="px-8 pb-4" />}
      {games.isPending || (hasGames && !shown) ? (
        filters.view === "list" ? (
          <ListSkeleton />
        ) : (
          <GridSkeleton density={density} hasCaption={!isBigPicture} />
        )
      ) : games.isLoadingError ? (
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
      ) : shownCount === 0 && members !== null && members.size === 0 ? (
        <EmptyState
          key="collection"
          className="mt-24"
          icon={FolderOpen}
          title={t("collection-empty-title")}
          description={t("collection-empty-description")}
        />
      ) : shownCount === 0 ? (
        <EmptyState
          key="filtered"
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
        <GameList games={shown?.games ?? []} resultKey={shown?.key ?? ""} />
      ) : (
        <GameGrid games={shown?.games ?? []} resultKey={shown?.key ?? ""} density={density} />
      )}
    </div>
  );
}

function useElementWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    // What the observer reports may only render after a paint; this read renders before it.
    setWidth(element.getBoundingClientRect().width);
    const observer = new ResizeObserver(([entry]) => {
      // Zero means hidden: keep the last layout for when it shows again.
      if (entry && entry.contentRect.width > 0) setWidth(entry.contentRect.width);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, width };
}

/**
 * Fades the results in as one block when a filter, the sort or the search
 * changes them. Not when the same view refetches, and never item by item.
 * The view mounting is the page's own entrance.
 */
function useResultFade(ref: RefObject<HTMLElement | null>, resultKey: string) {
  const lastKey = useRef(resultKey);
  useLayoutEffect(() => {
    if (lastKey.current === resultKey) return;
    lastKey.current = resultKey;
    if (!isMotionReduced()) ref.current?.animate([{ opacity: 0 }, {}], RESULT_FADE);
  }, [ref, resultKey]);
}

function GameGrid({
  games,
  resultKey,
  density,
}: {
  games: GameSummary[];
  resultKey: string;
  density: keyof typeof CARD_MIN_WIDTH;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const { ref: listRef, width } = useElementWidth<HTMLUListElement>();
  useResultFade(ref, resultKey);
  // Big Picture cards show their caption over the cover, not under it.
  const look = useCardLook();
  const captionHeight = look.isBigPicture ? 0 : CARD_CAPTION_HEIGHT;
  const columns = Math.max(
    1,
    Math.floor((width + GRID_GAP) / (CARD_MIN_WIDTH[density] + GRID_GAP)),
  );
  const cardWidth =
    width > 0 ? (width - GRID_GAP * (columns - 1)) / columns : CARD_MIN_WIDTH[density];
  const rowHeight = (cardWidth * 3) / 2 + captionHeight + GRID_GAP;
  // Nothing until the width is known: one frame of giant covers would show otherwise.
  const rowCount = width > 0 ? Math.ceil(games.length / columns) : 0;
  const startOffset = useKeptScroll(ref, "library-grid", rowCount > 0);
  useKeptFocus(ref, "library-grid");

  const virtualizer = useVirtualizer({
    count: rowCount,
    getScrollElement: () => ref.current,
    estimateSize: () => rowHeight,
    overscan: 3,
    initialOffset: startOffset,
    // Rows may follow the scroll by a frame; the overscan covers it.
    useFlushSync: false,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: cached row sizes are stale when the row height changes
  useLayoutEffect(() => virtualizer.measure(), [virtualizer, rowHeight]);

  return (
    // The scrollbar keeps its place, so short and long results share the same columns.
    <div
      ref={ref}
      data-still-images
      className="min-h-0 flex-1 overflow-y-auto px-8 py-6 [scrollbar-gutter:stable]"
    >
      <ul ref={listRef} className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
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
              <GameCard key={game.id} game={game} look={look} isEager />
            ))}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** One game of the list view, rendered again only for its own changes. */
const GameListRow = memo(function GameListRow({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const prefetch = usePrefetchGame();
  const read = () => prefetch(game);
  return (
    <Link
      to={`/game/${game.id}`}
      onPointerEnter={read}
      onFocus={read}
      className={cx(
        LIST_COLUMNS,
        "h-full rounded-md px-2 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus",
      )}
    >
      <span className="flex min-w-0 items-center gap-3">
        <Cover game={game} isThumbnail isEager className="w-7 shrink-0 rounded-sm" />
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
        {game.last_played ? formatRelativeTime(locale, game.last_played) : t("game-never-played")}
      </span>
      <span className="text-fg-muted tabular-nums">
        {game.size_bytes ? formatBytes(locale, game.size_bytes) : ""}
      </span>
    </Link>
  );
});

function GameList({ games, resultKey }: { games: GameSummary[]; resultKey: string }) {
  const { t } = useI18n();
  const ref = useRef<HTMLDivElement>(null);
  useResultFade(ref, resultKey);
  const startOffset = useKeptScroll(ref, "library-list", games.length > 0);
  useKeptFocus(ref, "library-list");
  const virtualizer = useVirtualizer({
    count: games.length,
    getScrollElement: () => ref.current,
    estimateSize: () => LIST_ROW_HEIGHT,
    overscan: 8,
    initialOffset: startOffset,
    useFlushSync: false,
  });

  return (
    <div
      ref={ref}
      data-still-images
      className="min-h-0 flex-1 overflow-y-auto px-8 py-4 [scrollbar-gutter:stable]"
    >
      <div>
        <div
          aria-hidden
          className={cx(LIST_COLUMNS, "h-10 border-border border-b px-2 text-fg-subtle text-xs")}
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
                <GameListRow game={game} />
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}

/** The same columns, gaps and caption height as the grid, so the covers land in place. */
function GridSkeleton({
  density,
  hasCaption,
}: {
  density: keyof typeof CARD_MIN_WIDTH;
  hasCaption: boolean;
}) {
  return (
    <div
      className="grid min-h-0 flex-1 content-start gap-4 overflow-hidden px-8 py-6 [scrollbar-gutter:stable]"
      style={{
        gridTemplateColumns: `repeat(auto-fill, minmax(${CARD_MIN_WIDTH[density]}px, 1fr))`,
      }}
      aria-busy="true"
    >
      {Array.from({ length: SKELETON_CARDS }, (_, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
        <div key={index}>
          <Skeleton className="aspect-[2/3] w-full" />
          {hasCaption && (
            <div className="pt-2" style={{ height: CARD_CAPTION_HEIGHT }}>
              <Skeleton className="h-4 w-3/4" />
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

function ListSkeleton() {
  return (
    <div
      className="min-h-0 flex-1 overflow-hidden px-8 py-4 [scrollbar-gutter:stable]"
      aria-busy="true"
    >
      <div className="h-10 border-border border-b" />
      {Array.from({ length: SKELETON_ROWS }, (_, index) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          key={index}
          className="flex items-center gap-3 px-2"
          style={{ height: LIST_ROW_HEIGHT }}
        >
          <Skeleton className="aspect-[2/3] w-7" />
          <Skeleton className="h-4 w-1/3" />
        </div>
      ))}
    </div>
  );
}
