import { cx, Skeleton } from "@patina/ui";
import {
  QueryClient,
  QueryClientProvider,
  type QueryKey,
  useQueryClient,
} from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { createHashRouter, RouterProvider } from "react-router";
import { QueryError } from "./components/ErrorMessage";
import { RouteError } from "./components/RouteError";
import { I18nProvider } from "./i18n/I18nProvider";
import { LaunchOverlay } from "./launch/LaunchOverlay";
import { useBigPicture } from "./lib/bigPicture";
import { api } from "./lib/ipc";
import {
  gameQuery,
  keys,
  libraryStatsQuery,
  NO_FILTERS,
  storeGameQuery,
  useBootstrap,
} from "./lib/queries";
import { useReduceMotionSetting } from "./lib/useAppearance";
import { isOverlayWindow } from "./lib/window";
import { Overlay } from "./overlay/Overlay";
import { BigPictureHome } from "./screens/BigPictureHome";
import { GamePage } from "./screens/GamePage";
import { Home } from "./screens/Home";
import { Library } from "./screens/Library";
import { Onboarding } from "./screens/Onboarding";
import { LibraryLayout } from "./shell/LibraryLayout";
import { Shell } from "./shell/Shell";

/**
 * Screens other than Home, the library and a game's page load on their own,
 * so the window opens without reading them all. The page before stays until
 * the next is there.
 */
const screens = {
  chat: () => import("./screens/Chat").then(({ Chat }) => ({ Component: Chat })),
  discover: () => import("./screens/Discover").then(({ Discover }) => ({ Component: Discover })),
  downloads: () =>
    import("./screens/Downloads").then(({ Downloads }) => ({ Component: Downloads })),
  feed: () => import("./screens/Feed").then(({ Feed }) => ({ Component: Feed })),
  friends: () => import("./screens/Friends").then(({ Friends }) => ({ Component: Friends })),
  person: () =>
    import("./screens/PersonPage").then(({ PersonPage }) => ({ Component: PersonPage })),
  requests: () => import("./screens/Requests").then(({ Requests }) => ({ Component: Requests })),
  series: () =>
    import("./screens/SeriesPage").then(({ SeriesPage }) => ({ Component: SeriesPage })),
  settings: () => import("./screens/Settings").then(({ Settings }) => ({ Component: Settings })),
  stats: () => import("./screens/Stats").then(({ Stats }) => ({ Component: Stats })),
  storeGame: () =>
    import("./screens/StoreGame").then(({ StoreGame }) => ({ Component: StoreGame })),
  storeBrowse: () =>
    import("./screens/StoreBrowse").then(({ StoreBrowse }) => ({ Component: StoreBrowse })),
  search: () => import("./screens/Search").then(({ Search }) => ({ Component: Search })),
  recap: () =>
    import("./screens/YearInReview").then(({ YearInReview }) => ({ Component: YearInReview })),
};

/** Once the window has settled, reads the other screens one by one, so opening them is instant. */
const PRELOAD_DELAY_MS = 4_000;
const PRELOAD_GAP_MS = 250;

async function preloadScreens(client: QueryClient) {
  // The feed takes the longest to put together; Discover opens with it.
  await client.prefetchQuery({
    queryKey: keys.discover(NO_FILTERS),
    queryFn: () => api.getDiscover(NO_FILTERS),
    staleTime: Number.POSITIVE_INFINITY,
  });
  for (const load of Object.values(screens)) {
    // A screen that cannot load now is asked for again when it is opened.
    await load().catch(() => undefined);
    await new Promise((resolve) => setTimeout(resolve, PRELOAD_GAP_MS));
  }
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // Data is local, so refetching on focus only adds work; events keep it fresh.
      refetchOnWindowFocus: false,
      retry: 1,
      staleTime: 30_000,
      // A screen opened again shows what it had and refreshes behind it, never
      // its skeletons. What grows without end sets its own limit (SHORT_LIVED_MS).
      gcTime: Number.POSITIVE_INFINITY,
      // These are commands to this computer: they work without a network.
      networkMode: "always",
    },
    mutations: { networkMode: "always" },
  },
});

/** Past this, a page opens on its skeleton: a press must not seem lost. */
const READ_FIRST_LIMIT_MS = 200;

/**
 * For pages made of one answer from this computer: the page before stays until
 * it is there, a few milliseconds later, instead of an empty page between two.
 */
async function readFirst(query: { queryKey: QueryKey; queryFn: () => Promise<unknown> }) {
  if (queryClient.getQueryData(query.queryKey) === undefined) {
    // A failed read is left to the page, which asks again and shows the error.
    await Promise.race([
      queryClient.prefetchQuery(query),
      new Promise((resolve) => setTimeout(resolve, READ_FIRST_LIMIT_MS)),
    ]);
  }
  return null;
}

/** Home is the hero layout in Big Picture, the rows layout on the desktop. */
function HomeRoute() {
  const bigPicture = useBigPicture();
  return bigPicture.data?.is_on ? <BigPictureHome /> : <Home />;
}

const router = createHashRouter([
  {
    element: <Shell />,
    errorElement: <RouteError />,
    HydrateFallback: () => null,
    children: [
      {
        // Inside the shell: a broken page leaves the navigation working.
        errorElement: <RouteError />,
        children: [
          { index: true, element: <HomeRoute /> },
          { path: "discover", lazy: screens.discover },
          { path: "discover/browse", lazy: screens.storeBrowse },
          { path: "search", lazy: screens.search },
          {
            path: "store/:catalogId",
            lazy: screens.storeGame,
            loader: ({ params }) => readFirst(storeGameQuery(params.catalogId ?? "")),
          },
          { path: "stats", lazy: screens.stats, loader: () => readFirst(libraryStatsQuery) },
          { path: "recap/:year?", lazy: screens.recap },
          {
            element: <LibraryLayout />,
            children: [
              { path: "library", element: <Library /> },
              {
                path: "game/:gameId",
                element: <GamePage />,
                loader: ({ params }) => readFirst(gameQuery(params.gameId ?? "")),
              },
              { path: "series/:name", lazy: screens.series },
            ],
          },
          { path: "downloads", lazy: screens.downloads },
          { path: "requests", lazy: screens.requests },
          { path: "feed", lazy: screens.feed },
          { path: "friends", lazy: screens.friends },
          { path: "people/:userId", lazy: screens.person },
          { path: "chat", lazy: screens.chat },
          { path: "chat/:userId", lazy: screens.chat },
          { path: "settings", lazy: screens.settings },
        ],
      },
    ],
  },
]);

function Root() {
  const bootstrap = useBootstrap();
  useReduceMotionSetting(bootstrap.data?.settings);
  const wasOnboarding = useRef(false);
  const isAppShown = !isOverlayWindow && bootstrap.data?.settings.is_onboarded === true;
  const client = useQueryClient();
  useEffect(() => {
    if (!isAppShown) return;
    // Known before Home asks, so its account card is not put in above the rows later.
    void client.prefetchQuery({ queryKey: keys.accounts, queryFn: api.getAccounts });
  }, [client, isAppShown]);
  useEffect(() => {
    if (!isAppShown) return;
    const timer = setTimeout(() => void preloadScreens(client), PRELOAD_DELAY_MS);
    return () => clearTimeout(timer);
  }, [client, isAppShown]);
  const hasStarted = !isOverlayWindow && bootstrap.isSuccess;
  useEffect(() => {
    // Only a window that got this far ends a new version's trial.
    if (hasStarted) void api.confirmAppStarted();
  }, [hasStarted]);
  if (bootstrap.isPending) {
    return (
      <div className="launch-late flex h-full" aria-busy="true">
        <Skeleton className="h-full w-56 rounded-none" />
      </div>
    );
  }
  if (bootstrap.isLoadingError) {
    return (
      <I18nProvider language="system">
        <div className="p-8">
          <QueryError error={bootstrap.error} onRetry={() => void bootstrap.refetch()} />
        </div>
      </I18nProvider>
    );
  }
  if (!bootstrap.data.settings.is_onboarded) wasOnboarding.current = true;
  if (isOverlayWindow) {
    return (
      <I18nProvider language={bootstrap.data.settings.language}>
        <Overlay settings={bootstrap.data.settings} />
      </I18nProvider>
    );
  }
  return (
    <I18nProvider language={bootstrap.data.settings.language}>
      {bootstrap.data.settings.is_onboarded ? (
        <div className={cx("h-full", wasOnboarding.current && "launch-app-enter")}>
          <RouterProvider router={router} />
          <LaunchOverlay trigger="app-start" />
        </div>
      ) : (
        <Onboarding />
      )}
    </I18nProvider>
  );
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Root />
    </QueryClientProvider>
  );
}
