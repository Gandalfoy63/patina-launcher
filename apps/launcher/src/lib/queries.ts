import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { DiscoverFilters } from "@patina/bindings/DiscoverFilters";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { ReportEvent } from "@patina/bindings/ReportEvent";
import type { SessionEvent } from "@patina/bindings/SessionEvent";
import type { Settings } from "@patina/bindings/Settings";
import {
  keepPreviousData,
  type QueryClient,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect } from "react";
import { keepArtReady } from "./artMemory";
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
  conversations: ["chat", "conversations"] as const,
  conversation: (userId: number) => ["chat", "conversation", userId] as const,
  // Under "groups", so one event refreshes the list, a group and its messages.
  groups: ["groups", "list"] as const,
  group: (groupId: number) => ["groups", "detail", groupId] as const,
  groupMessages: (groupId: number) => ["groups", "messages", groupId] as const,
  groupEvents: (groupId: number) => ["groups", "events", groupId] as const,
  upcomingEvents: ["groups", "upcoming-events"] as const,
  groupLeaderboard: (groupId: number) => ["groups", "leaderboard", groupId] as const,
  challenges: ["groups", "challenges"] as const,
  gameLeaderboard: (gameId: string) => ["leaderboard", gameId] as const,
};

/** Everything that depends on the catalog, taste or wishlist. */
const DISCOVER_KEYS = [
  ["discover"],
  ["catalog-game"],
  ["wishlist"],
  ["calendar"],
  ["taste"],
  ["favourite-candidates"],
  ["feedback"],
] as const;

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
const LIBRARY_CHANGED_EVENT = "library-changed";
const SESSION_EVENT = "session";
const CATALOG_CHANGED_EVENT = "catalog-changed";
const DOWNLOADS_CHANGED_EVENT = "downloads-changed";
const NOTIFICATION_EVENT = "notification-added";
const REQUESTS_CHANGED_EVENT = "depot-requests-changed";
const SOCIAL_CHANGED_EVENT = "social-changed";
const FEED_CHANGED_EVENT = "feed-changed";
const CHAT_CHANGED_EVENT = "chat-changed";
const GROUPS_CHANGED_EVENT = "groups-changed";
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
        invalidateDiscover(client);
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

/** The ids of the games that changed, or null when anything may have. */
type LibraryChange = string[] | null;
/** Scans, syncs and lookups report in bursts: they are answered once. */
const LIBRARY_BURST_MS = 1000;

function refreshAfterLibraryChange(client: QueryClient, change: LibraryChange) {
  void client.invalidateQueries({ queryKey: keys.games });
  void client.invalidateQueries({ queryKey: keys.stats });
  void client.invalidateQueries({ queryKey: ["search"] });
  invalidateDiscoverQuietly(client);
  if (change === null) {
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
  let timer: number | undefined;
  return {
    add(change: LibraryChange) {
      if (change === null) {
        refreshAfterLibraryChange(client, null);
        return;
      }
      for (const gameId of change) changed.add(gameId);
      timer ??= window.setTimeout(() => {
        timer = undefined;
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
        void client.invalidateQueries({ queryKey: keys.games });
        void client.invalidateQueries({ queryKey: keys.progression });
        // Playtime is what the taste profile is made of.
        invalidateDiscoverQuietly(client);
      }
    });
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
    const groupsChanged = listen(GROUPS_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: ["groups"] });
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
      void notificationAdded.then((unlisten) => unlisten());
      void clipsChanged.then((unlisten) => unlisten());
      void reportReady.then((unlisten) => unlisten());
      void screenshotsChanged.then((unlisten) => unlisten());
      void modsChanged.then((unlisten) => unlisten());
      void socialChanged.then((unlisten) => unlisten());
      void feedChanged.then((unlisten) => unlisten());
      void chatChanged.then((unlisten) => unlisten());
      void groupsChanged.then((unlisten) => unlisten());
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

export const useGroups = (isLinked: boolean) =>
  useQuery({ queryKey: keys.groups, queryFn: api.getGroups, enabled: isLinked });
export const useChatStatus = (isLinked: boolean) =>
  useQuery({ queryKey: keys.chatStatus, queryFn: api.getChatStatus, enabled: isLinked });
export const useDepotStatus = () => useQuery({ queryKey: keys.depot, queryFn: api.depotStatus });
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
