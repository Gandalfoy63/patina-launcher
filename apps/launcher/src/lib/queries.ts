import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { DiscoverFilters } from "@patina/bindings/DiscoverFilters";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { LaunchProgress } from "@patina/bindings/LaunchProgress";
import type { ReportEvent } from "@patina/bindings/ReportEvent";
import type { SessionEvent } from "@patina/bindings/SessionEvent";
import type { Settings } from "@patina/bindings/Settings";
import type { StorePage } from "@patina/bindings/StorePage";
import type { StoreQuery } from "@patina/bindings/StoreQuery";
import {
  type InfiniteData,
  keepPreviousData,
  type Query,
  type QueryClient,
  skipToken,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect } from "react";
import { keepArtReady } from "./artMemory";
import { readStoreCover } from "./coverQueue";
import { api, fileUrl, PatinaError } from "./ipc";

export const keys = {
  bootstrap: ["bootstrap"] as const,
  games: ["games"] as const,
  game: (gameId: string) => ["game", gameId] as const,
  search: (query: string) => ["search", query] as const,
  folders: ["library-folders"] as const,
  platformFolderPresets: ["platform-folder-presets"] as const,
  runners: ["runners"] as const,
  protonDb: (gameId: string) => ["protondb", gameId] as const,
  system: ["system-scan"] as const,
  emulators: ["emulators"] as const,
  dats: ["dats"] as const,
  secrets: ["secrets"] as const,
  accounts: ["accounts"] as const,
  reorganizePlan: ["reorganize-plan"] as const,
  reorganizeUndo: ["reorganize-undo"] as const,
  discover: (filters: object) => ["discover", filters] as const,
  /** The teasers of store pages: a list of them, each with its query after this. */
  storePreview: ["store-preview"] as const,
  /** Discover as it was left, for Back. */
  leftFeed: ["left-feed"] as const,
  browseMenu: ["browse-menu"] as const,
  browseStore: (query: object) => ["browse-store", query] as const,
  storeCover: (catalogId: string) => ["store-cover", catalogId] as const,
  catalogGame: (catalogId: string) => ["catalog-game", catalogId] as const,
  storeMedia: (catalogId: string, wanted: string) => ["store-media", catalogId, wanted] as const,
  gamePrices: (gameId: string) => ["prices", "game", gameId] as const,
  catalogPrices: (catalogId: string) => ["prices", "catalog", catalogId] as const,
  wishlist: ["wishlist"] as const,
  calendar: ["calendar"] as const,
  taste: ["taste"] as const,
  favouriteCandidates: ["favourite-candidates"] as const,
  stats: ["stats"] as const,
  recentUnlocks: ["achievements", "recent"] as const,
  homeFeed: ["feed", "home"] as const,
  completion: (gameId: string) => ["completion", gameId] as const,
  feedback: (itemKey: string) => ["feedback", itemKey] as const,
  gameHistory: (gameId: string) => ["game-history", gameId] as const,
  gameSaves: (gameId: string) => ["game-saves", gameId] as const,
  gameAchievements: (gameId: string) => ["game-achievements", gameId] as const,
  depot: ["depot"] as const,
  // Under "depot", so linking or unlinking refreshes it too.
  depotSystemFiles: ["depot", "system-files"] as const,
  depotPending: ["depot", "pending"] as const,
  depotRequests: ["depot", "requests"] as const,
  depotOpenRequest: (catalogKey: string) => ["depot", "open-request", catalogKey] as const,
  downloads: ["downloads"] as const,
  notifications: ["notifications"] as const,
  setupPlan: (gameId: string) => ["setup-plan", gameId] as const,
  // Under "social", so one event refreshes them all.
  people: ["social", "people"] as const,
  person: (userId: number) => ["social", "person", userId] as const,
  mySocial: ["social", "me"] as const,
  publicLink: ["social", "public-link"] as const,
  reviewYears: ["recap"] as const,
  // Under "feed", so one event refreshes the feed and every review.
  feed: ["feed", "entries"] as const,
  comments: (activityId: number) => ["feed", "comments", activityId] as const,
  reviews: (gameKey: string) => ["feed", "reviews", gameKey] as const,
  invites: ["feed", "invites"] as const,
  depotQuota: ["depot", "quota"] as const,
  collections: ["collections"] as const,
  themes: ["themes"] as const,
  screenshots: (gameId: string) => ["screenshots", gameId] as const,
  clips: (gameId: string) => ["clips", gameId] as const,
  recorder: ["clips", "recorder"] as const,
  plugins: ["plugins"] as const,
  gameMods: (gameId: string) => ["mods", gameId] as const,
  modioStatus: (gameId: string) => ["mods", gameId, "modio"] as const,
  modpacks: (gameKey: string) => ["modpacks", gameKey] as const,
  progression: ["progression"] as const,
  shaderPack: ["emulators", "shader-pack"] as const,
  gameDisplayFilter: (gameId: string) => ["game", gameId, "display-filter"] as const,
  romPatches: (gameId: string) => ["game", gameId, "rom-patches"] as const,
  quickResume: (gameId: string) => ["game", gameId, "quick-resume"] as const,
  gameSaveStates: (gameId: string) => ["game", gameId, "save-states"] as const,
  gameScans: (gameId: string) => ["game", gameId, "scans"] as const,
  gamePorts: (gameId: string) => ["game", gameId, "ports"] as const,
  sunshine: ["streaming", "sunshine"] as const,
  myDevices: ["streaming", "devices"] as const,
  obsScenes: ["streaming", "obs-scenes"] as const,
  spaceForecast: ["downloads", "space-forecast"] as const,
  moveSuggestions: ["storage", "move-suggestions"] as const,
  movableGame: (gameId: string) => ["storage", "movable", gameId] as const,
  gameArchive: (gameId: string) => ["storage", "archive", gameId] as const,
  systemCapabilities: ["system", "capabilities"] as const,
  soundtrack: (gameId: string) => ["soundtrack", gameId] as const,
  speedrun: (gameId: string) => ["speedrun", gameId] as const,
  autoSplitter: (gameId: string) => ["auto-splitter", gameId] as const,
  seriesGames: (name: string) => ["series-games", name] as const,
  gameSystemSettings: (gameId: string) => ["system", "game", gameId] as const,
  nowPlayingPath: ["streaming", "now-playing-path"] as const,
  scanFile: (mediaId: number) => ["scans", "file", mediaId] as const,
  depotBuilds: (depotGameId: string) => ["depot", "builds", depotGameId] as const,
  remapStatus: ["remap", "status"] as const,
  gameLayout: (gameId: string) => ["remap", "layout", gameId] as const,
  sharedLayouts: (gameKey: string) => ["remap", "shared", gameKey] as const,
  controllerCombos: (gameId: string) => ["controller-combos", gameId] as const,
  launchScripts: (gameId: string) => ["launch-scripts", gameId] as const,
  performanceTools: ["performance", "tools"] as const,
  performanceReports: (gameId: string) => ["performance", "reports", gameId] as const,
  gamePerformance: (gameKey: string) => ["performance", "community", gameKey] as const,
  canRun: (gameId: string) => ["performance", "can-run", gameId] as const,
  emulatorData: (gameId: string) => ["emulator-data", gameId] as const,
  shaderCaches: (gameId: string) => ["emulator-data", gameId, "caches"] as const,
  emulatorConfigs: (gameId: string) => ["emulator-data", gameId, "configs"] as const,
  modpack: (modpackId: number) => ["modpacks", "detail", modpackId] as const,
  modpackComments: (modpackId: number) => ["modpacks", "comments", modpackId] as const,
  modpackDraft: (gameId: string) => ["mods", gameId, "modpack-draft"] as const,
  nexusStatus: (gameId: string) => ["mods", gameId, "nexus"] as const,
  modioMods: (gameId: string, query: string) => ["mods", gameId, "modio", "search", query] as const,
  overlaySupport: (gameId: string) => ["overlay", "support", gameId] as const,
  community: (gameId: string) => ["community", gameId] as const,
  compatibility: (gameId: string) => ["compatibility", gameId] as const,
  // Under "chat", so one event refreshes the list, the thread and the count.
  chatStatus: ["chat", "status"] as const,
  /** A changed picture has another key, so one is only ever read once. */
  avatar: (userId: number, changedAt: number) => ["avatar", userId, changedAt] as const,
  depotCover: (depotGameId: string) => ["depot-cover", depotGameId] as const,
  depotTools: ["depot", "tools"] as const,
  // Under "social", so a change of profile or privacy refreshes it.
  retroProfile: (userId: number) => ["social", "retro", userId] as const,
  conversations: ["chat", "conversations"] as const,
  conversation: (userId: number) => ["chat", "conversation", userId] as const,
  challenges: ["challenges"] as const,
  gameLeaderboard: (gameId: string) => ["leaderboard", gameId] as const,
};

/** Everything that depends on the catalog, taste or wishlist. */
const DISCOVER_KEYS = [
  keys.storePreview,
  ["discover"],
  ["catalog-game"],
  ["wishlist"],
  ["calendar"],
  ["taste"],
  ["favourite-candidates"],
  ["feedback"],
] as const;

/** Every page of every store list, and what the search field suggests. */
const BROWSE_LISTS = ["browse-store"] as const;

/** What the backend chose for one profile, its limits and the content filter. */
const CHOSEN_KEYS = new Set<unknown>([
  ...DISCOVER_KEYS.map(([name]) => name).filter((name) => name !== "feedback"),
  BROWSE_LISTS[0],
  keys.browseMenu[0],
  keys.leftFeed[0],
]);
const isChosen = (query: Query) => CHOSEN_KEYS.has(query.queryKey[0]);

/**
 * Takes the store's games off every screen and out of memory, then reads what
 * is on screen again. For a change of who may see what: games that were right
 * before must not stay while the store is slow or out of reach.
 */
export function forgetStoreGames(client: QueryClient) {
  void client.resetQueries({ predicate: isChosen });
}

/** After another profile, or other limits: everything is read again, the store from nothing. */
export function readForProfile(client: QueryClient) {
  forgetStoreGames(client);
  void client.invalidateQueries({ predicate: (query) => !isChosen(query) });
}

/** Shows or takes away the heart in the lists already read, which stay where they are. */
export function showWish(client: QueryClient, catalogId: string, isWishlisted: boolean) {
  const mark = (page: StorePage): StorePage =>
    page.items.some((item) => item.catalog_id === catalogId)
      ? {
          ...page,
          items: page.items.map((item) =>
            item.catalog_id === catalogId ? { ...item, is_wishlisted: isWishlisted } : item,
          ),
        }
      : page;
  client.setQueriesData<InfiniteData<StorePage, number | null> | StorePage>(
    { queryKey: BROWSE_LISTS },
    (data) => {
      if (!data) return data;
      return "pages" in data ? { ...data, pages: data.pages.map(mark) } : mark(data);
    },
  );
}

/** Discover as it opens. */
export const NO_FILTERS: DiscoverFilters = {
  platform: null,
  genre: null,
  era: null,
  max_price_cents: null,
  ownership: "all",
  players: null,
};

/** After a press that changes what Discover shows: read it all again now. */
export function invalidateDiscover(client: QueryClient) {
  for (const queryKey of DISCOVER_KEYS) void client.invalidateQueries({ queryKey });
}

/**
 * After a change nobody asked for: what is on screen stays as it is, so no row
 * reorders under the reader. The rest is read now, ready for the next visit.
 */
function invalidateDiscoverQuietly(client: QueryClient) {
  for (const queryKey of DISCOVER_KEYS) {
    void client.invalidateQueries({ queryKey, refetchType: "none" });
  }
  readOutdatedFeed(client);
}

/** Reads the feed again while Discover is not on screen, so it opens up to date. */
function readOutdatedFeed(client: QueryClient) {
  void client.refetchQueries({
    queryKey: ["discover"],
    type: "inactive",
    predicate: (query) => query.state.isInvalidated,
  });
}

/** Brings the store catalog up to date while a screen that shows it is open. */
export function useCatalogRefresh() {
  const client = useQueryClient();
  useEffect(() => {
    void api.refreshCatalog(false);
    // Once the screen has let go of its queries: what changed meanwhile.
    return () => void setTimeout(() => readOutdatedFeed(client));
  }, [client]);
}

// Names of the events the backend emits; they match the Rust constants.
export const LIBRARY_CHANGED_EVENT = "library-changed";
const SESSION_EVENT = "session";
const LAUNCH_PROGRESS_EVENT = "launch-progress";
export const CATALOG_CHANGED_EVENT = "catalog-changed";
const DOWNLOADS_CHANGED_EVENT = "downloads-changed";
const NOTIFICATION_EVENT = "notification-added";
const REQUESTS_CHANGED_EVENT = "depot-requests-changed";
const SOCIAL_CHANGED_EVENT = "social-changed";
const FEED_CHANGED_EVENT = "feed-changed";
const CHAT_CHANGED_EVENT = "chat-changed";
const SAVE_STATES_CHANGED_EVENT = "save-states-changed";
const CLIPS_CHANGED_EVENT = "clips-changed";
const PERFORMANCE_REPORT_EVENT = "performance-report";
const SCREENSHOTS_CHANGED_EVENT = "screenshots-changed";
const MODS_CHANGED_EVENT = "mods-changed";
const CHALLENGES_CHANGED_EVENT = "challenges-changed";
export const DOWNLOAD_PROGRESS_EVENT = "download-progress";
export const DEPOT_LINK_EVENT = "depot-link";
export const DISCORD_LOGIN_EVENT = "discord-login";

/**
 * For data whose every change is announced, by an event or by the mutation that
 * made it: reading it again on each mount would only cost time.
 */
const ANNOUNCED = { staleTime: Number.POSITIVE_INFINITY } as const;
/** For keys that make an entry per typed text or filter: they are dropped after a while. */
export const SHORT_LIVED_MS = 5 * 60_000;

export const useBootstrap = () =>
  useQuery({ queryKey: keys.bootstrap, queryFn: api.getBootstrap, ...ANNOUNCED });
export const useGames = () =>
  useQuery({ queryKey: keys.games, queryFn: api.listGames, ...ANNOUNCED });

export const gameQuery = (gameId: string) => ({
  queryKey: keys.game(gameId),
  queryFn: () => api.getGame(gameId),
});

export const storeGameQuery = (catalogId: string) => ({
  queryKey: keys.catalogGame(catalogId),
  queryFn: () => api.getCatalogGame(catalogId),
});

export const libraryStatsQuery = { queryKey: keys.stats, queryFn: api.getLibraryStats };

/** `keepsPrevious`: another game stays in place until this one is there. */
export const useGame = (gameId: string, keepsPrevious = false) =>
  useQuery({
    ...gameQuery(gameId),
    placeholderData: keepsPrevious ? keepPreviousData : undefined,
    // A game that is gone does not come back by asking twice.
    retry: (failures, error) =>
      failures < 1 && !(error instanceof PatinaError && error.code === "not_found"),
  });

/** Moving over a list passes many games: only one stayed on this long is read ahead. */
const PREFETCH_AFTER_MS = 150;
let prefetchTimer: number | undefined;

/** Reads a game and its art as the pointer or focus rests on its link, so its page opens at once. */
export function usePrefetchGame() {
  const client = useQueryClient();
  return useCallback(
    (game: GameSummary) => {
      window.clearTimeout(prefetchTimer);
      prefetchTimer = window.setTimeout(() => {
        void client.prefetchQuery(gameQuery(game.id));
        keepArtReady(fileUrl(game.hero_path ?? game.header_path));
      }, PREFETCH_AFTER_MS);
    },
    [client],
  );
}

export function useSearch(query: string) {
  const trimmed = query.trim();
  return useQuery({
    queryKey: keys.search(trimmed),
    queryFn: () => api.searchGames(trimmed),
    enabled: trimmed.length > 0,
    placeholderData: (previous) => previous,
    gcTime: SHORT_LIVED_MS,
  });
}

/** Long enough to look at a few games and come back to the same place. */
const BROWSE_KEPT_MS = 30 * 60_000;

/**
 * A store list, page after page. It never reads itself again behind the
 * reader: that would ask for every page and move what is on screen. Refresh
 * starts it over from its first page, which replaces the old ones once it is there.
 */
export function useStorePages(query: StoreQuery) {
  const client = useQueryClient();
  const queryKey = keys.browseStore(query);
  const pages = useInfiniteQuery({
    queryKey,
    queryFn: ({ pageParam }) => api.browseStore(query, pageParam),
    initialPageParam: null as number | null,
    getNextPageParam: (page) => page.next_cursor,
    // A new function each time, unlike `keepPreviousData`: with the same one
    // React Query would go on showing a list that `forgetStoreGames` took away.
    placeholderData: (previous) => previous,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: BROWSE_KEPT_MS,
  });
  const refresh = useMutation({
    mutationFn: ({ wanted, isForced }: { wanted: StoreQuery; isForced: boolean }) =>
      api.browseStore(wanted, null, isForced),
    onSuccess: async (page, { wanted }) => {
      const key = keys.browseStore(wanted);
      // A next page still on its way would bring the old ones back with it.
      await client.cancelQueries({ queryKey: key, exact: true });
      client.setQueryData<InfiniteData<StorePage, number | null>>(key, {
        pages: [page],
        pageParams: [null],
      });
    },
  });
  return { pages, refresh };
}

/** One text goes on from the other: "hol" and "hollow". */
const isSameTyping = (left: string, right: string) =>
  left !== "" && right !== "" && (left.startsWith(right) || right.startsWith(left));

/**
 * Store games for the search field, once typing has paused; `text` is empty
 * until then. The last ones stay while more of the same words is typed.
 */
export function useStoreSuggestions(query: StoreQuery) {
  return useQuery({
    queryKey: [...keys.browseStore(query), "suggestions"],
    queryFn: () => api.browseStore(query, null),
    enabled: query.text !== "",
    placeholderData: (previous, previousQuery) => {
      const last = previousQuery?.queryKey[1] as StoreQuery | undefined;
      return last && isSameTyping(last.text, query.text) ? previous : undefined;
    },
    gcTime: SHORT_LIVED_MS,
    retry: false,
  });
}

/** The cover of a store card on screen, read in turn when the list came without it. */
export function useQueuedCover(catalogId: string | null, known: string | null): string | null {
  const cover = useQuery({
    queryKey: keys.storeCover(catalogId ?? ""),
    queryFn: ({ signal }) => readStoreCover(catalogId ?? "", signal),
    enabled: known === null && catalogId !== null,
    // A game without a cover today may have one on the next visit.
    staleTime: (query) => (query.state.data ? Number.POSITIVE_INFINITY : SHORT_LIVED_MS),
    gcTime: BROWSE_KEPT_MS,
    retry: false,
  });
  return known ?? cover.data ?? null;
}

const SETTINGS_WRITE = ["update-settings"] as const;

/**
 * Settings change on screen at once and are saved behind it. Writes run one
 * after the other, and only the last one reads the result back, so an answer
 * to an earlier press never undoes a later one.
 */
export function useUpdateSettings() {
  const client = useQueryClient();
  const show = (settings: Settings) =>
    client.setQueryData<Bootstrap>(keys.bootstrap, (now) => now && { ...now, settings });
  return useMutation({
    mutationKey: SETTINGS_WRITE,
    scope: { id: SETTINGS_WRITE[0] },
    mutationFn: (settings: Settings) => api.updateSettings(settings),
    onMutate: async (settings) => {
      const previous = client.getQueryData<Bootstrap>(keys.bootstrap)?.settings;
      show(settings);
      await client.cancelQueries({ queryKey: keys.bootstrap });
      return { previous };
    },
    onSuccess: (saved) => {
      if (client.isMutating({ mutationKey: SETTINGS_WRITE }) === 1) show(saved);
    },
    onError: (_error, _settings, context) => {
      if (context?.previous && client.isMutating({ mutationKey: SETTINGS_WRITE }) === 1) {
        show(context.previous);
      }
    },
    onSettled: (_saved, _error, settings, context) => {
      // The content filter decides which games the library and Discover list.
      if (settings.hide_adult_content !== context?.previous?.hide_adult_content) {
        void client.invalidateQueries({ queryKey: keys.games });
        void client.invalidateQueries({ queryKey: ["search"] });
        forgetStoreGames(client);
      }
      // It chooses between two sizes of every picture.
      if (settings.sharp_pictures !== context?.previous?.sharp_pictures) {
        void client.invalidateQueries({ queryKey: keys.games });
        void client.invalidateQueries({ queryKey: ["game"] });
        invalidateDiscover(client);
      }
      if (client.isMutating({ mutationKey: SETTINGS_WRITE }) > 1) return;
      void client.invalidateQueries({ queryKey: keys.bootstrap });
    },
  });
}

export function useImportLibrary() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: api.importLibrary,
    onSuccess: () => client.invalidateQueries({ queryKey: keys.games }),
  });
}

export function useLaunchGame() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (gameId: string) => api.launchGame(gameId),
    onSettled: (_data, _error, gameId) => client.invalidateQueries({ queryKey: keys.game(gameId) }),
  });
}

const LAUNCHING = ["launching"];

/** The game being started and what it waits for, or null. Only the backend's events fill it. */
export function useLaunchProgress(): LaunchProgress | null {
  const { data } = useQuery<LaunchProgress | null>({
    queryKey: LAUNCHING,
    queryFn: skipToken,
    staleTime: Number.POSITIVE_INFINITY,
  });
  return data ?? null;
}

function setLaunchProgress(client: QueryClient, progress: LaunchProgress) {
  client.setQueryData<LaunchProgress | null>(LAUNCHING, (current) => {
    if (progress.step !== null) return progress;
    // The end of one launch says nothing about another.
    return current?.game_id === progress.game_id ? null : (current ?? null);
  });
}

/** The ids of the games that changed, or null when anything may have. */
type LibraryChange = string[] | null;
/** Scans, syncs and lookups report in bursts: they are answered once. */
const LIBRARY_BURST_MS = 1000;

/**
 * Games that came in by an import, a scan or a sync are not for sale any more.
 * A list on screen stays as it is, and is read again when it is next opened;
 * Back to Discover shows it without them.
 */
function outdateStoreLists(client: QueryClient) {
  client.removeQueries({ queryKey: BROWSE_LISTS, type: "inactive" });
  void client.invalidateQueries({ queryKey: BROWSE_LISTS, refetchType: "none" });
  client.removeQueries({ queryKey: keys.leftFeed });
}

function refreshAfterLibraryChange(client: QueryClient, change: LibraryChange) {
  void client.invalidateQueries({ queryKey: keys.games });
  void client.invalidateQueries({ queryKey: keys.stats });
  void client.invalidateQueries({ queryKey: ["search"] });
  invalidateDiscoverQuietly(client);
  if (change === null) {
    outdateStoreLists(client);
    void client.invalidateQueries({ queryKey: keys.depot });
    void client.invalidateQueries({ queryKey: ["game"] });
    // A game that was removed or merged leaves its collections too.
    void client.invalidateQueries({ queryKey: keys.collections });
    return;
  }
  // The link's own state only: requests and quota are calls to the Depot.
  void client.invalidateQueries({ queryKey: keys.depot, exact: true });
  for (const gameId of change) void client.invalidateQueries({ queryKey: keys.game(gameId) });
}

/** Someone's own action shows at once; the ids of background work are gathered first. */
function createLibraryRefresh(client: QueryClient) {
  const changed = new Set<string>();
  /** Every id heard of: a game the library hides is only new once. */
  const known = new Set<string>();
  let timer: number | undefined;
  /**
   * Whether games joined the library. Artwork and metadata passes name games
   * too, and must not cost the reader the place in a long list.
   */
  const hasNewGames = (gameIds: string[]) => {
    for (const game of client.getQueryData<GameSummary[]>(keys.games) ?? []) known.add(game.id);
    const newIds = gameIds.filter((gameId) => !known.has(gameId));
    for (const gameId of newIds) known.add(gameId);
    return newIds.length > 0;
  };
  return {
    add(change: LibraryChange) {
      if (change === null) {
        refreshAfterLibraryChange(client, null);
        return;
      }
      for (const gameId of change) changed.add(gameId);
      timer ??= window.setTimeout(() => {
        timer = undefined;
        if (hasNewGames([...changed])) outdateStoreLists(client);
        refreshAfterLibraryChange(client, [...changed]);
        changed.clear();
      }, LIBRARY_BURST_MS);
    },
    stop: () => window.clearTimeout(timer),
  };
}

/** Keeps cached data in step with what the backend changes on its own. */
export function useBackendEvents() {
  const client = useQueryClient();
  useEffect(() => {
    const catalogChanged = listen<boolean>(CATALOG_CHANGED_EVENT, ({ payload: showsNow }) =>
      showsNow ? invalidateDiscover(client) : invalidateDiscoverQuietly(client),
    );
    const libraryRefresh = createLibraryRefresh(client);
    const libraryChanged = listen<LibraryChange>(LIBRARY_CHANGED_EVENT, ({ payload }) =>
      libraryRefresh.add(payload),
    );
    const session = listen<SessionEvent>(SESSION_EVENT, (event) => {
      void client.invalidateQueries({ queryKey: keys.game(event.payload.game_id) });
      if (event.payload.state === "stopped") {
        setLaunchProgress(client, { game_id: event.payload.game_id, step: null });
        void client.invalidateQueries({ queryKey: keys.games });
        void client.invalidateQueries({ queryKey: keys.progression });
        // Playtime is what the taste profile is made of.
        invalidateDiscoverQuietly(client);
      }
    });
    const launchProgress = listen<LaunchProgress>(LAUNCH_PROGRESS_EVENT, ({ payload }) =>
      setLaunchProgress(client, payload),
    );
    const downloadsChanged = listen(DOWNLOADS_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: keys.downloads });
    });
    const socialChanged = listen(SOCIAL_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: ["social"] });
    });
    const feedChanged = listen(FEED_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: ["feed"] });
    });
    const chatChanged = listen(CHAT_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: ["chat"] });
    });
    const saveStatesChanged = listen(SAVE_STATES_CHANGED_EVENT, () => {
      void client.invalidateQueries({
        predicate: (query) => query.queryKey[0] === "game" && query.queryKey[2] === "save-states",
      });
    });
    const challengesChanged = listen(CHALLENGES_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: keys.challenges });
    });
    const reportReady = listen<ReportEvent>(PERFORMANCE_REPORT_EVENT, (event) => {
      void client.invalidateQueries({ queryKey: keys.performanceReports(event.payload.game_id) });
    });
    const clipsChanged = listen<string>(CLIPS_CHANGED_EVENT, (event) => {
      void client.invalidateQueries({ queryKey: keys.clips(event.payload) });
    });
    const screenshotsChanged = listen<string>(SCREENSHOTS_CHANGED_EVENT, (event) => {
      void client.invalidateQueries({ queryKey: keys.screenshots(event.payload) });
    });
    const modsChanged = listen(MODS_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: ["mods"] });
    });
    const notificationAdded = listen(NOTIFICATION_EVENT, () => {
      void client.invalidateQueries({ queryKey: keys.notifications });
    });
    const requestsChanged = listen(REQUESTS_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: keys.depotRequests });
      void client.invalidateQueries({ queryKey: ["depot", "open-request"] });
    });
    return () => {
      libraryRefresh.stop();
      void launchProgress.then((unlisten) => unlisten());
      void notificationAdded.then((unlisten) => unlisten());
      void clipsChanged.then((unlisten) => unlisten());
      void reportReady.then((unlisten) => unlisten());
      void screenshotsChanged.then((unlisten) => unlisten());
      void modsChanged.then((unlisten) => unlisten());
      void socialChanged.then((unlisten) => unlisten());
      void feedChanged.then((unlisten) => unlisten());
      void chatChanged.then((unlisten) => unlisten());
      void challengesChanged.then((unlisten) => unlisten());
      void saveStatesChanged.then((unlisten) => unlisten());
      void requestsChanged.then((unlisten) => unlisten());
      void downloadsChanged.then((unlisten) => unlisten());
      void catalogChanged.then((unlisten) => unlisten());
      void libraryChanged.then((unlisten) => unlisten());
      void session.then((unlisten) => unlisten());
    };
  }, [client]);
}

export const usePeople = () => useQuery({ queryKey: keys.people, queryFn: api.getPeople });
export const useMySocial = (isLinked = true) =>
  useQuery({ queryKey: keys.mySocial, queryFn: api.getMySocialProfile, enabled: isLinked });
export const useChatStatus = (isLinked: boolean) =>
  useQuery({ queryKey: keys.chatStatus, queryFn: api.getChatStatus, enabled: isLinked });
export const useDepotStatus = () => useQuery({ queryKey: keys.depot, queryFn: api.depotStatus });
/** Games the Depot still checks. Refreshed every minute while shown. */
export const usePendingGames = () =>
  useQuery({
    queryKey: keys.depotPending,
    queryFn: api.depotPendingGames,
    refetchInterval: 60_000,
    retry: false,
  });
/** Brings the Depot's games in now. The library hears of it by itself. */
export const useSyncDepot = () => useMutation({ mutationFn: api.syncDepot });
/** Refreshed every minute while shown: the owner answers from elsewhere. */
export const useDepotRequests = (isLinked: boolean) =>
  useQuery({
    queryKey: keys.depotRequests,
    queryFn: api.depotRequests,
    enabled: isLinked,
    refetchInterval: 60_000,
  });
export const useDownloads = () =>
  useQuery({ queryKey: keys.downloads, queryFn: api.listDownloads });

export const useNotifications = () =>
  useQuery({ queryKey: keys.notifications, queryFn: api.listNotifications });

export const useCollections = () =>
  useQuery({ queryKey: keys.collections, queryFn: api.listCollections, ...ANNOUNCED });

export const useThemes = () =>
  useQuery({ queryKey: keys.themes, queryFn: api.listThemes, ...ANNOUNCED });

/**
 * Screenshots, hero, logo and trailer for a store game, downloaded on first
 * use and cached on disk for a week; never refetched while the app runs.
 */
export const useStoreMedia = (
  catalogId: string | null,
  wanted: "hover" | "featured",
  isEnabled = true,
) =>
  useQuery({
    queryKey: keys.storeMedia(catalogId ?? "", wanted),
    queryFn: () => api.getStoreMedia(catalogId ?? "", wanted),
    enabled: isEnabled && catalogId !== null,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
